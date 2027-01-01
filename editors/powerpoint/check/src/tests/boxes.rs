//! Text boxes keep the size their file gives them while someone types.

use deckcraft_engine::cmd::file;
use deckcraft_engine::geom::Xfrm;
use deckcraft_engine::model::Shape;
use deckcraft_engine::model::defaults::new_presentation;
use deckcraft_engine::model::text::AutoFit;
use deckcraft_engine::model::text::TextBody;
use deckcraft_engine::{DocState, Session};
use serde_json::json;
use std::sync::Arc;

const TALL: f64 = 200.0;

fn with_boxes(settings: &[Option<AutoFit>]) -> Vec<u8> {
    let mut presentation = new_presentation(None);
    let boxes = settings.iter().map(|autofit| {
        let mut text = TextBody::from_text("Plan");
        text.body.autofit = *autofit;
        let id = deckcraft_engine::model::ShapeId(presentation.alloc_id().unwrap());
        let xfrm = Some(Xfrm::new(20.0, 20.0, 400.0, TALL));
        Shape { id, xfrm, text: Some(text), text_box: true, ..Default::default() }
    });
    let boxes = boxes.collect();
    Arc::make_mut(&mut presentation.slides[0]).shapes = boxes;
    file::save_bytes(&presentation, "pptx").unwrap()
}

#[test]
fn typing_resizes_only_the_boxes_that_say_so() {
    let bytes = with_boxes(&[None, Some(AutoFit::None), Some(AutoFit::Shape)]);
    let opened = file::open_presentation("a.pptx", &bytes).unwrap();
    let ids: Vec<_> = opened.slides[0].shapes.iter().map(|shape| shape.id).collect();
    let mut session = Session::new();
    session.add_document(DocState::new(opened, None, "a".into()));
    for id in ids {
        session.execute("text.edit", &json!({ "id": id, "end": true })).unwrap();
        session.execute("text.insert", &json!({ "text": "!" })).unwrap();
    }
    let saved = file::save_bytes(&session.active().unwrap().doc, "pptx").unwrap();
    let again = file::open_presentation("a.pptx", &saved).unwrap();
    let shapes = &again.slides[0].shapes;
    assert!(shapes.iter().all(|shape| shape.text.as_ref().unwrap().text() == "Plan!"));
    let kept: Vec<bool> = shapes.iter().map(|shape| (shape.xfrm.unwrap().h - TALL).abs() < 0.1).collect();
    assert_eq!(kept, [true, true, false]);
}
