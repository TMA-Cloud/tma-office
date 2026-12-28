//! What every tma-office page shares. Pages run on TMA Cloud's own address, so its session cookie
//! signs each request and no key or token passes through here.

mod api;
mod ask;
pub mod autosave;
pub mod browser;
mod http;
pub mod page;
pub mod plan;
mod start;
pub mod store;

pub use api::{Access, download, fetch_file, open, unlock_on_leave};
use ask::{Answer, ask_name};
pub use http::Error;
pub use start::{Start, keep_lock, open_in_editor, open_to_edit};
