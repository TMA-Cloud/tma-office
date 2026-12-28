//! The document open from TMA Cloud. A save goes there, and the editor hears "saved" only once TMA
//! Cloud has it: until then the document counts as unsaved.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash as _, Hasher as _};
use std::rc::Rc;

use crate::autosave::Outcome;
use crate::page::{self, Tone};
use crate::plan::{Plan, Target};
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
    /// Why it hasn't. The editor may have closed the document meanwhile, so it gets the file back.
    Failed(String, Rc<Vec<u8>>),
    Cancelled(Rc<Vec<u8>>),
    /// It went to this computer instead, by the person's own choice, so the document stays unsaved.
    Copied,
    /// It was never meant for TMA Cloud, and went to this computer.
    Downloaded(String),
}

/// A file an editor saves.
pub struct Offer {
    pub ticket: u64,
    pub name: String,
    pub bytes: Vec<u8>,
    pub save_as: bool,
    /// Nobody asked for it, so only trouble is worth a notice.
    by_itself: bool,
}

impl Offer {
    pub fn new(ticket: u64, name: String, bytes: Vec<u8>, save_as: bool) -> Self {
        Self { ticket, name, bytes, save_as, by_itself: with_store(|s| s.by_itself).unwrap_or(false) }
    }
}

struct Save {
    ticket: u64,
    bytes: Rc<Vec<u8>>,
    /// The name of the new file to make; `None` replaces the open one.
    new_name: Option<String>,
    by_itself: bool,
}

/// Saves go one at a time: each names the version the one before it made.
struct Store {
    access: Access,
    format: Format,
    /// Why the document may only be read; a save makes a new file then.
    view_only: Option<String>,
    /// What an editor saved whose document isn't known yet; see [`offer_later`].
    offers: Vec<Offer>,
    waiting: VecDeque<Save>,
    sending: bool,
    /// The saves that got no answer since the last that did: TMA Cloud may have any of them nevertheless.
    unanswered: Vec<Mark>,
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
    /// Whether the last save failed without the editor having read it: it may still call the document saved.
    unheard: bool,
    wake: Rc<dyn Fn()>,
}

impl Store {
    fn answer(&mut self, ticket: u64, reply: Reply) {
        self.unheard = !matches!(reply, Reply::Saved(_) | Reply::Downloaded(_));
        self.replies.insert(ticket, reply);
    }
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
            offers: Vec::new(),
            waiting: VecDeque::new(),
            sending: false,
            unanswered: Vec::new(),
            by_itself: false,
            ended: None,
            told: false,
            save_as: false,
            lost: false,
            replies: HashMap::new(),
            unheard: false,
            wake: Rc::new(wake),
        });
    });
}

/// Whether a save has not been answered yet.
pub fn saving() -> bool {
    with_store(|s| s.sending || !s.waiting.is_empty()).unwrap_or(false)
}

/// Whether leaving the page would lose a save, whatever the editor says: it reads an answer only when it draws,
/// which a hidden tab doesn't.
pub fn unconfirmed() -> bool {
    saving() || with_store(|s| s.unheard).unwrap_or(false)
}

/// The TMA Cloud file that is open now: Save As goes on in the new one.
pub fn open_file() -> Option<Access> {
    with_store(|s| s.access.clone())
}

/// Why the document may only be read. Save As ends it: the new file is the person's own.
pub fn view_only() -> Option<String> {
    with_store(|s| s.view_only.clone()).flatten()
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
    with_store(|s| {
        let reply = s.replies.remove(&ticket)?;
        s.unheard = false;
        Some(reply)
    })
    .flatten()
}

/// Someone else holds the lock now, so what is typed here can no longer replace the document.
pub(crate) fn lost(why: &str) {
    let first = with_store(|s| (!std::mem::replace(&mut s.lost, true)).then_some(s.access.may_create)).flatten();
    if let Some(may_create) = first {
        let text = format!("{why} Your changes can't be saved over theirs.");
        page::notice(Tone::Problem, &text, may_create.then(as_a_new_file));
    }
}

/// Save As was asked for while another document covers TMA Cloud's, and an editor saves the one in front.
pub fn covered() {
    if let Some(name) = with_store(|s| s.access.name.clone()) {
        page::notice(Tone::Problem, &format!("Go back to {name} first."), Some(as_a_new_file()));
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

/// Keeps a save of an editor that can't say which document it is for until [`take_offers`], when the editor
/// has shown it.
pub fn offer_later(offer: Offer) {
    with_store(|s| s.offers.push(offer));
}

pub fn take_offers() -> Vec<Offer> {
    with_store(|s| std::mem::take(&mut s.offers)).unwrap_or_default()
}

/// Takes a save of TMA Cloud's document, never of another one open beside it.
pub fn offer(offer: Offer) {
    let Offer { ticket, name, bytes, save_as, by_itself } = offer;
    let plan = with_store(|s| {
        let Access { name: open, may_create, .. } = &s.access;
        let target = Target {
            name: open,
            view_only: s.view_only.is_some(),
            may_create: *may_create,
            can_write: s.format.can_write,
        };
        target.plan(&name, save_as)
    });
    let Some(plan) = plan else { return };
    match plan {
        Plan::Replace => {
            with_store(|s| s.waiting.push_back(Save { ticket, bytes: Rc::new(bytes), new_name: None, by_itself }));
            send_next();
        }
        Plan::NewFile => save_as_new(ticket, Rc::new(bytes), &name),
        Plan::Copy | Plan::Export => {
            page::notice(Tone::Info, "A copy was downloaded. The document in TMA Cloud was not changed.", None);
            download_copy(&name, &bytes);
            settle(ticket, if plan == Plan::Copy { Reply::Copied } else { Reply::Downloaded(name) });
        }
    }
}

/// Takes a save of a document that was started or opened beside TMA Cloud's.
pub fn download_other(offer: Offer) {
    page::notice(Tone::Info, "This document isn't in TMA Cloud, so it was downloaded to your computer.", None);
    download_copy(&offer.name, &offer.bytes);
    settle(offer.ticket, Reply::Downloaded(offer.name));
}

/// Sends waiting saves until none is left.
fn send_next() {
    let next = with_store(|s| {
        if s.sending {
            return None;
        }
        let save = s.waiting.pop_front()?;
        s.sending = true;
        Some((s.access.clone(), s.format, save, s.unanswered.clone()))
    })
    .flatten();
    let Some((access, format, save, before)) = next else { return };
    wasm_bindgen_futures::spawn_local(async move {
        let started = web_time::Instant::now();
        let checked = (format.opens_again)(save.new_name.as_deref().unwrap_or(&access.name), &save.bytes);
        let took = started.elapsed().as_secs_f64() * 1000.0;
        let mut sent = false;
        let result = match checked {
            Ok(()) => store(&access, &save, &before, &mut sent).await,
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
            match &result {
                Err(e) if sent && e.unanswered() => s.unanswered.push(mark(&save.bytes)),
                Err(_) => {}
                Ok(_) => s.unanswered.clear(),
            }
            // A new file that was refused says nothing about saving the open one.
            if save.new_name.is_none() || result.is_ok() {
                s.ended = Some((outcome, took));
            }
            let reply = match &result {
                Ok(stored) => {
                    if stored.id == s.access.id {
                        // It may have been renamed meanwhile.
                        s.access.version = stored.version;
                    } else {
                        s.access = stored.clone();
                        if stored.may_edit {
                            s.view_only = None;
                        }
                    }
                    Reply::Saved(s.access.name.clone())
                }
                Err(e) => Reply::Failed(e.message.clone(), save.bytes.clone()),
            };
            s.answer(save.ticket, reply);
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

/// What tells the bytes of one save from another's, without keeping them all.
type Mark = (usize, u64);

fn mark(bytes: &[u8]) -> Mark {
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    (bytes.len(), hasher.finish())
}

/// `before` are the saves before this one that got no answer; `sent` becomes whether this one went out to
/// replace the file.
async fn store(access: &Access, save: &Save, before: &[Mark], sent: &mut bool) -> Result<Access, Error> {
    if let Some(name) = &save.new_name {
        return api::create(access, name, &save.bytes).await;
    }
    *sent = true;
    let version = match api::replace(&access.id, &access.name, access.version, &save.bytes).await {
        Err(e) if e.is_conflict() => match own_version(access, &save.bytes, before).await {
            Some(Own::This(version)) => version,
            Some(Own::Before(version)) => api::replace(&access.id, &access.name, version, &save.bytes).await?,
            None => return Err(e),
        },
        answered => answered?,
    };
    Ok(Access { version, ..access.clone() })
}

/// A newer version that is no conflict, since this page made it.
enum Own {
    /// By this save: a browser repeats a request by itself when its answer got lost.
    This(i64),
    Before(i64),
}

async fn own_version(access: &Access, this: &[u8], before: &[Mark]) -> Option<Own> {
    let now = api::version(&access.id).await.ok()?;
    if now == access.version || !access.may_download {
        return None;
    }
    let stored = api::download(&access.id).await.ok()?;
    if stored == this {
        return Some(Own::This(now));
    }
    before.contains(&mark(&stored)).then_some(Own::Before(now))
}

/// Save As made another file, which is the open one now: others may edit the first again.
fn went_on(from: &Access, to: &Access) {
    api::unlock_on_leave(&from.id);
    with_store(|s| s.lost = false);
    page::set_document(&to.id, &to.name);
    page::notice(Tone::Info, &format!("Saved to TMA Cloud as {}", to.name), None);
    if !to.may_edit {
        return;
    }
    let to = to.clone();
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = api::lock(&to.id, &to.user).await {
            log::warn!("the new file isn't locked yet: {}", e.message);
        }
    });
}

/// Asks what the new file is called, then saves it beside the open one.
fn save_as_new(ticket: u64, bytes: Rc<Vec<u8>>, suggested: &str) {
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
            Answer::Download(name) => {
                download_copy(&full(if name.is_empty() { &stem } else { &name }), &bytes);
                settle(ticket, Reply::Copied);
            }
            Answer::Cancel => settle(ticket, Reply::Cancelled(bytes)),
        }
    });
}

fn settle(ticket: u64, reply: Reply) {
    with_store(|s| s.answer(ticket, reply));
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

fn refused(access: &Access, error: &Error, bytes: Rc<Vec<u8>>) {
    let text = format!("Not saved. {} Your changes are still open here.", sentence(error));
    let action = if error.is_conflict() && access.may_create {
        as_a_new_file()
    } else {
        let name = access.name.clone();
        ("Download my copy", Rc::new(move || download_copy(&name, &bytes)) as Rc<dyn Fn()>)
    };
    page::notice(Tone::Problem, &text, Some(action));
}
