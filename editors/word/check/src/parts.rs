//! What a Word package holds, reduced to what can be compared before and after a save.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;

/// The largest unpacked part read, so a crafted package can't exhaust memory.
const MAX_PART: u64 = 256 << 20;

const FIELD: &str = "a field";

/// Relationships a part names by id where it uses them; one never named shows nowhere.
const NAMED_BY_ID: [&str; 9] =
    ["/image", "/header", "/footer", "/chart", "/package", "/oleObject", "/diagramData", "/customXml", "/hyperlink"];

/// Elements whose disappearance means content was lost, with the words a person would use.
const COUNTED: [(&str, &str); 11] = [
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
];

/// Folders whose files carry content of their own, compared by how many the document uses.
const FOLDERS: [(&str, &str); 4] = [
    ("word/charts/chart", "a chart"),
    ("word/embeddings/", "an embedded file"),
    ("word/diagrams/data", "a SmartArt graphic"),
    ("word/ink/", "ink"),
];

#[derive(Default)]
pub struct Contents {
    /// How often each character of the text appears; spacing is left out.
    letters: BTreeMap<char, usize>,
    elements: BTreeMap<&'static str, usize>,
    folders: BTreeMap<&'static str, usize>,
    /// Pictures the document refers to, by content.
    media: BTreeSet<Vec<u8>>,
    macros: bool,
    mail_merge: bool,
}

impl Contents {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let names: Result<Vec<String>, _> = zip.file_names().map(|name| name.map(|n| n.into_owned())).collect();
        let mut parts = BTreeMap::new();
        for name in names.map_err(|e| e.to_string())? {
            let file = zip.by_name(&name).map_err(|e| e.to_string())?;
            let mut data = Vec::new();
            file.take(MAX_PART + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
            if data.len() as u64 > MAX_PART {
                return Err("a part of the file is too large".into());
            }
            parts.insert(name, data);
        }
        let mut out = Self::default();
        let used = referenced(&parts)?;
        for (name, data) in &parts {
            out.macros |= name.ends_with("vbaProject.bin");
            if !used.contains(name) {
                continue;
            }
            if name.starts_with("word/media/") {
                out.media.insert(data.clone());
            }
            for (folder, what) in FOLDERS {
                if name.starts_with(folder) {
                    *out.folders.entry(what).or_default() += 1;
                }
            }
            if is_story(name) {
                out.count_story(data)?;
            } else if name == "word/settings.xml" {
                out.mail_merge = String::from_utf8_lossy(data).contains("<w:mailMerge");
            }
        }
        Ok(out)
    }

    /// Counts text and elements, skipping the fallback copies Word writes for older readers.
    fn count_story(&mut self, xml: &[u8]) -> Result<(), String> {
        let mut reader = Reader::from_reader(xml);
        let (mut fallback, mut in_text) = (0usize, false);
        loop {
            match reader.read_event().map_err(|e| e.to_string())? {
                Event::Start(e) => {
                    let local = e.local_name();
                    match local.as_ref() {
                        b"Fallback" => fallback += 1,
                        b"t" | b"delText" => in_text = true,
                        name if fallback == 0 => self.count_element(name),
                        _ => {}
                    }
                }
                Event::Empty(e) if fallback == 0 => {
                    let begins = |a: quick_xml::events::attributes::Attribute<'_>| {
                        a.key.local_name().as_ref() == b"fldCharType" && *a.value == *b"begin"
                    };
                    // The long form of a field; WordCraft writes a short one this way too.
                    if e.local_name().as_ref() == b"fldChar" && e.attributes().flatten().any(begins) {
                        *self.elements.entry(FIELD).or_default() += 1;
                    }
                    self.count_element(e.local_name().as_ref());
                }
                Event::End(e) => match e.local_name().as_ref() {
                    b"Fallback" => fallback = fallback.saturating_sub(1),
                    b"t" | b"delText" => in_text = false,
                    _ => {}
                },
                Event::Text(t) if in_text && fallback == 0 => {
                    let text = t.decode().map_err(|e| e.to_string())?;
                    self.count_letters(text.chars());
                }
                // Some programs write letters as codes, such as `&#x645;`.
                Event::GeneralRef(code) if in_text && fallback == 0 => {
                    if let Some(c) = code.resolve_char_ref().map_err(|e| e.to_string())? {
                        self.count_letters([c]);
                    } else {
                        let name = code.decode().map_err(|e| e.to_string())?;
                        self.count_letters(resolve_predefined_entity(&name).unwrap_or_default().chars());
                    }
                }
                Event::Eof => return Ok(()),
                _ => {}
            }
        }
    }

    fn count_letters(&mut self, text: impl IntoIterator<Item = char>) {
        for c in text.into_iter().filter(|c| !c.is_whitespace()) {
            *self.letters.entry(c).or_default() += 1;
        }
    }

    fn count_element(&mut self, name: &[u8]) {
        if let Some((_, what)) = COUNTED.iter().find(|(n, _)| n.as_bytes() == name) {
            *self.elements.entry(what).or_default() += 1;
        }
    }

    pub fn into_letters(self) -> Vec<char> {
        self.letters.into_keys().collect()
    }

    /// What this package has and `after` doesn't, in words, each once.
    pub fn missing_from(&self, after: &Self) -> Vec<String> {
        let mut lost = BTreeSet::new();
        if self.letters.iter().any(|(c, n)| after.letters.get(c).copied().unwrap_or(0) < *n) {
            lost.insert("some text");
        }
        for (what, n) in self.elements.iter().chain(&self.folders) {
            let left = after.elements.get(what).or_else(|| after.folders.get(what)).copied().unwrap_or(0);
            if left < *n {
                lost.insert(what);
            }
        }
        if !self.media.is_subset(&after.media) {
            lost.insert("a picture");
        }
        if self.macros && !after.macros {
            lost.insert("the macros");
        }
        if self.mail_merge && !after.mail_merge {
            lost.insert("the mail merge setup");
        }
        lost.into_iter().map(str::to_owned).collect()
    }
}

/// Parts that hold text a person reads.
fn is_story(name: &str) -> bool {
    let Some(file) = name.strip_prefix("word/").filter(|f| f.ends_with(".xml")) else { return false };
    ["document", "header", "footer", "footnotes", "endnotes", "comments"].iter().any(|s| {
        file.strip_prefix(s)
            .and_then(|rest| rest.strip_suffix(".xml"))
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Every part another part really uses. Word leaves unused ones behind, and dropping those loses nothing.
fn referenced(parts: &BTreeMap<String, Vec<u8>>) -> Result<BTreeSet<String>, String> {
    let mut used = BTreeSet::new();
    for (name, data) in parts.iter().filter(|(n, _)| n.ends_with(".rels")) {
        // `word/_rels/document.xml.rels` holds paths relative to `word/`.
        let (base, owner) = name.split_once("_rels/").unwrap_or(("", name));
        let owner = parts.get(&format!("{base}{}", owner.trim_end_matches(".rels")));
        let owner = owner.map(|xml| String::from_utf8_lossy(xml)).unwrap_or_default();
        let mut reader = Reader::from_reader(data.as_slice());
        loop {
            let event = reader.read_event().map_err(|e| e.to_string())?;
            let element = match &event {
                Event::Start(e) | Event::Empty(e) => e,
                Event::Eof => break,
                _ => continue,
            };
            let value = |key: &[u8]| {
                element
                    .attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == key)
                    .map(|a| String::from_utf8_lossy(&a.value).into_owned())
            };
            let (Some(target), Some(kind), Some(id)) = (value(b"Target"), value(b"Type"), value(b"Id")) else {
                continue;
            };
            if !NAMED_BY_ID.iter().any(|k| kind.ends_with(k))
                || owner.contains(&format!("\"{id}\""))
                || owner.contains(&format!("'{id}'"))
            {
                used.insert(resolve(base, &target));
            }
        }
    }
    Ok(used)
}

fn resolve(base: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let mut path: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for step in target.split('/') {
        match step {
            ".." => drop(path.pop()),
            "." | "" => {}
            _ => path.push(step),
        }
    }
    path.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationship_paths_resolve() {
        assert_eq!(resolve("word/", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("word/charts/", "../embeddings/b.xlsx"), "word/embeddings/b.xlsx");
        assert_eq!(resolve("word/", "/word/media/c.png"), "word/media/c.png");
    }

    #[test]
    fn a_part_nothing_names_does_not_count_as_used() {
        let rels = r#"<Relationships><Relationship Id="r1" Type="x/image" Target="media/a.png"/>
            <Relationship Id="r2" Type="x/image" Target="media/b.png"/><Relationship Id="r3" Type="x/settings" Target="settings.xml"/></Relationships>"#;
        let parts = [("word/document.xml", r#"<a:blip r:embed="r1"/>"#), ("word/_rels/document.xml.rels", rels)];
        let used = referenced(&parts.map(|(n, x)| (n.to_owned(), x.as_bytes().to_vec())).into()).unwrap();
        assert_eq!(used.into_iter().collect::<Vec<_>>(), ["word/media/a.png", "word/settings.xml"]);
    }

    #[test]
    fn both_forms_of_a_field_count_the_same() {
        let read = |xml: &str| {
            let mut c = Contents::default();
            c.count_story(xml.as_bytes()).unwrap();
            c.elements
        };
        let long = r#"<p><w:fldChar w:fldCharType="begin"/><w:instrText>PAGE</w:instrText><w:fldChar w:fldCharType="end"/></p>"#;
        assert_eq!(read(long), read(r#"<p><w:fldSimple w:instr="PAGE"/></p>"#));
    }

    #[test]
    fn a_lost_letter_and_a_lost_table_are_named_and_fallback_copies_are_not() {
        let read = |xml: &str| {
            let mut c = Contents::default();
            c.count_story(xml.as_bytes()).unwrap();
            c
        };
        let before = read("<d><w:tbl/><w:t>ab</w:t><mc:Fallback><w:t>zz</w:t></mc:Fallback></d>");
        let after = read("<d><w:t>a</w:t></d>");
        assert_eq!(before.missing_from(&after), ["a table", "some text"]);
        assert!(after.missing_from(&before).is_empty());
    }

    #[test]
    fn letters_written_as_codes_count() {
        let mut c = Contents::default();
        c.count_story("<d><w:t>a&#x645;&#26085;&amp;</w:t></d>".as_bytes()).unwrap();
        assert_eq!(c.into_letters(), ['&', 'a', '\u{645}', '\u{65e5}']);
    }
}
