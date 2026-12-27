//! What every tma-office page shares. Pages run on TMA Cloud's own address, so its session cookie
//! signs each request and no key or token passes through here.

mod api;
mod http;
pub mod page;

pub use api::{Access, download, fetch_file, lock, open, replace, unlock_on_leave};
pub use http::Error;
