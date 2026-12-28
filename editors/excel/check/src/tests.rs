mod looks;

use office_package::testing::{laid_out, zipped, zipped_without};

use super::*;

const SHEET: &str = r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>2</v></c>
<c r="C1"><f>B1*2</f><v>4</v></c></row></sheetData><scenarios><scenario name="Best"/></scenarios>
<mergeCells><mergeCell ref="D1:E1"/></mergeCells><drawing r:id="r1"/></worksheet>"#;

const WORKBOOK: &str = r#"<workbook><workbookProtection lockStructure="1"/><sheets><sheet name="Costs" sheetId="1" rel:id="r1"/></sheets>
<customWorkbookViews><customWorkbookView name="Mine"/></customWorkbookViews></workbook>"#;
const FULL: [(&str, &str); 13] = [
    ("_rels/.rels", r#"<R><Relationship Id="r1" Type="x/officeDocument" Target="xl/workbook.xml"/></R>"#),
    ("xl/workbook.xml", WORKBOOK),
    (
        "xl/_rels/workbook.xml.rels",
        r#"<R><Relationship Id="r1" Type="x/worksheet" Target="worksheets/sheet1.xml"/>
        <Relationship Id="r2" Type="x/sharedStrings" Target="sharedStrings.xml"/>
        <Relationship Id="r3" Type="x/styles" Target="styles.xml"/></R>"#,
    ),
    ("xl/styles.xml", "<styleSheet><fills><fill><gradientFill/></fill></fills></styleSheet>"),
    ("xl/sharedStrings.xml", r#"<sst><si><r><t>Net </t></r><r><rPr><b/></rPr><t>total</t></r></si></sst>"#),
    ("xl/worksheets/sheet1.xml", SHEET),
    (
        "xl/worksheets/_rels/sheet1.xml.rels",
        r#"<R><Relationship Id="r1" Type="x/drawing" Target="../drawings/drawing1.xml"/>
        <Relationship Id="r2" Type="x/comments" Target="../comments1.xml"/></R>"#,
    ),
    ("xl/comments1.xml", r#"<comments><comment ref="A1"><t>Why?</t></comment></comments>"#),
    ("xl/drawings/drawing1.xml", r#"<wsDr><pic><blip r:embed="r1"/></pic><graphicFrame r:id="r2"/></wsDr>"#),
    (
        "xl/drawings/_rels/drawing1.xml.rels",
        r#"<R><Relationship Id="r1" Type="x/image" Target="../media/a.png"/>
        <Relationship Id="r2" Type="x/chart" Target="../charts/chart1.xml"/></R>"#,
    ),
    ("xl/charts/chart1.xml", "<chartSpace/>"),
    ("xl/media/a.png", "picture"),
    ("[Content_Types].xml", "<Types/>"),
];

#[test]
fn each_thing_a_save_drops_is_named() {
    let before = zipped(&FULL).unwrap();
    assert_eq!(compare(&before, || Ok(before.clone())), Ok(()));
    for (part, gone, lost) in [
        ("xl/workbook.xml", r#" lockStructure="1""#, "the workbook protection"),
        ("xl/workbook.xml", r#"<customWorkbookView name="Mine"/>"#, "a custom view"),
        ("xl/styles.xml", "<gradientFill/>", "a gradient fill"),
        ("xl/worksheets/sheet1.xml", r#"<c r="B1"><v>2</v></c>"#, "a value"),
        ("xl/worksheets/sheet1.xml", "<f>B1*2</f>", "a formula"),
        ("xl/worksheets/sheet1.xml", r#"<scenario name="Best"/>"#, "a What-If scenario"),
        ("xl/worksheets/sheet1.xml", r#"<mergeCell ref="D1:E1"/>"#, "a merged cell"),
        ("xl/sharedStrings.xml", "total", "a value"),
        ("xl/sharedStrings.xml", "<rPr><b/></rPr>", "formatting inside a cell"),
        ("xl/comments1.xml", "Why?", "some text"),
        ("xl/drawings/drawing1.xml", r#"<graphicFrame r:id="r2"/>"#, "a chart"),
        ("xl/media/a.png", "picture", "a picture"),
    ] {
        let after = zipped_without(&FULL, part, gone).unwrap();
        assert_eq!(compare(&before, || Ok(after)), Err(Unsafe::Loses(vec![lost.into()])), "{gone}");
    }
}

#[test]
fn it_does_not_matter_where_a_program_puts_the_parts() {
    let renamed =
        [("media/", "pictures/"), ("drawings/", "art/"), ("comments1", "notes"), ("sharedStrings.xml", "s.xml")];
    let full = laid_out(&FULL, &renamed);
    let full: Vec<(&str, &str)> = full.iter().map(|(name, data)| (name.as_str(), data.as_str())).collect();
    let before = zipped(&full).unwrap();
    for (part, gone, lost) in [
        ("xl/s.xml", "total", "a value"),
        ("xl/notes.xml", "Why?", "some text"),
        ("xl/art/drawing1.xml", r#"<graphicFrame r:id="r2"/>"#, "a chart"),
        ("xl/pictures/a.png", "picture", "a picture"),
    ] {
        let after = zipped_without(&full, part, gone).unwrap();
        assert_eq!(compare(&before, || Ok(after)), Err(Unsafe::Loses(vec![lost.into()])), "{gone}");
    }
}

fn plain() -> Vec<u8> {
    let (workbook, _) = io::open_bytes("a.csv", b"Rent,900\nTotal,=B1*2\n").unwrap();
    io::save_bytes(&workbook, "a.xlsx").unwrap()
}

#[test]
fn only_workbooks_may_be_edited() {
    assert_eq!(safe_to_edit("a.xlsx", &plain()), Ok(()));
    assert!(matches!(safe_to_edit("a.xls", &plain()), Err(Unsafe::Unreadable(_))));
    assert!(matches!(safe_to_edit("a.xlsx", b"PK but no package"), Err(Unsafe::Unreadable(_))));
}

#[test]
fn a_save_cut_short_does_not_open_again() {
    let saved = plain();
    assert_eq!(opens_again("a.xlsx", &saved), Ok(()));
    assert!(opens_again("a.xlsx", &saved[..saved.len() / 2]).is_err());
}
