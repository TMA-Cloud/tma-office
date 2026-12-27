//! Starts WordCraft's editor on the page's canvas. The order of the setup follows WordCraft's own
//! web page (apps/wordcraft-web, MIT OR Apache-2.0).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use craft::font_manager::{Catalog, Source};
use craft::host::{Host, Wake};
use craft::platform::appearance::SystemReader;
use craft::platform::browser_files::BrowserFiles;
use craft::platform::clipboard::{Clipboard, ClipboardError, EventClipboard, Flavor, TEXT};
use craft::platform::open::{DroppedFile, FileIntake};
use craft::print::spool::Spool;
use craft::settings::{LocalStorageFiles, Location, OpenOptions, SettingsStore, SharedSettings};
use craft::ui::InstallSpec;
use craft::ui::shell::embed;
use craft::window::system::NoWindows;
use tma_host::{Access, page};
use wasm_bindgen::JsCast as _;
use wordcraft_engine::Session;
use wordcraft_ui_egui::prefs::Prefs;
use wordcraft_ui_egui::{Services, WordApp};

use crate::files::{self, CloudFiles};

/// Largest stored settings value read back.
const MAX_SETTINGS: usize = 4 << 20;

pub async fn start(access: Access, bytes: Vec<u8>) -> Result<(), String> {
    let canvas = page::document()
        .and_then(|d| d.get_element_by_id("editor"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("the page has no canvas")?;
    let dirty = Rc::new(Cell::new(false));
    ask_before_leaving(dirty.clone());
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| Ok(Box::new(build(&cc.egui_ctx, access, bytes, dirty)))),
        )
        .await
        .map_err(|e| format!("{e:?}"))?;
    page::ready();
    Ok(())
}

/// Fills the font list with the built-in fonts. WordCraft fills it on a thread, which a browser page
/// can't start, so its list would say "Loading fonts" for good.
fn list_fonts() {
    let catalog = Catalog::global();
    for font in wordcraft_fonts::bundled() {
        if let Err(e) = catalog.add_static(font, Source::Bundled) {
            log::warn!("a built-in font isn't listed: {e}");
        }
    }
    catalog.rescan();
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

    list_fonts();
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
    app.autosave = false;
    app.session.author = author;
    sender.dropped(vec![file]);
    Shell { app, settings, name, ours: None }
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
    /// The TMA Cloud document's name, and its id in the editor once it is open.
    name: String,
    ours: Option<u64>,
}

impl Shell {
    fn follow_document(&mut self) {
        let session = &self.app.session;
        let named = session.path.as_ref().and_then(|p| p.file_name()).is_some_and(|n| n.to_str() == Some(&self.name));
        if self.ours.is_none() && named {
            self.ours = Some(session.document_id());
        }
        files::set_in_front(self.ours == Some(session.document_id()));
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.follow_document();
        self.app.logic(ctx);
        // Written at once: a closed tab runs no exit code.
        self.settings.lock().tick(web_time::Instant::now());
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // A document dropped here would take the place of the open one, under its name.
        raw.dropped_files.clear();
        embed::before_input(ctx, |out| self.app.frame_input(out));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.follow_document();
        self.app.ui(ui);
        self.follow_document();
    }
}
