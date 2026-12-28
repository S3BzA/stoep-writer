//! The application: which screen is showing, and what every screen shares.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Context, Key, OutputCommand, RichText, Ui, ViewportCommand, vec2};
use stoep_core::fonts::{Catalogue, FontSet};
use stoep_core::model::Medium;
use stoep_core::project::{Library, Project, is_in_project};

use crate::frame;
use crate::library::{Go, LibraryScreen};
use crate::preferences;
use crate::settings::Settings;
use crate::theme::{self, Palette};
use crate::typefaces;
use crate::widgets::{count, dialog, primary, quiet};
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
    /// A new main folder, waiting to hear what happens to the projects in
    /// the old one.
    moving: Option<PathBuf>,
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

    /// Lets the writer choose another main folder.
    pub fn pick_library(&mut self) {
        let start = rfd::FileDialog::new().set_directory(&self.library.root);
        if let Some(folder) = start.set_title("Where should your projects be kept?").pick_folder() {
            self.change_library(folder);
        }
    }

    /// Changes the main folder. If there are projects in the old one, asks
    /// first whether they should come along.
    pub fn change_library(&mut self, to: PathBuf) {
        let same = |a: &Path, b: &Path| {
            a == b || a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
        };
        if same(&to, &self.library.root) {
            return;
        }
        if is_in_project(&to) {
            self.fail("That folder belongs to a project. Please choose one outside it.");
        } else if self.library.list().is_empty() {
            self.set_library(to);
        } else {
            self.moving = Some(to);
        }
    }

    fn set_library(&mut self, root: PathBuf) {
        self.settings.library = (root != self.places.library).then(|| root.clone());
        self.library = Library::new(root);
    }

    fn ask_about_moving(&mut self, ctx: &Context) {
        let Some(to) = self.moving.clone() else { return };
        let old = self.library.root.clone();
        let projects = count(self.library.list().len(), "project", "projects");
        let (mut bring, mut leave, mut cancel) = (false, false, false);
        cancel |= dialog(ctx, "move-projects", "Move your projects too?", 440.0, |ui| {
            let path = |ui: &mut Ui, name: &str, path: &Path| {
                ui.weak(name);
                ui.add(egui::Label::new(path.display().to_string()).wrap());
                ui.add_space(4.0);
            };
            path(ui, &format!("You have {projects} in"), &old);
            path(ui, "New projects will be saved in", &to);
            ui.label("Projects left in the old folder are safe, but won’t be listed here.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                bring = primary(ui, &self.palette, "Move them too").clicked();
                leave = ui.button("Leave them there").clicked();
                cancel |= quiet(ui, "Cancel").clicked();
            });
        });
        if bring {
            let (moved, left) = self.library.move_all(&to);
            if moved > 0 {
                self.set_library(to);
            }
            if left.is_empty() {
                self.say(format!("Moved {projects}"));
            } else {
                let left = left.join(", ");
                self.fail(format!("Could not move {left}. Still in {}.", old.display()));
            }
        } else if leave {
            self.set_library(to);
        }
        if bring || leave || cancel {
            self.moving = None;
        }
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
    /// Tests have none.
    #[cfg(windows)]
    window: Option<frame::System>,
}

impl App {
    /// The application in a window of its own.
    pub fn open(places: Places, #[allow(unused)] cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            #[cfg(windows)]
            window: cc.winit_window().cloned(),
            ..Self::new(places)
        }
    }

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
                moving: None,
                toast: None,
            },
            dressed: None,
            typeset: None,
            interface,
            saved_settings: settings,
            window_title: String::new(),
            cannot_close: None,
            close_anyway: false,
            #[cfg(windows)]
            window: None,
        }
    }

    /// As if the writer had picked this folder, which tests cannot do.
    pub fn change_library(&mut self, to: PathBuf) {
        self.common.change_library(to);
    }

    #[cfg(test)]
    pub fn common(&self) -> &Common {
        &self.common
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
                self.common.settings.languages = meta.languages.clone();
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
        }
        self.common.ask_about_moving(&ctx);
        if let Screen::Library(library) = &mut self.screen {
            library.follow(&self.common.library);
        }
        if self.common.settings != self.saved_settings && !ctx.input(|i| i.pointer.any_down()) {
            self.saved_settings = self.common.settings.clone();
            if let Err(e) = self.saved_settings.save(&self.common.places.settings) {
                self.common.fail(format!("Could not save preferences: {e:#}"));
            }
        }
        self.toast(&ctx);
        // Focus mode fills the screen, with nothing on it but the page.
        if !self.common.focus {
            let is_workspace = matches!(self.screen, Screen::Workspace(_));
            frame::show(&ctx, &self.common.palette, is_workspace);
        }
        self.window_title(&ctx);
    }

    fn leave_project(&mut self, ctx: &Context) {
        self.common.set_focus(ctx, false);
        self.common.toast = None;
        if let Screen::Workspace(workspace) = &mut self.screen
            && let Err(e) = workspace.rename_folder()
        {
            self.common.fail(format!("Your work is saved, but its folder has its old name: {e:#}"));
        }
        self.screen = Screen::Library(Box::new(LibraryScreen::new(&self.common.library)));
    }

    /// Applies the theme and fonts whenever they change.
    fn dress(&mut self, ctx: &Context) {
        let system_is_dark = ctx.system_theme() == Some(egui::Theme::Dark);
        self.common.palette = self.common.settings.palette(system_is_dark);
        if self.dressed != Some(self.common.palette) {
            theme::apply(ctx, &self.common.palette);
            #[cfg(windows)]
            if let Some(window) = &self.window {
                frame::tint(window, &self.common.palette);
            }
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
        // eframe leaves links to us. This is not in `Self::ui`, since tests
        // should not open a browser.
        let is_link = |c: &mut OutputCommand| matches!(c, OutputCommand::OpenUrl(_));
        let links: Vec<_> = ui.output_mut(|o| o.commands.extract_if(.., is_link).collect());
        for link in links {
            if let OutputCommand::OpenUrl(link) = link
                && open::that_detached(&link.url).is_err()
            {
                self.common.fail(format!("Could not open your browser. The page is {}", link.url));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Screen::Workspace(workspace) = &mut self.screen
            && !self.close_anyway
        {
            // `closing` has already saved; this catches being shut down.
            let _ = workspace.save().and_then(|_| workspace.rename_folder());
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
