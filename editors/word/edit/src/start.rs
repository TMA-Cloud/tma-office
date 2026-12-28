//! Opens the document in the editor when it may be edited, and the view-only page otherwise.

use editor_shell::Document;
use tma_host::store::Format;
use tma_host::{Start, open_to_edit, page};

const FORMAT: Format =
    Format { can_write: word_check::is_word, opens_again: |_, bytes| word_check::opens_again(bytes) };

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    let harm = |name: &str, bytes: &[u8]| {
        let why = word_check::safe_to_edit(name, bytes).err()?;
        log::warn!("view-only: {why}");
        Some(why.why("document"))
    };
    let (access, bytes) = match open_to_edit(&id, harm).await {
        Ok(Start::Edit(access, bytes)) => (access, bytes),
        Ok(Start::ViewOnly(_, reason)) => return page::view_instead(&id, &reason),
        Err(e) => return page::fail(&e.message),
    };
    let mut letters = word_check::letters(&bytes);
    letters.extend(access.name.chars());
    word_fonts::load_stand_ins(&word_check::fonts(&bytes)).await;
    let fonts = crate::load_for(&letters).await;
    crate::editor::start(Document { access, format: FORMAT, view_only: None }, bytes, fonts).await;
}
