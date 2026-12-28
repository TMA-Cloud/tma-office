//! What a package holds: how often each letter, element and kind of part appears.

use std::collections::{BTreeMap, BTreeSet};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::Package;
use crate::package::{meant_by, text_of};

/// Where one format keeps what a person would miss.
pub struct Look {
    /// Parts that hold what a person reads, as [`Package::kind`] says: a program may keep them anywhere.
    pub stories: &'static [&'static str],
    /// Elements whose text is read, by local name.
    pub text: &'static [&'static str],
    /// The words for an element whose disappearance means content was lost.
    pub named: fn(&BytesStart<'_>) -> Option<&'static str>,
    /// Parts that carry content of their own, compared by how many the file uses: what they are, as
    /// [`Package::kind`] says, with the words for one.
    pub parts: &'static [(&'static str, &'static str)],
}

/// What someone fills in about the file itself. When it was made and in which language is left out: programs write
/// that by themselves.
const PROPERTIES: [&str; 4] = ["category", "contentStatus", "Manager", "HyperlinkBase"];

/// The kinds of part that are pictures, sounds and films.
const MEDIA: [&str; 5] = ["image", "hdphoto", "audio", "video", "media"];

#[derive(Default)]
pub struct Contents {
    /// How often each character of the text appears; spacing is left out.
    letters: BTreeMap<char, usize>,
    counts: BTreeMap<&'static str, usize>,
    /// The same for how things look: the words for it, and which look exactly.
    looks: BTreeMap<(&'static str, String), usize>,
    media: BTreeSet<Vec<u8>>,
    /// Whether someone signed it, which holds for the file only as it is.
    signed: bool,
}

impl Contents {
    pub fn read(package: &Package, look: &Look) -> Result<Self, String> {
        let mut out = Self::default();
        if package.has_macros {
            out.add("the macros", 1);
        }
        for (name, data) in package.parts() {
            let kind = package.kind(name);
            out.signed |= kind == "signature";
            if MEDIA.contains(&kind) {
                out.media.insert(data.to_vec());
            }
            if let Some((_, what)) = look.parts.iter().find(|(part, _)| *part == kind) {
                out.add(what, 1);
            }
            if look.stories.contains(&kind) {
                out.read_story(data, look)?;
            }
            if matches!(kind, "core-properties" | "extended-properties") {
                out.add_properties(data);
            }
        }
        Ok(out)
    }

    fn add_properties(&mut self, xml: &[u8]) {
        for property in PROPERTIES {
            // What a damaged part says after the damage no program shows.
            let _ = text_of(xml, property, &[property], &[], |_, value| {
                if !value.trim().is_empty() {
                    self.add_look("a property of the file", format!("{property}: {value}"));
                }
            });
        }
    }

    /// Counts text and elements, skipping the fallback copies Office writes for older readers.
    pub fn read_story(&mut self, xml: &[u8], look: &Look) -> Result<(), String> {
        let is_text = |name: &str| look.text.contains(&name);
        let mut reader = Reader::from_reader(xml);
        let (mut fallback, mut in_text) = (0usize, false);
        loop {
            match reader.read_event().map_err(|e| e.to_string())? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "Fallback" => fallback += 1,
                    name if is_text(name) => in_text = true,
                    _ if fallback == 0 => self.add_element(&e, look),
                    _ => {}
                },
                Event::Empty(e) if fallback == 0 => self.add_element(&e, look),
                Event::End(e) => match e.local_name().as_ref() {
                    "Fallback" => fallback = fallback.saturating_sub(1),
                    name if is_text(name) => in_text = false,
                    _ => {}
                },
                Event::Text(t) if in_text && fallback == 0 => self.add_text(t.chars()),
                Event::CData(t) if in_text && fallback == 0 => self.add_text(t.chars()),
                // Some programs write letters as codes, such as `&#x645;`.
                Event::GeneralRef(code) if in_text && fallback == 0 => self.add_text(meant_by(&code)?.chars()),
                Event::Eof => return Ok(()),
                _ => {}
            }
        }
    }

    fn add_element(&mut self, element: &BytesStart<'_>, look: &Look) {
        if let Some(what) = (look.named)(element) {
            self.add(what, 1);
        }
    }

    pub fn add_text(&mut self, text: impl IntoIterator<Item = char>) {
        for c in text.into_iter().filter(|c| !c.is_whitespace()) {
            *self.letters.entry(c).or_default() += 1;
        }
    }

    pub fn add(&mut self, what: &'static str, n: usize) {
        *self.counts.entry(what).or_default() += n;
    }

    /// Counts one look, such as a kind of shadow. A save that turns it into another one lost it.
    pub fn add_look(&mut self, what: &'static str, which: impl Into<String>) {
        *self.looks.entry((what, which.into())).or_default() += 1;
    }

    /// What this package has and `after` doesn't, in words, each once.
    pub fn missing_from(&self, after: &Self) -> Vec<String> {
        let mut lost = BTreeSet::new();
        // Also when the save has it still: it no longer fits.
        if self.signed {
            lost.insert("the digital signature");
        }
        if self.letters.iter().any(|(c, n)| after.letters.get(c).copied().unwrap_or(0) < *n) {
            lost.insert("some text");
        }
        for (what, n) in &self.counts {
            if after.counts.get(what).copied().unwrap_or(0) < *n {
                lost.insert(what);
            }
        }
        for (look, n) in &self.looks {
            if after.looks.get(look).copied().unwrap_or(0) < *n {
                lost.insert(look.0);
            }
        }
        if !self.media.is_subset(&after.media) {
            lost.insert("a picture");
        }
        lost.into_iter().map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        stories: &[],
        text: &["t"],
        named: |e| (e.local_name().as_ref() == "tbl").then_some("a table"),
        parts: &[],
    };

    fn read(xml: &str) -> Contents {
        let mut c = Contents::default();
        c.read_story(xml.as_bytes(), &LOOK).unwrap();
        c
    }

    #[test]
    fn a_lost_letter_and_a_lost_table_are_named_and_fallback_copies_are_not() {
        let before = read("<d><w:tbl/><w:t>ab</w:t><mc:Fallback><w:t>zz</w:t></mc:Fallback></d>");
        let after = read("<d><w:t>a</w:t></d>");
        assert_eq!(before.missing_from(&after), ["a table", "some text"]);
        assert!(after.missing_from(&before).is_empty());
    }

    #[test]
    fn any_save_breaks_a_signature() {
        let rels =
            |kind: &str, target: &str| format!(r#"<R><Relationship Id="r1" Type="x/{kind}" Target="{target}"/></R>"#);
        let root = r#"<R><Relationship Id="r1" Type="x/officeDocument" Target="a.xml"/><Relationship Id="r2" Type="x/origin" Target="sig/origin.sigs"/></R>"#;
        let signature = rels("signature", "one.xml");
        let parts = [
            ("_rels/.rels", root),
            ("a.xml", "<a/>"),
            ("sig/origin.sigs", ""),
            ("sig/_rels/origin.sigs.rels", &signature),
            ("sig/one.xml", "<Signature/>"),
        ];
        let read = |parts: &[(&str, &str)]| {
            Contents::read(&Package::read(&crate::testing::zipped(parts).unwrap()).unwrap(), &LOOK).unwrap()
        };
        let signed = read(&parts);
        assert_eq!(signed.missing_from(&signed), ["the digital signature"]);
        assert!(read(&parts[..2]).missing_from(&signed).is_empty());
    }

    #[test]
    fn a_property_someone_filled_in_counts_and_one_a_program_wrote_does_not() {
        let root = r#"<R><Relationship Id="r1" Type="x/officeDocument" Target="a.xml"/><Relationship Id="r2" Type="x/core-properties" Target="core.xml"/></R>"#;
        let read = |core: &str| {
            let parts = [("_rels/.rels", root), ("a.xml", "<a/>"), ("core.xml", core)];
            Contents::read(&Package::read(&crate::testing::zipped(&parts).unwrap()).unwrap(), &LOOK).unwrap()
        };
        let empty = read("<c/>");
        let ours = read("<c><cp:contentStatus>Draft</cp:contentStatus></c>");
        assert_eq!(ours.missing_from(&empty), ["a property of the file"]);
        let theirs = read("<c><cp:category></cp:category><cp:contentStatus/><dc:language>en-US</dc:language></c>");
        assert!(theirs.missing_from(&empty).is_empty());
    }

    #[test]
    fn letters_written_as_codes_count() {
        let c = read("<d><w:t>a&#x645;&#26085;&amp;<![CDATA[b]]></w:t></d>");
        assert_eq!(String::from_iter(c.letters.keys()), "&ab\u{645}\u{65e5}");
    }
}
