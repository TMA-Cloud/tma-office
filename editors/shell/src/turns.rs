//! Keeps keys in order. On a slow frame several come at once, and ArtCraft's text boxes put what an input
//! method wrote (Japanese, an accent key, an emoji panel) before the letters of the keyboard. A shortcut like
//! Ctrl+B only runs in the next frame, so what was pressed after it has to wait for that one.

use egui::{Event, Key, Modifiers};

#[derive(Default)]
pub struct Turns {
    held: Vec<Event>,
}

impl Turns {
    /// Leaves in `events` what one frame can take in order, and keeps the rest for the next frame.
    pub fn take_one(&mut self, events: &mut Vec<Event>) {
        events.splice(0..0, self.held.drain(..));
        if let Some(next) = end_of_turn(events) {
            self.held = events.split_off(next);
        }
    }

    /// Whether another frame is needed.
    pub fn waiting(&self) -> bool {
        !self.held.is_empty()
    }
}

fn end_of_turn(events: &[Event]) -> Option<usize> {
    let (mut turn, mut pressed) = (None, None);
    events.iter().enumerate().position(|(i, event)| {
        let kind = composed(event);
        let changed = kind.is_some() && turn.is_some() && kind != turn;
        turn = kind.or(turn);
        let late = pressed.is_some_and(|shortcut| !goes_with(event, shortcut));
        pressed = shortcut(event, events.get(i + 1)).or(pressed);
        changed || late
    })
}

/// Whether an input method wrote it, or `None` if it is neither that nor a key.
fn composed(event: &Event) -> Option<bool> {
    match event {
        Event::Ime(_) => Some(true),
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Key { pressed: true, .. } => Some(false),
        _ => None,
    }
}

/// The shortcut that `event` presses. A key with its letter right behind it typed that: AltGr is Ctrl and Alt.
fn shortcut(event: &Event, next: Option<&Event>) -> Option<(Key, Modifiers)> {
    match event {
        Event::Key { key, pressed: true, modifiers, .. }
            if modifiers.command && !matches!(next, Some(Event::Text(_))) =>
        {
            Some((*key, *modifiers))
        }
        _ => None,
    }
}

/// Whether the frame of a shortcut can take `event` too.
fn goes_with(event: &Event, (shortcut, held): (Key, Modifiers)) -> bool {
    match event {
        // A held shortcut stays together, or it would run on after its release.
        Event::Key { key, pressed: true, modifiers, .. } => *key == shortcut && *modifiers == held,
        // The browser sends these right after their keys.
        Event::Copy | Event::Cut | Event::Paste(_) => {
            matches!(shortcut, Key::C | Key::X | Key::V | Key::Insert)
        }
        Event::Text(_) | Event::Ime(_) | Event::PointerButton { pressed: true, .. } => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn command(k: Key) -> Event {
        key(k, Modifiers::COMMAND)
    }

    fn text(letter: &str) -> Event {
        Event::Text(letter.into())
    }

    /// How many events each frame gets, when all came in the first one.
    fn frames(mut events: Vec<Event>) -> Vec<usize> {
        let (mut turns, mut sizes) = (Turns::default(), Vec::new());
        loop {
            turns.take_one(&mut events);
            sizes.push(events.len());
            events.clear();
            if !turns.waiting() {
                return sizes;
            }
        }
    }

    #[test]
    fn what_follows_a_shortcut_waits_for_it() {
        let left = key(Key::ArrowLeft, Modifiers::SHIFT);
        assert_eq!(frames(vec![text("a"), command(Key::B), left.clone(), left]), [2, 2]);
        assert_eq!(frames(vec![command(Key::B), key(Key::B, Modifiers::NONE), text("b")]), [1, 2]);
        assert_eq!(frames(vec![command(Key::B), command(Key::A), command(Key::C), Event::Copy]), [1, 1, 2]);
        assert_eq!(frames(vec![command(Key::B), Event::Copy]), [1, 1]);
    }

    #[test]
    fn what_belongs_together_stays_in_one_frame() {
        assert_eq!(frames(vec![command(Key::Z); 5]), [5]);
        assert_eq!(frames(vec![command(Key::V), Event::Paste("a".into())]), [2]);
        let alt_gr = Modifiers { alt: true, ctrl: true, command: true, ..Modifiers::NONE };
        assert_eq!(frames(vec![key(Key::Q, alt_gr), text("@"), key(Key::A, Modifiers::NONE), text("a")]), [4]);
    }
}
