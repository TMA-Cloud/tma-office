//! Edits one Word document from TMA Cloud. WordCraft's editor is a dependency; this page decides
//! whether the document may be edited, hands it over, and stores what it saves.

#[cfg(any(target_arch = "wasm32", test))]
mod autosave;
#[cfg(target_arch = "wasm32")]
mod editor;
#[cfg(target_arch = "wasm32")]
mod files;
#[cfg(target_arch = "wasm32")]
mod fonts;
#[cfg(target_arch = "wasm32")]
mod spelling;
#[cfg(target_arch = "wasm32")]
mod start;
#[cfg(target_arch = "wasm32")]
mod switch;
#[cfg(target_arch = "wasm32")]
mod theme;

#[cfg(target_arch = "wasm32")]
fn main() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("word-edit runs in the browser: build it with `trunk build --release` in editors/word/edit");
}
