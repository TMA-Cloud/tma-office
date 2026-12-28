//! Looks and settings DeckCraft doesn't keep, each put into a small presentation and saved by it.

use office_package::testing::{rewritten, with_parts};

use super::*;

const SLIDE: &str = "ppt/slides/slide1.xml";

fn check(part: &str, at: &str, new: &str) -> Vec<String> {
    match safe_to_edit("a.pptx", &rewritten(&plain(), &[(part, at, new)]).unwrap()) {
        Ok(()) => Vec::new(),
        Err(Unsafe::Loses(what)) => what,
        Err(other) => panic!("{other:?}: {new}"),
    }
}

fn shape(locks: &str, look: &str, run: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="30" name="S"/><p:cNvSpPr><a:spLocks {locks}/></p:cNvSpPr><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{look}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr u="sng">{run}</a:rPr><a:t>Hi</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"#
    )
}

/// A table with a shadow.
const TABLE: &str = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="31" name="T"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr><a:effectLst><a:outerShdw dist="9000"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst></a:tblPr><a:tblGrid><a:gridCol w="900000"/></a:tblGrid><a:tr h="900000"><a:tc><a:txBody><a:bodyPr/><a:p/></a:txBody><a:tcPr/></a:tc></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree>"#;

/// The first shape fades in, faster and faster.
const FADE: &str = r#"</p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:par><p:cTn id="5" presetID="10" presetClass="entr" presetSubtype="0" fill="hold" grpId="0" nodeType="clickEffect"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst><p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="7" dur="750" accel="50000"/><p:tgtEl><p:spTgt spid="30"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#;

#[test]
fn each_look_a_save_drops_is_named() {
    let red = r#"<a:uLn><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></a:uLn>"#;
    let show = "</p:cSld>";
    let cases = [
        (SLIDE, "</p:spTree>", shape(r#"noMove="1""#, "", ""), "a lock on a shape"),
        (
            SLIDE,
            "</p:spTree>",
            shape("", r#"<a:effectLst><a:blur rad="9000"/></a:effectLst>"#, ""),
            "an effect on a shape",
        ),
        (SLIDE, "</p:spTree>", shape("", "", red), "the color of an underline"),
        (SLIDE, "</p:spTree>", TABLE.into(), "an effect on a table"),
        (SLIDE, "</p:spTree></p:cSld>", shape("", "", "") + FADE, "the timing of an animation"),
        (SLIDE, show, format!(r#"{show}<p:transition><p:wheel spokes="3"/></p:transition>"#), "a transition"),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(part, at, new, lost)| check(part, at, new) != [*lost]).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    // PowerPoint writes these for shapes nobody locked.
    let usual = shape(r#"noGrp="1" noChangeArrowheads="1" noChangeAspect="1""#, "", "");
    assert_eq!(check(SLIDE, "</p:spTree>", &usual), Vec::<String>::new());
    // Microsoft's own templates have this.
    let private = r#"<p:presentation removePersonalInfoOnSave="1" "#;
    assert_eq!(check("ppt/presentation.xml", "<p:presentation ", private), Vec::<String>::new());
}

#[test]
fn what_belongs_to_an_add_in_is_named() {
    let cases = [
        ("2011/relationships/webextension", "<webextension/>", "the data of an add-in"),
        ("2006/relationships/ui/extensibility", "<customUI/>", "a custom ribbon"),
    ];
    for (kind, part, lost) in cases {
        let link = format!(
            r#"<Relationship Id="rX" Type="http://schemas.microsoft.com/office/{kind}" Target="/more.xml"/></Relationships>"#
        );
        let linked = rewritten(&plain(), &[("_rels/.rels", "</Relationships>", &link)]).unwrap();
        let checked = safe_to_edit("a.pptx", &with_parts(&linked, &[("more.xml", part)]).unwrap());
        assert_eq!(checked, Err(Unsafe::Loses(vec![lost.into()])));
    }
}
