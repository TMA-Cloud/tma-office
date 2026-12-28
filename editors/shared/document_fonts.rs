//! The fonts a document is drawn with: the editor's own, and those a page fetches for the text. Each editor
//! compiles this file as its own, because each has a font database (`FontDb`) of its own.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use office_fonts::{CHINESE, Font};

use crate::FontDb;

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

/// Fetches the fonts that stand in for the `named` ones.
pub async fn load_stand_ins(named: &BTreeSet<String>) {
    let files: BTreeSet<_> = named.iter().filter_map(|name| office_fonts::stand_in(name)).flatten().copied().collect();
    load(files).await;
}

/// Fetches what `letters` needs and the page doesn't have yet, and answers the new font files. A font
/// that can't be had leaves boxes, never a closed document.
pub async fn load_for(letters: &[char]) -> Vec<Font> {
    let mut loaded = load(office_fonts::needed(letters.iter().copied().filter(|c| !is_built_in(*c)))).await;
    // Chinese beside Japanese or Korean uses characters their fonts don't have.
    let undrawn =
        |c: &char| office_fonts::font_of(*c) == Some(CHINESE) && FontDb::global().fallback_for(*c, u32::MAX).is_none();
    if letters.iter().any(undrawn) {
        loaded.extend(load([CHINESE]).await);
    }
    loaded
}

async fn load(files: impl IntoIterator<Item = &'static str>) -> Vec<Font> {
    let mut fonts = office_fonts::load_all(files).await;
    fonts.retain(|(font, bytes)| {
        let added = FontDb::global().add_font(bytes.clone()) > 0;
        if !added {
            log::warn!("{font}.ttf holds no font this page can use");
        }
        added
    });
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn western_text_needs_no_download() {
        assert!("Zoë, Ωмега “x” → • ½".chars().filter(|c| !c.is_whitespace()).all(is_built_in));
        assert!(!is_built_in('م') && !is_built_in('你'));
    }
}
