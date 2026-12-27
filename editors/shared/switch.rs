//! The AutoSave switch. The editors draw their own as "not available in the browser", as a page on its own
//! can't write files; this one is drawn in its place and turns our saving to TMA Cloud on and off.

use std::sync::Arc;

use craft::theme::ControlSize;
use craft::ui::choice::Switch;
use craft::ui::contract::{Bind, Pad, Props as _, Show as _, ShowContainer as _, TooltipSpec};
use craft::ui::layout_components::Stack;
use craft::ui::runtime::inspect::{Facts, Recorded};
use craft::ui::style::SurfaceKind;

/// The width of the switch with its label. A phone's title bar has less, where the label would break in two.
const WITH_LABEL: f32 = 80.0;

/// Shows the switch where the editor drew its own; answers whether it was pressed.
pub fn show(ui: &mut egui::Ui, drawn: Option<&Arc<Recorded>>, on: bool) -> bool {
    let Some(place) = drawn.and_then(|drawn| place(drawn)) else { return false };
    let mut over = ui.new_child(egui::UiBuilder::new().id_salt("tma-autosave").max_rect(place));
    // Nothing beside the old switch is painted over, whatever room the new one asks for.
    over.set_clip_rect(place.expand(1.0));
    let tip = "AutoSave: saves to TMA Cloud a few seconds after you stop typing";
    let shown = Stack::new().surface(SurfaceKind::Chrome).pad(Pad::None).show(&mut over, |ui, _| {
        let switch = Switch::new(Bind::given(on)).size(ControlSize::Sm).tooltip(TooltipSpec::new(tip));
        if place.width() < WITH_LABEL { switch.show(ui) } else { switch.label("AutoSave").show(ui) }
    });
    shown.inner.is_some_and(|switch| switch.response.clicked())
}

/// The switch the editor drew, with its label.
fn place(drawn: &Recorded) -> Option<egui::Rect> {
    let named = |facts: &Facts| facts.name.as_deref() == Some("AutoSave");
    let theirs = drawn.elements.iter().find(|e| e.component == "Switch" && e.facts.as_ref().is_some_and(named))?;
    drawn.elements.iter().filter(|e| e.id == theirs.id).map(|e| e.rect).reduce(egui::Rect::union)
}
