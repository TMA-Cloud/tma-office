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
use editor_shell::{Document, Editor, edits, waker};
use office_fonts::Font;
use serde_json::json;
use tma_host::{Access, browser};
use wordcraft_engine::Session;
use wordcraft_ui_egui::prefs::Prefs;
use wordcraft_ui_egui::{Services, WordApp};

use crate::cloud_files::CloudFiles;
use crate::fonts;
use crate::spelling::Spelling;
use crate::switch;
use crate::typed_fonts::Fonts;

/// Largest stored settings value read back.
const MAX_SETTINGS: usize = 4 << 20;

pub async fn start(document: Document, bytes: Vec<u8>, fonts: Vec<Font>) {
    let access = document.access.clone();
    let start = move |cc: &eframe::CreationContext<'_>| Ok(build(&cc.egui_ctx, access, bytes, fonts));
    editor_shell::open(document, eframe::WebOptions::default(), start).await;
}

fn build(ctx: &egui::Context, access: Access, bytes: Vec<u8>, loaded: Vec<Font>) -> Word {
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
    let cloud = CloudFiles { browser: Arc::new(BrowserFiles::new(waker(ctx))) };
    let dirty = Rc::new(Cell::new(false));
    let told = dirty.clone();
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
        on_dirty: Some(Box::new(move |d| told.set(d))),
        ..Default::default()
    };
    let mut session = Session::new(wordcraft_engine::doc::Document::new());
    session.system_region = wordcraft_ui_egui::i18n::system_region();
    let mut app = WordApp::new(session, services).with_host(host).with_settings(settings.clone());
    // WordCraft's own writes to files on the computer.
    app.autosave = false;
    app.session.author = author;
    sender.dropped(vec![file]);
    Word { app, settings, name, ours: None, dirty, fonts: Fonts::new(loaded), spelling: Spelling::default() }
}

/// eframe's text copy is the browser's only clipboard write.
fn copy_out(ctx: &egui::Context, flavors: &[Flavor]) -> Result<usize, ClipboardError> {
    let (index, text) = flavors.iter().enumerate().find(|(_, f)| f.mime == TEXT).ok_or(ClipboardError::NoFormat)?;
    ctx.copy_text(String::from_utf8_lossy(&text.data).into_owned());
    Ok(index)
}

struct Word {
    app: WordApp,
    settings: SharedSettings<Prefs>,
    /// The name TMA Cloud's document was opened with, and the editor's id for it once it is open.
    name: String,
    ours: Option<u64>,
    dirty: Rc<Cell<bool>>,
    fonts: Fonts,
    spelling: Spelling,
}

impl Word {
    fn is_in_front(&self) -> bool {
        self.ours == Some(self.app.session.document_id())
    }

    fn run(&mut self, command: &str) -> Result<(), String> {
        self.app.run(command, json!({})).map(|_| ()).map_err(|e| e.to_string())
    }
}

impl Editor for Word {
    fn in_front(&mut self) -> Option<String> {
        let session = &self.app.session;
        let named = session.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str());
        if self.ours.is_none() && named == Some(&self.name) {
            self.ours = Some(session.document_id());
            self.spelling.look_soon();
        }
        self.is_in_front().then(|| named.unwrap_or(&self.name).to_owned())
    }

    fn set_name(&mut self, name: &str) {
        self.app.session.path = Some(name.into());
        self.app.session.relayout();
    }

    fn unsaved(&self) -> bool {
        self.is_in_front() && self.app.session.dirty
    }

    fn dirty(&self) -> bool {
        self.dirty.get()
    }

    fn save(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.run("file.save")
    }

    fn save_as(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.run("file.saveAs")
    }

    /// A document that can't be edited opens in the view-only page instead.
    fn revert(&mut self) {}

    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if raw.events.iter().any(edits) {
            self.spelling.look_soon();
        }
        self.fonts.follow(ctx, &raw.events);
        embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.fonts.show(ctx) {
            self.app.session.relayout();
        }
        self.spelling.follow(ctx, &self.app.session);
        self.app.logic(ctx);
        browser::watch_print("craft-print-frame");
        // Written at once: a closed tab runs no exit code.
        self.settings.lock().tick(web_time::Instant::now());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame, autosave: Option<&mut bool>) {
        let ((), drawn) = inspect::record(ui, egui::Id::unique("tma-editor"), |ui| self.app.ui(ui));
        if let Some(on) = autosave
            && switch::show(ui, drawn.as_ref(), *on)
        {
            *on = !*on;
        }
    }
}
