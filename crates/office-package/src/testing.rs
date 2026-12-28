//! Small packages for tests, made in memory.

use std::io::{Cursor, Error, Read as _, Write as _};

use zip::result::ZipResult;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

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

/// A package a program wrote, with other words in some places: the part, what stands there and what shall.
/// It is an error when a place isn't there, as the test would then test nothing.
pub fn rewritten(package: &[u8], changes: &[(&str, &str, &str)]) -> ZipResult<Vec<u8>> {
    let mut parts = unzipped(package)?;
    for (name, from, to) in changes {
        let missing = || Error::other(format!("no {from} in {name}"));
        let (_, data) = parts.iter_mut().find(|(part, _)| part == name).ok_or_else(missing)?;
        let text = String::from_utf8_lossy(data).into_owned();
        let (before, after) = text.split_once(from).ok_or_else(missing)?;
        *data = [before, to, after].concat().into_bytes();
    }
    zipped(&named(&parts))
}

/// The same package with these parts besides its own.
pub fn with_parts(package: &[u8], more: &[(&str, &str)]) -> ZipResult<Vec<u8>> {
    let mut parts = unzipped(package)?;
    parts.retain(|(name, _)| !more.iter().any(|(new, _)| new == name));
    parts.extend(more.iter().map(|(name, data)| ((*name).to_owned(), data.as_bytes().to_vec())));
    zipped(&named(&parts))
}

fn named(parts: &[(String, Vec<u8>)]) -> Vec<(&str, &Vec<u8>)> {
    parts.iter().map(|(name, data)| (name.as_str(), data)).collect()
}

fn unzipped(package: &[u8]) -> ZipResult<Vec<(String, Vec<u8>)>> {
    let mut zip = ZipArchive::new(Cursor::new(package))?;
    let mut parts = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        parts.push((file.name()?.into_owned(), data));
    }
    Ok(parts)
}
