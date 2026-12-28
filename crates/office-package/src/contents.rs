//! What a package holds: how often each letter, element and kind of part appears.

use std::collections::{BTreeMap, BTreeSet};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::Package;
use crate::package::meant_by;

/// Where one format keeps what a person would miss.
pub struct Look {
    /// Whether a part holds what a person reads.
    pub is_story: fn(&str) -> bool,
    /// Elements whose text is read, by local name.
    pub text: &'static [&'static str],
    /// The words for an element whose disappearance means content was lost.
    pub named: fn(&BytesStart<'_>) -> Option<&'static str>,
    /// Parts that carry content of their own, compared by how many the file uses: what they are, as
    /// [`Package::kind`] says, with the words for one.
    pub parts: &'static [(&'static str, &'static str)],
    /// Where its pictures, sounds and films are.
    pub media: &'static str,
}

#[derive(Default)]
pub struct Contents {
    /// How often each character of the text appears; spacing is left out.
    letters: BTreeMap<char, usize>,
    counts: BTreeMap<&'static str, usize>,
    media: BTreeSet<Vec<u8>>,
}

impl Contents {
    pub fn read(package: &Package, look: &Look) -> Result<Self, String> {
        let mut out = Self::default();
        if package.has_macros {
            out.add("the macros", 1);
        }
        for (name, data) in package.parts() {
            if name.starts_with(look.media) {
                out.media.insert(data.to_vec());
            }
            if let Some((_, what)) = look.parts.iter().find(|(kind, _)| *kind == package.kind(name)) {
                out.add(what, 1);
            }
            if (look.is_story)(name) {
                out.read_story(data, look)?;
            }
        }
        Ok(out)
    }

    /// Counts text and elements, skipping the fallback copies Office writes for older readers.
    pub fn read_story(&mut self, xml: &[u8], look: &Look) -> Result<(), String> {
        let is_text = |name: &[u8]| look.text.iter().any(|text| text.as_bytes() == name);
        let mut reader = Reader::from_reader(xml);
        let (mut fallback, mut in_text) = (0usize, false);
        loop {
            match reader.read_event().map_err(|e| e.to_string())? {
                Event::Start(e) => match e.local_name().as_ref() {
                    b"Fallback" => fallback += 1,
                    name if is_text(name) => in_text = true,
                    _ if fallback == 0 => self.add_element(&e, look),
                    _ => {}
                },
                Event::Empty(e) if fallback == 0 => self.add_element(&e, look),
                Event::End(e) => match e.local_name().as_ref() {
                    b"Fallback" => fallback = fallback.saturating_sub(1),
                    name if is_text(name) => in_text = false,
                    _ => {}
                },
                Event::Text(t) if in_text && fallback == 0 => {
                    let text = t.decode().map_err(|e| e.to_string())?;
                    self.add_text(text.chars());
                }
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

    pub fn into_letters(self) -> Vec<char> {
        self.letters.into_keys().collect()
    }

    /// What this package has and `after` doesn't, in words, each once.
    pub fn missing_from(&self, after: &Self) -> Vec<String> {
        let mut lost = BTreeSet::new();
        if self.letters.iter().any(|(c, n)| after.letters.get(c).copied().unwrap_or(0) < *n) {
            lost.insert("some text");
        }
        for (what, n) in &self.counts {
            if after.counts.get(what).copied().unwrap_or(0) < *n {
                lost.insert(what);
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
        is_story: |_| true,
        text: &["t"],
        named: |e| (e.local_name().as_ref() == b"tbl").then_some("a table"),
        parts: &[],
        media: "media/",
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
    fn letters_written_as_codes_count() {
        let c = read("<d><w:t>a&#x645;&#26085;&amp;</w:t></d>");
        assert_eq!(c.into_letters(), ['&', 'a', '\u{645}', '\u{65e5}']);
    }
}
