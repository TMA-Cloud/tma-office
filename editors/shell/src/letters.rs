//! Fonts for the letters an editor draws with egui: those of the document, and those typed or pasted since.

use std::collections::BTreeSet;

use egui::{FontFamily, FontId};
use office_fonts::EMOJI;

use crate::InterfaceFonts;

pub struct Letters {
    /// The family most of the document is written with.
    family: FontFamily,
    /// Letters looked up already, so each is once.
    seen: BTreeSet<char>,
    /// Letters no font of the page was seen to draw yet.
    waiting: BTreeSet<char>,
    fonts: InterfaceFonts,
}

impl Letters {
    pub fn new(family: FontFamily) -> Self {
        Self { family, seen: BTreeSet::new(), waiting: BTreeSet::new(), fonts: InterfaceFonts::default() }
    }

    pub fn want(&mut self, letters: impl IntoIterator<Item = char>) {
        self.waiting.extend(letters.into_iter().filter(|c| !c.is_ascii() && self.seen.insert(*c)));
    }

    /// Notes what this frame's input types or pastes.
    pub fn follow(&mut self, events: &[egui::Event]) {
        self.want(typed(events));
    }

    /// Fetches the fonts still missing and shows those that came. Once a frame, inside it.
    pub fn load(&mut self, ctx: &egui::Context) {
        if self.fonts.show(ctx) || self.waiting.is_empty() {
            return;
        }
        let sample = FontId::new(14.0, self.family.clone());
        ctx.fonts_mut(|fonts| {
            self.waiting.retain(|c| match office_fonts::font_of(*c) {
                // The editors' own emoji are black and white.
                Some(EMOJI) => !office_fonts::is_asked(EMOJI),
                Some(_) => !fonts.has_glyph(&sample, *c),
                None => false,
            });
        });
        let mut wanted = office_fonts::needed(self.waiting.iter().copied());
        // One that is on its way, or is here and lacks the letter after all, isn't asked for again.
        wanted.retain(|font| !office_fonts::is_asked(font));
        if wanted.is_empty() {
            return;
        }
        let (fonts, ctx) = (self.fonts.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            fonts.add(office_fonts::load_all(wanted).await);
            ctx.request_repaint();
        });
    }
}

/// The letters this frame's input types or pastes.
pub fn typed(events: &[egui::Event]) -> impl Iterator<Item = char> {
    let text = events.iter().filter_map(|event| match event {
        egui::Event::Text(text) | egui::Event::Paste(text) => Some(text),
        egui::Event::Ime(egui::ImeEvent::Commit(text)) => Some(text),
        _ => None,
    });
    text.flat_map(|text| text.chars())
}
