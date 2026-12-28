//! Opens the presentation, for editing when nothing in it would be lost.

use editor_shell::Document;
use tma_host::store::Format;
use tma_host::{open_in_editor, page};

const FORMAT: Format = Format { can_write: powerpoint_check::is_presentation, opens_again: powerpoint_check::opens };

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    let (access, bytes, view_only) = match open_in_editor(&id, harm).await {
        Ok(opened) => opened,
        Err(e) => return page::fail(&e.message),
    };
    if let Err(e) = powerpoint_check::opens(&access.name, &bytes) {
        return page::fail(&format!("This file couldn't be opened. ({e})"));
    }
    let mut letters: Vec<char> = powerpoint_check::letters(&access.name, &bytes).into_iter().collect();
    letters.extend(access.name.chars());
    let mut named = powerpoint_check::fonts(&bytes);
    // DeckCraft draws every font it doesn't have as Calibri.
    named.insert("Calibri".into());
    crate::load_stand_ins(&named).await;
    let fonts = crate::load_for(&letters).await;
    crate::editor::start(Document { access, format: FORMAT, view_only }, bytes, fonts).await;
}

fn harm(name: &str, bytes: &[u8]) -> Option<String> {
    if !powerpoint_check::is_presentation(name) {
        let macros = name.to_ascii_lowercase().ends_with('m');
        let why = if macros {
            "Editing would remove its macros."
        } else {
            "This kind of file can be read here, but not written."
        };
        return Some(why.into());
    }
    let why = powerpoint_check::safe_to_edit(name, bytes).err()?;
    log::warn!("view-only: {why}");
    Some(why.why("presentation"))
}
