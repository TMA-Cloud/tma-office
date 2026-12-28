//! What a Word package holds, for the comparison before and after a save.

use office_package::{BytesStart, Contents, Look, Package, prefixed};

const FIELD: &str = "a field";

/// Elements whose disappearance means content was lost, with the words a person would use.
const COUNTED: [(&str, &str); 14] = [
    ("tbl", "a table"),
    ("drawing", "a drawing"),
    ("pict", "a drawing"),
    ("object", "an embedded object"),
    ("fldSimple", FIELD),
    ("sdt", "a form field"),
    ("oMath", "an equation"),
    ("footnoteReference", "a footnote"),
    ("endnoteReference", "an endnote"),
    ("commentReference", "a comment"),
    ("hyperlink", "a link"),
    ("altChunk", "an inserted document"),
    ("subDoc", "a linked document"),
    ("contentPart", "ink"),
];

const WORD: Look = Look {
    is_story,
    text: &["t", "delText"],
    named,
    parts: &[
        ("chart", "a chart"),
        ("chartEx", "a chart"),
        ("package", "an embedded file"),
        ("oleObject", "an embedded file"),
        ("diagramData", "a SmartArt graphic"),
    ],
    media: "word/media/",
};

pub fn read(bytes: &[u8]) -> Result<Contents, String> {
    let package = Package::read(bytes)?;
    let mut contents = Contents::read(&package, &WORD)?;
    if package.part("word/settings.xml").is_some_and(|xml| String::from_utf8_lossy(xml).contains("<w:mailMerge")) {
        contents.add("the mail merge setup", 1);
    }
    Ok(contents)
}

fn named(element: &BytesStart<'_>) -> Option<&'static str> {
    let name = element.local_name();
    // The long form of a field; WordCraft writes a short one this way too.
    if name.as_ref() == "fldChar" {
        return (prefixed(element, "fldCharType").as_deref() == Some("begin")).then_some(FIELD);
    }
    COUNTED.iter().find(|(n, _)| *n == name.as_ref()).map(|(_, what)| *what)
}

/// Parts that hold text a person reads, wherever the program that wrote them put them.
fn is_story(name: &str, kind: &str) -> bool {
    const STORIES: [&str; 6] = ["officeDocument", "header", "footer", "footnotes", "endnotes", "comments"];
    STORIES.contains(&kind) && name.ends_with(".xml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_forms_of_a_field_count_the_same() {
        let read = |xml: &str| {
            let mut c = Contents::default();
            c.read_story(xml.as_bytes(), &WORD).unwrap();
            c
        };
        let long = read(
            r#"<p><w:fldChar w:fldCharType="begin"/><w:instrText>PAGE</w:instrText><w:fldChar w:fldCharType="end"/></p>"#,
        );
        let short = read(r#"<p><w:fldSimple w:instr="PAGE"/></p>"#);
        assert!(long.missing_from(&short).is_empty() && short.missing_from(&long).is_empty());
        assert_eq!(short.missing_from(&read("<p/>")), ["a field"]);
    }
}
