//! Starts DeckCraft's editor on the page's canvas. The order of the setup follows DeckCraft's own web page
//! (apps/deckcraft-web, MIT OR Apache-2.0).

use std::path::Path;
use std::sync::Arc;

use craft::font_catalog::app::{self as catalog, AppFonts};
use craft::host::target::ShellInfo;
use craft::host::{AppInfo, Files, Host, PickId, PickRequest, Picked};
use craft::platform::browser_files::BrowserFiles;
use craft::settings::Location;
use craft::ui::runtime::InstallSpec;
use craft::ui::runtime::env::SystemReader;
use craft::window::policy::Frame;
use craft::window::system::NoWindows;
use deckcraft_engine::cmd::file;
use deckcraft_engine::{DocState, Prefs};
use deckcraft_model::Presentation;
use deckcraft_ui_egui::{Brightness, Platform, SlideApp, i18n, os_window};
use editor_shell::{Document, Editor, waker};
use office_fonts::Font;
use serde_json::json;
use tma_host::plan::{OpenNames, Whose};
use tma_host::{Access, page, store};

use crate::cloud_files::CloudFiles;
use crate::typed_fonts::Fonts;

const APP: AppInfo = AppInfo { id: "deckcraft", name: "DeckCraft", version: env!("CARGO_PKG_VERSION") };
/// Where this browser keeps DeckCraft's settings.
const SETTINGS: &str = "powerpoint.editing";

pub async fn start(document: Document, bytes: Vec<u8>, fonts: Vec<Font>) {
    catalog::start(AppFonts { store_poll: None, ..Default::default() });
    let access = document.access.clone();
    editor_shell::open(document, eframe::WebOptions::default(), move |cc| build(&cc.egui_ctx, access, &bytes, fonts))
        .await;
}

fn build(ctx: &egui::Context, access: Access, bytes: &[u8], fonts: Vec<Font>) -> Result<PowerPoint, String> {
    let files = Arc::new(CloudFiles { browser: Arc::new(BrowserFiles::new(waker(ctx))) });
    let platform = Platform {
        install: InstallSpec::new(ShellInfo::default(), Arc::new(NoWindows))
            .system(SystemReader::start(waker(ctx)))
            .app_id(os_window::app_id()),
        host: Host::builder(APP).files(files.clone()).i18n(i18n::host_i18n()).build(),
        // DeckCraft keeps settings in files only, so the page keeps the ones for editing itself.
        settings: Location::Memory,
        intake: None,
        audio_out: None,
        control: None,
        frame: Frame::Native,
        at_exit: None,
    };
    let mut app = SlideApp::new(ctx, platform).map_err(|e| e.to_string())?;
    // Its window would be a page of its own, and a link to ArtCraft's community has no place in TMA Cloud.
    app.disable_presenter_view();
    app.hide_about_community_link();
    let stored = page::setting(SETTINGS);
    if let Some(prefs) = stored.as_deref().and_then(|text| serde_json::from_str::<Prefs>(text).ok()) {
        app.session.prefs = prefs;
    }
    app.session.prefs.author = access.author;
    app.start_for_host()?;
    app.open_from_host(Some(&access.name), bytes);
    let doc = app.session.active_mut().ok_or("the presentation didn't open")?;
    powerpoint_check::keep_box_sizes(Arc::make_mut(&mut doc.doc));
    doc.saved_doc = doc.doc.clone();
    let (ours, name) = (doc.uid, access.name);
    let path = if powerpoint_check::is_presentation(&name) {
        name.clone()
    } else {
        format!("{}.pptx", name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem))
    };
    doc.path = Some(path.clone());
    // DeckCraft would ask for fonts to be installed on "this computer", which changes nothing here.
    doc.missing_fonts.clear();
    let fonts = Fonts::new(fonts);
    Ok(PowerPoint { app, files, asked: None, sent: Vec::new(), ours, name, path, stored, dark: None, fonts })
}

/// What the person asked for with the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    Save,
    SaveAs,
}

struct PowerPoint {
    app: SlideApp,
    files: Arc<CloudFiles>,
    asked: Option<Asked>,
    /// The presentation as each unanswered save of this page had it.
    sent: Vec<(PickId, Arc<Presentation>)>,
    /// DeckCraft's id for the presentation from TMA Cloud.
    ours: u64,
    /// The name of TMA Cloud's file, and what DeckCraft calls it: an older format gets another ending.
    name: String,
    path: String,
    /// The settings as last written, so only a change is.
    stored: Option<String>,
    dark: Option<bool>,
    fonts: Fonts,
}

impl PowerPoint {
    fn doc(&self) -> Option<&DocState> {
        self.app.session.active().filter(|doc| doc.uid == self.ours)
    }

    /// Hands the presentation over without DeckCraft, which refuses every other save until its own is answered:
    /// one AutoSave would swallow a Save As.
    fn send(&mut self, asked: Asked) -> Result<(), String> {
        // The shell takes back what was typed into a view-only one, but only later in this frame.
        if self.unsaved() && store::view_only().is_some() {
            self.revert();
        }
        let snapshot = self.doc().ok_or("another presentation is in front")?.doc.clone();
        let path = Path::new(&self.path);
        let save_as = asked == Asked::SaveAs;
        let named = if save_as { path.with_extension("pptx") } else { path.to_path_buf() };
        let name = named.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = file::save_bytes(&snapshot, file::format_for_path(&name)).map_err(|e| e.to_string())?;
        let request = PickRequest::save("document").file_name(name).save_as(save_as);
        self.sent.push((self.files.save(request, bytes), snapshot));
        Ok(())
    }

    /// Only what TMA Cloud has counts as saved.
    fn take_replies(&mut self) {
        let (files, session, ours) = (&self.files, &mut self.app.session, self.ours);
        self.sent.retain(|(ticket, snapshot)| {
            let Some(answer) = files.take_answer(*ticket) else { return true };
            if let Picked::Saved { path, .. } = answer {
                let path = Some(path.to_string_lossy().into_owned());
                if let Err(e) = file::mark_saved_snapshot(session, ours, snapshot.clone(), path) {
                    log::warn!("the saved presentation is gone: {e}");
                }
            }
            false
        });
    }

    /// Keeps Ctrl+S and Ctrl+Shift+S for [`Self::send`]. DeckCraft's own Save As writes its own format, which
    /// nothing else opens.
    fn take_shortcuts(&mut self, events: &mut Vec<egui::Event>) {
        let ours = self.doc().is_some();
        events.retain(|event| {
            let egui::Event::Key { key: egui::Key::S, pressed: true, repeat, modifiers, .. } = event else {
                return true;
            };
            // Ctrl and Alt together are AltGr, which types.
            if !modifiers.command || modifiers.alt || (!ours && !modifiers.shift) {
                return true;
            }
            if !repeat {
                self.asked = Some(if modifiers.shift { Asked::SaveAs } else { Asked::Save });
            }
            false
        });
    }

    /// At the end of a frame, when the letters typed before the keys are in the text.
    fn save_what_was_asked(&mut self) {
        let Some(asked) = self.asked.take() else { return };
        if self.doc().is_none() {
            self.app.save_as_dialog("pptx");
        } else if let Err(e) = self.send(asked) {
            page::notice(page::Tone::Problem, &format!("Not saved. {e}"), None);
        }
    }

    /// DeckCraft saves one without a name in a format only it opens. A name no other has also keeps the saves of
    /// two apart.
    fn name_others(&mut self) {
        let session = &mut self.app.session;
        let taken: Vec<String> = session.documents().iter().filter_map(|doc| doc.path.clone()).collect();
        let Some(doc) = session.active_mut().filter(|doc| doc.uid != self.ours && doc.path.is_none()) else { return };
        let title = doc.title();
        let names = (1..).map(|n| if n == 1 { format!("{title}.pptx") } else { format!("{title} ({n}).pptx") });
        doc.path = names.into_iter().find(|name| !taken.contains(name));
    }

    fn store_settings(&mut self) {
        // TMA Cloud names the author at every visit.
        let prefs = Prefs { author: String::new(), ..self.app.session.prefs.clone() };
        if let Ok(now) = serde_json::to_string(&prefs)
            && self.stored.as_ref() != Some(&now)
        {
            page::set_setting(SETTINGS, &now);
            self.stored = Some(now);
        }
    }

    /// DeckCraft is light or dark, whatever the browser is. Someone who changes it there keeps that until
    /// the browser or TMA Cloud changes.
    fn follow_theme(&mut self, ctx: &egui::Context) {
        let dark = ctx.system_theme() == Some(egui::Theme::Dark);
        if self.dark.replace(dark) != Some(dark) {
            self.app.ui.brightness = if dark { Brightness::Dark } else { Brightness::Light };
        }
    }
}

impl Editor for PowerPoint {
    fn in_front(&mut self) -> Option<String> {
        let path = self.doc()?.path.clone().unwrap_or_default();
        if path != self.path {
            let name = Path::new(&path).file_name().map(|name| name.to_string_lossy().into_owned());
            (self.name, self.path) = (name.unwrap_or_default(), path);
        }
        Some(self.name.clone())
    }

    /// DeckCraft also saves a presentation behind this one, when that is closed.
    fn saved_ours(&mut self, name: &str, save_as: bool) -> bool {
        let in_front = self.doc().is_some();
        let named = |ours: bool| -> Vec<String> {
            let docs = self.app.session.documents().iter().filter(|doc| (doc.uid == self.ours) == ours);
            docs.map(|doc| format!("{}.pptx", doc.title())).collect()
        };
        let open = OpenNames {
            ours: named(true).pop().unwrap_or_default(),
            others: named(false),
            // Only the one from TMA Cloud has a file to save over.
            in_front: Some(!save_as || in_front),
        };
        open.whose(name) == Whose::Ours
    }

    fn set_name(&mut self, name: &str) {
        (self.name, self.path) = (name.to_owned(), name.to_owned());
        let ours = self.ours;
        if let Some(doc) = self.app.session.active_mut().filter(|doc| doc.uid == ours) {
            doc.path = Some(name.to_owned());
        }
    }

    fn unsaved(&self) -> bool {
        self.doc().is_some_and(DocState::is_dirty)
    }

    fn has_switch(&self) -> bool {
        false
    }

    fn dirty(&self) -> bool {
        self.app.session.documents().iter().any(DocState::is_dirty)
    }

    fn save(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.send(Asked::Save)
    }

    fn save_as(&mut self, _ctx: &egui::Context) -> Result<(), String> {
        self.send(Asked::SaveAs)
    }

    fn revert(&mut self) {
        // Undo also puts back the slide and the selection each change began with.
        while self.unsaved() && self.doc().is_some_and(|doc| !doc.history.undo.is_empty()) {
            if self.app.session.execute("edit.undo", &json!({})).is_err() {
                break;
            }
        }
        let ours = self.ours;
        if let Some(doc) = self.app.session.active_mut().filter(|doc| doc.uid == ours) {
            doc.doc = doc.saved_doc.clone();
            doc.history.undo.clear();
            doc.history.redo.clear();
            doc.revision += 1;
        }
    }

    fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.take_shortcuts(&mut raw.events);
        self.follow_theme(ctx);
        self.fonts.follow(ctx, &raw.events);
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.take_replies();
        if self.fonts.show(ctx)
            && let Some(doc) = self.app.session.active_mut()
        {
            draw_again(doc);
        }
        self.app.logic(ctx);
        self.name_others();
        self.store_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame, _autosave: Option<&mut bool>) {
        self.app.ui(ui);
        self.save_what_was_asked();
    }
}

/// DeckCraft draws a slide again when it is another one, not when a font came for it.
fn draw_again(doc: &mut DocState) {
    let was_saved = !doc.is_dirty();
    for slide in &mut Arc::make_mut(&mut doc.doc).slides {
        *slide = Arc::new((**slide).clone());
    }
    if was_saved {
        doc.saved_doc = doc.doc.clone();
    }
    doc.revision += 1;
}
