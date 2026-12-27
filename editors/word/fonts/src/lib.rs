//! Browsers give a page no fonts of its own, and WordCraft's built-in ones cover Latin, Greek and
//! Cyrillic. The rest are large, so a page fetches only those its text needs.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::OnceLock;

use wordcraft_fonts::FontDb;

/// Where the font files are, beside the pages.
const FOLDER: &str = "/office/fonts/";

const JAPANESE: &str = "japanese";
const KOREAN: &str = "korean";
const CHINESE: &str = "chinese";

/// A font file and the characters that ask for it. A character goes to the first that names it.
const FONTS: [(&str, &[(char, char)]); 24] = [
    (
        "arabic",
        &[
            ('\u{600}', '\u{6ff}'),
            ('\u{750}', '\u{77f}'),
            ('\u{8a0}', '\u{8ff}'),
            ('\u{fb50}', '\u{fdff}'),
            ('\u{fe70}', '\u{fefe}'),
        ],
    ),
    ("armenian", &[('\u{530}', '\u{58f}')]),
    ("bengali", &[('\u{980}', '\u{9ff}')]),
    ("devanagari", &[('\u{900}', '\u{97f}'), ('\u{a8e0}', '\u{a8ff}')]),
    ("ethiopic", &[('\u{1200}', '\u{139f}'), ('\u{2d80}', '\u{2ddf}')]),
    ("georgian", &[('\u{10a0}', '\u{10ff}'), ('\u{1c90}', '\u{1cbf}')]),
    ("gujarati", &[('\u{a80}', '\u{aff}')]),
    ("gurmukhi", &[('\u{a00}', '\u{a7f}')]),
    ("hebrew", &[('\u{590}', '\u{5ff}'), ('\u{fb1d}', '\u{fb4f}')]),
    ("kannada", &[('\u{c80}', '\u{cff}')]),
    ("khmer", &[('\u{1780}', '\u{17ff}'), ('\u{19e0}', '\u{19ff}')]),
    ("lao", &[('\u{e80}', '\u{eff}')]),
    ("malayalam", &[('\u{d00}', '\u{d7f}')]),
    ("myanmar", &[('\u{1000}', '\u{109f}')]),
    ("sinhala", &[('\u{d80}', '\u{dff}')]),
    ("tamil", &[('\u{b80}', '\u{bff}')]),
    ("telugu", &[('\u{c00}', '\u{c7f}')]),
    ("thai", &[('\u{e00}', '\u{e7f}')]),
    (JAPANESE, &[('\u{3040}', '\u{30ff}'), ('\u{31f0}', '\u{31ff}'), ('\u{ff61}', '\u{ff9f}')]),
    (KOREAN, &[('\u{1100}', '\u{11ff}'), ('\u{3130}', '\u{318f}'), ('\u{ac00}', '\u{d7a3}')]),
    (
        CHINESE,
        &[
            ('\u{3000}', '\u{303f}'),
            ('\u{3100}', '\u{312f}'),
            ('\u{3400}', '\u{4dbf}'),
            ('\u{4e00}', '\u{9fff}'),
            ('\u{ff00}', '\u{ff60}'),
        ],
    ),
    ("emoji", &[('\u{1f300}', '\u{1f64f}'), ('\u{1f680}', '\u{1f6ff}'), ('\u{1f900}', '\u{1faff}')]),
    (
        "math",
        &[('\u{2100}', '\u{22ff}'), ('\u{27c0}', '\u{27ff}'), ('\u{2900}', '\u{2aff}'), ('\u{1d400}', '\u{1d7ff}')],
    ),
    (
        "symbols",
        &[('\u{2300}', '\u{28ff}'), ('\u{2b00}', '\u{2bff}'), ('\u{1f000}', '\u{1f2ff}'), ('\u{1f650}', '\u{1f8ff}')],
    ),
];

/// Whether the built-in fonts draw `c`, as they do some symbols of the ranges above.
fn is_built_in(c: char) -> bool {
    static BUILT_IN: OnceLock<FontDb> = OnceLock::new();
    let fonts = BUILT_IN.get_or_init(|| {
        let fonts = FontDb::with_font_dirs(Vec::new());
        fonts.set_system_fallback(false);
        fonts
    });
    fonts.fallback_for(c, u32::MAX).is_some()
}

fn font_of(c: char) -> Option<&'static str> {
    FONTS.iter().find(|(_, ranges)| ranges.iter().any(|(a, b)| (*a..=*b).contains(&c))).map(|(font, _)| *font)
}

/// The fonts `letters` needs.
fn needed(letters: &[char]) -> BTreeSet<&'static str> {
    let mut fonts: BTreeSet<_> = letters.iter().filter(|c| !is_built_in(**c)).filter_map(|c| font_of(*c)).collect();
    // These two draw the Chinese characters and the punctuation their own text uses.
    if fonts.contains(JAPANESE) || fonts.contains(KOREAN) {
        fonts.remove(CHINESE);
    }
    fonts
}

thread_local! {
    /// Fonts fetched, or being fetched, on this page.
    static ASKED: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
}

/// Fetches what `letters` needs and the page doesn't have yet, and answers the new font files. A font
/// that can't be had leaves boxes, never a closed document.
pub async fn load_for(letters: &[char]) -> Vec<(&'static str, Vec<u8>)> {
    let mut loaded = Vec::new();
    for font in needed(letters) {
        loaded.extend(load(font).await);
    }
    // Chinese beside Japanese or Korean uses characters their fonts don't have.
    let undrawn = |c: &char| font_of(*c) == Some(CHINESE) && FontDb::global().fallback_for(*c, u32::MAX).is_none();
    if letters.iter().any(undrawn) {
        loaded.extend(load(CHINESE).await);
    }
    loaded
}

/// Fetches one font, once for the page's life unless it fails.
async fn load(font: &'static str) -> Option<(&'static str, Vec<u8>)> {
    if !ASKED.with(|asked| asked.borrow_mut().insert(font)) {
        return None;
    }
    match tma_host::fetch_file(&format!("{FOLDER}{font}.ttf")).await {
        Ok(bytes) if FontDb::global().add_font(bytes.clone()) > 0 => return Some((font, bytes)),
        Ok(_) => log::warn!("{font}.ttf holds no font this page can use"),
        Err(e) => {
            log::warn!("{font}.ttf: {}", e.message);
            ASKED.with(|asked| asked.borrow_mut().remove(font));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(text: &str) -> Vec<&'static str> {
        needed(&text.chars().collect::<Vec<_>>()).into_iter().collect()
    }

    #[test]
    fn only_the_fonts_the_text_needs() {
        assert!(needs("Zoë, Ωмега “x” → • ½").is_empty());
        assert_eq!(needs("مرحبا नमस्ते বাংলা 你好。"), ["arabic", "bengali", "chinese", "devanagari"]);
        assert_eq!(needs("日本語です。"), ["japanese"]);
        assert_eq!(needs("한국어 漢字"), ["korean"]);
        assert_eq!(needs("😀 𝑥 ⣿"), ["emoji", "math", "symbols"]);
    }

    /// A line of `downloads.tsv` without a use here, or the other way round, would show as boxes.
    #[test]
    fn every_font_is_downloaded_for_the_pages() {
        let downloads = include_str!("../../../../xtask/downloads.tsv");
        for (font, _) in FONTS {
            assert!(downloads.contains(&format!("\nfonts/{font}.ttf\t")), "{font}");
        }
        assert_eq!(downloads.matches(".ttf\t").count(), FONTS.len());
    }
}
