//! Keeps typed letters in order. On a slow frame several come at once, and ArtCraft's text boxes put what an
//! input method wrote (Japanese, an accent key, an emoji panel) before the letters of the keyboard.

use egui::Event;

#[derive(Default)]
pub struct Turns {
    held: Vec<Event>,
}

impl Turns {
    /// Leaves in `events` what comes before the change from one kind to the other, and keeps the rest for the
    /// next frame.
    pub fn take_one(&mut self, events: &mut Vec<Event>) {
        events.splice(0..0, self.held.drain(..));
        let mut turn = None;
        let next = events.iter().position(|event| {
            let kind = composed(event);
            let changed = kind.is_some() && turn.is_some() && kind != turn;
            turn = kind.or(turn);
            changed
        });
        if let Some(next) = next {
            self.held = events.split_off(next);
        }
    }

    /// Whether another frame is needed.
    pub fn waiting(&self) -> bool {
        !self.held.is_empty()
    }
}

/// Whether an input method wrote it, or `None` if it is neither that nor a key.
fn composed(event: &Event) -> Option<bool> {
    match event {
        Event::Ime(_) => Some(true),
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Key { pressed: true, .. } => Some(false),
        _ => None,
    }
}
