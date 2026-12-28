//! Whether a PowerPoint presentation survives being opened and saved by DeckCraft.
//!
//! Before a presentation may be edited it is saved once in memory and compared with the original. Text,
//! pictures, tables or parts that would vanish make it view-only, so an editor gap never costs anyone work.

mod boxes;
mod looks;
mod parts;

use std::collections::BTreeSet;

pub use boxes::keep_box_sizes;
use deckcraft_engine::cmd::file;
pub use office_package::Unsafe;
use office_package::{Contents, Package};

/// The files DeckCraft can write as they are; it reads more. It keeps no macros, so no `.pptm`.
const WRITTEN: [&str; 3] = ["pptx", "potx", "ppsx"];

/// Whether the editor can write a file of this name.
pub fn is_presentation(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, end)| WRITTEN.iter().any(|w| end.eq_ignore_ascii_case(w)))
}

/// Ok when a trial save keeps everything this check knows how to look for.
pub fn safe_to_edit(name: &str, bytes: &[u8]) -> Result<(), Unsafe> {
    if !is_presentation(name) {
        return Err(Unsafe::Unreadable("not a .pptx, .potx or .ppsx file".into()));
    }
    compare(bytes, || {
        let (presentation, damage) = file::open_checked(name, bytes).map_err(|e| Unsafe::Unreadable(e.to_string()))?;
        if !damage.slides.is_empty() {
            return Err(Unsafe::Loses(vec!["a slide".into()]));
        }
        file::save_bytes(&presentation, file::format_for_path(name)).map_err(|e| Unsafe::CannotSave(e.to_string()))
    })
}

fn compare(before: &[u8], save: impl FnOnce() -> Result<Vec<u8>, Unsafe>) -> Result<(), Unsafe> {
    office_package::compare(before, save, parts::read, Contents::missing_from)
}

/// Whether DeckCraft can open these bytes; also asked of a save before it replaces the stored file.
pub fn opens(name: &str, bytes: &[u8]) -> Result<(), String> {
    file::open_checked(name, bytes).map(|_| ()).map_err(|e| e.to_string())
}

/// The fonts a presentation names; none for the old .ppt.
pub fn fonts(bytes: &[u8]) -> BTreeSet<String> {
    Package::read(bytes).map(|package| office_package::font_names(&package)).unwrap_or_default()
}

/// The letters a presentation uses beyond plain English ones, so the page knows which fonts it needs.
pub fn letters(name: &str, bytes: &[u8]) -> BTreeSet<char> {
    if let Ok(package) = Package::read(bytes) {
        return office_package::letters(&package);
    }
    let Ok(presentation) = file::open_presentation(name, bytes) else { return BTreeSet::new() };
    let outline = file::save_bytes(&presentation, "outline").unwrap_or_default();
    String::from_utf8_lossy(&outline).chars().filter(|c| !c.is_ascii()).collect()
}

#[cfg(test)]
mod tests;
