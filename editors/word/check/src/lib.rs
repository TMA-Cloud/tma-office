//! Whether a Word document survives being opened and saved by WordCraft.
//!
//! Before a document may be edited it is saved once in memory and compared with the original. Text,
//! pictures or parts that would vanish make it view-only, so an editor gap never costs anyone work.

mod parts;

use std::collections::BTreeSet;

use office_package::Package;
pub use office_package::Unsafe;

/// The package flavor a name asks for, so a trial save writes what a real one would.
fn flavor(name: &str) -> Option<wordcraft_docx::Flavor> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "docx" => Some(wordcraft_docx::Flavor::Document),
        "docm" => Some(wordcraft_docx::Flavor::MacroDocument),
        "dotx" => Some(wordcraft_docx::Flavor::Template),
        "dotm" => Some(wordcraft_docx::Flavor::MacroTemplate),
        _ => None,
    }
}

/// Whether the editor can write a file of this name.
pub fn is_word(name: &str) -> bool {
    flavor(name).is_some()
}

/// Ok when a trial save keeps everything this check knows how to look for.
pub fn safe_to_edit(name: &str, bytes: &[u8]) -> Result<(), Unsafe> {
    let flavor = flavor(name).ok_or_else(|| Unsafe::Unreadable("not a .docx, .docm, .dotx or .dotm file".into()))?;
    let before = parts::read(bytes).map_err(Unsafe::Unreadable)?;
    let doc = wordcraft_docx::read(bytes).map_err(|e| Unsafe::Unreadable(e.to_string()))?;
    let saved = wordcraft_docx::write_as(&doc, flavor).map_err(|e| Unsafe::CannotSave(e.to_string()))?;
    let after = parts::read(&saved).map_err(Unsafe::CannotSave)?;
    let lost = before.missing_from(&after);
    if lost.is_empty() { Ok(()) } else { Err(Unsafe::Loses(lost)) }
}

/// Every character the document's text uses; empty when it can't be read.
pub fn letters(bytes: &[u8]) -> Vec<char> {
    parts::read(bytes).map(|contents| contents.into_letters()).unwrap_or_default()
}

/// The fonts the document names; none for the old .doc.
pub fn fonts(bytes: &[u8]) -> BTreeSet<String> {
    Package::read(bytes).map(|package| office_package::font_names(&package)).unwrap_or_default()
}

/// Whether freshly saved bytes open again, asked before they replace the stored file.
pub fn opens_again(bytes: &[u8]) -> Result<(), String> {
    wordcraft_docx::read(bytes).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_word_packages_may_be_edited() {
        assert!(matches!(safe_to_edit("letter.doc", b""), Err(Unsafe::Unreadable(_))));
        assert!(matches!(safe_to_edit("letter.docx", b"not a zip"), Err(Unsafe::Unreadable(_))));
    }
}
