//! The question a new file needs answered: its name.

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{HtmlButtonElement, HtmlDialogElement, HtmlInputElement};

use crate::page;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Save to TMA Cloud under this name, without its extension.
    Save(String),
    /// To this computer, under what stands in the field.
    Download(String),
    Cancel,
}

/// Asks for the name of a new file, starting from `stem`. The browser's own dialog keeps the keyboard
/// inside and closes on Escape.
pub async fn ask_name(stem: &str, extension: &str) -> Answer {
    match show(stem, extension) {
        Ok((dialog, name, closed)) => {
            let _ = JsFuture::from(closed).await;
            let said = dialog.return_value();
            dialog.remove();
            let name = name.value().trim().to_owned();
            match said.as_str() {
                "save" => Answer::Save(name),
                "download" => Answer::Download(name),
                _ => Answer::Cancel,
            }
        }
        Err(e) => {
            log::error!("couldn't ask for a name: {e:?}");
            Answer::Cancel
        }
    }
}

/// TMA Cloud refuses these; the browser says so at the field.
const NAME: &str = r"[^\/\\]*[^\/\\\s][^\/\\]*";

fn show(stem: &str, extension: &str) -> Result<(HtmlDialogElement, HtmlInputElement, js_sys::Promise), JsValue> {
    let document = page::document().ok_or("no page")?;
    let dialog: HtmlDialogElement = document.create_element("dialog")?.unchecked_into();
    dialog.set_class_name("ask");
    dialog.set_attribute("aria-labelledby", "ask-title")?;
    let form = document.create_element("form")?;
    form.set_attribute("method", "dialog")?;
    let title = document.create_element("h2")?;
    title.set_id("ask-title");
    title.set_text_content(Some("Save as a new file"));
    let label = document.create_element("label")?;
    label.set_text_content(Some("Name"));
    let name: HtmlInputElement = document.create_element("input")?.unchecked_into();
    name.set_value(stem);
    name.set_required(true);
    // TMA Cloud's longest name is 255, with the extension.
    name.set_max_length(240);
    name.set_attribute("pattern", NAME)?;
    name.set_attribute("title", "A name without / or \\")?;
    name.set_attribute("autocomplete", "off")?;
    label.append_child(&name)?;
    let note = document.create_element("p")?;
    note.set_text_content(Some(&format!("A .{extension} file in the same folder of TMA Cloud.")));
    let buttons = document.create_element("div")?;
    // The first one is what Enter presses.
    for (value, text) in [("save", "Save"), ("download", "Download instead"), ("cancel", "Cancel")] {
        let button: HtmlButtonElement = document.create_element("button")?.unchecked_into();
        button.set_value(value);
        button.set_text_content(Some(text));
        button.set_form_no_validate(value != "save");
        if value == "save" {
            button.set_class_name("main");
        }
        buttons.append_child(&button)?;
    }
    for part in [&title, &label, &note, &buttons] {
        form.append_child(part)?;
    }
    dialog.append_child(&form)?;
    document.body().ok_or("no body")?.append_child(&dialog)?;
    let closed = js_sys::Promise::new(&mut |resolve, _| {
        page::listen(&dialog, "close", move |_| {
            let _ = resolve.call0(&JsValue::NULL);
        });
    });
    // The editor behind it must not take these as typing or shortcuts.
    for event in ["keydown", "keyup", "keypress", "paste", "copy", "cut"] {
        page::listen(&dialog, event, |event| event.stop_propagation());
    }
    dialog.show_modal()?;
    name.focus()?;
    name.select();
    Ok((dialog, name, closed))
}
