//! Small packages for tests, made in memory.

use std::io::{Cursor, Write as _};

use zip::ZipWriter;
use zip::result::ZipResult;
use zip::write::SimpleFileOptions;

/// A package of these parts, each a path and what it holds.
pub fn zipped<T: AsRef<[u8]>>(parts: &[(&str, T)]) -> ZipResult<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(*name, SimpleFileOptions::default())?;
        zip.write_all(data.as_ref())?;
    }
    Ok(zip.finish()?.into_inner())
}

/// The same package as another program may lay it out: `from` is called `to` there, also in the links.
pub fn laid_out(parts: &[(&str, &str)], renamed: &[(&str, &str)]) -> Vec<(String, String)> {
    let new = |text: &str| renamed.iter().fold(text.to_owned(), |text, (from, to)| text.replace(from, to));
    parts.iter().map(|(name, data)| (new(name), new(data))).collect()
}

/// The same package with `gone` cut out of the part called `name`.
pub fn zipped_without(parts: &[(&str, &str)], name: &str, gone: &str) -> ZipResult<Vec<u8>> {
    let cut = |(part, data): &(_, &str)| (*part, if *part == name { data.replace(gone, "") } else { (*data).into() });
    zipped(&parts.iter().map(cut).collect::<Vec<(&str, String)>>())
}
