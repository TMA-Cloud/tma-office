//! The document open from TMA Cloud. A save goes there, and the editor hears "saved" only once TMA
//! Cloud has it: until then the document counts as unsaved.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::autosave::Outcome;
use crate::page::{self, Tone};
use crate::{Access, Answer, Error, api, ask_name};

/// What a page knows about its kind of file.
#[derive(Clone, Copy)]
pub struct Format {
    /// Whether the editor can write a file of this name.
    pub can_write: fn(&str) -> bool,
    /// Whether freshly saved bytes open again, asked before they replace the stored file.
    pub opens_again: fn(&str, &[u8]) -> Result<(), String>,
}

/// What became of a save, told once to the ticket it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// TMA Cloud has it, under this name.
    Saved(String),
    Failed(String),
    /// The changes are not in TMA Cloud, by the person's own choice.
    Cancelled,
}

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
    format: Format,
    /// Why the document may only be read; a save makes a new file then.
    view_only: Option<String>,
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
    replies: HashMap<u64, Reply>,
    wake: Rc<dyn Fn()>,
}

thread_local! {
    /// The editors want their file service to be `Send`, which page handles aren't; the browser runs all
    /// of this on one thread.
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

fn with_store<T>(run: impl FnOnce(&mut Store) -> T) -> Option<T> {
    STORE.with(|s| s.borrow_mut().as_mut().map(run))
}

/// Takes charge of the document; `wake` has the editor look for news.
pub fn begin(access: Access, format: Format, view_only: Option<String>, wake: impl Fn() + 'static) {
    STORE.with(|s| {
        *s.borrow_mut() = Some(Store {
            access,
            format,
            view_only,
            waiting: VecDeque::new(),
            sending: false,
            in_front: false,
            by_itself: false,
            ended: None,
            told: false,
            save_as: false,
            lost: false,
            replies: HashMap::new(),
            wake: Rc::new(wake),
        });
    });
}

/// Whether a save has not been answered yet, so leaving the page must ask first.
pub fn saving() -> bool {
    with_store(|s| s.sending || !s.waiting.is_empty()).unwrap_or(false)
}

/// The TMA Cloud file that is open now: Save As goes on in the new one.
pub fn open_file() -> Option<Access> {
    with_store(|s| s.access.clone())
}

/// Why the document may only be read. Save As ends it: the new file is the person's own.
pub fn view_only() -> Option<String> {
    with_store(|s| s.view_only.clone()).flatten()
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

pub fn take_reply(ticket: u64) -> Option<Reply> {
    with_store(|s| s.replies.remove(&ticket)).flatten()
}

/// Someone else holds the lock now, so what is typed here can no longer replace the document.
pub(crate) fn lost(why: &str) {
    let first = with_store(|s| (!std::mem::replace(&mut s.lost, true)).then_some(s.access.may_create)).flatten();
    if let Some(may_create) = first {
        let text = format!("{why} Your changes can't be saved over theirs.");
        page::notice(Tone::Problem, &text, may_create.then(as_a_new_file));
    }
}

fn as_a_new_file() -> page::Action {
    let start = || {
        with_store(|s| s.save_as = true);
        wake();
    };
    ("Save as a new file", Rc::new(start))
}

/// Never called with the store borrowed: the editor may ask it something at once.
fn wake() {
    if let Some(wake) = with_store(|s| s.wake.clone()) {
        wake();
    }
}

enum Plan {
    /// It is no save of the open document, so the browser downloads it.
    Browser(&'static str),
    Replace,
    NewFile,
    Copy(String),
}

/// Takes a file the editor saves; `Err` gives it back for the browser to download.
pub fn offer(ticket: u64, name: Option<&str>, bytes: Vec<u8>, save_as: bool) -> Result<(), Vec<u8>> {
    let plan = with_store(|s| {
        let name = name.unwrap_or(&s.access.name);
        // Another document may carry the same name, so the name alone never picks the TMA Cloud file.
        let plan = if !s.in_front {
            Plan::Browser("This document isn't in TMA Cloud, so it was downloaded to your computer.")
        } else if save_as || s.view_only.is_some() {
            match s.access.may_create && (s.format.can_write)(name) {
                true => Plan::NewFile,
                false => Plan::Copy("A copy was downloaded. The document in TMA Cloud was not changed.".into()),
            }
        } else if name != s.access.name {
            Plan::Browser("A copy was downloaded. The document in TMA Cloud was not changed.")
        } else {
            Plan::Replace
        };
        (plan, name.to_owned())
    });
    let Some((plan, name)) = plan else { return Err(bytes) };
    match plan {
        Plan::Browser(why) => {
            page::notice(Tone::Info, why, None);
            return Err(bytes);
        }
        Plan::Replace => {
            with_store(|s| {
                let by_itself = s.by_itself;
                s.waiting.push_back(Save { ticket, bytes, new_name: None, by_itself });
            });
            send_next();
        }
        Plan::NewFile => save_as_new(ticket, bytes, &name),
        Plan::Copy(why) => {
            page::notice(Tone::Info, &why, None);
            download_copy(&name, &bytes);
            settle(ticket, Reply::Cancelled);
        }
    }
    Ok(())
}

/// Sends waiting saves until none is left.
fn send_next() {
    let next = with_store(|s| {
        if s.sending {
            return None;
        }
        let save = s.waiting.pop_front()?;
        s.sending = true;
        Some((s.access.clone(), s.format, save))
    })
    .flatten();
    let Some((access, format, save)) = next else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let started = web_time::Instant::now();
        let checked = (format.opens_again)(save.new_name.as_deref().unwrap_or(&access.name), &save.bytes);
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
            let reply = match &result {
                Ok(stored) => {
                    if stored.id == s.access.id {
                        // It may have been renamed meanwhile.
                        s.access.version = stored.version;
                    } else {
                        s.access = stored.clone();
                        s.view_only = None;
                    }
                    Reply::Saved(s.access.name.clone())
                }
                Err(e) => Reply::Failed(e.message.clone()),
            };
            s.replies.insert(save.ticket, reply);
            std::mem::replace(&mut s.told, outcome != Outcome::Saved)
        });
        wake();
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
        Some(name) => api::create(access, name, &save.bytes).await,
        None => {
            let version = api::replace(&access.id, &access.name, access.version, &save.bytes).await?;
            Ok(Access { version, ..access.clone() })
        }
    }
}

/// Save As made another file, which is the open one now: others may edit the first again.
fn went_on(from: &Access, to: &Access) {
    api::unlock_on_leave(&from.id);
    with_store(|s| s.lost = false);
    page::set_document(&to.id, &to.name);
    page::notice(Tone::Info, &format!("Saved to TMA Cloud as {}", to.name), None);
    let to = to.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = api::lock(&to.id, &to.user).await {
            log::warn!("the new file isn't locked yet: {}", e.message);
        }
    });
}

/// Asks what the new file is called, then saves it beside the open one.
fn save_as_new(ticket: u64, bytes: Vec<u8>, suggested: &str) {
    let (stem, extension) = suggested.rsplit_once('.').unwrap_or((suggested, ""));
    let (stem, extension) = (stem.to_owned(), extension.to_owned());
    wasm_bindgen_futures::spawn_local(async move {
        let full = |name: &str| {
            let given = name.rsplit_once('.').is_some_and(|(_, end)| end.eq_ignore_ascii_case(&extension));
            if given { name.to_owned() } else { format!("{name}.{extension}") }
        };
        match ask_name(&stem, &extension).await {
            Answer::Save(name) => {
                with_store(|s| {
                    s.waiting.push_back(Save { ticket, bytes, new_name: Some(full(&name)), by_itself: false });
                });
                send_next();
            }
            // Neither put the changes in TMA Cloud, so the document stays unsaved.
            Answer::Download => {
                download_copy(&full(&stem), &bytes);
                settle(ticket, Reply::Cancelled);
            }
            Answer::Cancel => settle(ticket, Reply::Cancelled),
        }
    });
}

fn settle(ticket: u64, reply: Reply) {
    with_store(|s| s.replies.insert(ticket, reply));
    wake();
}

pub fn download_copy(name: &str, bytes: &[u8]) {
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
        let result = api::rename(&id, &name).await;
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
