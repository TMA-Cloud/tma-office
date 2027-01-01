use deckcraft_engine::model::defaults::new_presentation;
mod boxes;
mod looks;

use office_package::testing::{laid_out, zipped, zipped_without};

use super::*;

const SLIDE: &str = r#"<p:sld><p:sp><a:t>Plan</a:t></p:sp><p:pic><a:blip r:embed="r1"/></p:pic><a:tbl/>
<p:graphicFrame r:id="r2"/><p:transition><p:fade/></p:transition></p:sld>"#;

const FULL: [(&str, &str); 9] = [
    ("_rels/.rels", r#"<R><Relationship Id="r1" Type="x/officeDocument" Target="ppt/presentation.xml"/></R>"#),
    ("ppt/presentation.xml", "<p:presentation><p:modifyVerifier/></p:presentation>"),
    ("ppt/_rels/presentation.xml.rels", r#"<R><Relationship Id="r1" Type="x/slide" Target="slides/slide1.xml"/></R>"#),
    ("ppt/slides/slide1.xml", SLIDE),
    (
        "ppt/slides/_rels/slide1.xml.rels",
        r#"<R><Relationship Id="r1" Type="x/image" Target="../media/a.png"/>
        <Relationship Id="r2" Type="x/chart" Target="../charts/c.xml"/>
        <Relationship Id="r3" Type="x/notesSlide" Target="../notesSlides/notesSlide1.xml"/>
        <Relationship Id="r4" Type="x/comments" Target="../comments/comment1.xml"/></R>"#,
    ),
    ("ppt/notesSlides/notesSlide1.xml", "<p:notes><a:t>Speak up</a:t></p:notes>"),
    ("ppt/comments/comment1.xml", "<p:cmLst><p:cm><p:text>Why?</p:text></p:cm></p:cmLst>"),
    ("ppt/charts/c.xml", "<c:chartSpace/>"),
    ("ppt/media/a.png", "picture"),
];

#[test]
fn each_thing_a_save_drops_is_named() {
    let before = zipped(&FULL).unwrap();
    assert_eq!(compare(&before, || Ok(before.clone())), Ok(()));
    for (part, gone, lost) in [
        ("ppt/presentation.xml", "<p:modifyVerifier/>", "the password against changes"),
        ("ppt/slides/slide1.xml", "Plan", "some text"),
        ("ppt/slides/slide1.xml", "<a:tbl/>", "a table"),
        ("ppt/slides/slide1.xml", r#"<p:graphicFrame r:id="r2"/>"#, "a chart"),
        ("ppt/slides/slide1.xml", "<p:fade/>", "a transition"),
        ("ppt/notesSlides/notesSlide1.xml", "Speak up", "some text"),
        ("ppt/comments/comment1.xml", "Why?", "some text"),
        ("ppt/comments/comment1.xml", "<p:cm><p:text>Why?</p:text></p:cm>", "a comment"),
        ("ppt/media/a.png", "picture", "a picture"),
        (
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationship Id="r1" Type="x/slide" Target="slides/slide1.xml"/>"#,
            "a slide",
        ),
    ] {
        let after = zipped_without(&FULL, part, gone).unwrap();
        let Err(Unsafe::Loses(what)) = compare(&before, || Ok(after)) else { panic!("losing {gone} went unnoticed") };
        assert!(what.contains(&lost.into()), "{gone}: {what:?}");
    }
}

#[test]
fn it_does_not_matter_where_a_program_puts_the_parts() {
    let renamed =
        [("media/", "pictures/"), ("slides/", "pages/"), ("comments/", "remarks/"), ("notesSlides/", "notes/")];
    let full = laid_out(&FULL, &renamed);
    let full: Vec<(&str, &str)> = full.iter().map(|(name, data)| (name.as_str(), data.as_str())).collect();
    let before = zipped(&full).unwrap();
    for (part, gone, lost) in [
        ("ppt/pages/slide1.xml", "Plan", "some text"),
        ("ppt/pages/slide1.xml", "<p:fade/>", "a transition"),
        ("ppt/notes/notesSlide1.xml", "Speak up", "some text"),
        ("ppt/remarks/comment1.xml", "Why?", "some text"),
        ("ppt/pictures/a.png", "picture", "a picture"),
    ] {
        let after = zipped_without(&full, part, gone).unwrap();
        assert_eq!(compare(&before, || Ok(after)), Err(Unsafe::Loses(vec![lost.into()])), "{gone}");
    }
}

fn plain() -> Vec<u8> {
    file::save_bytes(&new_presentation(None), "pptx").unwrap()
}

#[test]
fn only_presentations_may_be_edited() {
    assert_eq!(safe_to_edit("a.pptx", &plain()), Ok(()));
    assert!(matches!(safe_to_edit("a.ppt", &plain()), Err(Unsafe::Unreadable(_))));
    assert!(matches!(safe_to_edit("a.pptx", b"PK but no package"), Err(Unsafe::Unreadable(_))));
}

#[test]
fn a_save_cut_short_does_not_open_again() {
    let saved = plain();
    assert_eq!(opens("a.pptx", &saved), Ok(()));
    assert!(opens("a.pptx", &saved[..saved.len() / 2]).is_err());
}
