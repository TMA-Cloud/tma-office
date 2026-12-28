//! Opens the document and fills in the bar above it.

use tma_host::{Access, Error, page};
use wasm_bindgen::JsCast as _;
use web_sys::{Element, HtmlElement};

use crate::pages::Viewer;

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    match show(&id).await {
        Ok(()) => page::ready(),
        Err(e) => page::fail(&e.message),
    }
}

async fn show(id: &str) -> Result<(), Error> {
    let access = tma_host::open(id).await?;
    page::set_document(&access.id, &access.name);
    let reason = page::take_reason(id);
    fill_bar(&access, reason.as_deref());
    let bytes = tma_host::download(id).await?;
    word_fonts::load_stand_ins(&word_check::fonts(&bytes)).await;
    word_fonts::load_for(&word_check::letters(&bytes)).await;
    let failed = |message: String| Error { status: None, message };
    let doc = read(&bytes).map_err(|e| {
        log::error!("{}: {e}", access.name);
        failed("This document can't be shown. Download it to open it on your computer.".into())
    })?;
    Viewer::start(doc).map_err(|e| failed(format!("The pages couldn't be drawn. ({e:?})")))
}

fn read(bytes: &[u8]) -> Result<wordcraft_doc::Document, String> {
    if bytes.starts_with(b"PK") {
        wordcraft_docx::read(bytes).map_err(|e| e.to_string())
    } else {
        wordcraft_docbin::read(bytes).map_err(|e| e.to_string())
    }
}

/// Whether the editor could take this kind of file at all.
fn editable(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".docx", ".docm", ".dotx", ".dotm"].iter().any(|e| name.ends_with(e))
}

pub fn element(id: &str) -> Option<HtmlElement> {
    page::document()?.get_element_by_id(id).map(Element::unchecked_into)
}

fn fill_bar(access: &Access, reason: Option<&str>) {
    let id: String = js_sys::encode_uri_component(&access.id).into();
    if let Some(name) = element("name") {
        name.set_text_content(Some(&access.name));
        name.set_title(&access.name);
    }
    if let (Some(line), Some(reason)) = (element("reason"), reason) {
        line.set_text_content(Some(&format!("View only. {reason}")));
    }
    let link = |which: &str, shown: bool, href: String| {
        if let Some(link) = element(which).filter(|_| shown) {
            let _ = link.set_attribute("href", &href);
            link.set_hidden(false);
        }
    };
    link("download", access.may_download, format!("/api/files/{id}/download"));
    // After a refusal the button would only lead back here.
    link("edit", access.may_edit && reason.is_none() && editable(&access.name), format!("../edit/?file={id}"));
}
