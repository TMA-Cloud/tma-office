//! Everything that must be true before a document may be edited.

use crate::{Access, Error, api, page, store};

/// TMA Cloud drops a lock after two minutes without a renewal.
const RENEW_LOCK_MS: i32 = 40_000;

/// Whether this browser may change the document.
pub enum Start {
    /// It holds the edit lock.
    Edit(Access, Vec<u8>),
    /// Why it may only be read, as a sentence.
    ViewOnly(Access, String),
}

/// Asks for the document and its lock; `unsafe_to_edit` says what an edit would harm in it.
pub async fn open_to_edit(
    id: &str,
    unsafe_to_edit: impl FnOnce(&str, &[u8]) -> Option<String>,
) -> Result<Start, Error> {
    let mut access = api::open(id).await?;
    if !access.may_edit {
        return Ok(Start::ViewOnly(access, "You don't have permission to edit files.".into()));
    }
    if let Some(who) = api::lock(id, &access.user).await? {
        return Ok(Start::ViewOnly(access, format!("{who} editing this document in another window.")));
    }
    let opened = async {
        // Someone may have saved right before the lock was free: this is the version the bytes are of.
        access.version = api::version(id).await?;
        api::download(id).await
    };
    let instead = match opened.await {
        Ok(bytes) => match unsafe_to_edit(&access.name, &bytes) {
            None => return Ok(Start::Edit(access, bytes)),
            Some(why) => Ok(Start::ViewOnly(access, why)),
        },
        Err(e) => Err(e),
    };
    api::unlock_on_leave(id);
    instead
}

/// Asks for the document as [`open_to_edit`] does, for an editor that also shows it when it may only be
/// read. Answers why, as a sentence.
pub async fn open_in_editor(
    id: &str,
    unsafe_to_edit: impl FnOnce(&str, &[u8]) -> Option<String>,
) -> Result<(Access, Vec<u8>, Option<String>), Error> {
    match open_to_edit(id, unsafe_to_edit).await? {
        Start::Edit(access, bytes) => Ok((access, bytes, None)),
        Start::ViewOnly(access, why) => {
            let bytes = api::download(id).await?;
            Ok((access, bytes, Some(why)))
        }
    }
}

/// Holds the open file's lock while the page is open and says so when it is lost.
pub fn keep_lock() {
    page::every(RENEW_LOCK_MS, renew_lock);
    // The browser's Back button may bring the page back as it was, but it gave its lock up on leaving.
    page::on_window("pageshow", |_| renew_lock());
    page::on_window("pagehide", |_| {
        if let Some(open) = store::open_file().filter(|_| store::view_only().is_none()) {
            api::unlock_on_leave(&open.id);
        }
    });
}

fn renew_lock() {
    let Some(open) = store::open_file().filter(|_| store::view_only().is_none()) else { return };
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(Some(who)) = api::lock(&open.id, &open.user).await {
            store::lost(&format!("{who} now editing this document in another window."));
        }
    });
}
