//! Opens the PDF. One with a password is asked for it by the editor.

use std::sync::Arc;

use editor_shell::Document;
use pdfcraft_engine::Session;
use tma_host::store::Format;
use tma_host::{open_in_editor, page};

const FORMAT: Format = Format { can_write: is_pdf, opens_again };

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    // One that can't be read gives its lock back.
    let (access, bytes, view_only) = match open_in_editor(&id, |name, bytes| opens_again(name, bytes).err()).await {
        Ok(opened) => opened,
        Err(e) => return page::fail(&e.message),
    };
    if view_only.is_some()
        && let Err(e) = opens_again(&access.name, &bytes)
    {
        return page::fail(&format!("This file couldn't be opened. ({e})"));
    }
    crate::editor::start(Document { access, format: FORMAT, view_only }, bytes).await;
}

fn is_pdf(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, end)| end.eq_ignore_ascii_case("pdf"))
}

fn opens_again(name: &str, bytes: &[u8]) -> Result<(), String> {
    use pdfcraft_render::OpenError::{NeedsPassword, WrongPassword};
    match Session::default().prepare_open(name, None, Arc::new(bytes.to_vec()), None) {
        Ok(_) | Err(NeedsPassword | WrongPassword) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
