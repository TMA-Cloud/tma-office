//! What every tma-office page shares. Pages run on TMA Cloud's own address, so its session cookie
//! signs each request and no key or token passes through here.

mod api;
mod ask;
mod http;
pub mod page;

pub use api::{Access, create, download, fetch_file, lock, open, rename, replace, unlock_on_leave};
pub use ask::{Answer, ask_name};
pub use http::Error;
