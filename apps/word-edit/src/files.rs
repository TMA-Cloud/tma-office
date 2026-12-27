//! The editor's file service. A save of the open document goes to TMA Cloud, and the editor hears
//! "saved" only once TMA Cloud has it: until then the document counts as unsaved.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use craft::host::{FileError, Files, PendingPick, PickId, PickRequest, Picked, WriteIntent};
use craft::platform::browser_files::BrowserFiles;
use tma_host::page::{self, Tone};
use tma_host::{Access, Error};

type Answers = Arc<Mutex<HashMap<u64, Picked>>>;

struct Save {
    ticket: u64,
    bytes: Vec<u8>,
}

/// Saves go one at a time: each names the version the one before it made.
struct Store {
    access: Access,
    waiting: VecDeque<Save>,
    sending: bool,
    /// Whether the document in front is the one opened from TMA Cloud, not one started beside it.
    in_front: bool,
    answers: Answers,
    wake: Box<dyn Fn()>,
}

thread_local! {
    /// `Files` must be `Send`, which page handles aren't; the browser runs all of this on one thread.
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

fn with_store<T>(run: impl FnOnce(&mut Store) -> T) -> Option<T> {
    STORE.with(|s| s.borrow_mut().as_mut().map(run))
}

/// Whether a save has not been answered yet, so leaving the page must ask first.
pub fn saving() -> bool {
    with_store(|s| s.sending || !s.waiting.is_empty()).unwrap_or(false)
}

/// Tells the store whether the document in front is the one TMA Cloud has.
pub fn set_in_front(ours: bool) {
    with_store(|s| s.in_front = ours);
}

pub struct CloudFiles {
    browser: Arc<BrowserFiles>,
    answers: Answers,
    name: String,
}

impl CloudFiles {
    pub fn new(browser: Arc<BrowserFiles>, access: Access, wake: impl Fn() + 'static) -> Self {
        let answers = Answers::default();
        let name = access.name.clone();
        STORE.with(|s| {
            *s.borrow_mut() = Some(Store {
                access,
                waiting: VecDeque::new(),
                sending: false,
                in_front: false,
                answers: answers.clone(),
                wake: Box::new(wake),
            });
        });
        Self { browser, answers, name }
    }

    /// A ticket from the browser's own numbering, so the two never clash: a folder pick opens nothing.
    fn ticket(&self) -> PickId {
        let id = self.browser.pick(PickRequest::folder("tma-save"));
        self.browser.forget(id);
        id
    }
}

fn answer(answers: &Answers, ticket: u64, picked: Picked) {
    answers.lock().unwrap_or_else(PoisonError::into_inner).insert(ticket, picked);
}

/// Sends waiting saves until none is left.
fn send_next() {
    let next = with_store(|s| {
        if s.sending {
            return None;
        }
        let save = s.waiting.pop_front()?;
        s.sending = true;
        Some((s.access.clone(), save))
    })
    .flatten();
    let Some((access, save)) = next else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let result = store(&access, &save.bytes).await;
        with_store(|s| {
            s.sending = false;
            if let Ok(version) = &result {
                s.access.version = *version;
            }
            let picked = match &result {
                Ok(_) => Picked::Downloaded(s.access.name.clone()),
                Err(e) => Picked::Failed(e.message.clone()),
            };
            answer(&s.answers, save.ticket, picked);
            (s.wake)();
        });
        match result {
            Ok(_) => page::notice(Tone::Info, "Saved to TMA Cloud", None),
            Err(e) => refused(&access.name, &e, save.bytes),
        }
        send_next();
    });
}

async fn store(access: &Access, bytes: &[u8]) -> Result<i64, Error> {
    word_check::opens_again(bytes).map_err(|e| Error {
        status: None,
        message: format!("The saved file was damaged, so it was not sent. ({e})"),
    })?;
    tma_host::replace(&access.id, &access.name, access.version, bytes).await
}

fn refused(name: &str, error: &Error, bytes: Vec<u8>) {
    let name = name.to_owned();
    let download = Rc::new(move || {
        if let Err(e) = page::save_to_computer(&name, &bytes) {
            log::error!("couldn't download the copy: {e:?}");
        }
    });
    // TMA Cloud's own messages end without a full stop.
    let text = format!("Not saved. {}. Your changes are still open here.", error.message.trim_end_matches('.'));
    page::notice(Tone::Problem, &text, Some(("Download my copy", download)));
}

impl Files for CloudFiles {
    fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
        if request.purpose != "document" {
            return self.browser.save(request, bytes);
        }
        // Another document may carry the same name, so the name alone never picks the TMA Cloud file.
        if with_store(|s| s.in_front) != Some(true) {
            page::notice(Tone::Info, "This document isn't in TMA Cloud, so it was downloaded to your computer.", None);
            return self.browser.save(request, bytes);
        }
        if request.save_as {
            // Taking it as saved would leave the document in TMA Cloud behind without a word.
            let ticket = self.ticket();
            answer(
                &self.answers,
                ticket.0,
                Picked::Failed("Save As isn't available here. Use Save, or export a copy.".into()),
            );
            return ticket;
        }
        if request.file_name.as_deref() != Some(self.name.as_str()) {
            page::notice(Tone::Info, "A copy was downloaded. The document in TMA Cloud was not changed.", None);
            return self.browser.save(request, bytes);
        }
        let ticket = self.ticket();
        with_store(|s| s.waiting.push_back(Save { ticket: ticket.0, bytes }));
        send_next();
        ticket
    }

    fn take_answer(&self, id: PickId) -> Option<Picked> {
        let ours = self.answers.lock().unwrap_or_else(PoisonError::into_inner).remove(&id.0);
        ours.or_else(|| self.browser.take_answer(id))
    }

    fn forget(&self, id: PickId) {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).remove(&id.0);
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
}
