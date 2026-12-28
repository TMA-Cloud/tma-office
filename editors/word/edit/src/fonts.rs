//! WordCraft's font list.

use craft::font_manager::{Catalog, Source};

/// Fills the font list with the built-in fonts. WordCraft fills it on a thread, which a browser page
/// can't start, so its list would say "Loading fonts" for good.
pub fn list_built_in() {
    let catalog = Catalog::global();
    for font in wordcraft_fonts::bundled() {
        if let Err(e) = catalog.add_static(font, Source::Bundled) {
            log::warn!("a built-in font isn't listed: {e}");
        }
    }
    catalog.rescan();
}
