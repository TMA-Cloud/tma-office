//! Fetched fonts behind the ones an editor draws its own interface with.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use epaint::text::{FontData, VariationCoords};
use office_fonts::{EMOJI, Font};

/// egui's black and white emoji, which some editors bring.
const PLAIN_EMOJI: &str = "NotoEmoji-Regular";

/// Some of the fonts hold every weight and start at the thinnest.
fn regular(bytes: Vec<u8>) -> FontData {
    let mut font = FontData::from_owned(bytes);
    font.tweak.coords = VariationCoords::new([(b"wght", 400.0)]);
    font
}

/// A font's name and its data.
type Named = (&'static str, Arc<FontData>);

#[derive(Clone, Default)]
pub struct InterfaceFonts(Rc<RefCell<Vec<Named>>>);

impl InterfaceFonts {
    pub fn add(&self, fonts: impl IntoIterator<Item = Font>) {
        self.0.borrow_mut().extend(fonts.into_iter().map(|(name, bytes)| (name, Arc::new(regular(bytes)))));
    }

    /// Puts them behind every family of the editor's, and answers whether it had to. Call it each frame: an
    /// editor that sets its fonts anew, as for another language, drops these.
    pub fn show(&self, ctx: &egui::Context) -> bool {
        let missing = |fonts: &epaint::text::FontDefinitions| {
            self.0.borrow().iter().filter(|(name, _)| !fonts.font_data.contains_key(*name)).cloned().collect::<Vec<_>>()
        };
        let missing = ctx.fonts(|fonts| missing(fonts.definitions()));
        if missing.is_empty() {
            return false;
        }
        let mut fonts = ctx.fonts(|fonts| fonts.definitions().clone());
        for (name, data) in missing {
            fonts.font_data.insert(name.into(), data);
            for family in fonts.families.values_mut() {
                let before = family.iter().position(|font| name == EMOJI && font == PLAIN_EMOJI);
                family.insert(before.unwrap_or(family.len()), name.into());
            }
        }
        ctx.set_fonts(fonts);
        true
    }
}
