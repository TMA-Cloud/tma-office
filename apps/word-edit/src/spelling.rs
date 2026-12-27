//! Has the languages of a document looked up now and then, so their spelling can be checked.

use std::time::Duration;

use web_time::Instant;
use wordcraft_engine::{Session, packs};

/// Reading every paragraph's language again for each letter would be felt in a long document.
const PAUSE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Spelling {
    due: Option<Instant>,
}

impl Spelling {
    /// The document may have got text in another language.
    pub fn look_soon(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + PAUSE);
    }

    pub fn follow(&mut self, ctx: &egui::Context, session: &Session) {
        let Some(due) = self.due else { return };
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.due = None;
        let (ctx, languages) = (ctx.clone(), packs::wanted_languages(session));
        wasm_bindgen_futures::spawn_local(async move {
            if word_spelling::load_for(&languages).await {
                ctx.request_repaint();
            }
        });
    }
}
