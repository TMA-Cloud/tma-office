//! An ArtCraft editor's file service, with TMA Cloud behind it. Each editor page compiles this file
//! as its own, because each has its own version of craft-libs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::host::{FileError, Files, PendingPick, PickId, PickRequest, Picked, WriteIntent};
use craft::platform::browser_files::BrowserFiles;
use tma_host::store::{self, Offer, Reply};

pub struct CloudFiles {
    pub browser: Arc<BrowserFiles>,
}

impl CloudFiles {
    /// A ticket from the browser's own numbering, so the two never clash: a folder pick opens nothing.
    fn ticket(&self) -> PickId {
        let id = self.browser.pick(PickRequest::folder("tma-save"));
        self.browser.forget(id);
        id
    }
}

impl Files for CloudFiles {
    fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
        if request.purpose != "document" {
            return self.browser.save(request, bytes);
        }
        let ticket = self.ticket();
        store::offer_later(Offer::new(ticket.0, request.file_name.unwrap_or_default(), bytes, request.save_as));
        ticket
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        let ours = store::take_reply(id.0).map(|reply| match reply {
            Reply::Saved(name) => Picked::Saved { path: name.into(), file_type: None },
            Reply::Failed(why, _) => Picked::Failed(why),
            Reply::Cancelled(_) | Reply::Copied => Picked::Cancelled,
            Reply::Downloaded(name) => Picked::Downloaded(name),
        });
        ours.or_else(|| self.browser.take_answer(id))
    }

    fn forget(&self, id: PickId) {
        store::take_reply(id.0);
        self.browser.forget(id);
    }

    fn pick(&self, request: PickRequest) -> PickId {
        self.browser.pick(request)
    }

    fn pending_pick(&self) -> Option<PendingPick> {
        self.browser.pending_pick()
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
        self.browser.read(path)
    }

    fn write(&self, path: &Path, bytes: &[u8], intent: WriteIntent) -> Result<bool, FileError> {
        self.browser.write(path, bytes, intent)
    }

    fn last_folder(&self, purpose: &str) -> Option<PathBuf> {
        self.browser.last_folder(purpose)
    }

    /// Documents are opened from TMA Cloud, so the editor offers no picker for them.
    fn can_pick(&self) -> bool {
        false
    }

    fn browser_saves(&self) -> bool {
        true
    }

    /// The editors say "Save" then, not "Download".
    fn saves_to_page(&self) -> bool {
        true
    }
}
