//! Starts WordCraft's editor on the page's canvas. The order of the setup follows WordCraft's own
//! web page (apps/wordcraft-web, MIT OR Apache-2.0).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use craft::host::{Host, Wake};
use craft::platform::appearance::SystemReader;
use craft::platform::browser_files::BrowserFiles;
use craft::platform::clipboard::{Clipboard, ClipboardError, EventClipboard, Flavor, TEXT};
use craft::platform::open::{DroppedFile, FileIntake};
use craft::print::spool::Spool;
use craft::settings::{LocalStorageFiles, Location, OpenOptions, SettingsStore, SharedSettings};
use craft::ui::InstallSpec;
use craft::ui::runtime::inspect;
use craft::ui::shell::embed;
use craft::window::system::NoWindows;
use serde_json::json;
use tma_host::{Access, page};
use wasm_bindgen::JsCast as _;
use wordcraft_engine::Session;
use wordcraft_ui_egui::prefs::Prefs;
use wordcraft_ui_egui::{Services, WordApp};

use crate::autosave::{Autosave, Outcome};
use crate::files::{self, CloudFiles};
use crate::fonts::{self, Fonts};
use crate::spelling::Spelling;
use crate::switch;
use crate::theme::CloudTheme;

/// Where this browser keeps whether AutoSave is off.
const AUTOSAVE: &str = "autosave";

/// Largest stored settings value read back.
const MAX_SETTINGS: usize = 4 << 20;

pub async fn start(access: Access, bytes: Vec<u8>, fonts: Vec<(&'static str, Vec<u8>)>) -> Result<(), String> {
    let canvas = page::document()
        .and_then(|d| d.get_element_by_id("editor"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("the page has no canvas")?;
    let dirty = Rc::new(Cell::new(false));
    ask_before_leaving(dirty.clone());
    let runner = eframe::WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| {
                let shell = build(&cc.egui_ctx, access, bytes, dirty);
                fonts::show_in_interface(&cc.egui_ctx, fonts);
                Ok(Box::new(shell))
            }),
        )
        .await
        .map_err(|e| format!("{e:?}"))?;
    save_when_hidden(runner);
    page::ready();
    Ok(())
}

/// A hidden tab draws no frames, so the save that waits for a pause would never come.
fn save_when_hidden(runner: eframe::WebRunner) {
    let Some(document) = page::document() else { return };
    page::listen(&document, "visibilitychange", move |_| {
        if page::hidden()
            && let Some(mut shell) = runner.app_mut::<Shell>()
            && shell.autosave.on_leaving(shell.unsaved())
        {
            shell.save();
        }
    });
}

fn build(ctx: &egui::Context, access: Access, bytes: Vec<u8>, dirty: Rc<Cell<bool>>) -> Shell {
    let options = OpenOptions::new(Location::Dir("tma-office-word".into()))
        .files(Arc::new(LocalStorageFiles::new(MAX_SETTINGS)))
        .debounce(Duration::ZERO);
    let (store, report) = SettingsStore::<Prefs>::open_with(options);
    if report.has_problems() {
        log::warn!("settings: {report:?}");
    }
    let settings = SharedSettings::new(store);
    // A link to ArtCraft's own community has no place in TMA Cloud.
    settings.lock().update(|prefs| prefs.show_discord = false);
    let lang = wordcraft_ui_egui::i18n::Lang::from_pref(&settings.lock().get().language);

    let (frames, copies) = (ctx.clone(), ctx.clone());
    let clipboard =
        EventClipboard::new(move || frames.cumulative_frame_nr(), move |flavors| copy_out(&copies, flavors))
            .with_wake(waker(ctx));
    let spec = InstallSpec::new(craft::host::target::ShellInfo::current(), Arc::new(NoWindows))
        .app_id("wordcraft")
        .system(SystemReader::start(waker(ctx)))
        .clipboard(Clipboard::new(clipboard));
    if let Err(e) = embed::install(ctx, spec, &wordcraft_ui_egui::ui_fonts(lang)) {
        log::error!("the editor's interface didn't install: {e:?}");
    }

    fonts::list_built_in();
    let (author, name) = (access.author.clone(), access.name.clone());
    let file = DroppedFile { path: None, name: access.name.clone(), bytes: Some(Arc::from(bytes)), handle: None };
    let cloud = CloudFiles::new(Arc::new(BrowserFiles::new(waker(ctx))), access, waker(ctx));
    let host = Arc::new(
        Host::builder(wordcraft_ui_egui::APP)
            .i18n(wordcraft_ui_egui::i18n::catalogs())
            .files(Arc::new(cloud))
            .settings(Arc::new(settings.clone()))
            .lang(lang.craft_lang())
            .build(),
    );
    let (intake, sender) = FileIntake::new(Wake::new(waker(ctx)));
    let services = Services {
        print: Some(Spool::new(host.jobs_shared().clone())),
        intake: Some(intake),
        on_dirty: Some(Box::new(move |d| dirty.set(d))),
        ..Default::default()
    };
    let mut session = Session::new(wordcraft_engine::doc::Document::new());
    session.system_region = wordcraft_ui_egui::i18n::system_region();
    let mut app = WordApp::new(session, services).with_host(host).with_settings(settings.clone());
    // WordCraft's own writes to files on the computer.
    app.autosave = false;
    let autosave = Autosave::new(page::setting(AUTOSAVE).as_deref() != Some("off"));
    app.session.author = author;
    sender.dropped(vec![file]);
    Shell {
        app,
        settings,
        name,
        ours: None,
        old_name: Rc::default(),
        autosave,
        started: web_time::Instant::now(),
        fonts: Fonts::default(),
        spelling: Spelling::default(),
        theme: CloudTheme::default(),
    }
}

/// A wake that asks for a frame; callable from any task.
fn waker(ctx: &egui::Context) -> impl Fn() + Send + Sync + Clone + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

/// eframe's text copy is the browser's only clipboard write.
fn copy_out(ctx: &egui::Context, flavors: &[Flavor]) -> Result<usize, ClipboardError> {
    let (index, text) = flavors.iter().enumerate().find(|(_, f)| f.mime == TEXT).ok_or(ClipboardError::NoFormat)?;
    ctx.copy_text(String::from_utf8_lossy(&text.data).into_owned());
    Ok(index)
}

/// Unsaved changes, or a save TMA Cloud hasn't confirmed, make the browser ask first.
fn ask_before_leaving(dirty: Rc<Cell<bool>>) {
    page::on_window("beforeunload", move |event| {
        if dirty.get() || files::saving() {
            event.prevent_default();
            if let Ok(event) = event.dyn_into::<web_sys::BeforeUnloadEvent>() {
                event.set_return_value("unsaved changes");
            }
        }
    });
}

struct Shell {
    app: WordApp,
    settings: SharedSettings<Prefs>,
    /// The name the editor last had for the TMA Cloud document, and its id there once it is open.
    name: String,
    ours: Option<u64>,
    /// The name to go back to after TMA Cloud refused a new one.
    old_name: Rc<Cell<Option<String>>>,
    autosave: Autosave,
    started: web_time::Instant,
    fonts: Fonts,
    spelling: Spelling,
    theme: CloudTheme,
}

impl Shell {
    fn follow_document(&mut self, ctx: &egui::Context) {
        let session = &self.app.session;
        let named = session.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str());
        if self.ours.is_none() && named == Some(&self.name) {
            self.ours = Some(session.document_id());
            self.spelling.look_soon();
        }
        let in_front = self.ours == Some(session.document_id());
        files::set_in_front(in_front);
        if let Some(named) = named.filter(|n| in_front && *n != self.name) {
            self.name = named.to_owned();
            // After Save As the store has the new name first; otherwise the person renamed it here.
            if files::open_file().is_some_and(|open| open.name != self.name) {
                let (old_name, wake) = (self.old_name.clone(), waker(ctx));
                files::rename(self.name.clone(), move |old| {
                    old_name.set(Some(old));
                    wake();
                });
            }
        }
        if let Some(old) = self.old_name.take()
            && in_front
        {
            self.app.session.path = Some(old.clone().into());
            self.app.session.relayout();
            self.name = old;
        }
    }
}

impl Shell {
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    /// Whether TMA Cloud lacks changes of its document, with no save of them under way.
    fn unsaved(&self) -> bool {
        let session = &self.app.session;
        self.ours == Some(session.document_id()) && session.dirty && !files::saving()
    }

    fn save(&mut self) {
        let before = self.now();
        let saved = files::by_itself(|| self.app.run("file.save", json!({})));
        let after = self.now();
        self.autosave.started(after, after - before);
        if let Err(e) = saved {
            // The editor says why in its status bar.
            log::warn!("not saved: {e}");
            self.autosave.ended(Outcome::Refused, 0.0);
        }
    }

    fn save_when_due(&mut self, ctx: &egui::Context) {
        if let Some((outcome, took)) = files::take_ended() {
            self.autosave.ended(outcome, took);
        }
        match self.autosave.due_in(self.now(), self.unsaved()) {
            Some(0.0) => self.save(),
            Some(wait) => ctx.request_repaint_after(Duration::from_secs_f64(wait / 1000.0)),
            None => {}
        }
    }
}

/// Whether an event may change the document; a composed letter is one until it is finished.
fn edits(event: &egui::Event) -> bool {
    !matches!(
        event,
        egui::Event::PointerMoved(_)
            | egui::Event::MouseMoved(_)
            | egui::Event::PointerGone
            | egui::Event::MouseWheel { .. }
    )
}

impl eframe::App for Shell {
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.follow_document(ctx);
        if self.fonts.take_added() {
            self.app.session.relayout();
        }
        self.spelling.follow(ctx, &self.app.session);
        self.app.logic(ctx);
        self.save_when_due(ctx);
        if files::take_save_as()
            && let Err(e) = self.app.run("file.saveAs", json!({}))
        {
            log::warn!("Save As didn't start: {e}");
        }
        // Written at once: a closed tab runs no exit code.
        self.settings.lock().tick(web_time::Instant::now());
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // A document dropped here would take the place of the open one, under its name.
        raw.dropped_files.clear();
        let chosen = page::chosen_dark().map(|dark| if dark { egui::Theme::Dark } else { egui::Theme::Light });
        self.theme.follow(chosen, &mut raw.events);
        if raw.events.iter().any(edits) {
            self.autosave.input(self.now());
            self.spelling.look_soon();
        }
        self.fonts.follow(ctx, &raw.events);
        embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.follow_document(&ctx);
        let ((), drawn) = inspect::record(ui, egui::Id::unique("tma-editor"), |ui| self.app.ui(ui));
        if switch::show(ui, drawn.as_ref(), self.autosave.on) {
            self.autosave.on = !self.autosave.on;
            page::set_setting(AUTOSAVE, if self.autosave.on { "on" } else { "off" });
        }
        self.follow_document(&ctx);
    }
}
