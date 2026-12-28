//! Opens the workbook, for editing when nothing in it would be lost.

use editor_shell::Document;
use tma_host::store::Format;
use tma_host::{open_in_editor, page};

const FORMAT: Format = Format { can_write: excel_check::is_workbook, opens_again: excel_check::opens_again };

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    let (access, bytes, view_only) = match open_in_editor(&id, harm).await {
        Ok(opened) => opened,
        Err(e) => return page::fail(&e.message),
    };
    if let Err(e) = excel_check::opens(&access.name, &bytes) {
        return page::fail(&format!("This file couldn't be opened. ({e})"));
    }
    crate::editor::start(Document { access, format: FORMAT, view_only }, bytes).await;
}

fn harm(name: &str, bytes: &[u8]) -> Option<String> {
    // GridCraft reads no more of it.
    if name.to_lowercase().ends_with(".ods") {
        return Some("Only the values of an ods file are shown here, not its formulas or formatting.".into());
    }
    if !excel_check::is_workbook(name) {
        return Some("This kind of file can be read here, but not written.".into());
    }
    let why = excel_check::safe_to_edit(name, bytes).err()?;
    log::warn!("view-only: {why}");
    Some(why.why("workbook"))
}
