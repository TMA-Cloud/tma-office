//! Starts GridCraft's editor on the page's canvas. The order of the setup follows GridCraft's own web
//! page (apps/gridcraft-web, MIT OR Apache-2.0).

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, PoisonError};

use craft_ui::fonts::{FetchDone, FetchWake, FontFetcher};
use editor_shell::{Document, Editor, Letters};
use egui::FontFamily;
use gridcraft_engine::links::{LinkKind, classify};
use gridcraft_engine::model::Workbook;
use gridcraft_engine::{DocState, Session, io};
use gridcraft_ui_egui::i18n::Language;
use gridcraft_ui_egui::{Inbox, Services, SheetApp, framework, theme};
use tma_host::store::{self, Offer, Reply};
use tma_host::{Access, browser, page};

use crate::prefs::Settings;
use crate::stand_ins::StandIns;
use crate::steps::Steps;

pub async fn start(document: Document, bytes: Vec<u8>) {
    let access = document.access.clone();
    let letters = excel_check::letters(&access.name, &bytes);
    let mut options = eframe::WebOptions::default();
    // GridCraft asks for larger textures than some phones have.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let usual = setup.device_descriptor.clone();
        setup.device_descriptor = Arc::new(move |adapter| {
            let mut device = usual(adapter);
            device.required_limits = device.required_limits.or_worse_values_from(&adapter.limits());
            device
        });
    }
    editor_shell::open(document, options, move |cc| Ok(build(&cc.egui_ctx, access, bytes, letters))).await;
}

/// What the person asked for with GridCraft's own buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Save,
    SaveAs,
}

fn build(ctx: &egui::Context, access: Access, bytes: Vec<u8>, letters: BTreeSet<char>) -> Excel {
    let asked = Rc::new(Cell::new(None));
    let inbox = Inbox::default();
    inbox.lock().unwrap_or_else(PoisonError::into_inner).push((access.name.clone(), bytes));
    let mut app = SheetApp::new(Session::new(), services(ctx, inbox, &asked));
    app.ui.system_theme = true;
    let language = Language::system();
    // GridCraft's own fonts lack these; whoever wants one can still choose it.
    let foreign = matches!(language, Language::Zh | Language::Ja | Language::Ko);
    if !foreign && (!Language::INDIAN.contains(&language) || framework::web_covers(language)) {
        app.ui.language = language;
    }
    let settings = Settings::restore(&mut app);
    app.session.prefs.user_name = access.author;
    framework::install_web(ctx, Arc::new(NoFonts), app.ui.language);
    theme::apply(ctx, false);
    let mut fonts = Letters::new(FontFamily::Name(theme::CELL.into()));
    fonts.want(letters.into_iter().chain(access.name.chars()));
    let title = access.name.clone();
    Excel {
        app,
        settings,
        pressed: None,
        asked,
        due: None,
        name: access.name,
        title,
        ours: None,
        tickets: 0,
        sent: Vec::new(),
        fonts,
        stand_ins: StandIns::default(),
        steps: Steps::default(),
    }
}

fn services(ctx: &egui::Context, inbox: Inbox, asked: &Rc<Cell<Option<Asked>>>) -> Services {
    let (save, save_as, picture) = (asked.clone(), asked.clone(), ctx.clone());
    Services {
        inbox: Some(inbox),
        // GridCraft names every workbook .xlsx here, also one with macros, so the page writes its own.
        download: Some(Box::new(move |name, bytes| {
            if excel_check::is_workbook(name) {
                save.set(Some(Asked::Save));
            } else {
                store::download_copy(name, bytes);
            }
        })),
        host_save_as: Some(Box::new(move |_, _| save_as.set(Some(Asked::SaveAs)))),
        open_async: Some(Box::new(|| {
            page::notice(page::Tone::Info, "Open other workbooks from TMA Cloud's file list.", None);
        })),
        pick_picture_async: Some(Box::new(move |inbox| {
            let ctx = picture.clone();
            browser::pick_file("image/png,image/jpeg", move |name, bytes| {
                inbox.lock().unwrap_or_else(PoisonError::into_inner).push((name, bytes));
                ctx.request_repaint();
            });
        })),
        print: Some(Box::new(browser::print_pdf)),
        open_url: Some(Box::new(|url| {
            if let LinkKind::External(url) = classify(url) {
                browser::open_link(&url);
            }
        })),
        copy_html: Some(Box::new(browser::copy_html)),
        ..Default::default()
    }
}

/// GridCraft can fetch fonts that its own build adds; this build adds none, and [`Letters`] fetches ours.
struct NoFonts;

impl FontFetcher for NoFonts {
    fn fetch(&self, url: &'static str, _integrity: &'static str, done: FetchDone) {
        done(Err(format!("{url} is not part of this page")));
    }

    fn now(&self) -> f64 {
        gridcraft_ui_egui::monotonic_ms() / 1000.0
    }

    fn after(&self, _seconds: f64, _wake: FetchWake) {}
}

struct Excel {
    app: SheetApp,
    settings: Settings,
    /// GridCraft's command for the save key that was pressed.
    pressed: Option<&'static str>,
    asked: Rc<Cell<Option<Asked>>>,
    due: Option<Asked>,
    /// The name of TMA Cloud's file, and what GridCraft calls it: an older format gets another ending.
    name: String,
    title: String,
    /// GridCraft's id for the workbook from TMA Cloud, once it is open.
    ours: Option<u64>,
    tickets: u64,
    /// The workbook as each unanswered save had it.
    sent: Vec<(u64, Arc<Workbook>)>,
    fonts: Letters,
    stand_ins: StandIns,
    steps: Steps,
}

impl Excel {
    fn doc(&self) -> Option<&DocState> {
        self.app.session.active().filter(|doc| Some(doc.uid) == self.ours)
    }

    fn doc_mut(&mut self) -> Option<&mut DocState> {
        let ours = self.ours;
        self.app.session.active_mut().filter(|doc| Some(doc.uid) == ours)
    }

    /// The file's name with an ending GridCraft can write.
    fn writable_name(&self) -> String {
        if excel_check::is_workbook(&self.name) {
            return self.name.clone();
        }
        format!("{}.xlsx", self.name.rsplit_once('.').map_or(self.name.as_str(), |(stem, _)| stem))
    }

    fn send(&mut self, save_as: bool) -> Result<(), String> {
        // A workbook started beside the one from TMA Cloud goes under its own name, to this computer.
        let doc = self.app.session.active().ok_or("no workbook is open")?;
        let name = if self.doc().is_some() { self.writable_name() } else { doc.display_title() };
        let name = if excel_check::is_workbook(&name) { name } else { format!("{name}.xlsx") };
        let workbook = doc.wb.clone();
        let bytes = io::save_bytes(&workbook, &name).map_err(|e| e.to_string())?;
        self.tickets += 1;
        let offer = Offer::new(self.tickets, name, bytes, save_as);
        if self.doc().is_some() {
            store::offer(offer);
            self.sent.push((self.tickets, workbook));
        } else {
            store::download_other(offer);
            store::take_reply(self.tickets);
            if let Some(doc) = self.app.session.active_mut() {
                doc.saved = workbook;
            }
        }
        Ok(())
    }

    /// GridCraft hears its save keys only while the cells have the keyboard, not while one is open for typing.
    fn take_save_keys(&mut self, events: &mut Vec<egui::Event>) {
        if self.app.dialog.is_some() || self.app.message.is_some() {
            return;
        }
        events.retain(|event| {
            let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = event else { return true };
            // Ctrl and Alt together are AltGr, which types.
            let command = match key {
                egui::Key::S if modifiers.command && !modifiers.alt && modifiers.shift => "file.saveAs",
                egui::Key::S if modifiers.command && !modifiers.alt => "file.save",
                egui::Key::F12 if modifiers.is_none() => "file.saveAs",
                _ => return true,
            };
            if !repeat {
                self.pressed = Some(command);
            }
            false
        });
    }

    /// A save waits one frame: shortcuts run before the letters typed in the same frame reach their cell.
    fn save_what_was_asked(&mut self, ctx: &egui::Context) {
        let Some(asked) = self.due.take() else {
            self.due = self.asked.take();
            if self.due.is_some() {
                ctx.request_repaint();
            }
            return;
        };
        // A value its cell refuses stays open, with GridCraft's reason.
        if !self.app.commit_edit(0, 0, false, false) {
            return;
        }
        if let Err(e) = self.send(asked == Asked::SaveAs) {
            page::notice(page::Tone::Problem, &format!("Not saved. {e}"), None);
        }
    }

    /// Only what TMA Cloud has counts as saved. GridCraft lets only the workbook in front be marked so.
    fn take_replies(&mut self) {
        if self.doc().is_none() {
            return;
        }
        let mut open = std::mem::take(&mut self.sent);
        open.retain(|(ticket, workbook)| {
            let Some(reply) = store::take_reply(*ticket) else { return true };
            if let Reply::Saved(name) = reply
                && let Some(doc) = self.doc_mut()
            {
                doc.saved = workbook.clone();
                // Save As went on in another file.
                if name != self.name {
                    self.set_name(&name);
                }
            }
            false
        });
        self.sent = open;
    }
}

impl Editor for Excel {
    const SHORTCUTS: &'static str = "bdefghiklu";

    fn in_front(&mut self) -> Option<String> {
        if self.ours.is_none() {
            let from_cloud = |doc: &DocState| doc.wb.source_path.as_deref() == Some(Path::new(&self.name));
            let doc = self.app.session.active().filter(|doc| from_cloud(doc))?;
            (self.ours, self.title) = (Some(doc.uid), doc.title.clone());
            // What GridCraft noticed while opening it also stands in the bar above the sheet.
            self.app.message = None;
        }
        let title = &self.doc()?.title;
        if *title != self.title {
            (self.name, self.title) = (title.clone(), title.clone());
        }
        Some(self.name.clone())
    }

    fn set_name(&mut self, name: &str) {
        (self.name, self.title) = (name.to_owned(), name.to_owned());
        if let Some(doc) = self.doc_mut() {
            doc.title = name.to_owned();
        }
    }

    fn unsaved(&self) -> bool {
        self.doc().is_some_and(DocState::is_dirty)
    }

    fn touched(&self) -> bool {
        self.unsaved() || (self.doc().is_some() && (self.app.editor.is_some() || self.app.text_box_editor.is_some()))
    }

    fn dirty(&self) -> bool {
        self.app.editor.is_some()
            || self.app.text_box_editor.is_some()
            || self.app.session.documents().iter().any(DocState::is_dirty)
    }

    fn save(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.send(false)
    }

    fn save_as(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.send(true)
    }

    fn revert(&mut self) {
        (self.app.editor, self.app.text_box_editor) = (None, None);
        let changed = self.doc().is_some_and(DocState::is_dirty);
        if let Some(doc) = self.doc_mut().filter(|_| changed) {
            doc.wb = doc.saved.clone();
            doc.calc.rebuild(&doc.wb);
            doc.revision += 1;
            doc.undo.clear();
            doc.redo.clear();
        }
    }

    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let editing = self.app.editor.is_some() || ctx.text_edit_focused();
        if self.due.is_some() {
            // The save closes the open cell first. One begun after Ctrl+S would lose the letter it began with.
            self.steps.keep(&mut raw.events);
        } else {
            self.steps.take_one(&mut raw.events, editing);
        }
        self.take_save_keys(&mut raw.events);
        self.fonts.follow(&raw.events);
        self.app.raw_input_hook(ctx, raw);
        self.app.before_input(ctx);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take_replies();
        self.app.logic(ctx);
        self.app.close_path(ctx);
        self.fonts.load(ctx);
        let docs = self.app.session.documents();
        let state = docs.iter().fold((0, 0), |(docs, changes), doc| (docs + doc.uid, changes + doc.revision));
        self.stand_ins.follow(ctx, state, || self.app.used_fonts());
        self.stand_ins.show(ctx);
        self.settings.store(&self.app);
        if self.steps.waiting() {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame, autosave: Option<&mut bool>) {
        self.app.ui.autosave = autosave.as_ref().is_some_and(|on| **on);
        self.app.ui(ui);
        if let Some(on) = autosave {
            *on = self.app.ui.autosave;
        }
        if let Some(command) = self.pressed.take() {
            // It enters the open cell first.
            self.app.run_or_alert(command, serde_json::json!({}));
        }
        self.save_what_was_asked(ui.ctx());
    }
}
