//! What stands in each cell, with shared texts looked up: a save may number those anew.

use std::collections::BTreeMap;

use office_package::{Contents, Package, attribute, elements, is_on, prefixed, text_of};

use super::looks::of_a_setting;
use super::named;
use super::runs::{self, Look};

#[derive(Debug, Default, PartialEq)]
struct Cell {
    formula: bool,
    /// The value typed there; a formula's is worked out again.
    value: Value,
    /// Some of its text looks different from the rest.
    formatted: bool,
}

#[derive(Debug, Default, PartialEq)]
enum Value {
    #[default]
    None,
    Number(f64),
    Bool(bool),
    /// Written as text, or as a number in the style of a date.
    Date,
    /// Without its spacing, which XML readers and writers treat differently.
    Text(String),
}

impl Value {
    fn is(&self, other: &Self) -> bool {
        self == other || matches!((self, other), (Self::Date, Self::Number(_)) | (Self::Number(_), Self::Date))
    }
}

/// A cell's column and row, from 1 on.
type At = (u32, u32);

/// The cells of every sheet, by the sheet's name and the cell's place.
#[derive(Default)]
pub struct Cells(BTreeMap<(String, At), Cell>);

impl Cells {
    pub fn missing_from(&self, after: &Self) -> Vec<&'static str> {
        let mut lost = Vec::new();
        let mut miss = |what| {
            if !lost.contains(&what) {
                lost.push(what);
            }
        };
        for (place, cell) in &self.0 {
            let now = after.0.get(place);
            if cell.formula {
                if !now.is_some_and(|now| now.formula) {
                    miss("a formula");
                }
            } else if now.is_none_or(|now| !now.formula && !cell.value.is(&now.value)) {
                miss("a value");
            } else if cell.formatted && !now.is_some_and(|now| now.formatted) {
                miss("formatting inside a cell");
            }
        }
        lost
    }
}

/// What the cells of all sheets share.
#[derive(Default)]
struct Shared {
    texts: Vec<String>,
    /// The looks inside each of those texts.
    looks: Vec<Vec<Look>>,
    styles: Vec<Look>,
}

pub fn read(package: &Package, contents: &mut Contents) -> Result<Cells, String> {
    let mut shared = Shared::default();
    if let Some(xml) = package.of_kind("sharedStrings") {
        text_of(xml, "si", &["t"], &["rPh"], |_, text| shared.texts.push(solid(&text)))?;
        shared.looks = runs::inside(xml, "si")?;
    }
    if let Some(xml) = package.of_kind("styles") {
        shared.styles = runs::styles(xml)?;
    }
    let mut cells = Cells::default();
    // How Japanese names are read: many workbooks keep it, few show it above the cell.
    let (mut guides, mut shown) = (package.of_kind("sharedStrings").is_some_and(has_guides), false);
    for (name, path) in sheets(package)? {
        let xml = package.part(&path).ok_or("a sheet is missing in it")?;
        elements(xml, |element| {
            if let Some(what) = named(element) {
                contents.add(what, 1);
            }
            if let Some((what, which)) = of_a_setting(element, package.has_macros) {
                contents.add_look(what, which);
            }
            guides |= element.local_name().as_ref() == "rPh";
            shown |= ["ph", "phonetic"].into_iter().any(|key| is_on(attribute(element, key)));
        })?;
        read_sheet(xml, &name, &shared, &mut cells)?;
    }
    if guides && shown {
        contents.add("the phonetic guides", 1);
    }
    Ok(cells)
}

fn has_guides(texts: &[u8]) -> bool {
    String::from_utf8_lossy(texts).contains("<rPh")
}

fn solid(text: &str) -> String {
    // Excel writes a carriage return this way.
    text.replace("_x000D_", "").replace("_x000d_", "").split_whitespace().collect()
}

/// Every worksheet's name and part.
fn sheets(package: &Package) -> Result<Vec<(String, String)>, String> {
    let targets = package.targets("xl/workbook.xml")?;
    let mut sheets = Vec::new();
    let xml = package.part("xl/workbook.xml").ok_or("no workbook in it")?;
    elements(xml, |element| {
        if element.local_name().as_ref() == "sheet"
            && let (Some(name), Some(id)) = (attribute(element, "name"), prefixed(element, "id"))
            && let Some(path) = targets.get(&id)
        {
            sheets.push((name, path.clone()));
        }
    })?;
    Ok(sheets)
}

/// What a cell's own tag says.
struct Tag {
    at: At,
    kind: String,
    style: usize,
    formula: bool,
}

fn read_sheet(xml: &[u8], sheet: &str, shared: &Shared, cells: &mut Cells) -> Result<(), String> {
    let mut tags: Vec<Tag> = Vec::new();
    // One formula fills all of these; whoever opens the file works them out again.
    let mut filled = Vec::new();
    let ((mut column, mut row), mut in_cell) = ((0, 0), false);
    elements(xml, |element| match element.local_name().as_ref() {
        "row" => {
            // A row or a cell that doesn't say its place follows the one before.
            row = attribute(element, "r").and_then(|r| r.parse().ok()).unwrap_or(row + 1);
            (column, in_cell) = (0, false);
        }
        "c" => {
            let place = attribute(element, "r").as_deref().and_then(at).unwrap_or((column + 1, row));
            column = place.0;
            in_cell = true;
            let kind = attribute(element, "t").unwrap_or_default();
            let style = attribute(element, "s").and_then(|s| s.parse().ok()).unwrap_or_default();
            tags.push(Tag { at: place, kind, style, formula: false });
        }
        // Rules after the cells have formulas in an `f` too.
        "f" if in_cell => {
            if let Some(last) = tags.last_mut() {
                last.formula = true;
            }
            if attribute(element, "t").is_some_and(|t| t == "array" || t == "dataTable")
                && let Some((from, to)) = attribute(element, "ref").as_deref().and_then(range)
                && from != to
            {
                filled.push((from, to));
            }
        }
        "v" | "is" | "t" => {}
        _ => in_cell = false,
    })?;
    let inline = if tags.iter().any(|tag| tag.kind == "inlineStr") { runs::inside(xml, "c")? } else { Vec::new() };
    text_of(xml, "c", &["v", "t"], &["rPh", "f"], |nth, text| {
        let Some(tag) = tags.get(nth) else { return };
        let mut looks = inline.get(nth);
        let value = match tag.kind.as_str() {
            "s" => text.trim().parse().ok().and_then(|i: usize| {
                looks = shared.looks.get(i);
                shared.texts.get(i).cloned().map(Value::Text)
            }),
            "d" => Some(Value::Date),
            "b" => Some(Value::Bool(matches!(text.trim(), "1" | "true"))),
            "" | "n" => text.trim().parse().ok().map(Value::Number),
            _ => Some(Value::Text(solid(&text))),
        };
        let value = value.filter(|v| *v != Value::Text(String::new())).unwrap_or_default();
        let by_another = || filled.iter().any(|range| holds(range, tag.at));
        if tag.formula || (value != Value::None && !by_another()) {
            let formatted = looks.is_some_and(|looks| runs::stand_out(looks, &shared.styles, tag.style));
            cells.0.insert((sheet.to_owned(), tag.at), Cell { formula: tag.formula, value, formatted });
        }
    })
}

/// The place an address such as `AB12` names.
fn at(place: &str) -> Option<At> {
    let digits = place.find(|c: char| c.is_ascii_digit())?;
    let column = place[..digits].bytes().try_fold(0u32, |column, letter| {
        let letter = letter.is_ascii_alphabetic().then(|| u32::from(letter.to_ascii_uppercase() - b'A') + 1)?;
        column.checked_mul(26)?.checked_add(letter)
    })?;
    Some((column, place[digits..].parse().ok()?))
}

fn range(range: &str) -> Option<(At, At)> {
    let (from, to) = range.split_once(':').unwrap_or((range, range));
    Some((at(from)?, at(to)?))
}

fn holds((from, to): &(At, At), at: At) -> bool {
    (from.0..=to.0).contains(&at.0) && (from.1..=to.1).contains(&at.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(rows: &str) -> Cells {
        let mut cells = Cells::default();
        let texts = vec!["Total".to_owned(), "Rent".to_owned()];
        let shared = Shared { texts, ..Shared::default() };
        read_sheet(format!("<sheetData>{rows}</sheetData>").as_bytes(), "S", &shared, &mut cells).unwrap();
        cells
    }

    #[test]
    fn a_text_counts_the_same_wherever_it_is_kept() {
        let shared = sheet(r#"<c r="A1" t="s"><v>1</v></c><c r="B1"><v>5.0</v></c><c r="C1" s="3"/>"#);
        let inline = sheet(r#"<c r="A1" t="inlineStr"><is><t>Re</t><t>nt </t></is></c><c r="B1"><v>5</v></c>"#);
        assert!(shared.missing_from(&inline).is_empty() && inline.missing_from(&shared).is_empty());
    }

    #[test]
    fn cells_one_formula_fills_are_worked_out_again() {
        let before = sheet(
            r#"<c r="A1"><f t="array" ref="A1:AB2">B</f><v>1</v></c><c r="AA2"><v>2</v></c><c r="AC2"><v>3</v></c>"#,
        );
        assert!(before.missing_from(&sheet(r#"<c r="A1"><f>B</f></c><c r="AC2"><v>3</v></c>"#)).is_empty());
        assert_eq!(before.missing_from(&sheet(r#"<c r="A1"><f>B</f></c>"#)), ["a value"]);
    }

    #[test]
    fn a_lost_formula_and_a_changed_value_are_named() {
        let before = sheet(r#"<c r="A1"><f>B1*2</f><v>4</v></c><c r="B1"><v>2</v></c>"#);
        assert_eq!(
            before.missing_from(&sheet(r#"<c r="A1"><v>4</v></c><c r="B1"><v>3</v></c>"#)),
            ["a formula", "a value"]
        );
        assert!(before.missing_from(&sheet(r#"<c r="A1"><f>B1*2</f></c><c r="B1"><v>2</v></c>"#)).is_empty());
    }

    #[test]
    fn a_formula_of_a_rule_is_no_cells_formula() {
        let before = sheet(r#"<c r="A1"><v>1</v></c><extLst><x14:cfRule><xm:f>B1</xm:f></x14:cfRule></extLst>"#);
        assert!(before.missing_from(&sheet(r#"<c r="A1"><v>1</v></c>"#)).is_empty());
    }

    #[test]
    fn a_cell_without_a_place_follows_the_one_before() {
        let bare =
            sheet(r#"<row><c><v>1</v></c><c r="D1"><v>2</v></c><c><v>3</v></c></row><row><c><v>4</v></c></row>"#);
        let placed =
            sheet(r#"<c r="A1"><v>1</v></c><c r="d1"><v>2</v></c><c r="E1"><v>3</v></c><c r="A2"><v>4</v></c>"#);
        assert!(bare.missing_from(&placed).is_empty() && placed.missing_from(&bare).is_empty());
        assert_eq!(bare.missing_from(&sheet("")), ["a value"]);
    }

    #[test]
    fn both_ways_to_write_true_are_the_same() {
        let before = sheet(r#"<c r="A1" t="b"><v>true</v></c><c r="B1" t="b"><v>0</v></c>"#);
        assert!(
            before.missing_from(&sheet(r#"<c r="A1" t="b"><v>1</v></c><c r="B1" t="b"><v>false</v></c>"#)).is_empty()
        );
        assert_eq!(
            before.missing_from(&sheet(r#"<c r="A1" t="b"><v>0</v></c><c r="B1" t="b"><v>0</v></c>"#)),
            ["a value"]
        );
    }

    #[test]
    fn lost_formatting_inside_a_cell_is_named() {
        let before = sheet(r#"<c r="A1" t="inlineStr"><is><r><t>Re</t></r><r><rPr><b/></rPr><t>nt</t></r></is></c>"#);
        assert_eq!(before.missing_from(&sheet(r#"<c r="A1" t="s"><v>1</v></c>"#)), ["formatting inside a cell"]);
        assert!(before.missing_from(&before).is_empty());
    }
}
