//! How a Word document looks, as far as a save may change what a person sees or who changed what.
//!
//! What only WordCraft's own copy of a value replaces, such as a theme's color by the color itself, looks the
//! same and is left out.

use std::collections::{BTreeMap, BTreeSet};

use office_package::{BytesStart, Contents, Package, attribute, drawn, is_on, nested, prefixed};

/// The lines a page border may have; the others are rows of small pictures.
const LINES: [&str; 27] = [
    "nil",
    "none",
    "single",
    "thick",
    "double",
    "dotted",
    "dashed",
    "dotDash",
    "dotDotDash",
    "triple",
    "thinThickSmallGap",
    "thickThinSmallGap",
    "thinThickThinSmallGap",
    "thinThickMediumGap",
    "thickThinMediumGap",
    "thinThickThinMediumGap",
    "thinThickLargeGap",
    "thickThinLargeGap",
    "thinThickThinLargeGap",
    "wave",
    "doubleWave",
    "dashSmallGap",
    "dashDotStroked",
    "threeDEmboss",
    "threeDEngrave",
    "outset",
    "inset",
];

/// What the elements read so far say about the next ones.
#[derive(Default)]
struct Reader {
    /// The styles in use.
    styles: BTreeSet<String>,
    /// How each table around this place stands on the page.
    tables: Vec<Option<String>>,
    /// Something text flows around, and the breaks that end below it.
    floating: bool,
    breaks: usize,
    /// The shape's style makes its text light, and this run has no color of its own.
    light: bool,
    colorless: bool,
}

pub fn read(package: &Package, stories: &[&str], contents: &mut Contents) -> Result<(), String> {
    let mut reader = Reader::default();
    for (_, xml) in package.parts().filter(|(name, _)| stories.contains(&package.kind(name))) {
        nested(xml, |around, element| reader.see(around, element, contents))?;
    }
    if reader.floating && reader.breaks > 0 {
        (0..reader.breaks).for_each(|_| contents.add_look("a break below a picture", "break"));
    }
    if let Some(xml) = package.of_kind("styles") {
        let used = in_use(xml, std::mem::take(&mut reader.styles))?;
        let mut style = false;
        nested(xml, |around, element| {
            if element.local_name().as_ref() == "style" {
                style = prefixed(element, "styleId").is_some_and(|id| used.contains(&id));
            } else if style {
                reader.see(around, element, contents);
            }
        })?;
    }
    Ok(())
}

/// These styles with those they build on, and the ones a document uses without saying so.
fn in_use(xml: &[u8], mut used: BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut bases: BTreeMap<String, String> = BTreeMap::new();
    let mut id = String::new();
    nested(xml, |_, element| match element.local_name().as_ref() {
        "style" => {
            id = prefixed(element, "styleId").unwrap_or_default();
            if is_on(prefixed(element, "default")) {
                used.insert(id.clone());
            }
        }
        "basedOn" => drop(prefixed(element, "val").map(|base| bases.insert(id.clone(), base))),
        _ => {}
    })?;
    let mut next: Vec<String> = used.iter().cloned().collect();
    while let Some(base) = next.pop().and_then(|id| bases.remove(&id)) {
        used.insert(base.clone());
        next.push(base);
    }
    Ok(used)
}

/// Whether a property that needs no value is on.
fn set(element: &BytesStart<'_>) -> bool {
    prefixed(element, "val").is_none_or(|value| is_on(Some(value)))
}

impl Reader {
    fn see(&mut self, around: &[String], element: &BytesStart<'_>, contents: &mut Contents) {
        self.remember(around, element);
        let inside = around.last().map_or("", String::as_str);
        let name = element.local_name();
        let look = drawn(around, element)
            .or_else(|| of_letters(inside, element).map(|(what, which)| (what, which.to_owned())))
            .or_else(|| of_borders(inside, element))
            .or_else(|| self.of_tables(around, element))
            .or_else(|| {
                let in_shape = || around.iter().any(|name| name == "wsp");
                let light = name.as_ref() == "t" && self.light && self.colorless && in_shape();
                light.then(|| ("the color of the text in a shape", "light".to_owned()))
            });
        if let Some((what, which)) = look {
            contents.add_look(what, which);
        }
    }

    fn remember(&mut self, around: &[String], element: &BytesStart<'_>) {
        let value = || prefixed(element, "val");
        match element.local_name().as_ref() {
            "pStyle" | "rStyle" | "tblStyle" => self.styles.extend(value()),
            "anchor" | "framePr" | "tblpPr" => self.floating = true,
            "br" => {
                let below = prefixed(element, "clear").is_some_and(|side| side != "none");
                self.breaks += usize::from(below);
            }
            "tbl" => {
                self.tables.truncate(around.iter().filter(|name| *name == "tbl").count());
                self.tables.push(None);
            }
            "wsp" => self.light = false,
            "schemeClr" if around.last().is_some_and(|name| name == "fontRef") => {
                self.light = attribute(element, "val").is_some_and(|color| color == "lt1" || color == "bg1");
            }
            "r" => self.colorless = true,
            "color" => self.colorless = false,
            _ => {}
        }
    }

    fn of_tables(&mut self, around: &[String], element: &BytesStart<'_>) -> Option<(&'static str, String)> {
        let inside = around.last().map_or("", String::as_str);
        // The table this belongs to: one in a cell above it may have been read since.
        let depth = around.iter().filter(|name| *name == "tbl").count();
        let name = element.local_name();
        let value = prefixed(element, "val");
        let look = |what| Some((what, name.as_ref().to_owned()));
        match (inside, name.as_ref()) {
            ("tblPr", "jc") => {
                if let Some(table) = depth.checked_sub(1).and_then(|at| self.tables.get_mut(at)) {
                    *table = value;
                }
                None
            }
            ("trPr", "jc") if self.tables.get(depth.wrapping_sub(1)).is_some_and(|table| *table != value) => {
                look("the alignment of a table row")
            }
            ("trPr", "ins" | "del") | ("tcPr", "cellIns" | "cellDel" | "cellMerge") => {
                look("a tracked change to a table")
            }
            ("trPr", "hidden") if set(element) => look("a hidden table row"),
            (_, "tblCellSpacing") if prefixed(element, "w").is_some_and(|w| w != "0") => {
                look("the space between table cells")
            }
            _ => None,
        }
    }
}

fn of_letters(inside: &str, element: &BytesStart<'_>) -> Option<(&'static str, &'static str)> {
    let value = prefixed(element, "val");
    let other_than = |usual: &str| value.as_deref().is_some_and(|value| value != usual);
    let some = |key| prefixed(element, key).is_some_and(|value| value != "0");
    Some(match (inside, element.local_name().as_ref()) {
        (_, "effect") if other_than("none") => ("a text effect", "moving"),
        ("props3d", "bevelT" | "bevelB") => ("a text effect", "bevel"),
        (_, "props3d") if some("extrusionH") || some("contourW") => ("a text effect", "depth"),
        ("scene3d", "camera") if prefixed(element, "prst").is_some_and(|kind| kind != "orthographicFront") => {
            ("a text effect", "turned in space")
        }
        (_, "numForm" | "numSpacing") if other_than("default") => ("a form of numbers", "numbers"),
        ("stylisticSets", "styleSet") if some("id") => ("a set of letter forms", "set"),
        (_, "cntxtAlts") if set(element) => ("a set of letter forms", "by context"),
        (_, "specVanish") if set(element) => ("a heading in line with its text", "separator"),
        (_, "fitText") if some("val") => ("text fitted to a width", "text"),
        (_, "tcFitText") if set(element) => ("text fitted to a width", "cell"),
        (_, "bdo") => ("the direction of some text", "forced"),
        (_, "dir") => ("the direction of some text", "set"),
        _ => return None,
    })
}

fn of_borders(inside: &str, element: &BytesStart<'_>) -> Option<(&'static str, String)> {
    let name = element.local_name();
    let value = prefixed(element, "val").unwrap_or_default();
    let line = !matches!(value.as_str(), "" | "nil" | "none");
    let of_text = name.as_ref() == "bdr" || matches!(inside, "pBdr" | "pgBorders");
    let says = |key: &str, what: &str| prefixed(element, key).is_some_and(|value| value == what);
    Some(match (inside, name.as_ref()) {
        (_, "shd") if !matches!(value.as_str(), "" | "nil" | "clear") => ("a shading pattern", value),
        (_, "tl2br" | "tr2bl") if line => ("a diagonal line in a table cell", name.as_ref().to_owned()),
        ("pBdr", "bar") if line => ("the look of a border", "bar".into()),
        _ if of_text && line && is_on(prefixed(element, "shadow")) => ("the look of a border", "shadow".into()),
        ("pgBorders", _) if !LINES.contains(&value.as_str()) => ("a page border", value),
        (_, "pgBorders") if says("offsetFrom", "page") => ("a page border", "at the page's edge".into()),
        (_, "pgBorders") if says("display", "firstPage") || says("display", "notFirstPage") => {
            ("a page border", "on some pages".into())
        }
        (_, "rtlGutter") if set(element) => ("the side of the gutter", "right".into()),
        _ => return None,
    })
}
