//! What an Excel package holds, for the comparison before and after a save.

mod cells;
mod looks;
mod runs;

use office_package::{BytesStart, Contents, Look, Package, attribute, elements};

use cells::Cells;

const EXCEL: Look = Look {
    // [`cells`] reads the sheets.
    stories: &["drawing", "chartUserShapes", "comments", "threadedComment"],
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
        ("Python", "the Python code"),
        ("namedSheetView", "a sheet view"),
        ("revisionHeaders", "the history of changes"),
        ("customProperty", "the data of an add-in"),
        ("dialogsheet", "a dialog sheet"),
        ("xlMacrosheet", "the macros"),
    ],
};

/// Elements whose disappearance means content was lost, with the words a person would use.
const COUNTED: [(&str, &str); 14] = [
    ("pic", "a picture"),
    ("sp", "a shape"),
    ("cxnSp", "a shape"),
    ("graphicFrame", "a chart"),
    ("comment", "a comment"),
    ("threadedComment", "a comment"),
    ("hyperlink", "a link"),
    ("hlinkClick", "a link"),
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

/// What belongs to the workbook or its styles rather than to a sheet.
fn of_the_whole(element: &BytesStart<'_>) -> Option<&'static str> {
    // Some programs write one that locks nothing.
    let locks = |key| attribute(element, key).is_some_and(|on| on == "1" || on == "true");
    match element.local_name().as_ref() {
        "workbookProtection" if locks("lockStructure") || locks("lockWindows") => Some("the workbook protection"),
        "customWorkbookView" => Some("a custom view"),
        "gradientFill" => Some("a gradient fill"),
        _ => None,
    }
}

pub struct Workbook {
    contents: Contents,
    cells: Cells,
}

pub fn read(bytes: &[u8]) -> Result<Workbook, String> {
    let package = Package::read(bytes)?;
    let mut contents = Contents::read(&package, &EXCEL)?;
    for xml in [package.of_kind("officeDocument"), package.of_kind("styles")].into_iter().flatten() {
        elements(xml, |element| {
            if let Some(what) = of_the_whole(element) {
                contents.add(what, 1);
            }
            if let Some((what, which)) = looks::of_a_setting(element, package.has_macros) {
                contents.add_look(what, which);
            }
        })?;
    }
    for (_, xml) in package.parts().filter(|(name, _)| package.kind(name) == "drawing") {
        looks::on_a_sheet(xml, &mut contents)?;
    }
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
