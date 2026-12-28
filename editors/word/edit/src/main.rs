//! Edits one Word document from TMA Cloud. WordCraft's editor is a dependency; this page decides
//! whether the document may be edited, hands it over, and stores what it saves.

#[cfg(target_arch = "wasm32")]
mod clipboard;
#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/cloud_files.rs"]
mod cloud_files;
#[cfg(any(target_arch = "wasm32", test))]
mod copy_formats;
#[cfg(target_arch = "wasm32")]
mod editor;
#[cfg(target_arch = "wasm32")]
mod fonts;
#[cfg(target_arch = "wasm32")]
mod spelling;
#[cfg(target_arch = "wasm32")]
mod start;
#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/switch.rs"]
mod switch;
#[cfg(target_arch = "wasm32")]
#[path = "../../../shared/typed_fonts.rs"]
mod typed_fonts;

#[cfg(target_arch = "wasm32")]
use word_fonts::load_for;

#[cfg(target_arch = "wasm32")]
fn main() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("word-edit runs in the browser: build it with `trunk build --release` in editors/word/edit");
}
