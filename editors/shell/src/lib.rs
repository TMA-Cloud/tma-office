//! What every editor page does around its editor: it saves by itself, keeps the file's name and
//! TMA Cloud's in step, undoes changes to a view-only document, and follows TMA Cloud's theme.

#[cfg(target_arch = "wasm32")]
mod interface_fonts;
pub mod keys;
#[cfg(target_arch = "wasm32")]
mod letters;
#[cfg(target_arch = "wasm32")]
mod shell;
pub mod theme;
pub mod turns;

#[cfg(target_arch = "wasm32")]
pub use interface_fonts::InterfaceFonts;
#[cfg(target_arch = "wasm32")]
pub use letters::{Letters, typed};
#[cfg(target_arch = "wasm32")]
pub use shell::{Document, Editor, edits, open, waker};
