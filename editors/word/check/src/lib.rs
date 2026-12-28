//! Whether a Word document survives being opened and saved by WordCraft.
//!
//! Before a document may be edited it is saved once in memory and compared with the original. Text,
//! pictures or parts that would vanish make it view-only, so an editor gap never costs anyone work.

mod looks;
mod parts;

use std::collections::BTreeSet;

pub use office_package::Unsafe;
use office_package::{Contents, Package};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_docbin::DocbinError;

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
    compare(bytes, || {
        let doc = wordcraft_docx::read(bytes).map_err(|e| Unsafe::Unreadable(e.to_string()))?;
        wordcraft_docx::write_as(&doc, flavor).map_err(|e| Unsafe::CannotSave(e.to_string()))
    })
}

fn compare(before: &[u8], save: impl FnOnce() -> Result<Vec<u8>, Unsafe>) -> Result<(), Unsafe> {
    office_package::compare(before, save, parts::read, Contents::missing_from)
}

/// Why a document can't be shown.
#[derive(Debug, PartialEq)]
pub enum Closed {
    ByPassword,
    Damaged(String),
}

/// Reads a document to show it: a Word package or the old .doc, whatever its name says.
pub fn open(bytes: &[u8]) -> Result<Document, Closed> {
    if bytes.starts_with(b"PK") {
        return wordcraft_docx::read(bytes).map_err(|e| Closed::Damaged(e.to_string()));
    }
    wordcraft_docbin::read(bytes).map_err(|e| {
        // A package with a password is wrapped in the container the old format has.
        let package = || wordcraft_docx::read(bytes).err().map(|e| e.to_string());
        if e == DocbinError::PasswordRequired || package().as_deref() == Some(wordcraft_docx::PASSWORD_REQUIRED) {
            Closed::ByPassword
        } else {
            Closed::Damaged(e.to_string())
        }
    })
}

/// The letters a document uses beyond plain English ones, so the page knows which fonts it needs.
pub fn letters(bytes: &[u8]) -> Vec<char> {
    if let Ok(package) = Package::read(bytes) {
        return office_package::letters(&package).into_iter().collect();
    }
    let Ok(doc) = open(bytes) else { return Vec::new() };
    let stories = doc.parts.keys().map(|id| StoryRef::Part(*id)).chain([StoryRef::Body]);
    let text: String = stories.map(|story| doc.shown_text(story)).collect();
    text.chars().filter(|c| !c.is_ascii()).collect::<BTreeSet<_>>().into_iter().collect()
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
mod tests;
