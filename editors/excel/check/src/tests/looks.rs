//! Looks and settings GridCraft doesn't keep, each put into a small workbook and saved by it.

use office_package::testing::{rewritten, with_parts};

use super::*;

const SHEET: &str = "xl/worksheets/sheet1.xml";

/// What the check says about a workbook changed in these places.
fn check(changes: &[(&str, &str, &str)]) -> Vec<String> {
    match safe_to_edit("a.xlsx", &rewritten(&plain(), changes).unwrap()) {
        Ok(()) => Vec::new(),
        Err(Unsafe::Loses(what)) => what,
        Err(other) => panic!("{other:?}: {changes:?}"),
    }
}

/// The same for a sheet with this on it.
fn drawn(object: &str) -> Vec<String> {
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = |links: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{links}</Relationships>"#
        )
    };
    let drawing = format!(
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{kind}"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>7</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{object}</xdr:twoCellAnchor></xdr:wsDr>"#
    );
    let of_the_sheet =
        rels(&format!(r#"<Relationship Id="rD" Type="{kind}/drawing" Target="../drawings/drawing1.xml"/>"#));
    let of_the_drawing = rels(&format!(r#"<Relationship Id="rP" Type="{kind}/image" Target="../media/a.png"/>"#));
    let shown = format!(r#"<drawing xmlns:r="{kind}" r:id="rD"/></worksheet>"#);
    let kinds = r#"<Default Extension="png" ContentType="image/png"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/></Types>"#;
    let sheet = rewritten(&plain(), &[(SHEET, "</worksheet>", &shown), ("[Content_Types].xml", "</Types>", kinds)]);
    let more = [
        ("xl/worksheets/_rels/sheet1.xml.rels", of_the_sheet.as_str()),
        ("xl/drawings/drawing1.xml", &drawing),
        ("xl/drawings/_rels/drawing1.xml.rels", &of_the_drawing),
        ("xl/media/a.png", "picture"),
    ];
    match safe_to_edit("a.xlsx", &with_parts(&sheet.unwrap(), &more).unwrap()) {
        Ok(()) => Vec::new(),
        Err(Unsafe::Loses(what)) => what,
        Err(other) => panic!("{other:?}: {object}"),
    }
}

const PLACE: &str = r#"<a:off x="0" y="0"/><a:ext cx="900" cy="900"/></a:xfrm>"#;
const RED: &str = r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;

fn picture(name: &str, fill: &str, place: &str, look: &str) -> String {
    format!(
        r#"<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="P" {name}</xdr:cNvPr><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill>{fill}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm{place}>{PLACE}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{look}</xdr:spPr></xdr:pic><xdr:clientData/>"#
    )
}

fn shape(name: &str, kind: &str, look: &str, text: &str) -> String {
    format!(
        r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="3" name="S"{name}/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm>{PLACE}<a:prstGeom prst="{kind}"><a:avLst/></a:prstGeom>{look}<xdr:txBody><a:bodyPr/><a:p>{text}</a:p></xdr:txBody></xdr:sp><xdr:clientData/>"#
    )
}

const BLIP: &str = r#"<a:blip r:embed="rP"/>"#;
const TEXT: &str = r#"<a:r><a:rPr sz="1100"/><a:t>Hi</a:t></a:r>"#;
/// The style of a shape as Excel inserts it: blue with white text.
const STYLE: &str = r#"</xdr:spPr><xdr:style><a:lnRef idx="2"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="1"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></xdr:style>"#;

#[test]
fn each_look_of_a_drawing_a_save_drops_is_named() {
    const PICTURE: &str = "the formatting of a picture";
    const SHAPE: &str = "the formatting of a shape";
    let cropped = format!(r#"{BLIP}<a:srcRect l="10000"/>"#);
    let plain = |look: &str| shape("", "rect", &format!("{look}</xdr:spPr>"), TEXT);
    let dark = r#"<a:solidFill><a:schemeClr val="accent2"><a:lumMod val="75000"/></a:schemeClr></a:solidFill>"#;
    let two = r#"<a:r><a:rPr b="1"/><a:t>A</a:t></a:r><a:r><a:rPr i="1"/><a:t>B</a:t></a:r>"#;
    let red_text = format!(r#"<a:r><a:rPr sz="1100">{RED}</a:rPr><a:t>Hi</a:t></a:r>"#);
    let gradient = r#"<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill>"#;
    let cases = [
        (picture(">", &cropped, "", ""), PICTURE),
        (picture(">", BLIP, r#" rot="2700000""#, ""), PICTURE),
        (picture(">", BLIP, "", &format!(r#"<a:ln w="9525">{RED}</a:ln>"#)), PICTURE),
        (picture(r#"hidden="1">"#, BLIP, "", ""), "a hidden object"),
        (
            picture(">", BLIP, "", "").replace("Data/>", r#"Data fPrintsWithSheet="0"/>"#),
            "an object left out when printing",
        ),
        (plain(gradient), SHAPE),
        (plain(dark), SHAPE),
        (shape("", "rightArrow", "</xdr:spPr>", TEXT), SHAPE),
        (shape("", "rect", STYLE, &red_text), SHAPE),
        (shape("", "rect", &format!("{RED}{STYLE}"), TEXT), "the color of the text in a shape"),
        (shape(r#" descr="A box""#, "rect", "</xdr:spPr>", TEXT), "the alternative text of a shape"),
        (shape("", "rect", "</xdr:spPr>", two), "formatting inside a shape"),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(object, lost)| drawn(object) != [*lost]).map(|(o, l)| (l, o)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    for same in [picture(">", BLIP, "", "<a:ln><a:noFill/></a:ln>"), plain(RED), plain("")] {
        assert_eq!(drawn(&same), Vec::<String>::new(), "{same}");
    }
}

/// Bars that start at zero or the lowest value, as Excel makes them since 2010.
const BARS: &str = r#"<extLst><ext xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="dataBar" id="{11111111-1111-1111-1111-111111111111}"><x14:dataBar minLength="0" maxLength="100"><x14:cfvo type="autoMin"/><x14:cfvo type="autoMax"/></x14:dataBar></x14:cfRule><xm:sqref>B1:B2</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"#;

#[test]
fn each_setting_a_save_drops_is_named() {
    let end = "</sheetData>";
    let after = |more: &str| format!("{end}{more}");
    let bars = r#"<conditionalFormatting sqref="B1"><cfRule type="iconSet" priority="1"><iconSet><cfvo type="percent" val="0"/><cfvo type="num" val="2" gte="0"/><cfvo type="percent" val="67"/></iconSet></cfRule></conditionalFormatting>"#;
    let filter = |column: &str| {
        after(&format!(r#"<autoFilter ref="A1:B2"><filterColumn colId="1"{column}</filterColumn></autoFilter>"#))
    };
    let day = r#"><filters><dateGroupItem year="2026" dateTimeGrouping="year"/></filters>"#;
    let protection = r#"<sheetProtection sheet="1" pivotTables="0"/>"#;
    let cases = [
        (end, filter(day), "a filter"),
        (end, filter(r#" hiddenButton="1">"#), "a filter"),
        (end, after(bars), "conditional formatting"),
        (end, after(protection), "the sheet protection"),
        ("</worksheet>", format!("{BARS}</worksheet>"), "conditional formatting"),
        ("<sheetView ", r#"<sheetView defaultGridColor="0" colorId="10" "#.into(), "the color of the gridlines"),
        ("<sheetData>", r#"<sheetFormatPr defaultRowHeight="15" zeroHeight="1"/><sheetData>"#.into(), "hidden rows"),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(at, new, lost)| check(&[(SHEET, at, new)]) != [*lost]).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let aligned = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment horizontal="distributed" justifyLastLine="1"/></xf></cellXfs>"#;
    assert_eq!(check(&[("xl/styles.xml", "</cellXfs>", aligned)]), ["the alignment in a cell"]);
    // Who sorts a list or a filter leaves this behind: the rows keep their order.
    let sorted = r#"<autoFilter ref="A1:B2"><sortState ref="A2:B2"><sortCondition ref="B2:B2"/></sortState></autoFilter><ignoredErrors><ignoredError sqref="A1" numberStoredAsText="1"/></ignoredErrors>"#;
    assert_eq!(check(&[(SHEET, end, &after(sorted))]), Vec::<String>::new());
}

#[test]
fn phonetic_guides_count_only_where_they_are_shown() {
    let texts = "xl/sharedStrings.xml";
    let read = r#"</t><rPh sb="0" eb="1"><t>re</t></rPh></si>"#;
    let kept = (texts, "</t></si>", read);
    assert_eq!(check(&[kept]), Vec::<String>::new());
    assert_eq!(check(&[kept, (SHEET, "<c r=\"A1\"", "<c r=\"A1\" ph=\"1\"")]), ["the phonetic guides"]);
}

#[test]
fn a_sheets_name_for_its_macros_counts_only_with_macros() {
    let looks = |code: &str| {
        let save = |book| zipped(&[FULL[0], ("xl/workbook.xml", book), FULL[2], FULL[5], (code, "code")]).unwrap();
        let before = save(r#"<workbook><workbookPr codeName="Book"/></workbook>"#);
        compare(&before, || Ok(save("<workbook><workbookPr/></workbook>")))
    };
    assert_eq!(looks("xl/other.bin"), Ok(()));
    assert_eq!(looks("xl/vbaProject.bin"), Err(Unsafe::Loses(vec!["the links between macros and sheets".into()])));
}

/// What the check says when the sheet, or else the workbook, links to one more part of a kind.
fn linked(by_the_sheet: bool, kind: &str, part: &str) -> Vec<String> {
    let link = format!(
        r#"<Relationship Id="rX" Type="http://schemas.microsoft.com/office/{kind}" Target="/xl/more.xml"/></Relationships>"#
    );
    let of_the_sheet =
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{link}"#);
    let (book, more) = if by_the_sheet {
        (plain(), vec![("xl/more.xml", part), ("xl/worksheets/_rels/sheet1.xml.rels", of_the_sheet.as_str())])
    } else {
        let of_the_book = ("xl/_rels/workbook.xml.rels", "</Relationships>", link.as_str());
        (rewritten(&plain(), &[of_the_book]).unwrap(), vec![("xl/more.xml", part)])
    };
    match safe_to_edit("a.xlsx", &with_parts(&book, &more).unwrap()) {
        Ok(()) => Vec::new(),
        Err(Unsafe::Loses(what)) => what,
        Err(other) => panic!("{other:?}: {kind}"),
    }
}

#[test]
fn parts_nobody_sees_on_the_sheet_are_named_too() {
    let cases = [
        (true, "2006/relationships/customProperty", "<data/>", "the data of an add-in"),
        (true, "2019/04/relationships/namedSheetView", "<namedSheetViews/>", "a sheet view"),
        (false, "2023/09/relationships/Python", "<python/>", "the Python code"),
        (false, "2006/relationships/revisionHeaders", "<headers/>", "the history of changes"),
    ];
    for (by_the_sheet, kind, part, lost) in cases {
        assert_eq!(linked(by_the_sheet, kind, part), [lost], "{kind}");
    }
    // Excel works these values out again when it opens the file.
    assert_eq!(linked(false, "2006/relationships/volatileDependencies", "<volTypes/>"), Vec::<String>::new());
}
