//! Whether an Excel workbook survives being opened and saved by GridCraft.
//!
//! Before a workbook may be edited it is saved once in memory and compared with the original. Values,
//! formulas, charts or parts that would vanish make it view-only, so an editor gap never costs anyone work.

mod parts;

use std::collections::BTreeSet;

use gridcraft_engine::core::Value;
use gridcraft_engine::io;
use office_package::Package;
pub use office_package::Unsafe;

/// The files GridCraft can write as they are; it reads more.
const WRITTEN: [&str; 4] = ["xlsx", "xlsm", "xltx", "xltm"];

/// Whether the editor can write a file of this name.
pub fn is_workbook(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, end)| WRITTEN.iter().any(|w| end.eq_ignore_ascii_case(w)))
}

/// Ok when a trial save keeps everything this check knows how to look for.
pub fn safe_to_edit(name: &str, bytes: &[u8]) -> Result<(), Unsafe> {
    if !is_workbook(name) {
        return Err(Unsafe::Unreadable("not an .xlsx, .xlsm, .xltx or .xltm file".into()));
    }
    let before = parts::read(bytes).map_err(Unsafe::Unreadable)?;
    let (workbook, _) = io::open_bytes(name, bytes).map_err(|e| Unsafe::Unreadable(e.to_string()))?;
    let saved = io::save_bytes(&workbook, name).map_err(|e| Unsafe::CannotSave(e.to_string()))?;
    let after = parts::read(&saved).map_err(Unsafe::CannotSave)?;
    let lost = before.missing_from(&after);
    if lost.is_empty() { Ok(()) } else { Err(Unsafe::Loses(lost)) }
}

/// Whether GridCraft can open it; a workbook with a password counts, as the editor asks for it.
pub fn opens(name: &str, bytes: &[u8]) -> Result<(), String> {
    match opens_again(name, bytes) {
        Err(e) if e.contains(io::PASSWORD_REQUIRED) || e.contains(io::MODIFY_PASSWORD_REQUIRED) => Ok(()),
        opened => opened,
    }
}

/// The letters a workbook uses beyond plain English ones, so the page knows which fonts it needs.
pub fn letters(name: &str, bytes: &[u8]) -> BTreeSet<char> {
    if let Ok(package) = Package::read(bytes) {
        return office_package::letters(&package);
    }
    let Ok((workbook, _)) = io::open_bytes(name, bytes) else { return BTreeSet::new() };
    let mut letters = BTreeSet::new();
    for sheet in &workbook.sheets {
        let texts = sheet.cells.iter().filter_map(|(_, cell)| match &cell.value {
            Value::Text(text) => Some(text.as_ref()),
            _ => None,
        });
        letters.extend(texts.chain([sheet.name.as_str()]).flat_map(str::chars).filter(|c| !c.is_ascii()));
    }
    letters
}

/// Whether freshly saved bytes open again, asked before they replace the stored file.
pub fn opens_again(name: &str, bytes: &[u8]) -> Result<(), String> {
    io::open_bytes(name, bytes).map(|_| ()).map_err(|e| e.to_string())
}
