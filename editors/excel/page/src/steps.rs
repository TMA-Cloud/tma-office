//! Hands GridCraft keys in steps. On a slow frame several come at once, and it takes a frame for one
//! step: it drops what follows the letter that begins a cell's edit, and lets the edit an arrow came before
//! see that arrow again.

use egui::{Event, ImeEvent, Key};

#[derive(Default)]
pub struct Steps {
    held: Vec<Event>,
}

impl Steps {
    /// Leaves one step in `events` and keeps the rest for the next frame. `editing` is whether a text field
    /// already takes the letters.
    pub fn take_one(&mut self, events: &mut Vec<Event>, editing: bool) {
        events.splice(0..0, self.held.drain(..));
        if let Some(end) = end_of_step(events, editing) {
            self.held = events.split_off(end);
        }
    }

    /// Keeps all of `events` for the next frame.
    pub fn keep(&mut self, events: &mut Vec<Event>) {
        self.held.append(events);
    }

    /// Whether another frame is needed.
    pub fn waiting(&self) -> bool {
        !self.held.is_empty()
    }
}

fn end_of_step(events: &[Event], editing: bool) -> Option<usize> {
    let mut acted: Option<(usize, Key)> = None;
    for (i, event) in events.iter().enumerate() {
        let typed = matches!(event, Event::Text(_) | Event::Ime(ImeEvent::Commit(_)));
        let pressed = if let Event::Key { key, pressed: true, .. } = event { Some(*key) } else { None };
        // A held arrow stays together, or it would run on after its release.
        if let Some((at, key)) = acted
            && (typed || pressed.is_some_and(|next| next != key))
        {
            return Some(at + 1);
        }
        if typed && !editing {
            return (i + 1 < events.len()).then_some(i + 1);
        }
        if let Some(key) = pressed.filter(|_| acts(event)) {
            acted = Some((i, key));
        }
    }
    None
}

/// Whether the key does something, rather than type a letter.
fn acts(event: &Event) -> bool {
    let Event::Key { key, modifiers, .. } = event else { return false };
    // Ctrl and Alt together are AltGr, which types.
    let command = modifiers.command && !modifiers.alt;
    command
        || matches!(
            key,
            Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::ArrowUp
                | Key::Backspace
                | Key::Delete
                | Key::End
                | Key::Enter
                | Key::Escape
                | Key::F2
                | Key::Home
                | Key::PageDown
                | Key::PageUp
                | Key::Tab
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn press(k: Key) -> Event {
        key(k, Modifiers::NONE)
    }

    fn text(letter: &str) -> Event {
        Event::Text(letter.into())
    }

    /// How many events each frame gets, when all came in the first one.
    fn frames(mut events: Vec<Event>, editing: impl Fn(usize) -> bool) -> Vec<usize> {
        let (mut steps, mut sizes) = (Steps::default(), Vec::new());
        loop {
            steps.take_one(&mut events, editing(sizes.len()));
            sizes.push(events.len());
            events.clear();
            if !steps.waiting() {
                return sizes;
            }
        }
    }

    #[test]
    fn a_cell_is_entered_and_saved_step_by_step() {
        let events = vec![
            press(Key::ArrowRight),
            press(Key::Num1),
            text("1"),
            press(Key::Num0),
            text("0"),
            press(Key::Enter),
            key(Key::S, Modifiers::COMMAND),
        ];
        // The arrow; the letter that begins the edit; the rest of the text with Enter; the save.
        assert_eq!(frames(events, |frame| frame == 2), [1, 2, 3, 1]);
    }

    #[test]
    fn what_is_kept_comes_first_in_the_next_frame() {
        let mut steps = Steps::default();
        steps.keep(&mut vec![text("a")]);
        assert!(steps.waiting());
        let mut events = vec![text("b")];
        steps.take_one(&mut events, true);
        assert_eq!(events, [text("a"), text("b")]);
    }

    #[test]
    fn what_belongs_together_stays_in_one_frame() {
        assert_eq!(frames(vec![press(Key::ArrowDown); 5], |_| false), [5]);
        assert_eq!(frames(vec![text("a"), text("b"), text("c")], |_| true), [3]);
        // AltGr+Q types "@", and Alt+= is a shortcut whose "=" GridCraft must see beside it.
        let alt_gr = Modifiers { alt: true, ctrl: true, command: true, ..Modifiers::NONE };
        assert_eq!(frames(vec![key(Key::Q, alt_gr), text("@")], |_| false), [2]);
        assert_eq!(frames(vec![key(Key::Equals, Modifiers::ALT), text("=")], |_| false), [2]);
    }
}
