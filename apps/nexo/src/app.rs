// SPDX-License-Identifier: MIT OR Apache-2.0
//! The application: its state, the commands, background work and the frame loop.
//!
//! Nothing here reads a file, hashes one or analyses a project on the window's thread. Files are
//! read and written on threads of their own and answer through a channel; the checks run on a
//! thread per project; the file dialog runs on a thread too.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use nexo_analysis::artifacts::{self, Report};
use nexo_app::commands::Cmd;
use nexo_app::i18n::{self, tr, trf, Lang};
use nexo_app::settings::{Appearance, Settings};
use nexo_app::workspace::{describe, file_name, today, Analysis, View, Workspace};
use nexo_core::{Id, Kind, LinkKind, Project, State};
use nodalia_theme::engineering::{self as eng, Look};
use nodalia_theme::for_egui::{self, Appearance as NdlAppearance};
use nodalia_theme::{Accent, Mode};

use crate::{chrome, ui};

/// What covers the document.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    None,
    Search(String),
    Preferences,
    Shortcuts(String),
    About,
    /// A project with changes the file does not have is about to go.
    Unsaved(Pending),
    /// The name of the baseline about to be captured.
    Baseline(String),
    /// The title and reason of the engineering change about to be opened.
    Change {
        title: String,
        reason: String,
    },
    /// A link from this item: the kind chosen and the filter typed to find the other end.
    Link {
        from: String,
        kind: LinkKind,
        filter: String,
        quantity: String,
    },
}

/// What waits for the answer about unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// Close the project with this id.
    Close(u64),
    /// Quit the application.
    Quit,
}

pub struct Toast {
    pub text: String,
    pub until: f64,
}

/// Where a file that was read goes.
enum Target {
    /// Open it as a project of its own.
    New,
    /// Replace the project with this id, which was read from the same file.
    Reload(u64),
}

/// What a background thread says.
enum Msg {
    Picked(Option<PathBuf>),
    Loaded {
        path: PathBuf,
        target: Target,
        result: Box<Result<Project, String>>,
    },
    /// The name chosen for a project that has none.
    SavePicked {
        id: u64,
        path: Option<PathBuf>,
    },
    Saved {
        id: u64,
        path: PathBuf,
        rev: u64,
        result: Result<(), String>,
    },
    /// Where to write the CSV of a view.
    CsvPicked {
        id: u64,
        view: View,
        path: Option<PathBuf>,
    },
    CsvWritten(Result<PathBuf, String>),
    Analysed {
        id: u64,
        rev: u64,
        analysis: Box<Analysis>,
    },
    /// The linked files were looked at; `record` keeps their checksums in the project.
    FilesChecked {
        id: u64,
        rev: u64,
        record: bool,
        reports: Vec<Report>,
    },
}

pub struct App {
    pub settings: Settings,
    pub ws: Workspace,
    pub overlay: Overlay,
    /// Home (start cards and recent files) covers the document.
    pub home: bool,
    pub toasts: Vec<Toast>,
    /// Files being read.
    pub loading: usize,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    dialog_open: bool,
    /// What to do once the project being saved is on disk.
    after_save: Option<Pending>,
    /// The window may close: nothing is left to ask about.
    quitting: bool,
    applied: Option<(Appearance, bool, bool)>,
    decorated: Option<bool>,
    #[cfg(target_os = "linux")]
    menu: Option<crate::linux_menu::GlobalMenu>,
    ctx: egui::Context,
    icon: Option<egui::TextureHandle>,
    updates: crate::updates::Runtime,
    /// Projects that reach Nexo from the file manager after it started (Finder, Open With, a
    /// second launch with a file).
    opener: nodalia_open::Opener,
}

pub fn mode_for(dark: bool, high_contrast: bool) -> Mode {
    match (dark, high_contrast) {
        (false, false) => Mode::Light,
        (true, false) => Mode::Dark,
        (false, true) => Mode::LightHc,
        (true, true) => Mode::DarkHc,
    }
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        open: Vec<PathBuf>,
        opener: nodalia_open::Opener,
    ) -> App {
        i18n::set(Lang::from_setting(&settings.language));
        let ctx = cc.egui_ctx.clone();
        let wake = ctx.clone();
        opener.set_wake(move || wake.request_repaint());
        let mut fonts = eng::font_definitions();
        nodalia_arco::install!(egui, fonts, TECHNICAL);
        ctx.set_fonts(fonts);
        eng::apply_text_styles(&ctx);
        let (tx, rx) = channel();
        let mut app = App {
            ws: Workspace::default(),
            settings,
            overlay: Overlay::None,
            home: false,
            toasts: Vec::new(),
            loading: 0,
            tx,
            rx,
            dialog_open: false,
            after_save: None,
            quitting: false,
            applied: None,
            decorated: None,
            #[cfg(target_os = "linux")]
            menu: crate::linux_menu::install(
                &ctx,
                std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()),
            ),
            ctx,
            icon: None,
            updates: crate::updates::Runtime::default(),
            opener,
        };
        if app.settings.check_updates {
            app.updates.start(false);
        }
        let ctx = app.ctx.clone();
        app.apply_appearance(&ctx);
        app.start(open);
        app
    }

    /// The first projects: the files named on the command line, the sample on the very first
    /// launch, else Home.
    fn start(&mut self, open: Vec<PathBuf>) {
        let given: Vec<PathBuf> = open.into_iter().filter(|p| p.is_file()).collect();
        if !given.is_empty() {
            for path in given {
                self.load(path, Target::New);
            }
        } else if !self.settings.sample_shown {
            self.settings.sample_shown = true;
            self.save_settings();
            self.open_sample();
        } else {
            self.home = true;
        }
    }

    pub fn ndl_controls(&self) -> bool {
        chrome::NDL_CONTROLS_POSSIBLE && !self.settings.native_window_controls
    }

    pub fn dark(&self, ctx: &egui::Context) -> bool {
        match self.settings.appearance {
            Appearance::System => ctx.theme() == egui::Theme::Dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// The colours to draw with, following the system theme when asked to.
    pub fn look(&self, ctx: &egui::Context) -> (Look, Mode) {
        let mode = mode_for(self.dark(ctx), self.settings.high_contrast);
        (Look::new(mode.palette_with(Accent::Nexo)), mode)
    }

    /// The icon as a texture, made once.
    pub fn icon(&mut self, ctx: &egui::Context) -> egui::TextureId {
        self.icon
            .get_or_insert_with(|| {
                // A missing icon draws as one transparent pixel rather than failing.
                let (w, h, rgba) = nexo_app::icon::rgba(nexo_app::icon::SMALL)
                    .unwrap_or_else(|| (1, 1, vec![0; 4]));
                let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                ctx.load_texture("nexo-icon", image, egui::TextureOptions::LINEAR)
            })
            .id()
    }

    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let key = (
            self.settings.appearance,
            self.settings.high_contrast,
            self.settings.reduced_motion,
        );
        if self.applied == Some(key) {
            return;
        }
        self.applied = Some(key);
        let appearance = |dark: bool| NdlAppearance {
            mode: mode_for(dark, self.settings.high_contrast),
            accent: Accent::Nexo,
            reduced_motion: self.settings.reduced_motion,
            ..NdlAppearance::default()
        };
        match self.settings.appearance {
            Appearance::System => for_egui::apply_system(ctx, &appearance(false)),
            Appearance::Light => for_egui::apply(ctx, &appearance(false)),
            Appearance::Dark => for_egui::apply(ctx, &appearance(true)),
        }
        eng::apply_text_styles(ctx);
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        let now = self.ctx.input(|i| i.time);
        self.toasts.push(Toast {
            text: text.into(),
            until: now + 4.0,
        });
        self.ctx.request_repaint();
    }

    /// Save the preferences on a thread of their own.
    pub fn save_settings(&self) {
        self.settings.save_in_background(|result| {
            if let Err(e) = result {
                tracing::warn!("could not save the preferences: {e}");
            }
        });
    }

    fn now(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }

    // --- Files --------------------------------------------------------------------------------

    /// Read `path` on a thread of its own.
    fn load(&mut self, path: PathBuf, target: Target) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let read = path.clone();
        let spawned = std::thread::Builder::new()
            .name("open-file".into())
            .spawn(move || {
                let result = Box::new(Project::read(&read).map_err(|e| describe(&e)));
                let _ = tx.send(Msg::Loaded {
                    path: read,
                    target,
                    result,
                });
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.loading += 1,
            Err(_) => {
                let name = file_name(&path);
                self.toast(trf(
                    "Could not open {}: {}",
                    &[&name, tr("no thread to read it")],
                ));
            }
        }
    }

    fn pick_open(&mut self) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let title = tr("Open a project");
        let filter = tr("Nexo projects");
        let spawned = std::thread::Builder::new()
            .name("open-dialog".into())
            .spawn(move || {
                let picked = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title(title)
                        .add_filter(filter, &[nexo_core::io::EXTENSION])
                        .pick_file(),
                )
                .map(|f| f.path().to_path_buf());
                let _ = tx.send(Msg::Picked(picked));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.dialog_open = false;
            self.toast(tr("Could not open the file dialog."));
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        self.load(path, Target::New);
    }

    pub fn open_sample(&mut self) {
        self.ws.open(nexo_analysis::sample::sample(), None);
        self.opened();
    }

    /// What follows a project coming up as the shown one.
    fn opened(&mut self) {
        self.home = false;
        if let Some(doc) = self.ws.active_mut() {
            doc.view = View::Items;
        }
    }

    // --- Saving -------------------------------------------------------------------------------

    /// Save project `id`; ask for a name first when it has none (or `as_new`).
    pub fn save_doc(&mut self, id: u64, as_new: bool) {
        let Some(doc) = self.ws.docs().iter().find(|d| d.id == id) else {
            return;
        };
        let known = doc.path.clone();
        match known {
            Some(path) if !as_new => self.write(id, path),
            other => self.pick_save(id, other),
        }
    }

    fn pick_save(&mut self, id: u64, current: Option<PathBuf>) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let name = self
            .ws
            .docs()
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.project.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| tr("Project").to_owned());
        let title = tr("Save the project");
        let filter = tr("Nexo projects");
        let spawned = std::thread::Builder::new()
            .name("save-dialog".into())
            .spawn(move || {
                let mut dialog = rfd::AsyncFileDialog::new()
                    .set_title(title)
                    .set_file_name(format!("{name}.{}", nexo_core::io::EXTENSION))
                    .add_filter(filter, &[nexo_core::io::EXTENSION]);
                if let Some(dir) = current.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                let picked =
                    pollster::block_on(dialog.save_file()).map(|f| with_extension(f.path()));
                let _ = tx.send(Msg::SavePicked { id, path: picked });
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.dialog_open = false;
            self.after_save = None;
            self.toast(tr("Could not open the file dialog."));
        }
    }

    /// Write project `id` to `path` on a thread of its own, through a temporary sibling.
    fn write(&mut self, id: u64, path: PathBuf) {
        let Some(doc) = self.ws.docs().iter().find(|d| d.id == id) else {
            self.after_save = None;
            return;
        };
        let (rev, project) = (doc.rev, Arc::clone(&doc.project));
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let target = path.clone();
        let spawned = std::thread::Builder::new()
            .name("save-file".into())
            .spawn(move || {
                let result = project.write(&target).map_err(|e| describe(&e));
                let _ = tx.send(Msg::Saved {
                    id,
                    path: target,
                    rev,
                    result,
                });
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.after_save = None;
            self.toast(tr("Could not start saving."));
        }
    }

    fn saved(&mut self, id: u64, path: PathBuf, rev: u64, result: Result<(), String>) {
        let name = file_name(&path);
        if let Err(e) = result {
            self.after_save = None;
            self.toast(trf("Could not save {}: {}", &[&name, &e]));
            return;
        }
        if let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) {
            doc.mark_saved(rev, path.clone());
        }
        self.settings.remember(&path);
        self.save_settings();
        self.toast(trf("Saved {}", &[&name]));
        if let Some(Pending::Close(close)) = self.after_save.take() {
            if close == id {
                self.close_id(id);
            }
        }
    }

    /// Ask where to write the CSV of the view being shown.
    fn pick_csv(&mut self) {
        let Some((id, view)) = self.ws.active().map(|d| (d.id, d.view)) else {
            self.toast(tr("Open a project to export a table."));
            return;
        };
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let name = csv_name(view);
        let title = tr("Export as CSV");
        let filter = tr("CSV tables");
        let spawned = std::thread::Builder::new()
            .name("csv-dialog".into())
            .spawn(move || {
                let path = pollster::block_on(
                    rfd::AsyncFileDialog::new()
                        .set_title(title)
                        .set_file_name(name)
                        .add_filter(filter, &["csv"])
                        .save_file(),
                )
                .map(|f| f.path().to_path_buf());
                let _ = tx.send(Msg::CsvPicked { id, view, path });
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.dialog_open = false;
            self.toast(tr("Could not open the file dialog."));
        }
    }

    /// Build the table of `view` and write it to `path`, off the window's thread.
    fn write_csv(&mut self, id: u64, view: View, path: PathBuf) {
        let Some(project) = self
            .ws
            .docs()
            .iter()
            .find(|d| d.id == id)
            .map(|d| Arc::clone(&d.project))
        else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("export-csv".into())
            .spawn(move || {
                let text = csv_of(&project, view);
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("table.csv");
                let tmp = path.with_file_name(format!(".{name}.tmp"));
                let result = std::fs::write(&tmp, text.as_bytes())
                    .and_then(|()| std::fs::rename(&tmp, &path))
                    .map(|()| path.clone())
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&tmp);
                        e.to_string()
                    });
                let _ = tx.send(Msg::CsvWritten(result));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.toast(tr("Could not start the export."));
        }
    }

    /// Close project `id` without asking.
    fn close_id(&mut self, id: u64) {
        if let Some(i) = self.ws.docs().iter().position(|d| d.id == id) {
            self.ws.close(i);
            if self.ws.docs().is_empty() {
                self.home = true;
            }
        }
    }

    /// Close project `id`, asking first when it has changes the file does not.
    pub fn request_close(&mut self, id: u64) {
        let dirty = self
            .ws
            .docs()
            .iter()
            .find(|d| d.id == id)
            .is_some_and(|d| d.dirty());
        if dirty {
            self.overlay = Overlay::Unsaved(Pending::Close(id));
        } else {
            self.close_id(id);
        }
    }

    /// Quit, asking first when something would be lost.
    fn request_quit(&mut self) {
        if self.ws.docs().iter().any(|d| d.dirty()) {
            self.overlay = Overlay::Unsaved(Pending::Quit);
        } else {
            self.quit_now();
        }
    }

    fn quit_now(&mut self) {
        self.quitting = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// The answer "save" to the question about closing one project.
    pub fn save_then_close(&mut self, id: u64) {
        self.after_save = Some(Pending::Close(id));
        self.save_doc(id, false);
    }

    /// The answer "discard" to the question about unsaved changes.
    pub fn discard(&mut self, pending: Pending) {
        match pending {
            Pending::Close(id) => self.close_id(id),
            Pending::Quit => self.quit_now(),
        }
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Picked(path) => {
                    self.dialog_open = false;
                    if let Some(path) = path {
                        self.load(path, Target::New);
                    }
                }
                Msg::Loaded {
                    path,
                    target,
                    result,
                } => {
                    self.loading = self.loading.saturating_sub(1);
                    self.loaded(path, target, *result);
                }
                Msg::SavePicked { id, path } => {
                    self.dialog_open = false;
                    match path {
                        Some(path) => self.write(id, path),
                        None => self.after_save = None,
                    }
                }
                Msg::Saved {
                    id,
                    path,
                    rev,
                    result,
                } => self.saved(id, path, rev, result),
                Msg::CsvPicked { id, view, path } => {
                    self.dialog_open = false;
                    if let Some(path) = path {
                        self.write_csv(id, view, path);
                    }
                }
                Msg::CsvWritten(result) => match result {
                    Ok(path) => self.toast(trf("Exported {}", &[&file_name(&path)])),
                    Err(e) => self.toast(trf("Could not export: {}", &[&e])),
                },
                Msg::Analysed { id, rev, analysis } => {
                    if let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) {
                        doc.analysis = *analysis;
                        doc.analysis_rev = Some(rev);
                        doc.analysing = false;
                    }
                }
                Msg::FilesChecked {
                    id,
                    rev,
                    record,
                    reports,
                } => self.files_checked(id, rev, record, reports),
            }
        }
    }

    fn loaded(&mut self, path: PathBuf, target: Target, result: Result<Project, String>) {
        let name = file_name(&path);
        let project = match result {
            Ok(p) => p,
            Err(message) => {
                self.settings.recent.retain(|p| p != &path);
                self.save_settings();
                self.toast(trf("Could not open {}: {}", &[&name, &message]));
                return;
            }
        };
        match target {
            Target::New => {
                self.ws.open(project, Some(path.clone()));
                self.settings.remember(&path);
                self.save_settings();
                self.opened();
            }
            Target::Reload(id) => {
                let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) else {
                    return;
                };
                doc.replace(project);
                self.toast(trf("Reloaded {}", &[&name]));
            }
        }
    }

    // --- The linked files ---------------------------------------------------------------------

    /// Look at the files the artifacts name, and keep their checksums when `record` is set.
    fn check_files(&mut self, id: u64, record: bool) {
        let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) else {
            return;
        };
        let Some(base) = doc
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
        else {
            if record {
                self.toast(tr(
                    "Save the project first: the files' paths are relative to it.",
                ));
            }
            return;
        };
        if doc.checking_files {
            return;
        }
        doc.checking_files = true;
        let (rev, project) = (doc.rev, Arc::clone(&doc.project));
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("check-files".into())
            .spawn(move || {
                let reports = artifacts::check_artifacts(&project, &base);
                let _ = tx.send(Msg::FilesChecked {
                    id,
                    rev,
                    record,
                    reports,
                });
                ctx.request_repaint();
            });
        if spawned.is_err() {
            if let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) {
                doc.checking_files = false;
            }
            self.toast(tr("Could not start checking the files."));
        }
    }

    fn files_checked(&mut self, id: u64, rev: u64, record: bool, reports: Vec<Report>) {
        let now = self.now();
        let mut said: Option<String> = None;
        if let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) {
            doc.checking_files = false;
            if record {
                if doc.rev != rev {
                    said = Some(tr("The project changed meanwhile. Try again.").to_owned());
                } else {
                    let hashes: Vec<(String, String)> = reports
                        .iter()
                        .filter_map(|r| r.hash.clone().map(|h| (r.id.clone(), h)))
                        .collect();
                    let count = hashes.len();
                    let result = doc.edit("", now, |p| {
                        for (id, hash) in &hashes {
                            if let Some(a) = p.item_mut(id).and_then(|i| match &mut i.data {
                                nexo_core::item::Data::Artifact(a) => Some(a),
                                _ => None,
                            }) {
                                a.hash = hash.clone();
                            }
                        }
                        Ok(())
                    });
                    said = Some(match result {
                        Ok(()) => trf("Recorded the checksums of {} files.", &[&count.to_string()]),
                        Err(e) => describe(&e),
                    });
                }
            }
            // What was seen belongs to the revision it was made for; recording changes the
            // project, so the files are looked at again.
            doc.artifacts = if record { None } else { Some((rev, reports)) };
        }
        if let Some(text) = said {
            self.toast(text);
        }
    }

    // --- Checks -------------------------------------------------------------------------------

    /// Keep each project's checks in step with it, on a thread per project.
    fn sync(&mut self, ctx: &egui::Context) {
        let holding = ctx.input(|i| i.pointer.any_down());
        if holding {
            return;
        }
        let mut again = false;
        let mut files: Option<u64> = None;
        for doc in self.ws.docs_mut() {
            if doc.analysis_rev != Some(doc.rev) && !doc.analysing {
                doc.analysing = true;
                let (id, rev, project) = (doc.id, doc.rev, Arc::clone(&doc.project));
                let (tx, wake) = (self.tx.clone(), ctx.clone());
                let spawned = std::thread::Builder::new()
                    .name("analyse".into())
                    .spawn(move || {
                        let analysis = Box::new(Analysis::of(&project));
                        let _ = tx.send(Msg::Analysed { id, rev, analysis });
                        wake.request_repaint();
                    });
                if spawned.is_err() {
                    doc.analysing = false;
                    doc.analysis_rev = Some(doc.rev);
                }
                again = true;
            }
        }
        if let Some(doc) = self.ws.active() {
            let stale = doc
                .artifacts
                .as_ref()
                .is_none_or(|(rev, _)| *rev != doc.rev);
            if doc.view == View::Artifacts && stale && !doc.checking_files && !self.home {
                files = Some(doc.id);
            }
        }
        if let Some(id) = files {
            // A project that was never saved has no folder to look in; nothing to announce.
            self.check_files(id, false);
            if let Some(doc) = self.ws.docs_mut().iter_mut().find(|d| d.id == id) {
                if !doc.checking_files {
                    doc.artifacts = Some((doc.rev, Vec::new()));
                }
            }
        }
        if again {
            ctx.request_repaint();
        }
    }

    // --- Commands -----------------------------------------------------------------------------

    /// Run `change` on the shown project; a refusal is said in a toast. Returns whether it held.
    pub fn edit<T>(
        &mut self,
        key: &str,
        change: impl FnOnce(&mut Project) -> Result<T, nexo_core::Error>,
    ) -> Option<T> {
        let now = self.now();
        let doc = self.ws.active_mut()?;
        match doc.edit(key, now, change) {
            Ok(v) => Some(v),
            Err(e) => {
                self.toast(describe(&e));
                None
            }
        }
    }

    fn add(&mut self, kind: Kind) {
        let now = self.now();
        let title = match kind {
            Kind::Requirement => tr("New requirement"),
            Kind::Part => tr("New part"),
            Kind::Verification => tr("New verification"),
            Kind::Risk => tr("New risk"),
            Kind::Artifact => tr("New file"),
        };
        let Some(doc) = self.ws.active_mut() else {
            self.toast(tr("Open a project first."));
            return;
        };
        match doc.add(kind, title, now) {
            Ok(_) => {
                doc.view = View::Items;
                doc.kind_filter = None;
                doc.filter.clear();
                self.home = false;
            }
            Err(e) => self.toast(describe(&e)),
        }
    }

    fn move_selected(&mut self, to: Option<State>) {
        let now = self.now();
        let Some(doc) = self.ws.active_mut() else {
            return;
        };
        let Some(item) = doc.selected() else {
            self.toast(tr("Select an item first."));
            return;
        };
        let to = to.or(match item.state {
            State::Released => Some(State::InReview),
            State::InReview | State::Obsolete => Some(State::Draft),
            State::Draft => None,
        });
        let Some(to) = to else {
            self.toast(tr("It is already a draft."));
            return;
        };
        if let Err(e) = doc.move_selected(to, now) {
            self.toast(describe(&e));
        }
    }

    fn show_view(&mut self, view: View) {
        self.home = false;
        if let Some(doc) = self.ws.active_mut() {
            doc.view = view;
        }
    }

    fn toggle(&mut self, pick: fn(&mut Settings) -> &mut bool) {
        let flag = pick(&mut self.settings);
        *flag = !*flag;
        self.save_settings();
    }

    /// Capture the baseline `name` of the shown project.
    pub fn capture_baseline(&mut self, name: &str) {
        let at = today();
        let name = name.to_owned();
        if self.edit("", |p| p.capture_baseline(&name, &at)).is_some() {
            self.toast(trf("Captured the baseline {}", &[name.trim()]));
        }
    }

    /// Open an engineering change naming the selected item, when there is one.
    pub fn open_change(&mut self, title: &str, reason: &str) {
        let selected = self
            .ws
            .active()
            .and_then(|d| d.selection.clone())
            .and_then(|s| Id::parse(&s).ok());
        let affected: Vec<Id> = selected.into_iter().collect();
        let (title, reason) = (title.to_owned(), reason.to_owned());
        if let Some(id) = self.edit("", |p| p.add_change(&title, &reason, &affected)) {
            if let Some(doc) = self.ws.active_mut() {
                doc.change = Some(id.as_str().to_owned());
                doc.view = View::Changes;
            }
            self.toast(trf("Opened the change {}", &[id.as_str()]));
        }
    }

    pub fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Open => self.pick_open(),
            Cmd::ExportCsv => self.pick_csv(),
            Cmd::Reload => {
                let target = self
                    .ws
                    .active()
                    .and_then(|d| d.path.clone().map(|p| (d.id, p)));
                match target {
                    Some((id, path)) => self.load(path, Target::Reload(id)),
                    None => self.toast(tr(
                        "This project is not a file yet, so there is nothing to reload.",
                    )),
                }
            }
            Cmd::CloseDocument => {
                if let Some(id) = self.ws.active().map(|d| d.id) {
                    self.request_close(id);
                }
            }
            Cmd::New => {
                self.ws.open(Project::new(""), None);
                self.opened();
            }
            Cmd::Save | Cmd::SaveAs => {
                if let Some(id) = self.ws.active().map(|d| d.id) {
                    self.save_doc(id, cmd == Cmd::SaveAs);
                }
            }
            Cmd::Undo => {
                if let Some(doc) = self.ws.active_mut() {
                    if !doc.undo() {
                        self.toast(tr("Nothing to undo."));
                    }
                }
            }
            Cmd::Redo => {
                if let Some(doc) = self.ws.active_mut() {
                    if !doc.redo() {
                        self.toast(tr("Nothing to redo."));
                    }
                }
            }
            Cmd::AddRequirement => self.add(Kind::Requirement),
            Cmd::AddPart => self.add(Kind::Part),
            Cmd::AddVerification => self.add(Kind::Verification),
            Cmd::AddRisk => self.add(Kind::Risk),
            Cmd::AddArtifact => self.add(Kind::Artifact),
            Cmd::Delete => {
                let now = self.now();
                if let Some(doc) = self.ws.active_mut() {
                    match doc.delete_selected(now) {
                        Ok(Some(id)) => self.toast(trf("Deleted {}", &[&id])),
                        Ok(None) => {}
                        Err(e) => self.toast(describe(&e)),
                    }
                }
            }
            Cmd::ToReview => self.move_selected(Some(State::InReview)),
            Cmd::Release => self.move_selected(Some(State::Released)),
            Cmd::Reopen => self.move_selected(None),
            Cmd::MakeObsolete => self.move_selected(Some(State::Obsolete)),
            Cmd::NewChange => {
                if self.ws.active().is_some() {
                    self.overlay = Overlay::Change {
                        title: String::new(),
                        reason: String::new(),
                    };
                }
            }
            Cmd::CaptureBaseline => {
                if let Some(doc) = self.ws.active() {
                    let n = doc.project.baselines.len() + 1;
                    self.overlay = Overlay::Baseline(trf("Baseline {}", &[&n.to_string()]));
                }
            }
            Cmd::RecordArtifacts => {
                if let Some(id) = self.ws.active().map(|d| d.id) {
                    self.check_files(id, true);
                }
            }
            Cmd::ShowItems => self.show_view(View::Items),
            Cmd::ShowMatrix => self.show_view(View::Matrix),
            Cmd::ShowTrace => self.show_view(View::Trace),
            Cmd::ShowBom => self.show_view(View::Bom),
            Cmd::ShowFmea => self.show_view(View::Fmea),
            Cmd::ShowChanges => self.show_view(View::Changes),
            Cmd::ShowBaselines => self.show_view(View::Baselines),
            Cmd::ShowArtifacts => self.show_view(View::Artifacts),
            Cmd::ToggleNavigator => self.toggle(|s| &mut s.show_navigator),
            Cmd::ToggleProperties => self.toggle(|s| &mut s.show_properties),
            Cmd::ToggleBottomPanel => self.toggle(|s| &mut s.show_results),
            Cmd::Home => self.home = true,
            Cmd::NextFinding | Cmd::PreviousFinding => {
                self.home = false;
                if !self.settings.show_results {
                    self.settings.show_results = true;
                    self.save_settings();
                }
                if let Some(doc) = self.ws.active_mut() {
                    if let Some(subject) = doc.step_finding(cmd == Cmd::NextFinding) {
                        doc.select(Some(subject));
                    }
                }
            }
            Cmd::NextDocument => {
                self.ws.step(true);
                self.home = false;
            }
            Cmd::PreviousDocument => {
                self.ws.step(false);
                self.home = false;
            }
            Cmd::CommandSearch => self.overlay = Overlay::Search(String::new()),
            Cmd::Preferences => self.overlay = Overlay::Preferences,
            Cmd::KeyboardShortcuts => self.overlay = Overlay::Shortcuts(String::new()),
            Cmd::CheckForUpdates => self.updates.start(true),
            Cmd::About => self.overlay = Overlay::About,
            Cmd::Quit => self.request_quit(),
        }
    }

    /// Link `from` to `to` in the shown project; a refusal is said in a toast.
    pub fn link(&mut self, from: &str, kind: LinkKind, to: &str, quantity: Option<f64>) -> bool {
        let (a, b) = match (Id::parse(from), Id::parse(to)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                self.toast(describe(&e));
                return false;
            }
        };
        let mut link = nexo_core::Link::new(a, b, kind);
        if let Some(q) = quantity {
            link = link.with_quantity(q);
        }
        self.edit("", |p| p.add_link(link)).is_some()
    }

    /// Runs the commands whose shortcut was pressed this frame.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.overlay != Overlay::None {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        // Most specific first: egui matches a shortcut even when Shift or Alt are also held.
        let mut table: Vec<(Cmd, egui::KeyboardShortcut)> = Cmd::ALL
            .iter()
            .filter(|c| !(typing && (c.is_plain_key() || c.is_text_edit_key())))
            .filter_map(|c| c.shortcut().map(|s| (*c, s)))
            .collect();
        table.sort_by_key(|(_, s)| {
            std::cmp::Reverse(u8::from(s.modifiers.shift) + u8::from(s.modifiers.alt))
        });
        let mut commands = Vec::new();
        ctx.input_mut(|i| {
            for (cmd, s) in &table {
                if i.consume_shortcut(s) {
                    commands.push(*cmd);
                }
            }
        });
        for cmd in commands {
            self.run(cmd);
        }
    }

    /// Opens what the file manager handed over since the last frame, each in its own tab, and
    /// brings the window forward.
    fn open_from_file_manager(&mut self, ctx: &egui::Context) {
        let files = self.opener.take_files();
        if files.is_empty() {
            return;
        }
        // Focus alone is ignored while the window is minimized.
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        for path in files {
            self.load(path, Target::New);
        }
    }

    /// Projects dropped on the window open.
    fn dropped(&mut self, ctx: &egui::Context) {
        let files: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in files {
            self.load(path, Target::New);
        }
    }
}

/// `path` with the project extension when it has none.
fn with_extension(path: &Path) -> PathBuf {
    if path.extension().is_some() {
        path.to_path_buf()
    } else {
        path.with_extension(nexo_core::io::EXTENSION)
    }
}

/// A folder's name for a path, for Home.
pub fn folder_of(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |p| p.display().to_string())
}

/// The suggested name of the CSV of a view.
fn csv_name(view: View) -> &'static str {
    match view {
        View::Matrix => "verification-matrix.csv",
        View::Bom => "bill-of-materials.csv",
        View::Fmea => "risks.csv",
        _ => "checks.csv",
    }
}

/// The CSV of a view: the matrix, the bill of materials and the risk table have their own, and
/// any other view exports the findings of the checks.
fn csv_of(project: &Project, view: View) -> String {
    use nexo_analysis::export;
    match view {
        View::Matrix => export::matrix_csv(&nexo_analysis::coverage::coverage(project)),
        View::Bom => match nexo_analysis::bom::roots(project)
            .first()
            .and_then(|root| nexo_analysis::bom::bom(project, root).ok())
        {
            Some(bom) => export::bom_csv(&bom),
            None => String::new(),
        },
        View::Fmea => export::fmea_csv(&nexo_analysis::fmea::fmea(project)),
        _ => export::findings_csv(&nexo_analysis::check::check(project)),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_appearance(&ctx);
        self.updates.tick(&ctx);
        self.poll();

        let decorated = !self.ndl_controls();
        if self.decorated != Some(decorated) {
            if self.decorated.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(decorated));
            }
            self.decorated = Some(decorated);
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.ws.docs().iter().any(|d| d.dirty())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.overlay = Overlay::Unsaved(Pending::Quit);
        }

        self.dropped(&ctx);
        self.open_from_file_manager(&ctx);
        self.shortcuts(&ctx);
        self.sync(&ctx);
        ui::show(ui, self);
        let idle = !self.ws.docs().iter().any(|d| d.dirty());
        self.updates.show(&ctx, idle);

        #[cfg(target_os = "linux")]
        if let Some(menu) = &self.menu {
            for id in menu.take() {
                if let Some(cmd) = Cmd::from_id(&id) {
                    self.run(cmd);
                }
            }
        }

        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| t.until > now);
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self
            .ws
            .docs()
            .iter()
            .any(|d| d.analysing || d.checking_files)
        {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.window_fill.to_normalized_gamma_f32()
    }
}
