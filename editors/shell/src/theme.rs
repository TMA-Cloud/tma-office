//! The editor's "Use system setting" means the theme chosen in TMA Cloud, and the browser's only when
//! TMA Cloud follows that too.

use egui::{Event, Theme};

#[derive(Default)]
pub struct CloudTheme {
    browser: Option<Theme>,
    told: Option<Theme>,
}

impl CloudTheme {
    /// Puts the theme `chosen` in TMA Cloud in the place of what the browser reports, whenever it changes.
    pub fn follow(&mut self, chosen: Option<Theme>, events: &mut Vec<Event>) {
        events.retain(|event| {
            if let Event::SystemTheme(theme) = event {
                self.browser = Some(*theme);
            }
            !matches!(event, Event::SystemTheme(_))
        });
        let wanted = chosen.or(self.browser);
        if wanted != self.told {
            self.told = wanted;
            events.extend(wanted.map(Event::SystemTheme));
        }
    }
}
