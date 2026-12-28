//! What an Excel package holds, for the comparison before and after a save.

mod cells;
mod runs;

use office_package::{BytesStart, Contents, Look, Package};

use cells::Cells;

const EXCEL: Look = Look {
    is_story,
    text: &["t"],
    named,
    parts: &[
        ("chart", "a chart"),
        ("chartEx", "a chart"),
        ("chartsheet", "a chart sheet"),
        ("package", "an embedded file"),
        ("oleObject", "an embedded file"),
        ("diagramData", "a SmartArt graphic"),
        ("pivotTable", "a PivotTable"),
        ("table", "a table"),
        ("slicer", "a slicer"),
        ("timeline", "a timeline"),
        ("externalLink", "a link to another workbook"),
        ("ctrlProp", "a form control"),
        ("control", "an ActiveX control"),
        ("connections", "a data connection"),
        ("queryTable", "a data connection"),
        ("powerPivotData", "the data model"),
        ("richValueRel", "a picture in a cell"),
        ("dialogsheet", "a dialog sheet"),
        ("xlMacrosheet", "the macros"),
    ],
    media: "xl/media/",
};

/// Elements whose disappearance means content was lost, with the words a person would use.
const COUNTED: [(&str, &str); 13] = [
    ("pic", "a picture"),
    ("sp", "a shape"),
    ("cxnSp", "a shape"),
    ("graphicFrame", "a chart"),
    ("comment", "a comment"),
    ("threadedComment", "a comment"),
    ("hyperlink", "a link"),
    ("mergeCell", "a merged cell"),
    ("cfRule", "conditional formatting"),
    ("dataValidation", "a rule for what a cell accepts"),
    ("sparkline", "a sparkline"),
    ("autoFilter", "a filter"),
    ("scenario", "a What-If scenario"),
];

fn named(element: &BytesStart<'_>) -> Option<&'static str> {
    let name = element.local_name();
    COUNTED.iter().find(|(n, _)| *n == name.as_ref()).map(|(_, what)| *what)
}

/// Parts whose text and elements count as they are; [`cells`] reads the sheets.
fn is_story(name: &str, _kind: &str) -> bool {
    ["xl/drawings/", "xl/comments", "xl/threadedComments/"].iter().any(|folder| name.starts_with(folder))
        && name.ends_with(".xml")
}

pub struct Workbook {
    contents: Contents,
    cells: Cells,
}

pub fn read(bytes: &[u8]) -> Result<Workbook, String> {
    let package = Package::read(bytes)?;
    let mut contents = Contents::read(&package, &EXCEL)?;
    let cells = cells::read(&package, &mut contents)?;
    Ok(Workbook { contents, cells })
}

impl Workbook {
    /// What this workbook has and `after` doesn't, in words, each once.
    pub fn missing_from(&self, after: &Self) -> Vec<String> {
        let mut lost = self.contents.missing_from(&after.contents);
        lost.extend(self.cells.missing_from(&after.cells).into_iter().map(str::to_owned));
        lost.sort();
        lost
    }
}
