//! Starts PdfCraft's editor on the page's canvas. The order of the setup follows PdfCraft's own web page
//! (apps/pdfcraft-web, MIT OR Apache-2.0).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use craft::host::Host;
use craft::host::target::ShellInfo;
use craft::platform::browser_files::BrowserFiles;
use craft::platform::open::FileIntake;
use craft::ui::InstallSpec;
use craft::ui::runtime::env::SystemReader;
use craft::window::system::NoWindows;
use editor_shell::{Document, Editor, Letters, waker};
use eframe::App as _;
use egui::FontFamily;
use pdfcraft_engine::{DocId, Document as Pdf};
use pdfcraft_ui_egui::i18n::{AUTO, Lang, host_catalogs, normalize_pref};
use pdfcraft_ui_egui::{APP_INFO, AppServices, PdfCraftApp, SaveTarget, fonts, settings};
use tma_host::Access;
use tma_host::store::{self, Reply};

/// The width, in points, below which PdfCraft starts with its lists at the sides closed.
const NARROW: f32 = 700.0;

pub async fn start(document: Document, bytes: Vec<u8>) {
    let access = document.access.clone();
    let options = eframe::WebOptions { renderer: eframe::Renderer::Glow, ..Default::default() };
    editor_shell::open(document, options, move |cc| build(&cc.egui_ctx, access, bytes)).await;
}

fn build(ctx: &egui::Context, access: Access, bytes: Vec<u8>) -> Result<PdfEditor, String> {
    let settings = settings::open();
    let chosen = settings.get();
    let language = chosen.behavior.language.as_deref().and_then(normalize_pref).unwrap_or(AUTO);
    let spec = InstallSpec::new(ShellInfo::default(), Arc::new(NoWindows)).system(SystemReader::start(waker(ctx)));
    craft::ui::shell::embed::install(ctx, spec, &fonts::ui_fonts(Lang::from_pref(language)))
        .map_err(|e| e.to_string())?;

    let (intake, opens) = FileIntake::new(craft::host::Wake::new(waker(ctx)));
    let files = BrowserFiles::new(waker(ctx));
    let host = Host::builder(APP_INFO).files(Arc::new(files)).i18n(host_catalogs()).build();
    let mut app = PdfCraftApp::with_host(Arc::new(host), AppServices::system(ctx, intake));
    app.session = std::mem::take(&mut app.session).with_wall_clock(
        || (js_sys::Date::now() / 1000.0) as i64,
        // JavaScript says how many minutes west of UTC this is, PdfCraft asks for seconds east.
        || (-js_sys::Date::new_0().get_timezone_offset() * 60.0) as i64,
    );
    app.apply_settings(chosen);
    app.attach_settings(settings);
    // Its links to ArtCraft's community have no place in TMA Cloud.
    app.embedded = true;
    app.comment_prefs.author = access.author;

    let state = Rc::new(State::default());
    let (offered, name) = (state.clone(), Rc::new(RefCell::new(access.name.clone())));
    let named = name.clone();
    app.host_save = Some(Box::new(move |theirs, bytes, save_as| {
        let name = if save_as { theirs.to_owned() } else { named.borrow().clone() };
        offered.offer(&name, bytes, save_as);
        Ok(())
    }));
    let mut letters = Letters::new(FontFamily::Proportional);
    letters.want(access.name.chars());
    opens.open_bytes(access.name, bytes.into());
    Ok(PdfEditor { app, ours: None, name, state, letters })
}

/// PdfCraft counts a document as saved once it handed it over; this knows what TMA Cloud said to it.
#[derive(Default)]
struct State {
    tickets: Cell<u64>,
    /// The save TMA Cloud hasn't answered yet.
    sent: Cell<Option<u64>>,
    /// Whether the last one failed, so TMA Cloud lacks what PdfCraft calls saved.
    failed: Cell<bool>,
}

impl State {
    fn offer(&self, name: &str, bytes: &[u8], save_as: bool) {
        let ticket = self.tickets.get() + 1;
        self.tickets.set(ticket);
        match store::offer(ticket, Some(name), bytes.to_vec(), save_as) {
            Ok(()) => self.sent.set(Some(ticket)),
            Err(bytes) => store::download_copy(name, &bytes),
        }
    }
}

struct PdfEditor {
    app: PdfCraftApp,
    /// PdfCraft's id for the PDF from TMA Cloud, once it is open.
    ours: Option<DocId>,
    /// The name of TMA Cloud's file.
    name: Rc<RefCell<String>>,
    state: Rc<State>,
    letters: Letters,
}

impl PdfEditor {
    fn active(&self) -> Option<&Pdf> {
        let view = self.app.views.get(self.app.active?)?;
        self.app.session.get(view.id)
    }

    fn doc(&self) -> Option<&Pdf> {
        self.active().filter(|doc| Some(doc.id) == self.ours)
    }

    fn take_reply(&mut self) {
        let Some(ticket) = self.state.sent.get() else { return };
        let Some(reply) = store::take_reply(ticket) else { return };
        self.state.sent.set(None);
        match reply {
            Reply::Saved(name) => {
                self.state.failed.set(false);
                *self.name.borrow_mut() = name;
            }
            Reply::Failed(_) | Reply::Cancelled => self.state.failed.set(true),
        }
    }
}

impl Editor for PdfEditor {
    fn in_front(&mut self) -> Option<String> {
        if self.ours.is_none() {
            self.ours = Some(self.active()?.id);
        }
        self.doc()?;
        Some(self.name.borrow().clone())
    }

    fn set_name(&mut self, name: &str) {
        name.clone_into(&mut self.name.borrow_mut());
    }

    fn unsaved(&self) -> bool {
        self.doc().is_some_and(|doc| doc.dirty) || self.state.failed.get()
    }

    fn touched(&self) -> bool {
        self.doc().is_some_and(|doc| doc.dirty)
    }

    fn dirty(&self) -> bool {
        self.state.failed.get() || self.app.session.docs().iter().any(|doc| doc.dirty)
    }

    /// Saving may have something to ask, such as whether a signature is final, so it waits for the person.
    fn saves_by_itself(&self) -> bool {
        false
    }

    fn save(&mut self, ctx: &egui::Context) -> Result<(), String> {
        self.app.save_active(ctx, SaveTarget::InPlace);
        Ok(())
    }

    fn save_as(&mut self, ctx: &egui::Context) -> Result<(), String> {
        self.app.save_active(ctx, SaveTarget::As);
        Ok(())
    }

    fn revert(&mut self) {
        if let Some(id) = self.ours
            && let Err(e) = self.app.session.revert(id)
        {
            log::error!("couldn't go back to the file as it was: {e}");
        }
    }

    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.letters.follow(&raw.events);
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.take_reply();
        // On a phone a list on either side would leave the PDF a third of the screen.
        if self.ours.is_none() && ctx.content_rect().width() < NARROW {
            self.app.set_left_open(false);
            self.app.right_panel_closed = true;
        }
        self.app.logic(ctx, frame);
        self.letters.load(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, _autosave: Option<&mut bool>) {
        self.app.ui(ui, frame);
    }
}
