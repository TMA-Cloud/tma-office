//! Shows one Word document from TMA Cloud. Nothing here can change or save it: the page is built
//! without the editor, so view-only holds however it is used.

#[cfg(any(target_arch = "wasm32", test))]
mod find;
#[cfg(target_arch = "wasm32")]
mod pages;
#[cfg(target_arch = "wasm32")]
mod search;
#[cfg(target_arch = "wasm32")]
mod start;
#[cfg(target_arch = "wasm32")]
mod text;
#[cfg(any(target_arch = "wasm32", test))]
mod words;

#[cfg(target_arch = "wasm32")]
fn main() {
    let _ = console_log::init_with_level(log::Level::Info);
    wasm_bindgen_futures::spawn_local(start::run());
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("word-view runs in the browser: build it with `trunk build --release` in editors/word/view");
}
