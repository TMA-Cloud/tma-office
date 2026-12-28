//! WordCraft's fonts, and those a page fetches for the text.

#[path = "../../../shared/document_fonts.rs"]
mod document_fonts;

use wordcraft_fonts::FontDb;

pub use document_fonts::{load_for, load_stand_ins};
