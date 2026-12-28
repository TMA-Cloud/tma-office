//! The parts of a package, and which of them it really uses.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};

/// The largest unpacked part read, so a crafted package can't exhaust memory.
const MAX_PART: u64 = 256 << 20;

/// Relationships a part names by id where it uses them; one never named shows nowhere.
const NAMED_BY_ID: [&str; 10] = [
    "/image",
    "/header",
    "/footer",
    "/chart",
    "/package",
    "/oleObject",
    "/diagramData",
    "/customXml",
    "/hyperlink",
    "/media",
];

/// Every used part by its path, without a leading slash, and what the parts that use it call it: the last
/// step of the relationship's type, such as "chart".
type Used = BTreeMap<String, String>;

pub struct Package {
    parts: BTreeMap<String, Vec<u8>>,
    used: Used,
    pub has_macros: bool,
}

impl Package {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let names: Result<Vec<String>, _> = zip.file_names().map(|name| name.map(|n| n.into_owned())).collect();
        let mut parts = BTreeMap::new();
        for name in names.map_err(|e| e.to_string())? {
            let file = zip.by_name(&name).map_err(|e| e.to_string())?;
            let mut data = Vec::new();
            file.take(MAX_PART + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
            if data.len() as u64 > MAX_PART {
                return Err("a part of the file is too large".into());
            }
            parts.insert(name, data);
        }
        let has_macros = parts.keys().any(|name| name.ends_with("vbaProject.bin"));
        let used = referenced(&parts)?;
        parts.retain(|name, _| used.contains_key(name));
        Ok(Self { parts, used, has_macros })
    }

    pub fn parts(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.parts.iter().map(|(name, data)| (name.as_str(), data.as_slice()))
    }

    /// What a part is, whatever its file is called: "chart", "table" and so on.
    pub fn kind(&self, name: &str) -> &str {
        self.used.get(name).map(String::as_str).unwrap_or_default()
    }

    /// The parts `name` refers to, by the ids it uses for them.
    pub fn targets(&self, name: &str) -> Result<BTreeMap<String, String>, String> {
        let (base, file) = name.rsplit_once('/').map_or(("", name), |(base, file)| (base, file));
        let mut targets = BTreeMap::new();
        if let Some(rels) = self.part(&format!("{base}/_rels/{file}.rels")) {
            elements(rels, |element| {
                if let (Some(id), Some(target)) = (attribute(element, "Id"), attribute(element, "Target")) {
                    targets.insert(id, resolve(base, &target));
                }
            })?;
        }
        Ok(targets)
    }

    pub fn part(&self, name: &str) -> Option<&[u8]> {
        self.parts.get(name).map(Vec::as_slice)
    }
}

/// Every letter anywhere in the package's XML, for choosing fonts. More than a person sees, never less.
pub fn letters(package: &Package) -> BTreeSet<char> {
    let xml = package.parts().filter(|(name, _)| name.ends_with(".xml"));
    let mut letters = BTreeSet::new();
    for (_, data) in xml {
        let text = String::from_utf8_lossy(data);
        letters.extend(text.chars().filter(|c| !c.is_ascii()));
        // Some programs write letters as codes, such as `&#x645;`.
        for code in text.split("&#").skip(1).filter_map(|rest| rest.split(';').next()) {
            let number = match code.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => code.parse(),
            };
            letters.extend(number.ok().and_then(char::from_u32));
        }
    }
    letters
}

/// The fonts a Word document or a presentation names for its Latin text.
pub fn font_names(package: &Package) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (_, data) in package.parts().filter(|(name, _)| name.ends_with(".xml")) {
        // A damaged part still names the fonts before the damage.
        let _ = elements(data, |element| {
            let attributes: &[&str] = match element.local_name().as_ref() {
                b"latin" => &["typeface"],
                b"rFonts" => &["w:ascii", "w:hAnsi"],
                _ => &[],
            };
            names.extend(attributes.iter().filter_map(|name| attribute(element, name)));
        });
    }
    names
}

/// Calls `see` with every opening tag of `xml`, also of empty elements.
pub fn elements(xml: &[u8], mut see: impl FnMut(&BytesStart<'_>)) -> Result<(), String> {
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) | Event::Empty(e) => see(&e),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// Calls `found` with the text of every `unit` element and its place among them: what stands in its
/// `text` elements, leaving out those inside `skipped` ones.
pub fn text_of(
    xml: &[u8],
    unit: &str,
    text: &[&str],
    skipped: &[&str],
    mut found: impl FnMut(usize, String),
) -> Result<(), String> {
    let is_in = |names: &[&str], name: &[u8]| names.iter().any(|n| n.as_bytes() == name);
    let mut reader = Reader::from_reader(xml);
    let (mut nth, mut skipping, mut reading) = (0, 0usize, false);
    let mut words = String::new();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                skipping += usize::from(is_in(skipped, e.local_name().as_ref()));
                reading = is_in(text, e.local_name().as_ref());
            }
            // An empty unit still has a place.
            Event::Empty(e) if e.local_name().as_ref() == unit.as_bytes() => {
                found(nth, String::new());
                nth += 1;
            }
            Event::End(e) => {
                let name = e.local_name();
                skipping -= usize::from(skipping > 0 && is_in(skipped, name.as_ref()));
                reading = false;
                if name.as_ref() == unit.as_bytes() {
                    found(nth, std::mem::take(&mut words));
                    nth += 1;
                }
            }
            Event::Text(t) if reading && skipping == 0 => words.push_str(&t.decode().map_err(|e| e.to_string())?),
            Event::CData(t) if reading && skipping == 0 => words.push_str(&String::from_utf8_lossy(&t)),
            Event::GeneralRef(code) if reading && skipping == 0 => words.push_str(&meant_by(&code)?),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// The letters a code such as `&#x645;` or `&amp;` stands for.
pub(crate) fn meant_by(code: &BytesRef<'_>) -> Result<String, String> {
    if let Some(c) = code.resolve_char_ref().map_err(|e| e.to_string())? {
        return Ok(c.into());
    }
    let name = code.decode().map_err(|e| e.to_string())?;
    Ok(resolve_predefined_entity(&name).unwrap_or_default().into())
}

/// An attribute by its full name.
pub fn attribute(element: &BytesStart<'_>, key: &str) -> Option<String> {
    let found = element.attributes().flatten().find(|a| a.key.as_ref() == key.as_bytes())?;
    let raw = String::from_utf8_lossy(&found.value).into_owned();
    Some(quick_xml::escape::unescape(&raw).map(|text| text.into_owned()).unwrap_or(raw))
}

/// Every part another part really uses. Office leaves unused ones behind, and dropping those loses nothing.
fn referenced(parts: &BTreeMap<String, Vec<u8>>) -> Result<Used, String> {
    let mut used = Used::new();
    for (name, data) in parts.iter().filter(|(n, _)| n.ends_with(".rels")) {
        // `word/_rels/document.xml.rels` holds paths relative to `word/`.
        let (base, owner) = name.split_once("_rels/").unwrap_or(("", name));
        let owner = parts.get(&format!("{base}{}", owner.trim_end_matches(".rels")));
        let owner = owner.map(|xml| String::from_utf8_lossy(xml)).unwrap_or_default();
        elements(data, |element| {
            let value = |key| attribute(element, key);
            let (Some(target), Some(kind), Some(id)) = (value("Target"), value("Type"), value("Id")) else { return };
            if !NAMED_BY_ID.iter().any(|k| kind.ends_with(k))
                || owner.contains(&format!("\"{id}\""))
                || owner.contains(&format!("'{id}'"))
            {
                let kind = kind.rsplit('/').next().unwrap_or_default().to_owned();
                used.insert(resolve(base, &target), kind);
            }
        })?;
        used.insert(name.clone(), "relationships".into());
    }
    Ok(used)
}

fn resolve(base: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let mut path: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for step in target.split('/') {
        match step {
            ".." => drop(path.pop()),
            "." | "" => {}
            _ => path.push(step),
        }
    }
    path.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationship_paths_resolve() {
        assert_eq!(resolve("word/", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("word/charts/", "../embeddings/b.xlsx"), "word/embeddings/b.xlsx");
        assert_eq!(resolve("word/", "/word/media/c.png"), "word/media/c.png");
    }

    #[test]
    fn letters_are_found_in_attributes_and_codes() {
        let sheet = r#"<sheet name="Лист"/><t>&#x645;&#26085;&amp;</t>"#;
        let parts = BTreeMap::from([("a.xml".to_owned(), sheet.as_bytes().to_vec())]);
        let package = Package { parts, used: Used::new(), has_macros: false };
        assert_eq!(String::from_iter(letters(&package)), "Листم日");
    }

    #[test]
    fn fonts_are_found_in_runs_and_themes() {
        let run =
            r#"<w:rFonts w:ascii="Arial" w:hAnsi="Times New Roman" w:eastAsia="SimSun"/><a:latin typeface="Calibri"/>"#;
        let parts = BTreeMap::from([("word/document.xml".to_owned(), run.as_bytes().to_vec())]);
        let package = Package { parts, used: Used::new(), has_macros: false };
        assert_eq!(Vec::from_iter(font_names(&package)), ["Arial", "Calibri", "Times New Roman"]);
    }

    #[test]
    fn a_part_nothing_names_does_not_count_as_used() {
        let rels = r#"<Relationships><Relationship Id="r1" Type="x/image" Target="media/a.png"/>
            <Relationship Id="r2" Type="x/image" Target="media/b.png"/><Relationship Id="r3" Type="x/settings" Target="settings.xml"/></Relationships>"#;
        let parts = [("word/document.xml", r#"<a:blip r:embed="r1"/>"#), ("word/_rels/document.xml.rels", rels)];
        let used = referenced(&parts.map(|(n, x)| (n.to_owned(), x.as_bytes().to_vec())).into()).unwrap();
        let used: Vec<_> = used.iter().filter(|(n, _)| !n.ends_with(".rels")).map(|(n, k)| (&**n, &**k)).collect();
        assert_eq!(used, [("word/media/a.png", "image"), ("word/settings.xml", "settings")]);
    }
}
