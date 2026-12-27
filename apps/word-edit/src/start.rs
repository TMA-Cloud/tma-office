//! Everything that must be true before a document may be edited; otherwise the view-only page opens.

use tma_host::page;
use tma_host::{Access, Error};

use crate::files;

/// TMA Cloud drops a lock after two minutes without a renewal.
const RENEW_LOCK_MS: i32 = 40_000;

pub async fn run() {
    page::opening();
    let Some(id) = page::file_id() else { return page::fail("No document was named.") };
    match prepare(&id).await {
        Ok(Ready::Edit(access, bytes, fonts)) => {
            page::set_document(&access.id, &access.name);
            keep_lock();
            if let Err(e) = crate::editor::start(access, bytes, fonts).await {
                tma_host::unlock_on_leave(&id);
                page::fail(&format!("The editor couldn't start. It needs a browser with WebGPU or WebGL2. ({e})"));
            }
        }
        Ok(Ready::ViewOnly(reason)) => page::view_instead(&id, &reason),
        Err(e) => page::fail(&e.message),
    }
}

enum Ready {
    Edit(Access, Vec<u8>, Vec<(&'static str, Vec<u8>)>),
    ViewOnly(String),
}

async fn prepare(id: &str) -> Result<Ready, Error> {
    let access = tma_host::open(id).await?;
    if !access.may_edit {
        return Ok(Ready::ViewOnly("You don't have permission to edit files.".into()));
    }
    if let Some(who) = tma_host::lock(id, &access.user).await? {
        return Ok(Ready::ViewOnly(format!("{who} editing this document in another window.")));
    }
    let checked = match tma_host::download(id).await {
        Ok(bytes) => word_check::safe_to_edit(&access.name, &bytes).map(|()| bytes).map_err(|why| {
            log::warn!("view-only: {why:?}");
            Ok(Ready::ViewOnly(why.to_string()))
        }),
        Err(e) => Err(Err(e)),
    };
    match checked {
        Ok(bytes) => {
            let mut letters = word_check::letters(&bytes);
            letters.extend(access.name.chars());
            let fonts = word_fonts::load_for(&letters).await;
            Ok(Ready::Edit(access, bytes, fonts))
        }
        Err(instead) => {
            tma_host::unlock_on_leave(id);
            instead
        }
    }
}

/// Holds the open file's lock while the page is open and says so when it is lost.
fn keep_lock() {
    page::every(RENEW_LOCK_MS, || {
        let Some(open) = files::open_file() else { return };
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok(Some(who)) = tma_host::lock(&open.id, &open.user).await {
                files::lost(&format!("{who} now editing this document in another window."));
            }
        });
    });
    page::on_window("pagehide", |_| {
        if let Some(open) = files::open_file() {
            tma_host::unlock_on_leave(&open.id);
        }
    });
}
