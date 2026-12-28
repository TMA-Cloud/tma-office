//! Reads the text on scanned pages, away from the page's own thread. PdfCraft starts this worker and says
//! what it sends and expects in its `crates/ui-egui/src/workflows/ocr_web.rs`.

#[cfg(target_arch = "wasm32")]
mod messages;

#[cfg(target_arch = "wasm32")]
fn main() -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::{JsCast as _, closure::Closure};

    let worker: web_sys::DedicatedWorkerGlobalScope = js_sys::global().dyn_into()?;
    let (page, mut reader) = (worker.clone(), messages::Reader::default());
    let answer = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |asked: web_sys::MessageEvent| {
        // It can only fail once the page is gone.
        let _ = page.post_message(&reader.answer(&asked.data()));
    });
    worker.set_onmessage(Some(answer.as_ref().unchecked_ref()));
    answer.forget();
    worker.post_message(&messages::ready())
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("pdf-ocr runs in the browser: build it with `cargo xtask pages pdf`");
}
