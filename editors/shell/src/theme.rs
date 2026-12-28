//! The editor's "Use system setting" means the theme chosen in TMA Cloud, and the browser's only when
//! TMA Cloud follows that too.

use egui::{Event, RawInput, Theme};

#[derive(Default)]
pub struct CloudTheme {
    told: Option<Theme>,
}

impl CloudTheme {
    /// Puts the theme `chosen` in TMA Cloud in the place of what the browser reports. Some editors read the
    /// field, others wait for the event.
    pub fn follow(&mut self, chosen: Option<Theme>, raw: &mut RawInput) {
        raw.system_theme = chosen.or(raw.system_theme);
        raw.events.retain(|event| !matches!(event, Event::SystemTheme(_)));
        if raw.system_theme != self.told {
            self.told = raw.system_theme;
            raw.events.extend(self.told.map(Event::SystemTheme));
        }
    }
}
