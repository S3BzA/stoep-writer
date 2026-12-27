//! The application: which screen is showing, and what every screen shares.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Context, Key, RichText, Ui, ViewportCommand, vec2};
use stoep_core::fonts::{Catalogue, FontSet};
use stoep_core::model::Medium;
use stoep_core::project::{Library, Project};

use crate::library::{Go, LibraryScreen};
use crate::preferences;
use crate::settings::Settings;
use crate::theme::{self, Palette};
use crate::typefaces;
use crate::widgets::{dialog, quiet};
use crate::workspace::Workspace;

/// Where Stoep Writer keeps things on this computer.
#[derive(Clone)]
pub struct Places {
    pub settings: PathBuf,
    pub library: PathBuf,
}

impl Places {
    /// `STOEP_HOME` keeps everything in one folder, for testing or for
    /// carrying on a memory stick.
    pub fn find() -> Self {
        if let Some(home) = std::env::var_os("STOEP_HOME").map(PathBuf::from) {
            return Self::inside(home);
        }
        let config =
            |name| directories::ProjectDirs::from("", "", name).map(|d| d.config_dir().to_owned());
        let settings = config("Stoep Writer").unwrap_or_else(|| PathBuf::from("."));
        if let Some(old) = config("Scrypted") {
            carry_over(&old.join("preferences.toml"), &settings.join("preferences.toml"));
        }
        let documents = directories::UserDirs::new()
            .and_then(|d| d.document_dir().map(ToOwned::to_owned))
            .unwrap_or_else(|| settings.clone());
        Self {
            settings: settings.join("preferences.toml"),
            library: documents.join("Stoep Writer"),
        }
    }

    pub fn inside(home: PathBuf) -> Self {
        Self { settings: home.join("preferences.toml"), library: home.join("Projects") }
    }
}

/// Keeps the preferences from before the application was renamed.
fn carry_over(old: &Path, new: &Path) {
    if old.is_file() && !new.exists() {
        // Without them the application starts with the usual preferences.
        let _ = new.parent().map(std::fs::create_dir_all);
        let _ = std::fs::copy(old, new);
    }
}

pub struct Toast {
    pub text: String,
    /// When it goes away; `None` until first shown.
    until: Option<f64>,
    pub is_error: bool,
    /// A file to offer to show.
    pub file: Option<PathBuf>,
}

/// What every screen can reach.
pub struct Common {
    pub settings: Settings,
    pub places: Places,
    pub library: Library,
    pub palette: Palette,
    pub fonts: Catalogue,
    pub preferences_open: bool,
    /// Hide everything but the page.
    pub focus: bool,
    toast: Option<Toast>,
}

impl Common {
    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), until: None, is_error: false, file: None });
    }

    pub fn say_file(&mut self, text: impl Into<String>, file: PathBuf) {
        self.toast =
            Some(Toast { text: text.into(), until: None, is_error: false, file: Some(file) });
    }

    pub fn fail(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), until: None, is_error: true, file: None });
    }

    /// The chosen font for a medium, or the bundled one if it has gone.
    pub fn font(&mut self, medium: Medium) -> Arc<FontSet> {
        let name = self.settings.font(medium).0.to_owned();
        self.fonts.load(&name).unwrap_or_else(|| {
            let default = Settings::default();
            self.fonts.load(default.font(medium).0).expect("the bundled fonts always load")
        })
    }

    /// Follows a change of the library folder in the preferences.
    fn library_moved(&mut self) -> bool {
        let root = self.settings.library.as_ref().unwrap_or(&self.places.library);
        if self.library.root == *root {
            return false;
        }
        self.library = Library::new(root.clone());
        true
    }

    pub fn set_focus(&mut self, ctx: &Context, on: bool) {
        if self.focus != on {
            self.focus = on;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
            if on {
                self.say("Press Esc to leave focus mode");
            }
        }
    }
}

enum Screen {
    Library(Box<LibraryScreen>),
    Workspace(Box<Workspace>),
}

pub struct App {
    common: Common,
    screen: Screen,
    dressed: Option<Palette>,
    /// The page font currently handed to egui.
    typeset: Option<Arc<FontSet>>,
    interface: Option<Arc<FontSet>>,
    saved_settings: Settings,
    window_title: String,
    /// Closing failed to save; the writer decides what happens next.
    cannot_close: Option<String>,
    close_anyway: bool,
}

impl App {
    pub fn new(places: Places) -> Self {
        let settings = Settings::load(&places.settings);
        let root = settings.library.clone().unwrap_or_else(|| places.library.clone());
        let library = Library::new(root);
        let mut fonts = Catalogue::default();
        // The system's own interface font makes menus feel at home.
        let interface = ["Segoe UI", "SF Pro Text", "Helvetica Neue", "Cantarell", "Noto Sans"]
            .iter()
            .find_map(|name| fonts.load(name));
        let palette = settings.palette(false);
        Self {
            screen: Screen::Library(Box::new(LibraryScreen::new(&library))),
            common: Common {
                settings: settings.clone(),
                places,
                library,
                palette,
                fonts,
                preferences_open: false,
                focus: false,
                toast: None,
            },
            dressed: None,
            typeset: None,
            interface,
            saved_settings: settings,
            window_title: String::new(),
            cannot_close: None,
            close_anyway: false,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.dress(&ctx);
        self.closing(&ctx);

        let go = match &mut self.screen {
            Screen::Library(library) => library.show(ui, &mut self.common),
            Screen::Workspace(workspace) => {
                if workspace.show(ui, &mut self.common) {
                    self.leave_project(&ctx);
                }
                None
            }
        };
        match go {
            Some(Go::Open(dir)) => match Project::open(&dir) {
                Ok((project, doc)) => {
                    self.screen = Screen::Workspace(Box::new(Workspace::new(
                        &ctx,
                        project,
                        doc,
                        &mut self.common,
                    )));
                }
                Err(e) => self.common.fail(format!("Could not open that project: {e:#}")),
            },
            Some(Go::Create(meta)) => {
                if self.common.settings.author.is_empty() {
                    self.common.settings.author = meta.author.clone();
                }
                let made = self.common.library.create(meta);
                match made.and_then(|p| Project::open(&p.dir)) {
                    Ok((project, doc)) => {
                        self.screen = Screen::Workspace(Box::new(Workspace::new(
                            &ctx,
                            project,
                            doc,
                            &mut self.common,
                        )));
                    }
                    Err(e) => self.common.fail(format!("Could not create it: {e:#}")),
                }
            }
            None => {}
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Comma)) {
            self.common.preferences_open = !self.common.preferences_open;
        }
        if self.common.preferences_open {
            let medium = match &self.screen {
                Screen::Workspace(w) => Some(w.medium()),
                Screen::Library(_) => None,
            };
            preferences::show(&ctx, &mut self.common, medium);
            if let Screen::Library(_) = self.screen
                && self.common.library_moved()
            {
                self.screen = Screen::Library(Box::new(LibraryScreen::new(&self.common.library)));
            }
        }
        if self.common.settings != self.saved_settings && !ctx.input(|i| i.pointer.any_down()) {
            self.saved_settings = self.common.settings.clone();
            if let Err(e) = self.saved_settings.save(&self.common.places.settings) {
                self.common.fail(format!("Could not save preferences: {e:#}"));
            }
        }
        self.toast(&ctx);
        self.window_title(&ctx);
    }

    fn leave_project(&mut self, ctx: &Context) {
        self.common.set_focus(ctx, false);
        self.common.toast = None;
        self.common.library_moved();
        self.screen = Screen::Library(Box::new(LibraryScreen::new(&self.common.library)));
    }

    /// Applies the theme and fonts whenever they change.
    fn dress(&mut self, ctx: &Context) {
        let system_is_dark = ctx.system_theme() == Some(egui::Theme::Dark);
        self.common.palette = self.common.settings.palette(system_is_dark);
        if self.dressed != Some(self.common.palette) {
            theme::apply(ctx, &self.common.palette);
            ctx.options_mut(|o| o.zoom_with_keyboard = false);
            self.dressed = Some(self.common.palette);
        }
        let medium = match &self.screen {
            Screen::Workspace(w) => w.medium(),
            Screen::Library(_) => Medium::Novel,
        };
        let page = self.common.font(medium);
        if self.typeset.as_ref().is_none_or(|t| !Arc::ptr_eq(t, &page)) {
            let serif = self.common.fonts.load(stoep_core::fonts::BOOK_FONT);
            let serif = serif.expect("the bundled fonts always load");
            typefaces::install(ctx, &serif, &page, self.interface.as_deref());
            self.typeset = Some(page);
            ctx.request_repaint();
        }
    }

    /// Never lets the window close over work that could not be saved.
    fn closing(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.close_anyway
            && let Screen::Workspace(workspace) = &mut self.screen
            && let Err(e) = workspace.save()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cannot_close = Some(format!("{e:#}"));
        }
        let Some(problem) = self.cannot_close.clone() else { return };
        let mut stay = false;
        stay |= dialog(ctx, "cannot-close", "Your last changes are not saved", 400.0, |ui| {
            ui.label(problem);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                stay |= ui.button("Keep writing").clicked();
                if quiet(ui, "Close without saving").clicked() {
                    self.close_anyway = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
        if stay {
            self.cannot_close = None;
        }
    }

    fn toast(&mut self, ctx: &Context) {
        let Some(toast) = &mut self.common.toast else { return };
        let now = ctx.input(|i| i.time);
        // Problems stay until they are dismissed.
        let until = *toast.until.get_or_insert(now + 5.0);
        let mut close = !toast.is_error && now > until;
        let p = self.common.palette;
        egui::Area::new(egui::Id::unique("toast"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -52.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(16, 10)).show(
                    ui,
                    |ui| {
                        ui.set_max_width(520.0);
                        ui.horizontal(|ui| {
                            let colour = if toast.is_error { p.spelling } else { p.ink };
                            ui.label(RichText::new(&toast.text).color(colour));
                            if let Some(file) = &toast.file
                                && ui.button("Show in folder").clicked()
                            {
                                let _ = open::that_detached(file.parent().unwrap_or(file));
                                close = true;
                            }
                            if toast.is_error {
                                close |= quiet(ui, "Dismiss").clicked();
                            }
                        });
                    },
                );
            });
        if close {
            self.common.toast = None;
        } else if !toast.is_error {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn window_title(&mut self, ctx: &Context) {
        let title = match &self.screen {
            Screen::Library(_) => "Stoep Writer".to_owned(),
            Screen::Workspace(w) => format!("{} – Stoep Writer", w.title()),
        };
        if title != self.window_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        Self::ui(self, ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Screen::Workspace(workspace) = &mut self.screen
            && !self.close_anyway
        {
            // `closing` has already saved; this catches being shut down.
            let _ = workspace.save();
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        self.common.palette.desk.to_normalized_gamma_f32()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_are_carried_over_once() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old.toml"), dir.path().join("new/preferences.toml"));
        carry_over(&old, &new);
        assert!(!new.exists());
        std::fs::write(&old, "zoom = 1.5").unwrap();
        carry_over(&old, &new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "zoom = 1.5");
        std::fs::write(&new, "zoom = 2.0").unwrap();
        carry_over(&old, &new);
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "zoom = 2.0");
    }
}
