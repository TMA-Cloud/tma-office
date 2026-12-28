//! Puts what WordCraft copies on the browser's clipboard. From WordCraft's own web page (apps/wordcraft-web,
//! MIT OR Apache-2.0).

use std::cell::RefCell;

use craft::platform::clipboard::{ClipboardError, Flavor};
use tma_host::{browser, page};
use wasm_bindgen_futures::JsFuture;

use crate::copy_formats::{Copy, Writes, browser_copy};

thread_local! {
    static WRITES: RefCell<Writes> = RefCell::default();
}

/// The text with its HTML beside it, where eframe's own copy writes text only. A browser that refuses the two
/// gets the text by itself, and the person is told when that is refused too.
pub fn copy_out(ctx: &egui::Context, flavors: &[Flavor]) -> Result<usize, ClipboardError> {
    let copy = browser_copy(flavors)?;
    if !WRITES.with_borrow_mut(|writes| writes.start(&copy)) {
        return Ok(copy.index);
    }
    // Started here, while the key or the click still allows it.
    let mut write = match browser::write_clipboard(copy.html.as_deref(), &copy.text) {
        Ok(write) => write,
        Err(e) => {
            log::warn!("copying text only: {e:?}");
            WRITES.with_borrow_mut(Writes::ended);
            ctx.copy_text(copy.text);
            return Ok(copy.index);
        }
    };
    let index = copy.index;
    let mut written = copy;
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            let mut result = JsFuture::from(write).await;
            if let Err(e) = &result {
                log::warn!("copying text only: {e:?}");
                // Still the copy under way, so a newer one is written after it.
                result = JsFuture::from(started(&Copy { html: None, ..written })).await;
            }
            let next = WRITES.with_borrow_mut(Writes::ended);
            // A newer copy replaces this one, whatever became of it.
            if let (Err(e), None) = (&result, &next) {
                log::error!("nothing was copied: {e:?}");
                page::notice(page::Tone::Problem, "Couldn't copy. Try again; after a Cut, undo it first.", None);
            }
            let Some(next) = next else { return };
            write = started(&next);
            written = next;
        }
    });
    Ok(index)
}

fn started(copy: &Copy) -> js_sys::Promise {
    browser::write_clipboard(copy.html.as_deref(), &copy.text).unwrap_or_else(|e| js_sys::Promise::reject(&e))
}
