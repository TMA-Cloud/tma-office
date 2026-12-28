//! What an Office file holds, reduced to what can be compared before and after a save.
//!
//! It reads the package itself, not through an editor: what an editor's own reader overlooks would
//! otherwise never be missed.

mod contents;
mod drawing;
mod package;
#[cfg(not(target_arch = "wasm32"))]
mod sweep;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod verdict;

pub use contents::{Contents, Look};
pub use drawing::drawn;
pub use package::{Package, THEME_IMAGE, attribute, elements, font_names, is_on, letters, nested, prefixed, text_of};
pub use quick_xml::events::BytesStart;
#[cfg(not(target_arch = "wasm32"))]
pub use sweep::sweep;
pub use verdict::{Unsafe, compare};
