//! GridCraft's settings between visits, kept in this browser.

use gridcraft_ui_egui::{SheetApp, UiState, i18n};
use serde_json::Value;
use tma_host::page;

const INTERFACE: &str = "excel.interface";
const EDITING: &str = "excel.editing";

/// The settings as last written, so only a change is.
#[derive(Default)]
pub struct Settings {
    interface: Option<String>,
    editing: Option<String>,
}

impl Settings {
    /// Gives `app` what was chosen on an earlier visit; what can't be read leaves its defaults.
    pub fn restore(app: &mut SheetApp) -> Self {
        let stored = Self { interface: page::setting(INTERFACE), editing: page::setting(EDITING) };
        let json = stored.interface.as_deref().and_then(|text| serde_json::from_str::<Value>(text).ok());
        if let Some(json) = json
            && let Ok(state) = serde_json::from_value::<UiState>(json.clone())
        {
            let language = i18n::saved_language(&json).unwrap_or(app.ui.language);
            app.ui = state.at_startup();
            app.ui.language = language;
        }
        if let Some(editing) = stored.editing.as_deref().and_then(|text| serde_json::from_str(text).ok()) {
            app.session.prefs = editing;
        }
        stored
    }

    /// Writes what changed. At once, as a closed tab runs no exit code.
    pub fn store(&mut self, app: &SheetApp) {
        // TMA Cloud names the author at every visit.
        let mut editing = app.session.prefs.clone();
        editing.user_name.clear();
        let now = [
            (INTERFACE, &mut self.interface, serde_json::to_string(&app.ui)),
            (EDITING, &mut self.editing, serde_json::to_string(&editing)),
        ];
        for (name, last, json) in now {
            if let Ok(json) = json
                && last.as_ref() != Some(&json)
            {
                page::set_setting(name, &json);
                *last = Some(json);
            }
        }
    }
}
