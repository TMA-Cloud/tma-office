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
use tma_host::{Access, Answer, Error};

use crate::autosave::Outcome;

type Answers = Arc<Mutex<HashMap<u64, Picked>>>;

struct Save {
    ticket: u64,
    bytes: Vec<u8>,
    /// The name of the new file to make; `None` replaces the open one.
    new_name: Option<String>,
    /// Nobody asked for it, so only trouble is worth a notice.
    by_itself: bool,
}

/// Saves go one at a time: each names the version the one before it made.
struct Store {
    access: Access,
    waiting: VecDeque<Save>,
    sending: bool,
    /// Whether the document in front is the one opened from TMA Cloud, not one started beside it.
    in_front: bool,
    /// Whether the save being made is one nobody asked for.
    by_itself: bool,
    /// How the last save ended and how many milliseconds checking it took, until the editor reads it.
    ended: Option<(Outcome, f64)>,
    /// Whether the person was told that TMA Cloud can't be reached.
    told: bool,
    /// Whether they asked for a new file after a save was refused.
    save_as: bool,
    /// Whether the lost lock was reported: it is asked for every few seconds.
    lost: bool,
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

/// The TMA Cloud file that is open now: Save As goes on in the new one.
pub fn open_file() -> Option<Access> {
    with_store(|s| s.access.clone())
}

/// Tells the store whether the document in front is the one TMA Cloud has.
pub fn set_in_front(ours: bool) {
    with_store(|s| s.in_front = ours);
}

/// Runs `save` as one nobody asked for.
pub fn by_itself<T>(save: impl FnOnce() -> T) -> T {
    with_store(|s| s.by_itself = true);
    let done = save();
    with_store(|s| s.by_itself = false);
    done
}

/// How the last save ended, once.
pub fn take_ended() -> Option<(Outcome, f64)> {
    with_store(|s| s.ended.take()).flatten()
}

/// Whether to start Save As, once: a notice offered it.
pub fn take_save_as() -> bool {
    with_store(|s| std::mem::take(&mut s.save_as)).unwrap_or(false)
}

/// Someone else holds the lock now, so what is typed here can no longer replace the document.
pub fn lost(why: &str) {
    let first = with_store(|s| (!std::mem::replace(&mut s.lost, true)).then_some(s.access.may_create)).flatten();
    if let Some(may_create) = first {
        let text = format!("{why} Your changes can't be saved over theirs.");
        page::notice(Tone::Problem, &text, may_create.then(as_a_new_file));
    }
}

fn as_a_new_file() -> page::Action {
    let start = || {
        with_store(|s| {
            s.save_as = true;
            (s.wake)();
        });
    };
    ("Save as a new file", Rc::new(start))
}

pub struct CloudFiles {
    browser: Arc<BrowserFiles>,
    answers: Answers,
}

impl CloudFiles {
    pub fn new(browser: Arc<BrowserFiles>, access: Access, wake: impl Fn() + 'static) -> Self {
        let answers = Answers::default();
        STORE.with(|s| {
            *s.borrow_mut() = Some(Store {
                access,
                waiting: VecDeque::new(),
                sending: false,
                in_front: false,
                by_itself: false,
                ended: None,
                told: false,
                save_as: false,
                lost: false,
                answers: answers.clone(),
                wake: Box::new(wake),
            });
        });
        Self { browser, answers }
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
        let started = web_time::Instant::now();
        let checked = word_check::opens_again(&save.bytes);
        let took = started.elapsed().as_secs_f64() * 1000.0;
        let result = match checked {
            Ok(()) => store(&access, &save).await,
            Err(e) => Err(Error {
                status: Some(422),
                message: format!("The saved file was damaged, so it was not sent. ({e})"),
            }),
        };
        let outcome = match &result {
            Ok(_) => Outcome::Saved,
            Err(e) if e.may_pass() => Outcome::Unreachable,
            Err(_) => Outcome::Refused,
        };
        let told = with_store(|s| {
            s.sending = false;
            s.ended = Some((outcome, took));
            let picked = match &result {
                Ok(stored) => {
                    if stored.id == s.access.id {
                        // It may have been renamed meanwhile.
                        s.access.version = stored.version;
                    } else {
                        s.access = stored.clone();
                    }
                    Picked::Saved { path: s.access.name.clone().into(), file_type: None }
                }
                Err(e) => Picked::Failed(e.message.clone()),
            };
            answer(&s.answers, save.ticket, picked);
            (s.wake)();
            std::mem::replace(&mut s.told, outcome != Outcome::Saved)
        });
        match result {
            Ok(stored) if stored.id != access.id => went_on(&access, &stored),
            Ok(_) if save.by_itself && told != Some(true) => {}
            Ok(_) => page::notice(Tone::Info, "Saved to TMA Cloud", None),
            Err(_) if save.by_itself && outcome == Outcome::Unreachable && told == Some(true) => {}
            Err(e) => refused(&access, &e, save.bytes),
        }
        send_next();
    });
}

async fn store(access: &Access, save: &Save) -> Result<Access, Error> {
    match &save.new_name {
        Some(name) => tma_host::create(access, name, &save.bytes).await,
        None => {
            let version = tma_host::replace(&access.id, &access.name, access.version, &save.bytes).await?;
            Ok(Access { version, ..access.clone() })
        }
    }
}

/// Save As made another file, which is the open one now: others may edit the first again.
fn went_on(from: &Access, to: &Access) {
    tma_host::unlock_on_leave(&from.id);
    with_store(|s| s.lost = false);
    page::set_document(&to.id, &to.name);
    page::notice(Tone::Info, &format!("Saved to TMA Cloud as {}", to.name), None);
    let to = to.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = tma_host::lock(&to.id, &to.user).await {
            log::warn!("the new file isn't locked yet: {}", e.message);
        }
    });
}

/// Asks what the new file is called, then saves it beside the open one.
fn save_as(ticket: u64, bytes: Vec<u8>, suggested: &str) {
    let (stem, extension) = suggested.rsplit_once('.').unwrap_or((suggested, "docx"));
    let (stem, extension) = (stem.to_owned(), extension.to_owned());
    wasm_bindgen_futures::spawn_local(async move {
        let full = |name: &str| {
            let given = name.rsplit_once('.').is_some_and(|(_, end)| end.eq_ignore_ascii_case(&extension));
            if given { name.to_owned() } else { format!("{name}.{extension}") }
        };
        match tma_host::ask_name(&stem, &extension).await {
            Answer::Save(name) => {
                with_store(|s| {
                    s.waiting.push_back(Save { ticket, bytes, new_name: Some(full(&name)), by_itself: false })
                });
                send_next();
            }
            // Neither put the changes in TMA Cloud, so the document stays unsaved.
            Answer::Download => {
                download_copy(&full(&stem), &bytes);
                settle(ticket, Picked::Cancelled);
            }
            Answer::Cancel => settle(ticket, Picked::Cancelled),
        }
    });
}

fn settle(ticket: u64, picked: Picked) {
    with_store(|s| {
        answer(&s.answers, ticket, picked);
        (s.wake)();
    });
}

fn download_copy(name: &str, bytes: &[u8]) {
    if let Err(e) = page::save_to_computer(name, bytes) {
        log::error!("couldn't download the copy: {e:?}");
    }
}

/// Renames the file in TMA Cloud after the editor renamed its document; `undo` gets the old name back
/// when that failed.
pub fn rename(name: String, undo: impl FnOnce(String) + 'static) {
    // At once, so a save meanwhile still knows its file.
    let Some((id, old)) = with_store(|s| (s.access.id.clone(), std::mem::replace(&mut s.access.name, name.clone())))
    else {
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        let result = tma_host::rename(&id, &name).await;
        let named = result.as_ref().unwrap_or(&old);
        with_store(|s| {
            if s.access.id == id {
                s.access.name.clone_from(named);
                page::set_document(&id, named);
            }
        });
        if let Err(e) = &result {
            page::notice(Tone::Problem, &format!("Not renamed. {}", sentence(e)), None);
            undo(old);
        }
    });
}

/// TMA Cloud's own messages end without a full stop.
fn sentence(error: &Error) -> String {
    format!("{}.", error.message.trim_end_matches('.'))
}

fn refused(access: &Access, error: &Error, bytes: Vec<u8>) {
    let text = format!("Not saved. {} Your changes are still open here.", sentence(error));
    let action = if error.is_conflict() && access.may_create {
        as_a_new_file()
    } else {
        let name = access.name.clone();
        ("Download my copy", Rc::new(move || download_copy(&name, &bytes)) as Rc<dyn Fn()>)
    };
    page::notice(Tone::Problem, &text, Some(action));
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
        let Some(access) = open_file() else { return self.browser.save(request, bytes) };
        let name = request.file_name.clone().unwrap_or_else(|| access.name.clone());
        let ticket = self.ticket();
        if request.save_as {
            if access.may_create && word_check::is_word(&name) {
                save_as(ticket.0, bytes, &name);
            } else {
                page::notice(Tone::Info, "A copy was downloaded. The document in TMA Cloud was not changed.", None);
                download_copy(&name, &bytes);
                answer(&self.answers, ticket.0, Picked::Cancelled);
            }
            return ticket;
        }
        if name != access.name {
            page::notice(Tone::Info, "A copy was downloaded. The document in TMA Cloud was not changed.", None);
            self.browser.forget(ticket);
            return self.browser.save(request, bytes);
        }
        with_store(|s| {
            let save = Save { ticket: ticket.0, bytes, new_name: None, by_itself: s.by_itself };
            s.waiting.push_back(save);
        });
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
