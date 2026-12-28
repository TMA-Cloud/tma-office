//! Draws cells set in Microsoft's fonts with open ones of the same widths. GridCraft looks for installed
//! fonts only, and a browser page has none.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use egui::{FontData, FontFamily};
use gridcraft_ui_egui::{fonts, theme};

/// Each style in the order `office_fonts` names its files, and GridCraft's family for it.
const STYLES: [(bool, bool, &str); 4] = [
    (false, false, theme::CELL),
    (true, false, theme::CELL_BOLD),
    (false, true, theme::CELL_ITALIC),
    (true, true, theme::CELL_BOLD_ITALIC),
];

#[derive(Default)]
pub struct StandIns {
    /// The fonts the open workbooks name that have a stand-in, and the state they were read from.
    named: BTreeSet<String>,
    read: Option<(u64, u64)>,
    loaded: Rc<RefCell<BTreeMap<&'static str, Arc<FontData>>>>,
}

impl StandIns {
    /// Reads the names again only when `state` changed.
    pub fn follow(&mut self, ctx: &egui::Context, state: (u64, u64), names: impl FnOnce() -> Vec<String>) {
        if self.read.replace(state) == Some(state) {
            return;
        }
        self.named = names().into_iter().filter(|name| office_fonts::stand_in(name).is_some()).collect();
        let files = self.named.iter().filter_map(|name| office_fonts::stand_in(name)).flatten().copied();
        let new: BTreeSet<_> = files.filter(|file| !office_fonts::is_asked(file)).collect();
        if new.is_empty() {
            return;
        }
        let (loaded, ctx) = (self.loaded.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let fonts = office_fonts::load_all(new).await;
            loaded
                .borrow_mut()
                .extend(fonts.into_iter().map(|(name, bytes)| (name, Arc::new(FontData::from_owned(bytes)))));
            ctx.request_repaint();
        });
    }

    /// Hands what came to egui, and to GridCraft once egui has it: it may name no family egui lacks. Call it
    /// each frame, since GridCraft drops these when it sets its fonts anew.
    pub fn show(&self, ctx: &egui::Context) {
        let loaded = self.loaded.borrow();
        let ready = |name: &&String| {
            office_fonts::stand_in(name).is_some_and(|files| files.iter().all(|file| loaded.contains_key(file)))
        };
        let names: Vec<_> = self.named.iter().filter(ready).collect();
        let known = |name: &&&String| fonts::is_bound(&fonts::role_key(name, false, false));
        if names.iter().all(|name| known(&name)) {
            return;
        }
        let mut all = ctx.fonts(|fonts| fonts.definitions().clone());
        let mut added = false;
        for name in names {
            for ((bold, italic, like), file) in STYLES.iter().zip(office_fonts::stand_in(name).into_iter().flatten()) {
                let family = FontFamily::Name(fonts::role_key(name, *bold, *italic).into());
                if all.families.contains_key(&family) {
                    continue;
                }
                let mut chain = vec![(*file).to_owned()];
                chain.extend(all.families.get(&FontFamily::Name((*like).into())).cloned().unwrap_or_default());
                all.families.insert(family, chain);
                if let Some(data) = loaded.get(file) {
                    all.font_data.insert((*file).to_owned(), data.clone());
                }
                added = true;
            }
        }
        if added {
            ctx.set_fonts(all);
            ctx.request_repaint();
            return;
        }
        fonts::set_bound(all.families.into_keys().filter_map(|family| match family {
            FontFamily::Name(name) => Some(name.to_string()),
            _ => None,
        }));
    }
}
