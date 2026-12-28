//! How a workbook looks and is set up, as far as a save may change what a person sees.
//!
//! What only helps while editing is left out, as ordinary workbooks have it: the order last sorted by, and checks
//! someone switched off.

use office_package::{BytesStart, Contents, attribute, drawn, is_on, nested};

const SHAPE: &str = "the formatting of a shape";
const RULE: &str = "conditional formatting";

/// What one element of the workbook, its styles or a sheet sets.
pub fn of_a_setting(element: &BytesStart<'_>, has_macros: bool) -> Option<(&'static str, &'static str)> {
    let value = |key: &str| attribute(element, key);
    let on = |key| is_on(value(key));
    let off = |key| value(key).is_some_and(|value| value == "0" || value == "false");
    let says = |key: &str, what: &str| value(key).is_some_and(|value| value == what);
    Some(match element.local_name().as_ref() {
        "alignment" if on("justifyLastLine") => ("the alignment in a cell", "last line"),
        "filterColumn" => ("a filter", "column"),
        "dateGroupItem" => ("a filter", "date"),
        "sheetFormatPr" if on("zeroHeight") => ("hidden rows", "all others"),
        "sheetView" if off("defaultGridColor") => ("the color of the gridlines", "color"),
        "sheetProtection" if off("pivotTables") => ("the sheet protection", "PivotTables"),
        "cfvo" if off("gte") => (RULE, "above"),
        // How long the bars are, and where they start.
        "cfvo" if says("type", "autoMin") || says("type", "autoMax") => (RULE, "automatic"),
        "dataBar" if value("maxLength").is_some_and(|length| length != "100" && length != "90") => (RULE, "length"),
        "dataBar" if says("direction", "rightToLeft") => (RULE, "direction"),
        "dataBar" if on("border") => (RULE, "border"),
        // Excel ties the macros of a sheet to it by this name.
        "workbookPr" | "sheetPr" if has_macros && value("codeName").is_some() => {
            ("the links between macros and sheets", "name")
        }
        _ => return None,
    })
}

/// The shape read last.
#[derive(Default)]
struct Shape {
    filled: bool,
    light: bool,
    /// Whether the text read next has a color of its own.
    colored: bool,
    /// The looks of its stretches of text.
    texts: Vec<String>,
}

/// The pictures and shapes on a sheet.
pub fn on_a_sheet(xml: &[u8], contents: &mut Contents) -> Result<(), String> {
    let mut shape = Shape::default();
    nested(xml, |around, element| {
        if let Some((what, which)) = drawn(around, element) {
            contents.add_look(what, which);
        }
        let name = element.local_name();
        if matches!(name.as_ref(), "pic" | "sp" | "cxnSp") {
            shape = Shape::default();
        }
        match name.as_ref() {
            "cNvPr" if is_on(attribute(element, "hidden")) => contents.add_look("a hidden object", "hidden"),
            "clientData" if attribute(element, "fPrintsWithSheet").is_some_and(|on| !is_on(Some(on))) => {
                contents.add_look("an object left out when printing", "left out");
            }
            _ if around.iter().any(|name| name == "sp" || name == "cxnSp") => shape.see(around, element, contents),
            _ => {}
        }
    })
}

impl Shape {
    fn see(&mut self, around: &[String], element: &BytesStart<'_>, contents: &mut Contents) {
        let value = |key: &str| attribute(element, key);
        let set = |key: &str, usual: &str| value(key).is_some_and(|value| value != usual);
        let inside = around.last().map_or("", String::as_str);
        let name = element.local_name();
        match (inside, name.as_ref()) {
            (_, "cNvPr") if value("descr").is_some_and(|text| !text.trim().is_empty()) => {
                contents.add_look("the alternative text of a shape", "text");
            }
            ("spPr", "solidFill" | "noFill" | "gradFill" | "pattFill" | "blipFill" | "grpFill") => self.filled = true,
            // The shape's style fills it, unless it says otherwise itself.
            ("style", "fillRef") if set("idx", "0") && !self.filled => contents.add_look(SHAPE, "solidFill"),
            ("fontRef", "schemeClr") => self.light = !set("val", "lt1") || !set("val", "bg1"),
            (_, "lumMod" | "lumOff" | "shade" | "tint" | "alpha" | "satMod")
                if around.iter().any(|name| name == "spPr" || name == "rPr") =>
            {
                contents.add_look(SHAPE, format!("{} color", name.as_ref()));
            }
            ("txBody", "bodyPr") if set("rot", "0") || set("vert", "horz") => contents.add_look(SHAPE, "turned text"),
            ("r", "rPr") => {
                let on = |key: &str, off: &str| value(key).filter(|value| value != off && value != "0");
                let look = [on("sz", ""), on("b", "0"), on("i", "0"), on("u", "none"), on("strike", "noStrike")];
                if look[3].is_some() || look[4].is_some() {
                    contents.add_look(SHAPE, "lined text");
                }
                self.colored = false;
                self.texts.push(format!("{look:?}"));
            }
            ("solidFill", _) if around.iter().any(|name| name == "rPr") => {
                self.colored = true;
                if let Some(text) = self.texts.last_mut() {
                    text.push_str(&value("val").unwrap_or_default());
                }
            }
            ("r", "t") => {
                if self.light && !self.colored {
                    contents.add_look("the color of the text in a shape", "light");
                }
                if self.texts.len() > 1 && self.texts.last() != self.texts.first() {
                    contents.add_look("formatting inside a shape", "text");
                }
            }
            _ => {}
        }
    }
}
