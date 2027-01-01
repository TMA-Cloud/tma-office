use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use tma_host::Access;
use tma_host::autosave::{Autosave, Outcome};
use tma_host::browser;
use tma_host::page::{self, Tone};
use tma_host::store::{self, Format};
use wasm_bindgen::JsCast as _;

use crate::keys::{HeldWithCmd, Press};
use crate::theme::CloudTheme;
use crate::turns::Turns;

/// Where this browser keeps whether AutoSave is off.
const AUTOSAVE: &str = "autosave";

/// One ArtCraft editor with the document from TMA Cloud open in it.
pub trait Editor: 'static {
    /// The letters it has a shortcut for with Ctrl or Cmd that a browser has one for too.
    const SHORTCUTS: &'static str;

    /// The name the editor has for TMA Cloud's document, while that one is in front.
    fn in_front(&mut self) -> Option<String>;
    /// Whether the save it just made is of TMA Cloud's document. Asked when the editor has shown that one.
    fn saved_ours(&mut self, _name: &str, _save_as: bool) -> bool {
        self.in_front().is_some()
    }
    /// Gives TMA Cloud's document back the name it had.
    fn set_name(&mut self, name: &str);
    /// Whether TMA Cloud's document is in front and has changes no save has confirmed.
    fn unsaved(&self) -> bool;
    /// Whether the person began to change the document, for one that may only be read.
    fn touched(&self) -> bool {
        self.unsaved()
    }
    /// Whether any document has unsaved changes, so leaving the page must ask.
    fn dirty(&self) -> bool;
    /// Whether AutoSave makes sense for it.
    fn saves_by_itself(&self) -> bool {
        true
    }
    /// Whether it shows the AutoSave switch. Without one, AutoSave is on.
    fn has_switch(&self) -> bool {
        true
    }
    /// Hands the document to the store. The editor itself says why it can't.
    fn save(&mut self, ctx: &egui::Context) -> Result<(), String>;
    fn save_as(&mut self, ctx: &egui::Context) -> Result<(), String>;
    /// Takes back every change since the document was opened.
    fn revert(&mut self);
    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput);
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame);
    /// Draws the editor; `autosave` is the state of its AutoSave switch, `None` where it has no meaning.
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, autosave: Option<&mut bool>);
}

/// A wake that asks for a frame; callable from any task.
pub fn waker(ctx: &egui::Context) -> impl Fn() + Send + Sync + Clone + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// The document from TMA Cloud and what this browser may do with it.
pub struct Document {
    pub access: Access,
    pub format: Format,
    /// Why it may only be read, as a sentence.
    pub view_only: Option<String>,
}

/// Starts the editor `build` makes on the page's canvas, and says so on the page when it can't.
pub async fn open<E: Editor>(
    document: Document,
    options: eframe::WebOptions,
    build: impl FnOnce(&eframe::CreationContext<'_>) -> Result<E, String> + 'static,
) {
    let id = document.access.id.clone();
    let locked = document.view_only.is_none();
    page::set_document(&id, &document.access.name);
    if let Err(e) = start(document, options, build).await {
        if locked {
            tma_host::unlock_on_leave(&id);
        }
        return page::fail(&format!("The editor couldn't start. It needs a browser with WebGPU or WebGL2. ({e})"));
    }
    tma_host::keep_lock();
    page::ready();
    if let Some(why) = store::view_only() {
        page::notice(Tone::Info, &format!("View only. {why}"), None);
    }
}

async fn start<E: Editor>(
    document: Document,
    options: eframe::WebOptions,
    build: impl FnOnce(&eframe::CreationContext<'_>) -> Result<E, String> + 'static,
) -> Result<(), String> {
    let canvas = page::document()
        .and_then(|d| d.get_element_by_id("editor"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("the page has no canvas")?;
    let dirty = Rc::new(Cell::new(false));
    ask_before_leaving(dirty.clone());
    let runner = eframe::WebRunner::new();
    let shell = move |cc: &eframe::CreationContext<'_>| {
        let name = document.access.name.clone();
        store::begin(document.access, document.format, document.view_only, waker(&cc.egui_ctx));
        let editor = build(cc)?;
        share_keys(cc.egui_ctx.os().is_mac(), E::SHORTCUTS);
        let on = !editor.has_switch() || page::setting(AUTOSAVE).as_deref() != Some("off");
        Ok(Box::new(Shell {
            editor,
            dirty,
            name,
            old_name: Rc::default(),
            autosave: Autosave::new(on),
            ctx: cc.egui_ctx.clone(),
            started: web_time::Instant::now(),
            theme: CloudTheme::default(),
            held: HeldWithCmd::default(),
            turns: Turns::default(),
        }) as Box<dyn eframe::App>)
    };
    runner.start(canvas, options, Box::new(shell)).await.map_err(|e| format!("{e:?}"))?;
    say_when_it_stops(runner.clone());
    save_when_hidden::<E>(runner);
    Ok(())
}

/// After a crash the editor stays on the page as it was, but does nothing any more.
fn say_when_it_stops(runner: eframe::WebRunner) {
    let told = Cell::new(false);
    page::every(1_000, move || {
        if runner.has_panicked() && !told.replace(true) {
            let again: Rc<dyn Fn()> = Rc::new(page::reload);
            page::notice(
                Tone::Problem,
                "The editor stopped working. What you changed after the last save is lost.",
                Some(("Open it again", again)),
            );
        }
    });
}

/// A hidden tab draws no frames, so the save that waits for a pause would never come.
fn save_when_hidden<E: Editor>(runner: eframe::WebRunner) {
    let Some(document) = page::document() else { return };
    page::listen(&document, "visibilitychange", move |_| {
        if page::hidden()
            && let Some(mut shell) = runner.app_mut::<Shell<E>>()
            && shell.autosave.on_leaving(shell.unsaved())
        {
            shell.save();
        }
    });
}

/// Unsaved changes, or a save TMA Cloud hasn't confirmed, make the browser ask first.
fn ask_before_leaving(dirty: Rc<Cell<bool>>) {
    page::on_window("beforeunload", move |event| {
        if dirty.get() || store::unconfirmed() {
            event.prevent_default();
            if let Ok(event) = event.dyn_into::<web_sys::BeforeUnloadEvent>() {
                event.set_return_value("unsaved changes");
            }
        }
    });
}

/// Hears every key before the editor and the browser do. `letters` are the editor's [`Editor::SHORTCUTS`].
fn share_keys(mac: bool, letters: &'static str) {
    page::before("keydown", move |event| {
        let Some(event) = event.dyn_ref::<web_sys::KeyboardEvent>() else { return };
        let target = event.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        if !target.is_some_and(|t| t.matches("#editor, #editor + input").unwrap_or(false)) {
            return;
        }
        let (key, code) = (event.key(), event.code());
        let command = event.ctrl_key() || event.meta_key();
        let press = Press { key: &key, code: &code, command, option: event.alt_key(), shift: event.shift_key() };
        if press.is_only_ours(letters) {
            event.prevent_default();
        }
        if mac && press.types_with_option() {
            // The letter itself still comes, as text.
            event.stop_propagation();
        }
    });
}

struct Shell<E> {
    editor: E,
    dirty: Rc<Cell<bool>>,
    /// The name the editor last had for TMA Cloud's document.
    name: String,
    /// The name to go back to after TMA Cloud refused a new one.
    old_name: Rc<Cell<Option<String>>>,
    autosave: Autosave,
    ctx: egui::Context,
    started: web_time::Instant,
    theme: CloudTheme,
    held: HeldWithCmd,
    turns: Turns,
}

impl<E: Editor> Shell<E> {
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    /// Whether AutoSave has something to save, with no save under way.
    fn unsaved(&self) -> bool {
        store::view_only().is_none() && self.editor.saves_by_itself() && self.editor.unsaved() && !store::saving()
    }

    fn follow_document(&mut self, ctx: &egui::Context) {
        let named = self.editor.in_front();
        let in_front = named.is_some();
        if let Some(named) = named.filter(|named| *named != self.name) {
            self.name = named;
            // After Save As the store has the new name first; otherwise the person renamed it here.
            if store::open_file().is_some_and(|open| open.name != self.name) {
                self.rename(ctx);
            }
        }
        if in_front && let Some(old) = self.old_name.take() {
            self.editor.set_name(&old);
            self.name = old;
        }
    }

    fn rename(&self, ctx: &egui::Context) {
        let (old_name, wake) = (self.old_name.clone(), waker(ctx));
        let back = move |old| {
            old_name.set(Some(old));
            wake();
        };
        match (store::view_only(), store::open_file()) {
            (Some(_), Some(open)) => back(open.name),
            _ => store::rename(self.name.clone(), back),
        }
    }

    fn save(&mut self) {
        let before = self.now();
        let saved = store::by_itself(|| self.editor.save(&self.ctx));
        self.hand_over();
        let after = self.now();
        self.autosave.started(after, after - before);
        if let Err(e) = saved {
            page::notice(Tone::Problem, &format!("Not saved. {e}"), None);
            self.autosave.ended(Outcome::Refused, 0.0);
        }
    }

    /// Passes on what the editor saved, now that it shows which document that was.
    fn hand_over(&mut self) {
        for offer in store::take_offers() {
            if self.editor.saved_ours(&offer.name, offer.save_as) {
                store::offer(offer);
            } else {
                store::download_other(offer);
            }
        }
    }

    fn save_as(&mut self, ctx: &egui::Context) {
        if self.editor.in_front().is_none() {
            return store::covered();
        }
        if let Err(e) = self.editor.save_as(ctx) {
            log::warn!("Save As didn't start: {e}");
        }
        self.hand_over();
    }

    /// Links in a document open here, since eframe would let the new page change this one.
    fn open_links(ctx: &egui::Context) {
        ctx.output_mut(|output| {
            output.commands.retain(|command| match command {
                egui::OutputCommand::OpenUrl(link) => {
                    browser::open_link(&link.url);
                    false
                }
                _ => true,
            });
        });
    }

    fn save_when_due(&mut self, ctx: &egui::Context) {
        if let Some((outcome, took)) = store::take_ended() {
            self.autosave.ended(outcome, took);
        }
        match self.autosave.due_in(self.now(), self.unsaved()) {
            Some(0.0) => self.save(),
            Some(wait) => ctx.request_repaint_after(Duration::from_secs_f64(wait / 1000.0)),
            None => {}
        }
    }

    /// The editors have no read-only state, so a change to a view-only document is taken back.
    fn keep_view_only(&mut self, ctx: &egui::Context) {
        if let Some(why) = store::view_only().filter(|_| self.editor.touched()) {
            self.editor.revert();
            page::notice(Tone::Info, &format!("View only. {why}"), None);
            ctx.request_repaint();
        }
    }
}

/// Whether an event may change the document; a composed letter is one until it is finished.
pub fn edits(event: &egui::Event) -> bool {
    !matches!(
        event,
        egui::Event::PointerMoved(_)
            | egui::Event::MouseMoved(_)
            | egui::Event::PointerGone
            | egui::Event::MouseWheel { .. }
    )
}

impl<E: Editor> eframe::App for Shell<E> {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.follow_document(ctx);
        self.editor.logic(ctx, frame);
        self.hand_over();
        self.keep_view_only(ctx);
        self.save_when_due(ctx);
        if store::take_save_as() {
            self.save_as(ctx);
        }
        Self::open_links(ctx);
        self.dirty.set(self.editor.dirty());
        if self.turns.waiting() {
            ctx.request_repaint();
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // A document dropped here would take the place of the open one, under its name.
        raw.dropped_files.clear();
        let chosen = page::chosen_dark().map(|dark| if dark { egui::Theme::Dark } else { egui::Theme::Light });
        self.theme.follow(chosen, raw);
        if ctx.os().is_mac() {
            self.held.let_go(&mut raw.events);
        }
        self.turns.take_one(&mut raw.events);
        if raw.events.iter().any(edits) {
            self.autosave.input(self.now());
        }
        self.editor.input(ctx, raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.follow_document(&ctx);
        let mut on = self.autosave.on;
        self.editor.ui(ui, frame, store::view_only().is_none().then_some(&mut on));
        if let Some(open) = store::open_file() {
            page::set_title(&open.name);
        }
        if on != self.autosave.on {
            self.autosave.switch(on);
            page::set_setting(AUTOSAVE, if on { "on" } else { "off" });
        }
        self.hand_over();
        self.keep_view_only(&ctx);
        self.follow_document(&ctx);
        Self::open_links(&ctx);
        self.dirty.set(self.editor.dirty());
    }
}
