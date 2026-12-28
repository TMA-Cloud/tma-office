//! Shows and edits one presentation from TMA Cloud. DeckCraft's editor is a dependency; this page decides
//! whether the presentation may be edited, hands it over, and stores what it saves.

#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/cloud_files.rs"]
mod cloud_files;
#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/document_fonts.rs"]
mod document_fonts;
#[cfg(target_arch = "wasm32")]
mod editor;
#[cfg(target_arch = "wasm32")]
mod start;
#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/typed_fonts.rs"]
mod typed_fonts;

#[cfg(target_arch = "wasm32")]
use deckcraft_fonts::FontDb;
#[cfg(target_arch = "wasm32")]
use document_fonts::{load_for, load_stand_ins};

#[cfg(target_arch = "wasm32")]
fn main() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("powerpoint-page runs in the browser: build it with `cargo xtask pages powerpoint`");
}
