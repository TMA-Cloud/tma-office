//! Browsers give a page no fonts of its own, and WordCraft's built-in ones cover Latin, Greek and
//! Cyrillic. The rest are large, so a document fetches only those its text needs.

/// Where TMA Cloud serves the font files.
const FOLDER: &str = "/office/fonts/";

/// A font file and the characters that ask for it.
const FONTS: [(&str, &[(char, char)]); 7] = [
    (
        "arabic.ttf",
        &[
            ('\u{600}', '\u{6ff}'),
            ('\u{750}', '\u{77f}'),
            ('\u{8a0}', '\u{8ff}'),
            ('\u{fb50}', '\u{fdff}'),
            ('\u{fe70}', '\u{fefe}'),
        ],
    ),
    ("hebrew.ttf", &[('\u{590}', '\u{5ff}')]),
    ("devanagari.ttf", &[('\u{900}', '\u{97f}')]),
    ("thai.ttf", &[('\u{e00}', '\u{e7f}')]),
    ("japanese.ttf", &[('\u{3040}', '\u{30ff}')]),
    ("korean.ttf", &[('\u{1100}', '\u{11ff}'), ('\u{ac00}', '\u{d7a3}')]),
    ("chinese.ttf", &[('\u{3400}', '\u{4dbf}'), ('\u{4e00}', '\u{9fff}')]),
];

/// The font files `letters` needs.
fn needed(letters: &[char]) -> Vec<&'static str> {
    let mut files: Vec<_> = FONTS
        .iter()
        .filter(|(_, ranges)| letters.iter().any(|c| ranges.iter().any(|(a, b)| (a..=b).contains(&c))))
        .map(|(f, _)| *f)
        .collect();
    // A Japanese font draws the Chinese characters Japanese text uses.
    if files.contains(&"japanese.ttf") {
        files.retain(|f| *f != "chinese.ttf");
    }
    files
}

/// Loads what `letters` needs. A font that can't be had leaves boxes, never a closed document.
pub async fn load_for(letters: &[char]) {
    for file in needed(letters) {
        match tma_host::fetch_file(&format!("{FOLDER}{file}")).await {
            Ok(bytes) => {
                if wordcraft_fonts::FontDb::global().add_font(bytes) == 0 {
                    log::warn!("{file} holds no font this page can use");
                }
            }
            Err(e) => log::warn!("{file}: {}", e.message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fonts_the_text_needs() {
        let needs = |text: &str| needed(&text.chars().collect::<Vec<_>>());
        assert!(needs("Zoë, Ωмега").is_empty());
        assert_eq!(needs("مرحبا नमस्ते 你好"), ["arabic.ttf", "devanagari.ttf", "chinese.ttf"]);
        assert_eq!(needs("日本語です"), ["japanese.ttf"]);
    }
}
