//! Browsers give a page no fonts of their own, and the editors' built-in ones cover Latin, Greek and
//! Cyrillic. The rest are large, so a page fetches only those its text needs. It also fetches open fonts
//! for Microsoft's own, which it may not carry.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

use futures_util::future::join_all;

/// Where the font files are, beside the pages.
const FOLDER: &str = "/office/fonts/";

/// How long after a failed download the font may be asked for again.
const RETRY_MS: i32 = 10_000;

pub const EMOJI: &str = "emoji";
const JAPANESE: &str = "japanese";
const KOREAN: &str = "korean";
pub const CHINESE: &str = "chinese";

/// A font file and the characters that ask for it, by their numbers in hexadecimal. A character goes to the
/// first font that names it, so each may name only what it has or no other font has.
const FONTS: [(&str, &str); 24] = [
    ("arabic", "600-6ff 750-77f 870-8ff 2e41 fb50-fdff fe70-fefe 10efd-10eff"),
    ("armenian", "530-58f fb13-fb17"),
    ("bengali", "980-9ff"),
    ("devanagari", "900-97f a830-a839 a8e0-a8ff 11b00-11b09"),
    ("ethiopic", "1200-139f 2d80-2ddf ab01-ab2e 1e7e0-1e7ff"),
    ("georgian", "10a0-10ff 1c90-1cbf 2d00-2d2d"),
    ("gujarati", "a80-aff"),
    ("gurmukhi", "a00-a7f 262c"),
    ("hebrew", "590-5ff fb1d-fb4f"),
    ("kannada", "c80-cff"),
    ("khmer", "1780-17ff 19e0-19ff"),
    ("lao", "e80-eff"),
    ("malayalam", "d00-d7f"),
    ("myanmar", "1000-109f a92e a9e0-a9fe aa60-aa7f"),
    ("sinhala", "d80-dff 111e1-111f4"),
    ("tamil", "b80-bff 11301-11303 1133b-1133c"),
    ("telugu", "c00-c7f"),
    ("thai", "e00-e7f"),
    (JAPANESE, "3040-30ff 31f0-31ff f95f f9aa fa0e-fa6d ff61-ff9f 20000-2ffff"),
    (KOREAN, "1100-11ff 3130-318f a960-a97f ac00-d7ff f900-fa0b ffa0-ffdc"),
    // Symbols in color, flags, and the mark that asks for a symbol in color.
    (
        EMOJI,
        "2139 231a-231b 23e9-23ec 23f0 23f3 25fd-25fe 2614-2615 2626-262f 2638-263a 2648-2653 267f \
         2692-269c 26a1 26a7-26ab 26b0-26b1 26bd-26be 26c4-26c5 26ce 26d4 26e9-26fd 2705 270a-270b 271d \
         2721 2728 274c 274e 2753-2755 2757 2795-2797 27b0 27bf 2b1b-2b1c 2b50 2b55 fe0f 1f170-1f171 \
         1f17e-1f17f 1f18e 1f191-1f19a 1f1e6-1f1ff 1f201-1f202 1f21a 1f22f 1f232-1f23a 1f250-1f321 \
         1f324-1f393 1f396-1f397 1f399-1f39b 1f39e-1f3f0 1f3f3-1f3f5 1f3f7-1f4fd 1f4ff-1f53d 1f549-1f567 \
         1f56f-1f570 1f573-1f57a 1f587 1f58a-1f58d 1f590 1f595-1f596 1f5a4-1f5a5 1f5a8 1f5b1-1f5b2 1f5bc \
         1f5c2-1f5c4 1f5d1-1f5d3 1f5dc-1f5de 1f5e1 1f5e3 1f5e8 1f5ef 1f5f3 1f5fa-1f64f 1f680-1f6c5 \
         1f6cb-1f6d2 1f6d5-1f6e5 1f6e9 1f6eb-1f6f0 1f6f3-1f6fc 1f7e0-1f7f0 1f90c-1f93a 1f93c-1f945 \
         1f947-1f9ff 1fa70-1faff",
    ),
    // Also signs only the East Asian fonts have, such as ℃ and ①.
    (
        CHINESE,
        "2100 2103-2105 2109 2116 2121-2122 212e 213b 2160-217b 2307 2329-232a 23be-23cc 23da-23db 2460-24ff \
         2500-259f 2641 2672-267d 2776-2793 2e3a-2e3b 2e80-2fff 3000-303f 3100-312f 3190-31ef 3200-4dbf \
         4e00-9fff fa0c-fa0d fb00-fb04 fe10-fe1f fe30-fe6f ff00-ff60 ffe0-ffef 1f100-1f10c 1f110-1f16c \
         1f172-1f1ac 1f200-1f248",
    ),
    (
        "math",
        "2100-22ff 2300 2302 2305-2306 2308-2313 2317 2319 231c-2323 232c 2332 2336-237a 237c 2395 \
         239b-23b9 23d0 23dc-23e7 263b-2640 2642 2669-266f 267e 26a5 26b2 2720 27c0-27ff 2900-2aff \
         2b0e-2b11 2b30-2b4c 2bfe 1d400-1d7ff 1ee00-1eeff",
    ),
    // The rest of what these blocks hold.
    ("symbols", "2300-28ff 2b00-2bff 4dc0-4dff 10140-101ff 10e60-10e7e 102e0-102fb 1d2c0-1d378 1f000-1fbff"),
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
    static RANGES: LazyLock<Vec<(RangeInclusive<u32>, &str)>> =
        LazyLock::new(|| FONTS.iter().flat_map(|(font, text)| ranges(text).map(move |range| (range, *font))).collect());
    RANGES.iter().find(|(range, _)| range.contains(&u32::from(c))).map(|(_, font)| *font)
}

fn ranges(text: &str) -> impl Iterator<Item = RangeInclusive<u32>> + '_ {
    text.split_whitespace().filter_map(|range| {
        let (from, to) = range.split_once('-').unwrap_or((range, range));
        Some(u32::from_str_radix(from, 16).ok()?..=u32::from_str_radix(to, 16).ok()?)
    })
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
    use skrifa::{FontRef, MetadataProvider as _};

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

    /// Reads the real files, which `cargo xtask data` downloads: only they say what a font draws. A
    /// computer without them skips this, but never the CI.
    #[test]
    fn each_character_goes_to_a_font_that_draws_it() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/data/fonts");
        let files = FONTS.map(|(font, _)| (font, std::fs::read(format!("{folder}/{font}.ttf"))));
        if files.iter().any(|(_, file)| file.is_err()) {
            assert!(std::env::var_os("CI").is_none(), "no fonts in {folder}");
            return eprintln!("skipped: `cargo xtask data` downloads the fonts this needs");
        }
        let faces =
            files.each_ref().map(|(font, file)| (*font, FontRef::new(file.as_ref().unwrap()).unwrap().charmap()));
        let drawn_by = |c: char| faces.iter().filter(move |(_, face)| face.map(c).is_some()).map(|(font, _)| *font);
        let mut wrong = Vec::new();
        for c in ('\u{530}'..='\u{1ffff}').filter(|c| !is_shared(*c)) {
            let drawn: Vec<&str> = drawn_by(c).collect();
            // A sign every font has is any font's to draw.
            if !drawn.is_empty() && !font_of(c).is_some_and(|font| drawn.contains(&font)) {
                wrong.push(format!("{:x} goes to {:?}, but {drawn:?} draw it", u32::from(c), font_of(c)));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Letters with marks, punctuation and private characters, which no text needs one of these fonts for.
    fn is_shared(c: char) -> bool {
        matches!(c, '\u{1c80}'..='\u{1c8f}' | '\u{1cd0}'..='\u{20ff}' | '\u{e000}'..='\u{f8ff}' | '\u{fe00}' | '\u{feff}' | '\u{fff9}'..='\u{ffff}')
    }

    #[test]
    fn every_range_is_written_right() {
        for (font, text) in FONTS {
            assert_eq!(ranges(text).filter(|r| !r.is_empty()).count(), text.split_whitespace().count(), "{font}");
        }
    }
}
