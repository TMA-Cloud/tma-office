//! What stands in each cell, with shared texts looked up: a save may number those anew.

use std::collections::BTreeMap;

use office_package::{Contents, Package, attribute, elements, text_of};

use super::named;

#[derive(Debug, Default, PartialEq)]
struct Cell {
    formula: bool,
    /// The value typed there; a formula's is worked out again.
    value: Value,
}

#[derive(Debug, Default, PartialEq)]
enum Value {
    #[default]
    None,
    Number(f64),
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

/// The cells of every sheet, by the sheet's name and the cell's address.
#[derive(Default)]
pub struct Cells(BTreeMap<(String, String), Cell>);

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
            }
        }
        lost
    }
}

pub fn read(package: &Package, contents: &mut Contents) -> Result<Cells, String> {
    let mut texts = Vec::new();
    if let Some(xml) = package.part("xl/sharedStrings.xml") {
        text_of(xml, "si", &["t"], &["rPh"], |_, text| texts.push(solid(&text)))?;
    }
    let mut cells = Cells::default();
    for (name, path) in sheets(package)? {
        let Some(xml) = package.part(&path) else { continue };
        elements(xml, |element| {
            if let Some(what) = named(element) {
                contents.add(what, 1);
            }
        })?;
        read_sheet(xml, &name, &texts, &mut cells)?;
    }
    Ok(cells)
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
        if element.local_name().as_ref() == b"sheet"
            && let (Some(name), Some(id)) = (attribute(element, "name"), attribute(element, "r:id"))
            && let Some(path) = targets.get(&id)
        {
            sheets.push((name, path.clone()));
        }
    })?;
    Ok(sheets)
}

fn read_sheet(xml: &[u8], sheet: &str, texts: &[String], cells: &mut Cells) -> Result<(), String> {
    let mut kinds = Vec::new();
    let mut formulas = Vec::new();
    // One formula fills all of these; whoever opens the file works them out again.
    let mut filled = Vec::new();
    elements(xml, |element| match element.local_name().as_ref() {
        b"c" => {
            kinds.push((attribute(element, "r"), attribute(element, "t").unwrap_or_default()));
            formulas.push(false);
        }
        b"f" => {
            if let Some(last) = formulas.last_mut() {
                *last = true;
            }
            if attribute(element, "t").is_some_and(|t| t == "array" || t == "dataTable")
                && let Some(range) = attribute(element, "ref").as_deref().and_then(range)
            {
                filled.push(range);
            }
        }
        _ => {}
    })?;
    text_of(xml, "c", &["v", "t"], &["rPh", "f"], |nth, text| {
        let Some((Some(place), kind)) = kinds.get(nth) else { return };
        let value = match kind.as_str() {
            "s" => text.trim().parse().ok().and_then(|i: usize| texts.get(i)).cloned().map(Value::Text),
            "d" => Some(Value::Date),
            "" | "n" => text.trim().parse().ok().map(Value::Number),
            _ => Some(Value::Text(solid(&text))),
        };
        let value = value.filter(|v| *v != Value::Text(String::new())).unwrap_or_default();
        let formula = formulas.get(nth).copied().unwrap_or_default();
        let by_another = || at(place).is_some_and(|at| filled.iter().any(|range| holds(range, at)));
        if formula || (value != Value::None && !by_another()) {
            cells.0.insert((sheet.to_owned(), place.clone()), Cell { formula, value });
        }
    })
}

/// The column and row of an address such as `AB12`.
fn at(place: &str) -> Option<(u32, u32)> {
    let digits = place.find(|c: char| c.is_ascii_digit())?;
    let column = place[..digits].bytes().try_fold(0u32, |column, letter| {
        let letter = letter.is_ascii_uppercase().then(|| u32::from(letter - b'A') + 1)?;
        column.checked_mul(26)?.checked_add(letter)
    })?;
    Some((column, place[digits..].parse().ok()?))
}

type Range = ((u32, u32), (u32, u32));

fn range(range: &str) -> Option<Range> {
    let (from, to) = range.split_once(':').unwrap_or((range, range));
    Some((at(from)?, at(to)?))
}

fn holds((from, to): &Range, at: (u32, u32)) -> bool {
    (from.0..=to.0).contains(&at.0) && (from.1..=to.1).contains(&at.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(rows: &str) -> Cells {
        let mut cells = Cells::default();
        let texts = ["Total".to_owned(), "Rent".to_owned()];
        read_sheet(format!("<sheetData>{rows}</sheetData>").as_bytes(), "S", &texts, &mut cells).unwrap();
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
}
