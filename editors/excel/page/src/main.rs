//! Shows and edits one workbook from TMA Cloud. GridCraft's editor is a dependency; this page decides
//! whether the workbook may be edited, hands it over, and stores what it saves.

#[cfg(target_arch = "wasm32")]
mod editor;
#[cfg(target_arch = "wasm32")]
mod prefs;
#[cfg(target_arch = "wasm32")]
mod stand_ins;
#[cfg(target_arch = "wasm32")]
mod start;
#[cfg(any(test, target_arch = "wasm32"))]
mod steps;

#[cfg(target_arch = "wasm32")]
fn main() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("excel-page runs in the browser: build it with `cargo xtask pages excel`");
}
