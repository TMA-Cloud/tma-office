//! Fonts for the letters in use: those the document came with, and those typed or pasted since.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use craft::font_manager::{Catalog, Source};
use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};

/// The editor's own weights beside egui's two families.
const INTERFACE: [&str; 2] = ["medium", "semibold"];

#[derive(Default)]
pub struct Fonts {
    /// Every letter typed so far, so each is looked up once.
    seen: BTreeSet<char>,
    added: Rc<Cell<bool>>,
}

impl Fonts {
    /// Fetches what the letters in this frame's input need.
    pub fn follow(&mut self, ctx: &egui::Context, events: &[egui::Event]) {
        let mut new = Vec::new();
        for event in events {
            let text = match event {
                egui::Event::Text(text) | egui::Event::Paste(text) => text,
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => text,
                _ => continue,
            };
            new.extend(text.chars().filter(|c| !c.is_ascii() && self.seen.insert(*c)));
        }
        if new.is_empty() {
            return;
        }
        let (ctx, added) = (ctx.clone(), self.added.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let fonts = word_fonts::load_for(&new).await;
            if !fonts.is_empty() {
                show_in_interface(&ctx, fonts);
                added.set(true);
                ctx.request_repaint();
            }
        });
    }

    /// Whether a font came since the last call, so the document has to be laid out again.
    pub fn take_added(&self) -> bool {
        self.added.take()
    }
}

/// Lets menus, search and the title draw the same letters as the document.
pub fn show_in_interface(ctx: &egui::Context, fonts: Vec<(&'static str, Vec<u8>)>) {
    let last = |family| InsertFontFamily { family, priority: FontPriority::Lowest };
    for (name, bytes) in fonts {
        let mut families = vec![last(egui::FontFamily::Proportional), last(egui::FontFamily::Monospace)];
        families.extend(INTERFACE.map(|family| last(egui::FontFamily::Name(family.into()))));
        ctx.add_font(FontInsert::new(name, egui::FontData::from_owned(bytes), families));
    }
}

/// Fills the font list with the built-in fonts. WordCraft fills it on a thread, which a browser page
/// can't start, so its list would say "Loading fonts" for good.
pub fn list_built_in() {
    let catalog = Catalog::global();
    for font in wordcraft_fonts::bundled() {
        if let Err(e) = catalog.add_static(font, Source::Bundled) {
            log::warn!("a built-in font isn't listed: {e}");
        }
    }
    catalog.rescan();
}
