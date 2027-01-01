//! What an editor asks the browser for: a file from this computer, a print, the clipboard, a new tab.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::page;

/// Lets the person choose one file; `take` gets its name and bytes, or nothing when they cancel. Browsers
/// allow it only right after a click or a key.
pub fn pick_file(accept: &str, take: impl FnOnce(String, Vec<u8>) + 'static) {
    let pick = || -> Result<(), JsValue> {
        let input: web_sys::HtmlInputElement =
            page::document().ok_or("no page")?.create_element("input")?.unchecked_into();
        input.set_type("file");
        input.set_accept(accept);
        let (chosen, mut take) = (input.clone(), Some(take));
        page::listen(&input, "change", move |_| {
            let Some((file, take)) = chosen.files().and_then(|files| files.get(0)).zip(take.take()) else { return };
            wasm_bindgen_futures::spawn_local(async move {
                match JsFuture::from(file.array_buffer()).await {
                    Ok(buffer) => take(file.name(), js_sys::Uint8Array::new(&buffer).to_vec()),
                    Err(e) => log::error!("couldn't read {}: {e:?}", file.name()),
                }
            });
        });
        input.click();
        Ok(())
    };
    if let Err(e) = pick() {
        log::error!("couldn't ask for a file: {e:?}");
    }
}

thread_local! {
    /// The frame a PDF is printed from. It stays until the next print, as no browser says reliably when the
    /// print dialog is done with it.
    static PRINTED: RefCell<Option<(web_sys::HtmlIFrameElement, String)>> = const { RefCell::new(None) };
}

/// Opens the browser's print dialog on a PDF.
pub fn print_pdf(bytes: &[u8]) {
    if let Err(e) = try_print(bytes) {
        log::error!("couldn't print: {e:?}");
        page::notice(page::Tone::Problem, "The browser couldn't print this.", None);
    }
}

/// Firefox shows a PDF in a page of its own, which this one may not ask to print.
fn print_by_hand(url: String, e: &JsValue) {
    log::error!("couldn't print: {e:?}");
    let open = Rc::new(move || open_link(&url));
    let text = "If your browser doesn't print now, open the PDF and print it there.";
    page::notice(page::Tone::Problem, text, Some(("Open the PDF", open)));
}

thread_local! {
    /// The address in the frame [`watch_print`] saw last.
    static WATCHED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Notices when a print the editor starts itself, from the frame called `id`, is refused, which the editor keeps
/// to itself. Once a frame.
pub fn watch_print(id: &str) {
    let Some(frame) = page::document().and_then(|page| page.get_element_by_id(id)) else { return };
    let Ok(frame) = frame.dyn_into::<web_sys::HtmlIFrameElement>() else { return };
    let url = frame.src();
    if url.is_empty() || WATCHED.with_borrow(|seen| *seen == url) {
        return;
    }
    WATCHED.set(url.clone());
    let shown = frame.clone();
    page::listen(&frame, "load", move |_| {
        let Some(window) = shown.content_window() else { return };
        if let Err(e) = js_sys::Reflect::get(&window, &"print".into()) {
            print_by_hand(url.clone(), &e);
        }
    });
}

fn try_print(bytes: &[u8]) -> Result<(), JsValue> {
    let document = page::document().ok_or("no page")?;
    if let Some((frame, url)) = PRINTED.take() {
        frame.remove();
        web_sys::Url::revoke_object_url(&url)?;
    }
    let url = web_sys::Url::create_object_url_with_blob(&page::typed_blob(bytes, "application/pdf")?)?;
    let frame: web_sys::HtmlIFrameElement = document.create_element("iframe")?.unchecked_into();
    frame.style().set_property("display", "none")?;
    let (shown, address) = (frame.clone(), url.clone());
    page::listen(&frame, "load", move |_| {
        let printed = shown.content_window().ok_or(JsValue::NULL).and_then(|window| window.print());
        if let Err(e) = printed {
            print_by_hand(address.clone(), &e);
        }
    });
    frame.set_src(&url);
    document.body().ok_or("no body")?.append_child(&frame)?;
    PRINTED.set(Some((frame, url)));
    Ok(())
}

/// Opens a web address in a new tab, which learns nothing of this one.
pub fn open_link(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
    }
}

/// Starts putting a text on the clipboard, with its formatting where it has some. Browsers allow it only right
/// after a key or click. An error means nothing was started; the promise tells how it ended.
pub fn write_clipboard(html: Option<&str>, text: &str) -> Result<js_sys::Promise, JsValue> {
    let clipboard = web_sys::window().ok_or("no window")?.navigator().clipboard();
    // Browsers offer it only over https and on this computer.
    if clipboard.is_undefined() {
        return Err("the page has no clipboard".into());
    }
    let Some(html) = html else { return Ok(clipboard.write_text(text)) };
    let kinds = js_sys::Object::new();
    for (kind, data) in [("text/html", html), ("text/plain", text)] {
        js_sys::Reflect::set(&kinds, &kind.into(), &page::typed_blob(data.as_bytes(), kind)?.into())?;
    }
    let item = web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&kinds)?;
    Ok(clipboard.write(&js_sys::Array::of1(&item)))
}

/// Puts a text with its formatting on the clipboard, at once.
pub fn copy_html(html: &str, text: &str) -> Result<(), String> {
    let written = write_clipboard(Some(html), text).map_err(|e| format!("{e:?}"))?;
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = JsFuture::from(written).await {
            log::warn!("nothing was copied: {e:?}");
        }
    });
    Ok(())
}
