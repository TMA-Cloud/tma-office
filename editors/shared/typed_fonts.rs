//! Fonts for the letters in use: those the document came with, and those typed or pasted since. Menus,
//! search and the title draw the same letters as the document.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use editor_shell::{InterfaceFonts, typed};
use office_fonts::Font;

use crate::load_for;

pub struct Fonts {
    /// Every letter typed so far, so each is looked up once.
    seen: BTreeSet<char>,
    interface: InterfaceFonts,
    added: Rc<Cell<bool>>,
}

impl Fonts {
    /// `loaded` came with the document.
    pub fn new(loaded: Vec<Font>) -> Self {
        let interface = InterfaceFonts::default();
        interface.add(loaded);
        Self { seen: BTreeSet::new(), interface, added: Rc::default() }
    }

    /// Fetches what the letters in this frame's input need.
    pub fn follow(&mut self, ctx: &egui::Context, events: &[egui::Event]) {
        let new: Vec<char> = typed(events).filter(|c| !c.is_ascii() && self.seen.insert(*c)).collect();
        if new.is_empty() {
            return;
        }
        let (ctx, interface, added) = (ctx.clone(), self.interface.clone(), self.added.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let fonts = load_for(&new).await;
            if !fonts.is_empty() {
                interface.add(fonts);
                added.set(true);
                ctx.request_repaint();
            }
        });
    }

    /// Shows what came, and answers whether the document has to be laid out again for it. Once a frame,
    /// inside it.
    pub fn show(&self, ctx: &egui::Context) -> bool {
        self.interface.show(ctx);
        self.added.take()
    }
}
