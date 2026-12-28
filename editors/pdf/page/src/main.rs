//! Shows and edits one PDF from TMA Cloud. PdfCraft's editor is a dependency; this page hands it the file
//! and stores what it saves. PdfCraft adds changes at the end of the file, so an edit loses nothing.

#[cfg(target_arch = "wasm32")]
mod editor;
#[cfg(target_arch = "wasm32")]
mod saves;
#[cfg(target_arch = "wasm32")]
mod start;

#[cfg(target_arch = "wasm32")]
fn main() {
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("pdf-page runs in the browser: build it with `cargo xtask pages pdf`");
}
