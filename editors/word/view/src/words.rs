//! The words a page shows, which aren't always the document's own: a field shows its result and a note its
//! number where the text has only a placeholder.

use std::ops::Range;

use wordcraft_layout::ParaLayout;
use wordcraft_layout::para::ClKind;

/// What the cluster numbered `k` shows, and whether that stands for an object of the document.
pub fn shown<'a>(para: &'a ParaLayout, k: usize, text: &'a str) -> (&'a str, bool) {
    if let Ok(i) = para.shown.binary_search_by_key(&k, |(cluster, ..)| *cluster) {
        return (&para.shown[i].1, true);
    }
    (para.clusters.get(k).and_then(|c| text.get(c.start..c.end)).unwrap_or_default(), false)
}

/// The words of one paragraph, with where each stands in the document.
#[derive(Default)]
pub struct Words {
    pub text: String,
    stretches: Vec<Stretch>,
}

/// Words that stand in the document as they are here, or one object that shows them.
struct Stretch {
    at: usize,
    document: Range<usize>,
    object: bool,
}

impl Words {
    pub fn of(para: &ParaLayout, text: &str) -> Self {
        let mut words = Self::default();
        for (k, cluster) in para.clusters.iter().enumerate() {
            // Hidden text is a marker.
            if cluster.kind == ClKind::Marker {
                continue;
            }
            let (shown, object) = shown(para, k, text);
            match words.stretches.last_mut() {
                Some(last) if !object && !last.object && last.document.end == cluster.start => {
                    last.document.end = cluster.end;
                }
                _ => {
                    words.stretches.push(Stretch { at: words.text.len(), document: cluster.start..cluster.end, object })
                }
            }
            words.text.push_str(shown);
        }
        words
    }

    /// The place in the document of a stretch of `text`; an object is taken whole.
    pub fn place(&self, found: &Range<usize>) -> Range<usize> {
        let in_document = |at: usize, end: bool| {
            let after = self.stretches.partition_point(|s| if end { s.at < at } else { s.at <= at });
            let Some(stretch) = self.stretches.get(after.saturating_sub(1)) else { return 0 };
            match (stretch.object, end) {
                (true, true) => stretch.document.end,
                (true, false) => stretch.document.start,
                (false, _) => stretch.document.start + (at - stretch.at),
            }
        };
        in_document(found.start, false)..in_document(found.end, true)
    }
}

/// Copied paragraphs, one to a line. The pieces of a paragraph or a table cell that goes on over the page
/// have the same name, and are put together though other cells stand between them.
pub fn joined(pieces: impl IntoIterator<Item = (Option<String>, String)>) -> String {
    let mut lines: Vec<(Option<String>, String)> = Vec::new();
    for (name, words) in pieces {
        match lines.iter_mut().rfind(|(before, _)| name.is_some() && *before == name) {
            Some((_, line)) => line.push_str(&words),
            None => lines.push((name, words)),
        }
    }
    lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use office_package::testing::zipped;
    use wordcraft_layout::Placed;

    use super::*;
    use crate::find::places;

    const NOTE: &str = r#"<w:r><w:footnoteReference w:id="2"/></w:r>"#;
    const FIELD: &str = r#"<w:fldSimple w:instr=" SEQ Figure "><w:r><w:t>1</w:t></w:r></w:fldSimple>"#;

    /// A paragraph as it is in the document and as the page shows it.
    fn paragraph(runs: &str) -> (String, Words) {
        let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let types = "application/vnd.openxmlformats-officedocument.wordprocessingml";
        let bytes = zipped(&[
            (
                "[Content_Types].xml",
                format!(
                    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="{types}.document.main+xml"/><Override PartName="/word/footnotes.xml" ContentType="{types}.footnotes+xml"/></Types>"#
                ),
            ),
            (
                "_rels/.rels",
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="{office}/officeDocument" Target="word/document.xml"/></Relationships>"#
                ),
            ),
            (
                "word/_rels/document.xml.rels",
                format!(
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="{office}/footnotes" Target="footnotes.xml"/></Relationships>"#
                ),
            ),
            (
                "word/footnotes.xml",
                format!(
                    r#"<w:footnotes xmlns:w="{main}"><w:footnote w:id="2"><w:p><w:r><w:t>Why</w:t></w:r></w:p></w:footnote></w:footnotes>"#
                ),
            ),
            (
                "word/document.xml",
                format!(r#"<w:document xmlns:w="{main}"><w:body><w:p>{runs}</w:p></w:body></w:document>"#),
            ),
        ]);
        let doc = word_check::open(&bytes.unwrap()).unwrap();
        let layout = wordcraft_layout::layout(&doc, &mut Default::default(), &Default::default());
        let Some(Placed::Lines { story, path, para, .. }) = layout.pages[0].items.first() else { panic!("no text") };
        let text = doc.para(*story, path).unwrap().text.clone();
        let words = Words::of(para, &text);
        (text, words)
    }

    fn run(text: &str) -> String {
        format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
    }

    #[test]
    fn fields_and_notes_are_the_words_they_show() {
        let (text, words) = paragraph(&[&run("Figure "), FIELD, &run(": Costs"), NOTE, &run(" rise")].concat());
        assert_eq!(words.text, "Figure 1: Costs1 rise");
        assert_eq!(text, "Figure \u{fffc}: Costs\u{fffc} rise");
        let found = |wanted: &str| {
            let found: Vec<&str> = places(&words.text, wanted).iter().map(|at| &text[words.place(at)]).collect();
            found
        };
        assert_eq!(found("figure 1: c"), ["Figure \u{fffc}: C"]);
        assert_eq!(found("costs1"), ["Costs\u{fffc}"]);
        assert_eq!(found("rise"), ["rise"]);
    }

    #[test]
    fn hidden_text_is_no_word() {
        let hidden = "<w:r><w:rPr><w:vanish/></w:rPr><w:t>secret</w:t></w:r>";
        let (text, words) = paragraph(&[&run("Open"), hidden, &run("ing hours")].concat());
        assert_eq!(words.text, "Opening hours");
        assert_eq!(&text[words.place(&(8..13))], "hours");
    }

    #[test]
    fn a_cell_split_by_a_page_is_copied_in_one_piece() {
        let piece = |name: Option<&str>, words: &str| (name.map(str::to_owned), words.to_owned());
        let copied = joined([
            piece(None, "Title"),
            piece(Some("a"), "left cell "),
            piece(Some("b"), "right cell "),
            piece(Some("a"), "goes on"),
            piece(Some("b"), "too"),
            piece(None, "End"),
        ]);
        assert_eq!(copied, "Title\nleft cell goes on\nright cell too\nEnd");
    }
}
