//! Browsers give a page no fonts of their own, and the editors' built-in ones cover Latin, Greek and
//! Cyrillic. The rest are large, so a page fetches only those its text needs. It also fetches open fonts
//! for Microsoft's own, which it may not carry.

use std::cell::RefCell;
use std::collections::BTreeSet;

use futures_util::future::join_all;

/// Where the font files are, beside the pages.
const FOLDER: &str = "/office/fonts/";

/// How long after a failed download the font may be asked for again.
const RETRY_MS: i32 = 10_000;

pub const EMOJI: &str = "emoji";
const JAPANESE: &str = "japanese";
const KOREAN: &str = "korean";
pub const CHINESE: &str = "chinese";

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
    (
        EMOJI,
        &[
            ('\u{1f300}', '\u{1f64f}'),
            ('\u{1f680}', '\u{1f6ff}'),
            ('\u{1f900}', '\u{1faff}'),
            // Flags, and the mark that asks for a symbol in colour.
            ('\u{1f1e6}', '\u{1f1ff}'),
            ('\u{fe0f}', '\u{fe0f}'),
            // The older symbols drawn in colour without that mark.
            ('\u{231a}', '\u{231b}'),
            ('\u{23e9}', '\u{23ec}'),
            ('\u{2614}', '\u{2615}'),
            ('\u{26a1}', '\u{26a1}'),
            ('\u{2705}', '\u{2705}'),
            ('\u{2728}', '\u{2728}'),
            ('\u{274c}', '\u{274c}'),
            ('\u{2753}', '\u{2757}'),
            ('\u{2b50}', '\u{2b50}'),
        ],
    ),
    (
        "math",
        &[('\u{2100}', '\u{22ff}'), ('\u{27c0}', '\u{27ff}'), ('\u{2900}', '\u{2aff}'), ('\u{1d400}', '\u{1d7ff}')],
    ),
    (
        "symbols",
        &[('\u{2300}', '\u{28ff}'), ('\u{2b00}', '\u{2bff}'), ('\u{1f000}', '\u{1f2ff}'), ('\u{1f650}', '\u{1f8ff}')],
    ),
];

/// A font file's name and what it holds.
pub type Font = (&'static str, Vec<u8>);

/// Open fonts for Microsoft's: regular, bold, italic and both. Each has the widths of the first fonts named
/// after it, so lines break where they do in Office; the rest only look alike.
const STAND_INS: [([&str; 4], &[&str]); 5] = [
    (["carlito", "carlito-bold", "carlito-italic", "carlito-bold-italic"], &["Calibri", "Calibri Light"]),
    (["caladea", "caladea-bold", "caladea-italic", "caladea-bold-italic"], &["Cambria", "Cambria Math"]),
    (
        ["liberation-sans", "liberation-sans-bold", "liberation-sans-italic", "liberation-sans-bold-italic"],
        &["Arial", "Helvetica"],
    ),
    (
        ["liberation-serif", "liberation-serif-bold", "liberation-serif-italic", "liberation-serif-bold-italic"],
        &["Times New Roman", "Times"],
    ),
    (
        ["liberation-mono", "liberation-mono-bold", "liberation-mono-italic", "liberation-mono-bold-italic"],
        &["Courier New", "Courier", "Consolas"],
    ),
];

/// The files drawn in place of the font called `name`: regular, bold, italic and both.
pub fn stand_in(name: &str) -> Option<&'static [&'static str; 4]> {
    let is_named = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name.trim()));
    STAND_INS.iter().find(|(_, names)| is_named(names)).map(|(files, _)| files)
}

/// The font for `c`, where a built-in one has no picture of it.
pub fn font_of(c: char) -> Option<&'static str> {
    FONTS.iter().find(|(_, ranges)| ranges.iter().any(|(a, b)| (*a..=*b).contains(&c))).map(|(font, _)| *font)
}

/// The fonts for `letters`, which no built-in font draws.
pub fn needed(letters: impl IntoIterator<Item = char>) -> BTreeSet<&'static str> {
    let mut fonts: BTreeSet<_> = letters.into_iter().filter_map(font_of).collect();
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

/// Whether `font` was fetched already, or is on its way.
pub fn is_asked(font: &str) -> bool {
    ASKED.with(|asked| asked.borrow().contains(font))
}

/// Fetches fonts beside one another, without those that can't be had.
pub async fn load_all(fonts: impl IntoIterator<Item = &'static str>) -> Vec<Font> {
    let one = |font| async move { Some((font, load(font).await?)) };
    join_all(fonts.into_iter().map(one)).await.into_iter().flatten().collect()
}

/// Fetches one font, once for the page's life unless it fails.
async fn load(font: &'static str) -> Option<Vec<u8>> {
    if !ASKED.with(|asked| asked.borrow_mut().insert(font)) {
        return None;
    }
    match tma_host::fetch_file(&format!("{FOLDER}{font}.ttf")).await {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            log::warn!("{font}.ttf: {}", e.message);
            tma_host::page::after(RETRY_MS, move || {
                ASKED.with(|asked| asked.borrow_mut().remove(font));
            });
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_brings_its_own_chinese_characters() {
        let needs = |text: &str| needed(text.chars()).into_iter().collect::<Vec<_>>();
        assert_eq!(needs("مرحبا नमस्ते বাংলা 你好。"), ["arabic", "bengali", "chinese", "devanagari"]);
        assert_eq!(needs("日本語です。"), ["japanese"]);
        assert_eq!(needs("한국어 漢字"), ["korean"]);
        assert_eq!(needs("😀 𝑥 ⣿ abc"), ["emoji", "math", "symbols"]);
        assert_eq!(needs("🇳🇱"), ["emoji"]);
    }

    /// A line of `downloads.tsv` without a use here, or the other way round, would show as boxes.
    #[test]
    fn every_font_is_downloaded_for_the_pages() {
        let downloads = include_str!("../../../xtask/downloads.tsv");
        let fonts: Vec<&str> =
            FONTS.map(|(font, _)| font).into_iter().chain(STAND_INS.iter().flat_map(|(files, _)| *files)).collect();
        for font in &fonts {
            assert!(downloads.contains(&format!("\nfonts/{font}.ttf\t")), "{font}");
        }
        assert_eq!(downloads.matches(".ttf\t").count(), fonts.len());
    }
}
