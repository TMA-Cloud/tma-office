mod looks;

use office_package::testing::{laid_out, zipped, zipped_without};

use super::*;

const PACKAGE_RELS: &str =
    r#"<Relationships><Relationship Id="r1" Type="x/officeDocument" Target="word/document.xml"/></Relationships>"#;
const RELS: &str = r#"<Relationships><Relationship Id="r1" Type="x/header" Target="top.xml"/>
<Relationship Id="r2" Type="x/image" Target="media/a.png"/><Relationship Id="r3" Type="x/chart" Target="charts/c.xml"/>
<Relationship Id="r4" Type="x/comments" Target="comments.xml"/><Relationship Id="r5" Type="x/footnotes" Target="footnotes.xml"/>
</Relationships>"#;
const DOCUMENT: &str = r#"<w:document><w:body><w:p><w:r><w:t>Hello</w:t></w:r></w:p><w:p></w:p><w:tbl/>
<w:drawing><a:blip r:embed="r2"/></w:drawing><c:chart r:id="r3"/><w:commentReference w:id="0"/>
<w:altChunk r:id="r9"/><w:subDoc r:id="r9"/><w14:contentPart r:id="r9"/>
<w:sectPr><w:headerReference r:id="r1"/></w:sectPr></w:body></w:document>"#;

/// Everything the check tells apart; the header has a name of its own, which any program may give it.
const FULL: [(&str, &str); 8] = [
    ("_rels/.rels", PACKAGE_RELS),
    ("word/_rels/document.xml.rels", RELS),
    ("word/document.xml", DOCUMENT),
    ("word/top.xml", "<w:hdr><w:t>Page top</w:t></w:hdr>"),
    ("word/comments.xml", "<w:comments><w:t>Why?</w:t></w:comments>"),
    ("word/footnotes.xml", "<w:footnotes><w:t>See</w:t></w:footnotes>"),
    ("word/charts/c.xml", "<c:chartSpace/>"),
    ("word/media/a.png", "picture"),
];

#[test]
fn each_thing_a_save_drops_is_named() {
    let before = zipped(&FULL).unwrap();
    assert_eq!(compare(&before, || Ok(before.clone())), Ok(()));
    for (part, gone, lost) in [
        ("word/document.xml", "Hello", "some text"),
        ("word/document.xml", "<w:tbl/>", "a table"),
        ("word/document.xml", "</w:p><w:p>", "a paragraph break"),
        ("word/document.xml", r#"<w:altChunk r:id="r9"/>"#, "an inserted document"),
        ("word/document.xml", r#"<w:subDoc r:id="r9"/>"#, "a linked document"),
        ("word/document.xml", r#"<w14:contentPart r:id="r9"/>"#, "ink"),
        ("word/document.xml", r#"<w:commentReference w:id="0"/>"#, "a comment"),
        ("word/document.xml", r#"<c:chart r:id="r3"/>"#, "a chart"),
        ("word/top.xml", "Page top", "some text"),
        ("word/comments.xml", "Why?", "some text"),
        ("word/footnotes.xml", "See", "some text"),
        ("word/media/a.png", "picture", "a picture"),
    ] {
        let after = zipped_without(&FULL, part, gone).unwrap();
        assert_eq!(compare(&before, || Ok(after)), Err(Unsafe::Loses(vec![lost.into()])), "{gone}");
    }
}

#[test]
fn it_does_not_matter_where_a_program_puts_the_parts() {
    let full = laid_out(&FULL, &[("media/a.png", "pictures/a.png"), ("word/", "doc/"), ("comments.xml", "notes.xml")]);
    let full: Vec<(&str, &str)> = full.iter().map(|(name, data)| (name.as_str(), data.as_str())).collect();
    let before = zipped(&full).unwrap();
    for (part, gone, lost) in [
        ("doc/document.xml", "Hello", "some text"),
        ("doc/notes.xml", "Why?", "some text"),
        ("doc/pictures/a.png", "picture", "a picture"),
    ] {
        let after = zipped_without(&full, part, gone).unwrap();
        assert_eq!(compare(&before, || Ok(after)), Err(Unsafe::Loses(vec![lost.into()])), "{gone}");
    }
}

/// WordCraft joins a short paragraph with a large first letter and the one after it.
#[test]
fn paragraphs_the_editor_joins_make_a_document_view_only() {
    let paragraph =
        |properties: &str, text: &str| format!("<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
    let first = paragraph(r#"<w:framePr w:dropCap="drop" w:lines="3" w:wrap="around"/>"#, "O");
    let check = |rest: String| {
        let main = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let document = format!(r#"<w:document xmlns:w="{main}"><w:body>{first}{rest}</w:body></w:document>"#);
        let kinds = r#"<Types><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
        let parts = [("[Content_Types].xml", kinds), FULL[0], ("word/document.xml", &document)];
        safe_to_edit("story.docx", &zipped(&parts).unwrap())
    };
    let next = paragraph("", "There was a house.");
    assert_eq!(check(paragraph("", "nce upon a time in the west") + &next), Ok(()));
    assert_eq!(check(paragraph("", "nce") + &next), Err(Unsafe::Loses(vec!["a paragraph break".into()])));
}

fn plain() -> Vec<u8> {
    wordcraft_docx::write(&Document::from_text("Hello\nworld")).unwrap()
}

#[test]
fn only_word_packages_may_be_edited() {
    assert_eq!(safe_to_edit("letter.docx", &plain()), Ok(()));
    assert!(matches!(safe_to_edit("letter.doc", &plain()), Err(Unsafe::Unreadable(_))));
    assert!(matches!(safe_to_edit("letter.docx", b"not a zip"), Err(Unsafe::Unreadable(_))));
}

#[test]
fn a_save_cut_short_does_not_open_again() {
    let saved = plain();
    assert_eq!(opens_again(&saved), Ok(()));
    assert!(opens_again(&saved[..saved.len() / 2]).is_err());
}

#[test]
fn an_old_document_opens_and_names_its_letters() {
    let old = craft_doc_binary::write(&craft_wordmodel::Document::from_text("Hello م日")).unwrap();
    assert_eq!(open(&old).unwrap().plain_text(StoryRef::Body), "Hello م日");
    assert_eq!(letters(&old), ['م', '日']);
}

#[test]
fn a_package_names_the_letters_of_all_its_parts() {
    let mut parts = FULL;
    parts[6].1 = "<c:chartSpace><a:t>日本</a:t></c:chartSpace>";
    assert_eq!(letters(&zipped(&parts).unwrap()), ['日', '本']);
}

#[test]
fn a_password_is_told_from_damage() {
    let locked = wordcraft_docx::encrypt_with_spin_count(&plain(), "secret", 1).unwrap();
    assert_eq!(open(&locked).unwrap_err(), Closed::ByPassword);
    assert!(matches!(open(b"PK but no package"), Err(Closed::Damaged(_))));
    assert!(matches!(open(b"neither"), Err(Closed::Damaged(_))));
}
