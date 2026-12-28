//! What a PowerPoint package holds, for the comparison before and after a save.

use office_package::{BytesStart, Contents, Look, Package, THEME_IMAGE, attribute, elements, nested};

use crate::looks::of_a_slide;

/// Elements whose disappearance means content was lost, with the words a person would use.
const COUNTED: [(&str, &str); 13] = [
    ("sld", "a slide"),
    ("sp", "a shape"),
    ("cxnSp", "a line"),
    ("pic", "a picture"),
    ("tbl", "a table"),
    ("oleObj", "an embedded object"),
    ("hlinkClick", "a link"),
    ("anim", "an animation"),
    ("animEffect", "an animation"),
    ("animMotion", "an animation"),
    ("cm", "a comment"),
    ("oMath", "an equation"),
    ("contentPart", "ink"),
];

const POWERPOINT: Look = Look {
    stories: &["slide", "comments"],
    // The older comments have theirs in `text`.
    text: &["t", "text"],
    named,
    parts: &[
        ("slide", "a slide"),
        ("notesSlide", "the notes"),
        ("chart", "a chart"),
        ("chartEx", "a chart"),
        ("package", "an embedded file"),
        ("oleObject", "an embedded file"),
        ("diagramData", "a SmartArt graphic"),
        ("control", "an ActiveX control"),
        ("font", "an embedded font"),
        ("webextension", "the data of an add-in"),
        ("extensibility", "a custom ribbon"),
        // A slide may have it as its background.
        (THEME_IMAGE, "a picture"),
    ],
};

/// On the notes pages only what someone put there counts, not the boxes every such page has.
const NOTES: Look = Look { named: |e| named(e).filter(|what| *what != "a shape"), ..POWERPOINT };

pub fn read(bytes: &[u8]) -> Result<Contents, String> {
    let package = Package::read(bytes)?;
    let mut contents = Contents::read(&package, &POWERPOINT)?;
    for (name, xml) in package.parts().filter(|(name, _)| name.ends_with(".xml")) {
        match package.kind(name) {
            "officeDocument" => elements(xml, |element| {
                if element.local_name().as_ref() == "modifyVerifier" {
                    contents.add("the password against changes", 1);
                }
            })?,
            "slide" => {
                transitions(xml, &mut contents)?;
                nested(xml, |around, element| {
                    for (what, which) in of_a_slide(around, element) {
                        contents.add_look(what, which);
                    }
                })?;
            }
            "notesSlide" => {
                contents.read_story(without_page_numbers(&String::from_utf8_lossy(xml)).as_bytes(), &NOTES)?;
            }
            _ => {}
        }
    }
    Ok(contents)
}

/// PowerPoint writes a transition for slides without an effect too. Its effect or sound is the first element
/// inside a real one; the other names here can only follow it.
fn transitions(xml: &[u8], contents: &mut Contents) -> Result<(), String> {
    let mut opened = false;
    elements(xml, |element| {
        let name = element.local_name();
        let after = ["timing", "extLst", "AlternateContent", "Choice", "Fallback"];
        if std::mem::take(&mut opened) && !after.contains(&name.as_ref()) && name.as_ref() != "transition" {
            contents.add("a transition", 1);
        }
        if name.as_ref() == "transition" {
            opened = true;
            let set = |key| attribute(element, key);
            if set("advTm").is_some() || set("advClick").is_some_and(|on| on == "0" || on == "false") {
                contents.add("the slide timings", 1);
            }
        }
    })
}

/// The number of a printed notes page is worked out, and DeckCraft leaves the box for it out.
fn without_page_numbers(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some((before, field)) = rest.split_once("<a:fld ") {
        out.push_str(before);
        let (field, after) = field.split_once("</a:fld>").unwrap_or((field, ""));
        if !field.split('>').next().unwrap_or_default().contains("type=\"slidenum\"") {
            out.push_str("<a:fld ");
            out.push_str(field);
            out.push_str("</a:fld>");
        }
        rest = after;
    }
    out + rest
}

fn named(element: &BytesStart<'_>) -> Option<&'static str> {
    let name = element.local_name();
    if name.as_ref() == "graphicData" {
        let kind = attribute(element, "uri").unwrap_or_default();
        return kind.ends_with("/chart").then_some("a chart");
    }
    COUNTED.iter().find(|(n, _)| *n == name.as_ref()).map(|(_, what)| *what)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transitions_in(xml: &str) -> Contents {
        let mut contents = Contents::default();
        transitions(xml.as_bytes(), &mut contents).unwrap();
        contents
    }

    #[test]
    fn only_a_transition_that_does_something_counts() {
        let none = transitions_in("<s><p:transition spd=\"slow\"/><p:timing/></s>");
        let fade = transitions_in("<s><p:transition><p:fade/></p:transition><p:timing/></s>");
        let timed = transitions_in("<s><p:transition advTm=\"5000\"/></s>");
        assert!(none.missing_from(&Contents::default()).is_empty());
        assert_eq!(fade.missing_from(&none), ["a transition"]);
        assert_eq!(timed.missing_from(&none), ["the slide timings"]);
    }

    #[test]
    fn only_the_number_of_a_notes_page_is_left_out() {
        let xml =
            r#"<a:p><a:fld type="slidenum"><a:t>7</a:t></a:fld><a:fld type="datetime1"><a:t>May</a:t></a:fld></a:p>"#;
        assert_eq!(without_page_numbers(xml), r#"<a:p><a:fld type="datetime1"><a:t>May</a:t></a:fld></a:p>"#);
    }
}
