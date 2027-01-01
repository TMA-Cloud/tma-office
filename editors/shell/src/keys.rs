//! Who gets a key, the editor or the browser, and a Mac's keys as the editors expect them.

use egui::{Event, Key, Modifiers};

/// A key that was pressed, as the browser names it.
#[derive(Clone, Copy, Default)]
pub struct Press<'a> {
    /// What it types.
    pub key: &'a str,
    /// Its place on the keyboard.
    pub code: &'a str,
    /// With Ctrl or Cmd.
    pub command: bool,
    pub option: bool,
    pub shift: bool,
}

impl Press<'_> {
    /// Whether only the editor gets it. `letters` are those it has a shortcut for with Ctrl or Cmd: the browser would
    /// also open its own search, its bookmarks or the page's source, and take the keyboard with it.
    pub fn is_only_ours(self, letters: &str) -> bool {
        if !self.command {
            // It asks to browse with a text cursor; in the editors it checks the spelling.
            return self.key == "F7";
        }
        // A Greek or Russian keyboard types no Latin letter, but its shortcuts are where the Latin ones are.
        let letter = if self.key.is_ascii() { self.key } else { self.code.trim_start_matches("Key") };
        let developer_tools = self.shift && matches!(letter, "C" | "I" | "J" | "K");
        // With Ctrl and Alt a Windows keyboard types.
        letter.len() == 1 && !self.option && !developer_tools && letters.contains(&letter.to_ascii_lowercase())
    }

    /// Whether it only types, on a Mac. Option writes letters there ("@" on a German keyboard, "©"), but ArtCraft's
    /// editors look for a Mac when they are built, which a page is not, and take the key for one of the ribbon's.
    pub fn types_with_option(self) -> bool {
        self.option && !self.command && self.key.chars().count() == 1
    }
}

/// The keys pressed with Cmd that the browser hasn't let go of.
#[derive(Default)]
pub struct HeldWithCmd(Vec<Key>);

impl HeldWithCmd {
    /// Lets go of them when Cmd goes up. Safari doesn't say when a key goes up before Cmd; egui then lets go of it,
    /// but not of one pressed in the same frame, and the editor took the next press for the key still held.
    pub fn let_go(&mut self, events: &mut Vec<Event>) {
        for event in std::mem::take(events) {
            match &event {
                Event::Key { key, pressed: false, .. } => self.0.retain(|held| held != key),
                Event::Key { key, modifiers, .. } if modifiers.mac_cmd => {
                    if !self.0.contains(key) {
                        self.0.push(*key);
                    }
                }
                Event::ModifiersChanged(now) if !now.mac_cmd => events.extend(self.0.drain(..).map(release)),
                _ => {}
            }
            events.push(event);
        }
    }
}

fn release(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_keeps_what_the_editor_has_no_use_for() {
        let press = |key, code| Press { key, code, command: true, ..Press::default() };
        let ours = |press: Press<'_>| press.is_only_ours("fki");
        assert!(ours(press("f", "KeyF")) && ours(press("F", "KeyF")) && ours(press("а", "KeyF")));
        // To copy, paste and reload, and the developer tools.
        assert!(["c", "v", "x", "r", "", "Shift"].into_iter().all(|key| !ours(press(key, ""))));
        assert!(["I", "K"].into_iter().all(|key| !ours(Press { shift: true, ..press(key, "") })));
        // What only types.
        assert!(
            !ours(Press { command: false, ..press("f", "KeyF") })
                && !ours(Press { option: true, ..press("f", "KeyF") })
        );
    }

    #[test]
    fn option_types_but_keeps_its_shortcuts() {
        let press = |key| Press { key, option: true, ..Press::default() };
        assert!(press("@").types_with_option() && press("©").types_with_option());
        // An accent waits for its letter.
        assert!(["ArrowLeft", "Backspace", "F8", "Dead"].into_iter().all(|key| !press(key).types_with_option()));
        assert!(!Press { command: true, ..press("©") }.types_with_option());
    }

    #[test]
    fn a_key_goes_up_with_cmd() {
        let cmd = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };
        let b = Event::Key { key: Key::B, physical_key: None, pressed: true, repeat: false, modifiers: cmd };
        let up = Event::ModifiersChanged(Modifiers::NONE);
        let mut held = HeldWithCmd::default();
        let mut read = |mut events: Vec<Event>| {
            held.let_go(&mut events);
            events
        };
        // Twice in one frame.
        let twice = read(vec![b.clone(), up.clone(), b.clone(), up.clone()]);
        assert_eq!(twice, [b.clone(), release(Key::B), up.clone(), b.clone(), release(Key::B), up.clone()]);
        // Held on, it stays down until Cmd goes up, and a browser that says so is not told twice.
        assert_eq!(read(vec![b.clone(), b.clone()]), [b.clone(), b.clone()]);
        assert_eq!(read(vec![up.clone()]), [release(Key::B), up.clone()]);
        let said = vec![b, release(Key::B), up];
        assert_eq!(read(said.clone()), said);
    }
}
