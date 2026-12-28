//! The parts of a package, and which of them it really uses.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};

/// How much is unpacked, so a crafted package can't exhaust memory.
struct Limits {
    part: u64,
    whole: u64,
    parts: usize,
}

/// About what the editors themselves take; no real file comes near.
const LIMITS: Limits = Limits { part: 256 << 20, whole: 512 << 20, parts: 20_000 };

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

/// Every part's name by its lowercase form: links may write it in other case than the package does.
#[derive(Default)]
struct Names(BTreeMap<String, String>);

impl Names {
    fn of(parts: &BTreeMap<String, Vec<u8>>) -> Self {
        Self(parts.keys().map(|name| (name.to_ascii_lowercase(), name.clone())).collect())
    }

    /// The part a path means, or the path itself when there is none.
    fn meant(&self, path: String) -> String {
        let found = |path: &str| self.0.get(&path.to_ascii_lowercase()).cloned();
        found(&path).or_else(|| found(&decoded(&path))).unwrap_or(path)
    }
}

pub struct Package {
    parts: BTreeMap<String, Vec<u8>>,
    names: Names,
    used: Used,
    pub has_macros: bool,
}

impl Package {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::read_within(bytes, &LIMITS)
    }

    fn read_within(bytes: &[u8], limits: &Limits) -> Result<Self, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let names: Result<Vec<String>, _> = zip.file_names().map(|name| name.map(|n| n.into_owned())).collect();
        let names = names.map_err(|e| e.to_string())?;
        if names.len() > limits.parts {
            return Err("the file has too many parts".into());
        }
        let mut parts = BTreeMap::new();
        let mut room = limits.whole;
        for name in names {
            let file = zip.by_name(&name).map_err(|e| e.to_string())?;
            let most = room.min(limits.part);
            let mut data = Vec::new();
            file.take(most + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
            let size = data.len() as u64;
            if size > most {
                return Err("the file is too large unpacked".into());
            }
            room -= size;
            if name.ends_with(".xml") || name.ends_with(".rels") {
                data = in_utf8(data);
            }
            parts.insert(name, data);
        }
        let names = Names::of(&parts);
        let used = referenced(&parts, &names)?;
        let has_macros = used.values().any(|kind| kind == "vbaProject")
            || parts.keys().any(|name| name.to_ascii_lowercase().ends_with("vbaproject.bin"));
        parts.retain(|name, _| used.contains_key(name));
        let package = Self { parts, names, used, has_macros };
        // Without it there would be nothing to compare, and so nothing to miss.
        package.of_kind("officeDocument").ok_or("the file has no document in it")?;
        Ok(package)
    }

    pub fn parts(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.parts.iter().map(|(name, data)| (name.as_str(), data.as_slice()))
    }

    /// What a part is, whatever its file is called: "chart", "table" and so on.
    pub fn kind(&self, name: &str) -> &str {
        self.used.get(name).map(String::as_str).unwrap_or_default()
    }

    /// The first part of a kind, wherever the program that wrote it put it.
    pub fn of_kind(&self, kind: &str) -> Option<&[u8]> {
        self.used.iter().filter(|(_, is)| *is == kind).find_map(|(name, _)| self.part(name))
    }

    /// The parts `name` refers to, by the ids it uses for them.
    pub fn targets(&self, name: &str) -> Result<BTreeMap<String, String>, String> {
        let (base, file) = name.rsplit_once('/').map_or(("", name), |(base, file)| (base, file));
        let mut targets = BTreeMap::new();
        if let Some(rels) = self.part(&self.names.meant(format!("{base}/_rels/{file}.rels"))) {
            elements(rels, |element| {
                if let (Some(id), Some(target)) = (attribute(element, "Id"), attribute(element, "Target")) {
                    targets.insert(id, self.names.meant(resolve(base, &target)));
                }
            })?;
        }
        Ok(targets)
    }

    pub fn part(&self, name: &str) -> Option<&[u8]> {
        self.parts.get(name).map(Vec::as_slice)
    }
}

/// The part in UTF-8, if it was in UTF-16, the other encoding every XML reader takes.
fn in_utf8(xml: Vec<u8>) -> Vec<u8> {
    let read: fn([u8; 2]) -> u16 = match xml.as_slice() {
        [0xff, 0xfe, ..] | [b'<', 0, ..] => u16::from_le_bytes,
        [0xfe, 0xff, ..] | [0, b'<', ..] => u16::from_be_bytes,
        _ => return xml,
    };
    let units = xml.as_chunks().0.iter().map(|pair| read(*pair));
    let text: String = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
    text.trim_start_matches('\u{feff}').as_bytes().to_vec()
}

/// Every letter anywhere in the package's XML, for choosing fonts. More than a person sees, never less.
pub fn letters(package: &Package) -> BTreeSet<char> {
    // Every theme lists fonts for Japanese, Korean and Chinese by their own names, in any language's file.
    let only_fonts = |name| matches!(package.kind(name), "theme" | "fontTable");
    let xml = package.parts().filter(|(name, _)| name.ends_with(".xml") && !only_fonts(name));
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
                "latin" => &["typeface"],
                "rFonts" => &["w:ascii", "w:hAnsi"],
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
    let mut reader = Reader::from_reader(xml);
    let (mut nth, mut skipping, mut reading) = (0, 0usize, false);
    let mut words = String::new();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                skipping += usize::from(skipped.contains(&e.local_name().as_ref()));
                reading = text.contains(&e.local_name().as_ref());
            }
            // An empty unit still has a place.
            Event::Empty(e) if e.local_name().as_ref() == unit => {
                found(nth, String::new());
                nth += 1;
            }
            Event::End(e) => {
                let name = e.local_name();
                skipping -= usize::from(skipping > 0 && skipped.contains(&name.as_ref()));
                reading = false;
                if name.as_ref() == unit {
                    found(nth, std::mem::take(&mut words));
                    nth += 1;
                }
            }
            Event::Text(t) if reading && skipping == 0 => words.push_str(&t),
            Event::CData(t) if reading && skipping == 0 => words.push_str(&t),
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
    Ok(resolve_predefined_entity(code).unwrap_or_default().into())
}

/// Calls `see` with every element and the names of those around it, outside the fallback copies Office writes for
/// older readers and the looks it remembers but doesn't show.
pub fn nested(xml: &[u8], mut see: impl FnMut(&[String], &BytesStart<'_>)) -> Result<(), String> {
    let mut reader = Reader::from_reader(xml);
    let (mut around, mut skipping): (Vec<String>, _) = (Vec::new(), 0usize);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                let name = e.local_name();
                if skipping > 0 || matches!(name.as_ref(), "Fallback" | "hiddenFill" | "hiddenLine" | "hiddenEffects") {
                    skipping += 1;
                } else {
                    see(&around, &e);
                    around.push(name.as_ref().to_owned());
                }
            }
            Event::Empty(e) if skipping == 0 => see(&around, &e),
            Event::End(_) if skipping > 0 => skipping -= 1,
            Event::End(_) => drop(around.pop()),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// Whether an attribute's value switches something on.
pub fn is_on(value: Option<String>) -> bool {
    matches!(value.as_deref(), Some("1" | "true" | "on"))
}

/// An attribute by its full name.
pub fn attribute(element: &BytesStart<'_>, key: &str) -> Option<String> {
    attribute_where(element, |name| name == key)
}

/// An attribute of a namespace, such as `r:id`, whatever prefix the file gives that.
pub fn prefixed(element: &BytesStart<'_>, key: &str) -> Option<String> {
    attribute_where(element, |name| name.split_once(':').is_some_and(|(_, local)| local == key))
}

fn attribute_where(element: &BytesStart<'_>, is_it: impl Fn(&str) -> bool) -> Option<String> {
    let found = element.attributes().flatten().find(|a| is_it(a.key.as_ref()))?;
    Some(quick_xml::escape::unescape(&found.value).unwrap_or(Cow::Borrowed(&*found.value)).into_owned())
}

/// The kind of a picture only a theme has. It is a background to choose, which Word and Excel show nowhere.
pub const THEME_IMAGE: &str = "themeImage";

/// Every part another part really uses. Office leaves unused ones behind, and dropping those loses nothing.
fn referenced(parts: &BTreeMap<String, Vec<u8>>, names: &Names) -> Result<Used, String> {
    let mut used = Used::new();
    let mut users: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, data) in parts.iter().filter(|(n, _)| n.ends_with(".rels")) {
        // `word/_rels/document.xml.rels` holds paths relative to `word/`.
        let (base, owner) = name.split_once("_rels/").unwrap_or(("", name));
        let user = names.meant(format!("{base}{}", owner.trim_end_matches(".rels")));
        let owner = parts.get(&user).map(|xml| String::from_utf8_lossy(xml)).unwrap_or_default();
        let mut relationships = Vec::new();
        elements(data, |element| {
            let value = |key| attribute(element, key);
            if let (Some(target), Some(kind), Some(id)) = (value("Target"), value("Type"), value("Id")) {
                relationships.push((names.meant(resolve(base, &target)), kind, id));
            }
        })?;
        let ids: BTreeSet<&str> = relationships.iter().map(|(_, _, id)| id.as_str()).collect();
        // Looked for once for all ids: a crafted file has thousands of them.
        let named: BTreeSet<&str> =
            owner.split('"').chain(owner.split('\'')).filter_map(|value| ids.get(value).copied()).collect();
        for (path, kind, id) in &relationships {
            if named.contains(id.as_str()) || !NAMED_BY_ID.iter().any(|k| kind.ends_with(k)) {
                used.insert(path.clone(), kind.rsplit('/').next().unwrap_or_default().to_owned());
                users.entry(path.clone()).or_default().push(user.clone());
            }
        }
        used.insert(name.clone(), "relationships".into());
    }
    for (path, users) in &users {
        let of_a_theme = users.iter().all(|user| used.get(user).is_some_and(|kind| kind == "theme"));
        if of_a_theme && used.get(path).is_some_and(|kind| kind == "image") {
            used.insert(path.clone(), THEME_IMAGE.into());
        }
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

/// A path as it is without the codes of an address, such as `%20` for a space.
fn decoded(path: &str) -> String {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%').and_then(|code| std::str::from_utf8(code).ok());
        let byte = code.and_then(|code| u8::from_str_radix(code, 16).ok());
        out.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { after.get(2..).unwrap_or_default() } else { after };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::zipped;

    #[test]
    fn a_picture_only_a_theme_has_is_told_from_the_others() {
        let link =
            |id: &str, kind: &str, to: &str| format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{to}"/>"#);
        let of_the_book = link("r1", "theme", "look.xml") + &link("r2", "image", "b.png");
        let of_the_theme = link("r1", "image", "a.png") + &link("r2", "image", "b.png");
        let rels = |links: &str| format!("<R>{links}</R>");
        let parts = [
            ("_rels/.rels", rels(&link("r1", "officeDocument", "book.xml"))),
            ("book.xml", r#"<b id="r2"/>"#.into()),
            ("_rels/book.xml.rels", rels(&of_the_book)),
            ("look.xml", r#"<t a="r1" b="r2"/>"#.into()),
            ("_rels/look.xml.rels", rels(&of_the_theme)),
            ("a.png", "a".into()),
            ("b.png", "b".into()),
        ];
        let package = Package::read(&zipped(&parts).unwrap()).unwrap();
        assert_eq!([package.kind("a.png"), package.kind("b.png")], [THEME_IMAGE, "image"]);
    }

    #[test]
    fn relationship_paths_resolve() {
        assert_eq!(resolve("word/", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("word/charts/", "../embeddings/b.xlsx"), "word/embeddings/b.xlsx");
        assert_eq!(resolve("word/", "/word/media/c.png"), "word/media/c.png");
    }

    const ROOT: &str =
        r#"<Relationships><Relationship Id="r1" Type="x/officeDocument" Target="a.xml"/></Relationships>"#;

    #[test]
    fn a_package_stops_at_each_limit() {
        let bytes = zipped(&[("_rels/.rels", ROOT), ("a.xml", "<a>0123456789</a>")]).unwrap();
        let (part, whole) = (ROOT.len() as u64, ROOT.len() as u64 + 17);
        let read = |limits: Limits| Package::read_within(&bytes, &limits).map(|_| ());
        assert_eq!(read(Limits { part, whole, parts: 2 }), Ok(()));
        assert_eq!(read(Limits { part: part - 1, whole, parts: 2 }), Err("the file is too large unpacked".into()));
        assert_eq!(read(Limits { part, whole: whole - 1, parts: 2 }), Err("the file is too large unpacked".into()));
        assert_eq!(read(Limits { part, whole, parts: 1 }), Err("the file has too many parts".into()));
    }

    #[test]
    fn a_part_in_utf_16_reads_like_any_other() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><a>日𝄞</a>";
        let little: Vec<u8> = xml.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = "\u{feff}".encode_utf16().chain(xml.encode_utf16()).flat_map(u16::to_be_bytes).collect();
        for part in [little, big] {
            let package = Package::read(&zipped(&[("_rels/.rels", ROOT.as_bytes()), ("a.xml", &part)]).unwrap());
            let mut found = Vec::new();
            text_of(package.unwrap().part("a.xml").unwrap(), "a", &["a"], &[], |_, text| found.push(text)).unwrap();
            assert_eq!(found, ["日𝄞"]);
        }
    }

    #[test]
    fn a_themes_font_names_ask_for_no_font() {
        let parts = [("t.xml", "<a:font typeface=\"맑은 고딕\"/>"), ("a.xml", "<t>é</t>")];
        let parts = parts.map(|(name, xml)| (name.to_owned(), xml.as_bytes().to_vec())).into();
        let used = Used::from([("t.xml".to_owned(), "theme".to_owned())]);
        assert_eq!(
            String::from_iter(letters(&Package { parts, names: Names::default(), used, has_macros: false })),
            "é"
        );
    }

    #[test]
    fn a_prefix_may_be_any() {
        let mut found = Vec::new();
        elements(br#"<sheet id="1" rel:id="r7"/><sheet id="2"/>"#, |e| found.push(prefixed(e, "id"))).unwrap();
        assert_eq!(found, [Some("r7".to_owned()), None]);
    }

    #[test]
    fn letters_are_found_in_attributes_and_codes() {
        let sheet = r#"<sheet name="Лист"/><t>&#x645;&#26085;&amp;</t>"#;
        let parts = BTreeMap::from([("a.xml".to_owned(), sheet.as_bytes().to_vec())]);
        let package = Package { parts, names: Names::default(), used: Used::new(), has_macros: false };
        assert_eq!(String::from_iter(letters(&package)), "Листم日");
    }

    #[test]
    fn fonts_are_found_in_runs_and_themes() {
        let run =
            r#"<w:rFonts w:ascii="Arial" w:hAnsi="Times New Roman" w:eastAsia="SimSun"/><a:latin typeface="Calibri"/>"#;
        let parts = BTreeMap::from([("word/document.xml".to_owned(), run.as_bytes().to_vec())]);
        let package = Package { parts, names: Names::default(), used: Used::new(), has_macros: false };
        assert_eq!(Vec::from_iter(font_names(&package)), ["Arial", "Calibri", "Times New Roman"]);
    }

    #[test]
    fn a_part_nothing_names_does_not_count_as_used() {
        let rels = r#"<Relationships><Relationship Id="r1" Type="x/image" Target="media/a.png"/>
            <Relationship Id="r2" Type="x/image" Target="media/b.png"/><Relationship Id="r3" Type="x/settings" Target="settings.xml"/></Relationships>"#;
        let parts = [("word/document.xml", r#"<a:blip r:embed="r1"/>"#), ("word/_rels/document.xml.rels", rels)];
        let parts = parts.map(|(n, x)| (n.to_owned(), x.as_bytes().to_vec())).into();
        let used = referenced(&parts, &Names::of(&parts)).unwrap();
        let used: Vec<_> = used.iter().filter(|(n, _)| !n.ends_with(".rels")).map(|(n, k)| (&**n, &**k)).collect();
        assert_eq!(used, [("word/media/a.png", "image"), ("word/settings.xml", "settings")]);
    }

    #[test]
    fn a_link_finds_its_part_as_the_editors_do() {
        let root = ROOT.replace("a.xml", "/Word/Main.xml");
        let rels = r#"<Relationships><Relationship Id="r1" Type="x/image" Target="../My%20Pictures/%c3%a9.png"/></Relationships>"#;
        let parts = [
            ("_rels/.rels", root.as_str()),
            ("word/main.xml", r#"<a r:id="r1"/>"#),
            ("word/_rels/Main.xml.rels", rels),
            ("my pictures/é.png", "picture"),
        ];
        let package = Package::read(&zipped(&parts).unwrap()).unwrap();
        assert_eq!(package.kind("my pictures/é.png"), "image");
        assert_eq!(package.targets("word/main.xml").unwrap()["r1"], "my pictures/é.png");
        assert_eq!(decoded("100%.png%4"), "100%.png%4", "no code at all");
    }

    #[test]
    fn a_package_without_its_document_is_none() {
        let read = |parts: &[(&str, &str)]| Package::read(&zipped(parts).unwrap()).map(|_| ());
        assert_eq!(read(&[("_rels/.rels", ROOT), ("b.xml", "<a/>")]), Err("the file has no document in it".into()));
        assert_eq!(read(&[("a.xml", "<a/>")]), Err("the file has no document in it".into()));
    }

    #[test]
    fn macros_are_found_under_any_name() {
        let rels = r#"<Relationships><Relationship Id="r1" Type="x/vbaProject" Target="code.bin"/></Relationships>"#;
        let parts = [("_rels/.rels", ROOT), ("a.xml", "<a/>"), ("_rels/a.xml.rels", rels), ("code.bin", "code")];
        assert!(Package::read(&zipped(&parts).unwrap()).unwrap().has_macros);
        assert!(!Package::read(&zipped(&parts[..2]).unwrap()).unwrap().has_macros);
    }
}
