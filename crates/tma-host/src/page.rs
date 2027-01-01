//! The page around the document: its address, why it is view-only, and notices.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, HtmlElement};

/// How long a notice that asks for nothing stays, as in TMA Cloud's own apps.
const NOTICE_MS: i32 = 4_000;
/// Added for each letter of it, so a longer one can be read to its end.
const LETTER_MS: i32 = 60;

pub fn document() -> Option<Document> {
    web_sys::window()?.document()
}

/// The file id in `?file=`.
pub fn file_id() -> Option<String> {
    let query = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&query).ok()?.get("file").filter(|id| !id.is_empty())
}

/// Whether TMA Cloud was told to be dark or light; `None` follows the browser. loading.mjs reads it.
pub fn chosen_dark() -> Option<bool> {
    let root = document()?.document_element()?.dyn_into::<HtmlElement>().ok()?;
    match root.style().get_property_value("color-scheme").ok()?.as_str() {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

/// Names the tab after the document. Some editors put a name of their own there.
pub fn set_title(name: &str) {
    let title = format!("{name} - TMA Cloud");
    if let Some(document) = document().filter(|document| document.title() != title) {
        document.set_title(&title);
    }
}

/// Names the tab after the document, and the address, so a reload opens the same one.
pub fn set_document(id: &str, name: &str) {
    set_title(name);
    let id: String = js_sys::encode_uri_component(id).into();
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&format!("?file={id}")));
    }
}

pub(crate) fn blob(data: &[u8]) -> Result<web_sys::Blob, JsValue> {
    typed_blob(data, "application/octet-stream")
}

pub(crate) fn typed_blob(data: &[u8], kind: &str) -> Result<web_sys::Blob, JsValue> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(data));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(kind);
    web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
}

/// Hands `data` to the browser as a download.
pub fn save_to_computer(name: &str, data: &[u8]) -> Result<(), JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(&blob(data)?)?;
    let link: web_sys::HtmlAnchorElement = document().ok_or("no page")?.create_element("a")?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    after(60_000, move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    Ok(())
}

fn reason_key(id: &str) -> String {
    format!("tma-office.view-only.{id}")
}

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

/// Opens the view-only page instead of this one and says why there.
pub fn view_instead(id: &str, reason: &str) {
    if let Some(storage) = session_storage() {
        let _ = storage.set_item(&reason_key(id), reason);
    }
    if let Some(window) = web_sys::window() {
        let id: String = js_sys::encode_uri_component(id).into();
        let _ = window.location().replace(&format!("../view/?file={id}"));
    }
}

/// Why the editor sent the person here, once.
pub fn take_reason(id: &str) -> Option<String> {
    let storage = session_storage()?;
    let reason = storage.get_item(&reason_key(id)).ok()??;
    let _ = storage.remove_item(&reason_key(id));
    Some(reason)
}

/// A choice kept in this browser.
pub fn setting(name: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(&format!("tma-office.{name}")).ok()?
}

pub fn set_setting(name: &str, value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok()?) {
        let _ = storage.set_item(&format!("tma-office.{name}"), value);
    }
}

/// Opens the same document again; the browser asks first when changes would be lost.
pub fn reload() {
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}

/// Whether the tab is not shown, and with it draws nothing.
pub fn hidden() -> bool {
    document().is_some_and(|d| d.hidden())
}

pub fn after(ms: i32, run: impl FnOnce() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let _ =
        window.set_timeout_with_callback_and_timeout_and_arguments_0(&Closure::once_into_js(run).unchecked_into(), ms);
}

pub fn every(ms: i32, run: impl FnMut() + 'static) {
    let Some(window) = web_sys::window() else { return };
    let tick = Closure::<dyn FnMut()>::new(run);
    let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), ms);
    // It runs for as long as the page does.
    tick.forget();
}

/// Listens on the window for the page's life.
pub fn on_window(event: &str, run: impl FnMut(web_sys::Event) + 'static) {
    let Some(window) = web_sys::window() else { return };
    listen(&window, event, run);
}

/// Listens on the window for the page's life, before anything on the page hears the event.
pub fn before(event: &str, run: impl FnMut(web_sys::Event) + 'static) {
    let Some(window) = web_sys::window() else { return };
    let handler = Closure::<dyn FnMut(web_sys::Event)>::new(run);
    let _ = window.add_event_listener_with_callback_and_bool(event, handler.as_ref().unchecked_ref(), true);
    handler.forget();
}

pub fn listen(target: &web_sys::EventTarget, event: &str, run: impl FnMut(web_sys::Event) + 'static) {
    let handler = Closure::<dyn FnMut(web_sys::Event)>::new(run);
    let _ = target.add_event_listener_with_callback(event, handler.as_ref().unchecked_ref());
    handler.forget();
}

/// Says that the document is on its way, in place of the page's own loading.
pub fn opening() {
    if let Some(status) = document().and_then(|d| d.get_element_by_id("status")) {
        status.set_text_content(Some("Opening the document…"));
    }
}

/// Replaces the loading text with why nothing could be shown.
pub fn fail(message: &str) {
    log::error!("{message}");
    if let Some(status) = document().and_then(|d| d.get_element_by_id("status")) {
        status.set_text_content(Some(message));
        let _ = status.set_attribute("role", "alert");
    }
}

pub fn ready() {
    if let Some(status) = document().and_then(|d| d.get_element_by_id("status")) {
        status.remove();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    /// Stays until dismissed.
    Problem,
}

pub type Action = (&'static str, Rc<dyn Fn()>);

thread_local! {
    /// Which notice is up, so an older one's timer never closes a newer one.
    static SHOWN: Cell<u32> = const { Cell::new(0) };
}

/// Shows one notice, in place of the last.
pub fn notice(tone: Tone, text: &str, action: Option<Action>) {
    if let Err(e) = try_notice(tone, text, action) {
        log::error!("couldn't show the notice \"{text}\": {e:?}");
    }
}

fn try_notice(tone: Tone, text: &str, action: Option<Action>) -> Result<(), JsValue> {
    let document = document().ok_or("no page")?;
    clear_notice();
    let shown = SHOWN.with(|s| {
        s.set(s.get().wrapping_add(1));
        s.get()
    });
    let bar = document.create_element("div")?;
    bar.set_id("notice");
    bar.set_class_name(if tone == Tone::Problem { "notice problem" } else { "notice" });
    bar.set_attribute("role", if tone == Tone::Problem { "alert" } else { "status" })?;
    let words = document.create_element("p")?;
    words.set_text_content(Some(text));
    bar.append_child(&words)?;
    if let Some((label, run)) = action {
        bar.append_child(&*button(&document, label, move || run())?)?;
    }
    if tone == Tone::Problem {
        bar.append_child(&*button(&document, "Dismiss", clear_notice)?)?;
    }
    document.body().ok_or("no body")?.append_child(&bar)?;
    if tone == Tone::Info {
        let reading = i32::try_from(text.len()).unwrap_or_default().saturating_mul(LETTER_MS);
        after(NOTICE_MS.saturating_add(reading), move || {
            if SHOWN.with(Cell::get) == shown {
                clear_notice();
            }
        });
    }
    Ok(())
}

pub fn clear_notice() {
    if let Some(old) = document().and_then(|d| d.get_element_by_id("notice")) {
        old.remove();
    }
}

pub fn button(document: &Document, label: &str, mut run: impl FnMut() + 'static) -> Result<HtmlElement, JsValue> {
    let button: Element = document.create_element("button")?;
    button.set_attribute("type", "button")?;
    button.set_text_content(Some(label));
    listen(&button, "click", move |_| run());
    Ok(button.unchecked_into())
}
