//! Looks WordCraft doesn't keep, each put into a small document and saved by it.

use super::*;

const NAMESPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// What the check says about a document of this body, with these styles besides the usual ones.
fn check(body: &str, styles: &str) -> Vec<String> {
    let document = format!("<w:document {NAMESPACES}><w:body>{body}<w:p/></w:body></w:document>");
    let styles = format!("<w:styles {NAMESPACES}>{styles}</w:styles>");
    let kinds = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="png" ContentType="image/png"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
        <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
        <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="{kind}/styles" Target="styles.xml"/><Relationship Id="r2" Type="{kind}/image" Target="a.png"/></Relationships>"#
    );
    let root = rels.replace("/styles\" Target=\"styles.xml", "/officeDocument\" Target=\"word/document.xml");
    let root = root.split("<Relationship Id=\"r2\"").next().unwrap().to_owned() + "</Relationships>";
    let parts = [
        ("[Content_Types].xml", kinds),
        ("_rels/.rels", &root),
        ("word/_rels/document.xml.rels", &rels),
        ("word/document.xml", &document),
        ("word/styles.xml", &styles),
        ("word/a.png", "picture"),
    ];
    match safe_to_edit("a.docx", &zipped(&parts).unwrap()) {
        Ok(()) => Vec::new(),
        Err(Unsafe::Loses(what)) => what,
        Err(other) => panic!("{other:?}: {body}"),
    }
}

fn text(properties: &str) -> String {
    format!("<w:p><w:r><w:rPr>{properties}</w:rPr><w:t>Rent</w:t></w:r></w:p>")
}

fn paragraph(properties: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>Rent</w:t></w:r></w:p>")
}

/// A table of one cell.
fn table(table: &str, row: &str, cell: &str) -> String {
    format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/>{table}</w:tblPr><w:tblGrid><w:gridCol w:w="2500"/></w:tblGrid><w:tr><w:trPr>{row}</w:trPr><w:tc><w:tcPr><w:tcW w:w="2500" w:type="dxa"/>{cell}</w:tcPr><w:p><w:r><w:t>900</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
    )
}

const PLACE: &str = r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm>"#;
const RED: &str = r#"<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>"#;

fn picture(blip: &str, shape: &str, look: &str) -> String {
    format!(
        r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="900000" cy="900000"/><wp:docPr id="5" name="P"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="5" name="P"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="r2">{blip}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>{PLACE}<a:prstGeom prst="{shape}"><a:avLst/></a:prstGeom>{look}</pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    )
}

fn shape(look: &str, style: &str, run: &str) -> String {
    format!(
        r#"<w:p><w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="2" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="900000" cy="900000"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="9" name="S"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr>{PLACE}<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>{look}</wps:spPr>{style}<wps:txbx><w:txbxContent><w:p><w:r>{run}<w:t>In</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>"#
    )
}

const WHITE_TEXT: &str = r#"<wps:style><a:lnRef idx="0"><a:schemeClr val="accent1"/></a:lnRef><a:fillRef idx="0"><a:schemeClr val="accent1"/></a:fillRef><a:effectRef idx="0"><a:schemeClr val="accent1"/></a:effectRef><a:fontRef idx="minor"><a:schemeClr val="lt1"/></a:fontRef></wps:style>"#;
const DEEP: &str = r#"<w14:props3d w14:extrusionH="57150"><w14:bevelT w14:w="38100" w14:h="38100"/></w14:props3d>"#;
const PATTERN: &str = r#"<w:shd w:val="pct15" w:color="auto" w:fill="FFFFFF"/>"#;
const DIAGONAL: &str = r#"<w:tcBorders><w:tl2br w:val="single" w:sz="4" w:space="0" w:color="FF0000"/></w:tcBorders>"#;

fn section(borders: &str) -> String {
    let side = r#"<w:top w:val="single" w:sz="8" w:space="4" w:color="FF0000"/>"#;
    paragraph(&format!("<w:sectPr><w:pgBorders {borders}>{side}</w:pgBorders></w:sectPr>"))
}

#[test]
fn each_look_a_save_drops_is_named() {
    let effect =
        r#"<a:effectLst><a:outerShdw dist="38100" dir="0"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst>"#;
    let patterned = r#"<a:pattFill prst="wave"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr><a:bgClr><a:srgbClr val="00FF00"/></a:bgClr></a:pattFill>"#;
    let below = r#"<w:p><w:r><w:br w:type="textWrapping" w:clear="all"/><w:t>z</w:t></w:r></w:p>"#;
    let cases = [
        (text(r#"<w:effect w:val="shimmer"/>"#), "a text effect"),
        (text(DEEP), "a text effect"),
        (text(r#"<w14:numForm w14:val="oldStyle"/>"#), "a form of numbers"),
        (text(r#"<w14:stylisticSets><w14:styleSet w14:id="2"/></w14:stylisticSets>"#), "a set of letter forms"),
        (paragraph("<w:rPr><w:vanish/><w:specVanish/></w:rPr>"), "a heading in line with its text"),
        (text(r#"<w:fitText w:val="1440"/>"#), "text fitted to a width"),
        (text(PATTERN), "a shading pattern"),
        (paragraph(PATTERN), "a shading pattern"),
        (table("", "", PATTERN), "a shading pattern"),
        (text(r#"<w:bdr w:val="single" w:sz="4" w:space="0" w:shadow="1"/>"#), "the look of a border"),
        (paragraph(r#"<w:pBdr><w:bar w:val="single" w:sz="4" w:space="0"/></w:pBdr>"#), "the look of a border"),
        (section(r#"w:offsetFrom="page""#), "a page border"),
        (section(r#"w:display="firstPage""#), "a page border"),
        (section("").replace("single", "apples"), "a page border"),
        (paragraph("<w:sectPr><w:rtlGutter/></w:sectPr>"), "the side of the gutter"),
        (table("", "", "<w:tcFitText/>"), "text fitted to a width"),
        (table("", r#"<w:ins w:id="7" w:author="Ada"/>"#, ""), "a tracked change to a table"),
        (table("", "", r#"<w:cellDel w:id="7" w:author="Ada"/>"#), "a tracked change to a table"),
        (table("", "<w:hidden/>", ""), "a hidden table row"),
        (table("", r#"<w:jc w:val="right"/>"#, ""), "the alignment of a table row"),
        (table(r#"<w:tblCellSpacing w:w="50" w:type="dxa"/>"#, "", ""), "the space between table cells"),
        (table("", "", DIAGONAL), "a diagonal line in a table cell"),
        ("<w:p><w:r><w:dayLong/></w:r></w:p>".into(), "a field"),
        (r#"<w:p><w:bdo w:val="rtl"><w:r><w:t>abc</w:t></w:r></w:bdo></w:p>"#.into(), "the direction of some text"),
        (
            r#"<w:p><w:dir w:val="ltr"><w:r><w:t>+1 (555)</w:t></w:r></w:dir></w:p>"#.into(),
            "the direction of some text",
        ),
        (picture("<a:grayscl/>", "rect", ""), "the formatting of a picture"),
        (picture("", "ellipse", ""), "the formatting of a picture"),
        (picture("", "rect", &format!(r#"<a:ln w="9525">{RED}</a:ln>"#)), "the formatting of a picture"),
        (picture("", "rect", effect), "the formatting of a picture"),
        (shape(patterned, "", ""), "the formatting of a shape"),
        (shape("", WHITE_TEXT, ""), "the color of the text in a shape"),
        (shape("", "", "") + below, "a break below a picture"),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(body, lost)| check(body, "") != [*lost]).map(|(b, l)| (l, b)).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn what_looks_the_same_afterwards_leaves_a_document_editable() {
    let flat = r#"<w14:scene3d><w14:camera w14:prst="orthographicFront"/><w14:lightRig w14:rig="threePt" w14:dir="t"/></w14:scene3d><w14:props3d w14:extrusionH="0" w14:contourW="0" w14:prstMaterial="none"/>"#;
    let cases = [
        text(
            r#"<w:color w:val="4F81BD" w:themeColor="accent1"/><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/>"#,
        ),
        text(flat),
        text(r#"<w:rFonts w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi"/>"#),
        paragraph(r#"<w:spacing w:beforeLines="50" w:before="120"/><w:jc w:val="lowKashida"/>"#),
        table(r#"<w:jc w:val="center"/>"#, r#"<w:jc w:val="center"/>"#, ""),
        // A row after one with a table in its cell.
        {
            let centered = r#"<w:jc w:val="center"/>"#;
            let (one, inner) = (table(centered, centered, ""), table("", "", ""));
            let row = &one[one.find("<w:tr>").unwrap()..one.find("</w:tbl>").unwrap()];
            one.replacen("<w:tr>", &(row.replacen("<w:p>", &(inner + "<w:p>"), 1) + "<w:tr>"), 1)
        },
        r#"<w:p><w:r><w:br w:type="textWrapping" w:clear="all"/><w:t>z</w:t></w:r></w:p>"#.into(),
        r#"<w:p><w:r><w:t>a</w:t></w:r><w:smartTag w:element="place"><w:r><w:t>b</w:t></w:r></w:smartTag></w:p>"#
            .into(),
        picture("", "rect", "<a:noFill/><a:ln><a:noFill/></a:ln>"),
        shape(RED, WHITE_TEXT, r#"<w:rPr><w:color w:val="FFFFFF"/></w:rPr>"#),
        section(r#"w:offsetFrom="text""#),
    ];
    for body in cases {
        assert_eq!(check(&body, ""), Vec::<String>::new(), "{body}");
    }
}

#[test]
fn a_style_counts_only_where_it_is_used() {
    let styles = format!(
        r#"<w:style w:type="paragraph" w:styleId="Base"><w:name w:val="Base"/><w:pPr>{PATTERN}</w:pPr></w:style>
        <w:style w:type="paragraph" w:styleId="Note"><w:name w:val="Note"/><w:basedOn w:val="Base"/></w:style>"#
    );
    assert_eq!(check(&paragraph(""), &styles), Vec::<String>::new());
    assert_eq!(check(&paragraph(r#"<w:pStyle w:val="Note"/>"#), &styles), ["a shading pattern"]);
}
