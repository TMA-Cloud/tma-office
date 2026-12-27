//! Whether a Word document survives being opened and saved by WordCraft.
//!
//! Before a document may be edited it is saved once in memory and compared with the original. Text,
//! pictures or parts that would vanish make it view-only, so an editor gap never costs anyone work.

mod parts;

use std::fmt;

use parts::Contents;

/// Why a document opens view-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsafe {
    /// Not a Word package this editor can write (an old .doc, a password, a damaged file).
    Unreadable(String),
    /// WordCraft refuses to save it.
    CannotSave(String),
    /// Saving would drop these.
    Loses(Vec<String>),
}

impl fmt::Display for Unsafe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(_) => f.write_str("This file can't be edited here."),
            Self::CannotSave(_) => f.write_str("This document uses something the editor can't save yet."),
            Self::Loses(what) => write!(f, "Editing would remove {} from this document.", listed(what)),
        }
    }
}

/// "a table", "a table and a field", "a table, a field and a picture".
fn listed(what: &[String]) -> String {
    match what {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => what.concat(),
    }
}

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
    let before = Contents::read(bytes).map_err(Unsafe::Unreadable)?;
    let doc = wordcraft_docx::read(bytes).map_err(|e| Unsafe::Unreadable(e.to_string()))?;
    let saved = wordcraft_docx::write_as(&doc, flavor).map_err(|e| Unsafe::CannotSave(e.to_string()))?;
    let after = Contents::read(&saved).map_err(Unsafe::CannotSave)?;
    let lost = before.missing_from(&after);
    if lost.is_empty() { Ok(()) } else { Err(Unsafe::Loses(lost)) }
}

/// Every character the document's text uses; empty when it can't be read.
pub fn letters(bytes: &[u8]) -> Vec<char> {
    Contents::read(bytes).map(Contents::into_letters).unwrap_or_default()
}

/// Whether freshly saved bytes open again, asked before they replace the stored file.
pub fn opens_again(bytes: &[u8]) -> Result<(), String> {
    wordcraft_docx::read(bytes).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losses_read_as_a_sentence() {
        let why = |what: &[&str]| Unsafe::Loses(what.iter().map(|s| s.to_string()).collect()).to_string();
        assert_eq!(why(&["a table"]), "Editing would remove a table from this document.");
        assert_eq!(
            why(&["a table", "a field", "a picture"]),
            "Editing would remove a table, a field and a picture from this document."
        );
    }

    #[test]
    fn only_word_packages_may_be_edited() {
        assert!(matches!(safe_to_edit("letter.doc", b""), Err(Unsafe::Unreadable(_))));
        assert!(matches!(safe_to_edit("letter.docx", b"not a zip"), Err(Unsafe::Unreadable(_))));
    }
}
