//! The first screen: every project, and the way to start a new one.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use chrono::NaiveDate;
use eframe::egui::{
    self, Align2, Atom, CornerRadius, Margin, Rect, RichText, Role, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use stoep_core::language::Language;
use stoep_core::layout::{BookFormat, Paper};
use stoep_core::model::Medium;
use stoep_core::project::{COPIES_KEPT, Entry, Library, Meta};

use crate::app::Common;
use crate::frame;
use crate::greeting;
use crate::guides;
use crate::pattern::{self, Fade};
use crate::settings::Sort;
use crate::theme::{Palette, serif};
use crate::widgets::{choices, count, dialog, field, name_field, primary, quiet, row, title};

const CARD: egui::Vec2 = vec2(232.0, 168.0);

/// Beside a project's author.
pub const OWN_AUTHOR: &str = "Changing this name changes it for this project only.";

pub struct LibraryScreen {
    /// The folder that `entries` came from.
    root: PathBuf,
    entries: Vec<Entry>,
    search: String,
    /// Only projects of this kind are showing.
    only: Option<Medium>,
    shelving: Option<Shelving>,
    draft: Option<Meta>,
    deleting: Option<Entry>,
    /// A damaged project, and what to do about it.
    mending: Option<Entry>,
    /// The project whose safety copies are showing.
    copies: Option<(Entry, Vec<(NaiveDate, Entry)>)>,
    /// Help is open, at this topic.
    help: Option<usize>,
    /// What has been typed on the very first screen.
    name: Option<String>,
}

/// A shelf that is getting a name, and what is to go on it.
struct Shelving {
    entries: Vec<Entry>,
    /// What it is called now, if it is not a new one.
    old: String,
    name: String,
}

/// What the writer wants done with a project.
enum Act {
    Open,
    Show,
    Duplicate,
    Copies,
    Shelve(String),
    NewShelf,
    Delete,
}

pub enum Go {
    Open(PathBuf),
    Create(Meta),
}

impl LibraryScreen {
    pub fn new(library: &Library) -> Self {
        Self {
            root: library.root.clone(),
            entries: library.list(),
            search: String::new(),
            only: None,
            shelving: None,
            draft: None,
            deleting: None,
            mending: None,
            copies: None,
            help: None,
            name: None,
        }
    }

    /// Lists the projects again if the main folder has changed.
    pub fn follow(&mut self, library: &Library) {
        if self.root != library.root {
            self.root = library.root.clone();
            self.entries = library.list();
        }
    }

    pub fn show(&mut self, ui: &mut Ui, common: &mut Common) -> Option<Go> {
        if !common.settings.welcomed {
            self.introduce(ui, common);
            return None;
        }
        let mut go = None;
        let p = common.palette;
        let margin = Margin::symmetric(48, 36);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.desk).inner_margin(margin))
            .show(ui, |ui| {
                pattern::paint(ui.painter(), ui.ctx().content_rect(), &p, Fade::Up);
                handle(ui, 98.0);
                let bar = vec2(ui.available_width(), 62.0);
                let across = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(bar, across, |ui| {
                    if quiet(ui, "Preferences").clicked() {
                        common.preferences_open = true;
                    }
                    if quiet(ui, "Help").on_hover_text("F1").clicked() {
                        self.help = Some(0);
                    }
                    if !self.entries.is_empty() && primary(ui, &p, "New project").clicked() {
                        self.start(common);
                    }
                    // Last, so that a long name gives way to the buttons.
                    let down = egui::Layout::top_down(egui::Align::Min);
                    ui.with_layout(down, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.weak("Stoep Writer");
                        let (greeting, again) = greeting::now(&common.settings.author);
                        ui.add(egui::Label::new(title(&greeting, 34.0)).truncate());
                        ui.ctx().request_repaint_after(again);
                    });
                });
                ui.add_space(24.0);
                if self.entries.is_empty() {
                    self.welcome(ui, common);
                } else {
                    if self.entries.len() > 1 {
                        self.finder(ui, common);
                        ui.add_space(14.0);
                    }
                    go = self.cards(ui, common);
                }
            });
        if let Some(meta) = self.new_project(ui.ctx(), common) {
            go = Some(Go::Create(meta));
        }
        self.confirm_delete(ui.ctx(), common);
        self.mend(ui.ctx(), common);
        self.safety_copies(ui.ctx(), common);
        self.name_shelf(ui.ctx(), common);
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1)) {
            self.help = if self.help.is_some() { None } else { Some(0) };
        }
        if let Some(topic) = &mut self.help
            && !guides::help(ui.ctx(), common, topic)
        {
            self.help = None;
        }
        go
    }

    /// The very first screen, which asks who is writing.
    fn introduce(&mut self, ui: &mut Ui, common: &mut Common) {
        let p = common.palette;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.desk)).show(ui, |ui| {
            pattern::paint(ui.painter(), ui.ctx().content_rect(), &p, Fade::Up);
            handle(ui, frame::HEIGHT);
        });
        let name = self.name.get_or_insert_with(|| common.settings.author.clone());
        let (mut keep, mut skip) = (false, false);
        egui::Area::new(egui::Id::unique("introduce"))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).inner_margin(32).show(ui, |ui| {
                    ui.set_width(400.0);
                    ui.label(title("Welcome to Stoep Writer", 30.0));
                    ui.add_space(2.0);
                    ui.label("A quiet place to write books, screenplays and poetry.");
                    ui.add_space(20.0);
                    let field = field(ui, "What is your name?", name, "Your name");
                    // Before asking for the keyboard, which Enter has let go of.
                    keep = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.memory(|m| m.focused().is_none()) {
                        field.request_focus();
                    }
                    ui.add_space(4.0);
                    let note = "Used to greet you, and as the author of your new projects. Any \
                                project can have a different name on it.";
                    ui.add(egui::Label::new(RichText::new(note).small().weak()).wrap());
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        keep |= primary(ui, &p, "Continue").clicked();
                        skip = quiet(ui, "Skip for now").clicked();
                    });
                });
            });
        if keep {
            common.settings.author = name.trim().to_owned();
        }
        if keep || skip {
            common.settings.welcomed = true;
            self.name = None;
            ui.ctx().request_repaint();
        }
    }

    fn start(&mut self, common: &Common) {
        let mut meta = Meta::new("", &common.settings.author, Medium::Novel);
        meta.set_languages(common.settings.languages.clone());
        self.draft = Some(meta);
    }

    fn welcome(&mut self, ui: &mut Ui, common: &Common) {
        ui.add_space(ui.available_height() * 0.22);
        ui.vertical_centered(|ui| {
            ui.label(title("Every story starts with an empty page.", 28.0));
            ui.add_space(4.0);
            ui.weak("Start a book, a screenplay or some prose. Stoep Writer takes care of the formatting.");
            ui.add_space(18.0);
            if primary(ui, &common.palette, "Start writing").clicked() {
                self.start(common);
            }
        });
    }

    /// Ways to find one project among many.
    fn finder(&mut self, ui: &mut Ui, common: &mut Common) {
        let width = if ui.available_width() < 700.0 { 140.0 } else { 180.0 };
        ui.horizontal(|ui| {
            let search = egui::TextEdit::singleline(&mut self.search)
                .hint_text("Find a project")
                .desired_width(width);
            let search = ui.add(search).on_hover_text("By title, author or shelf (Ctrl+F)");
            name_field(&search, "Find a project", &self.search);
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
                search.request_focus();
            }
            let kinds = [
                (Medium::Novel, "Books"),
                (Medium::Screenplay, "Screenplays"),
                (Medium::Prose, "Prose"),
            ];
            let there_is = |kind| self.entries.iter().any(|e| e.meta.medium == kind);
            let mut options = vec![(None, "All")];
            options.extend(kinds.iter().filter(|k| there_is(k.0)).map(|k| (Some(k.0), k.1)));
            if options.len() > 2 {
                ui.add_space(8.0);
                choices(ui, &mut self.only, &options);
            } else {
                self.only = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let options = [(Sort::Title, "A to Z"), (Sort::Latest, "Latest first")];
                choices(ui, &mut common.settings.sort, &options);
            });
        });
    }

    fn cards(&mut self, ui: &mut Ui, common: &mut Common) -> Option<Go> {
        let mut act = None;
        let is_found =
            |e: &&Entry| self.only.is_none_or(|m| e.meta.medium == m) && e.matches(&self.search);
        let found: Vec<&Entry> = self.entries.iter().filter(is_found).collect();
        let is_searching = self.only.is_some() || !self.search.trim().is_empty();
        let names = shelf_names(&self.entries);
        let (mut rename, mut show_all) = (None, false);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if found.is_empty() {
                ui.horizontal(|ui| {
                    ui.weak("No project matches that.");
                    show_all = ui.button("Show all projects").clicked();
                });
            }
            for (shelf, entries) in shelves(&found, common.settings.sort) {
                // While there are no shelves, nothing needs to be said about them.
                if !names.is_empty() {
                    let folded = &mut common.settings.folded;
                    // What has been searched for is never out of sight.
                    let is_open = is_searching || !folded.contains(&shelf);
                    let heading = heading(ui, &common.palette, &shelf, entries.len(), is_open);
                    if heading.clicked() && !is_searching {
                        if is_open {
                            folded.push(shelf.clone());
                        } else {
                            folded.retain(|name| *name != shelf);
                        }
                    }
                    if !shelf.is_empty() {
                        heading.context_menu(|ui| {
                            if ui.button("Rename shelf…").clicked() {
                                rename = Some(shelf.clone());
                            }
                        });
                    }
                    if !is_open {
                        ui.add_space(6.0);
                        continue;
                    }
                    ui.add_space(4.0);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(18.0, 18.0);
                    for entry in entries {
                        let card = card(ui, common, entry);
                        if card.clicked() {
                            act = Some((entry.clone(), Act::Open));
                        }
                        card.context_menu(|ui| {
                            if let Some(chosen) = project_menu(ui, entry, &names) {
                                act = Some((entry.clone(), chosen));
                            }
                        });
                    }
                });
                ui.add_space(14.0);
            }
        });
        if show_all {
            self.search.clear();
            self.only = None;
        }
        if let Some(old) = rename {
            let on_it = self.entries.iter().filter(|e| e.meta.shelf == old);
            let entries = on_it.cloned().collect();
            self.shelving = Some(Shelving { entries, name: old.clone(), old });
        }
        act.and_then(|(entry, act)| self.act(entry, act, common))
    }

    fn act(&mut self, entry: Entry, act: Act, common: &mut Common) -> Option<Go> {
        match act {
            Act::Open if entry.is_damaged => self.mending = Some(entry),
            Act::Open => return Some(Go::Open(entry.dir)),
            Act::Show => {
                if let Err(e) = open::that_detached(&entry.dir) {
                    common.fail(format!("Could not open the folder: {e}"));
                }
            }
            Act::Duplicate => {
                if let Err(e) = common.library.duplicate(&entry) {
                    common.fail(format!("Could not duplicate it: {e:#}"));
                }
                self.entries = common.library.list();
            }
            Act::Copies => {
                let copies = entry.safety_copies();
                self.copies = Some((entry, copies));
            }
            Act::Shelve(shelf) => self.shelve(&[entry], &shelf, common),
            Act::NewShelf => {
                let (old, name) = Default::default();
                self.shelving = Some(Shelving { entries: vec![entry], old, name });
            }
            Act::Delete => self.deleting = Some(entry),
        }
        None
    }

    fn shelve(&mut self, entries: &[Entry], shelf: &str, common: &mut Common) {
        for entry in entries {
            if let Err(e) = common.library.put_on_shelf(entry, shelf) {
                let name = entry.meta.display_title();
                common.fail(format!("Could not move “{name}” to that shelf: {e:#}"));
            }
        }
        self.entries = common.library.list();
        let names = shelf_names(&self.entries);
        common.settings.folded.retain(|f| f.is_empty() || names.contains(f));
    }

    fn name_shelf(&mut self, ctx: &egui::Context, common: &mut Common) {
        let Some(shelving) = &mut self.shelving else { return };
        let (mut close, mut done) = (false, false);
        let is_new = shelving.old.is_empty();
        let heading = if is_new { "A new shelf" } else { "Rename this shelf" };
        close |= dialog(ctx, "name-shelf", heading, 360.0, |ui| {
            let name = field(ui, "Name", &mut shelving.name, "Poems, Drafts, Finished…");
            done = name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // Only now, since Enter lets go of the keyboard.
            if ui.memory(|m| m.focused().is_none()) {
                name.request_focus();
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let label = if is_new { "Put it there" } else { "Rename" };
                done |= primary(ui, &common.palette, label).clicked();
                close |= quiet(ui, "Cancel").clicked();
            });
        });
        let name = shelving.name.trim().to_owned();
        if done && !name.is_empty() {
            let Shelving { entries, old, .. } = self.shelving.take().expect("it is open");
            // "poems" goes on the shelf that is called "Poems".
            let same = |n: &String| *n != old && n.to_lowercase() == name.to_lowercase();
            let name = shelf_names(&self.entries).into_iter().find(same).unwrap_or(name);
            self.shelve(&entries, &name, common);
        } else if close {
            self.shelving = None;
        }
    }

    fn new_project(&mut self, ctx: &egui::Context, common: &mut Common) -> Option<Meta> {
        let mut created = None;
        let mut close = false;
        let meta = self.draft.as_mut()?;
        close |= dialog(ctx, "new-project", "A new project", 540.0, |ui| {
            let mut enter = false;
            // In a small window this part scrolls, so that the rest stays.
            let room = (ctx.content_rect().height() - 290.0).max(120.0);
            ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                ui.columns_const(|[book, script, prose]| {
                    for (ui, medium, about) in [
                        (book, Medium::Novel, "Novels, novellas, memoirs"),
                        (script, Medium::Screenplay, "Film and television"),
                        (prose, Medium::Prose, "Poetry and looser pieces"),
                    ] {
                        if medium_choice(ui, common, meta.medium == medium, medium.label(), about) {
                            let before = meta.clone();
                            *meta = Meta::new("", &before.author, medium);
                            meta.title = before.title;
                            meta.set_languages(before.languages);
                        }
                    }
                });
                ui.add_space(10.0);
                let first = field(ui, "Title", &mut meta.title, "Untitled");
                ui.add_space(4.0);
                let author = field(ui, "Written by", &mut meta.author, "Your name");
                enter = (first.lost_focus() || author.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                // Only now, since Enter lets go of the keyboard.
                if ui.memory(|m| m.focused().is_none()) {
                    first.request_focus();
                }
                if !common.settings.author.is_empty() {
                    ui.label(RichText::new(OWN_AUTHOR).small().weak());
                }
                ui.add_space(8.0);
                language_choices(ui, meta);
                page_choices(ui, meta);
            });
            ui.add_space(6.0);
            saved_in(ui, common, &meta.title);
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if primary(ui, &common.palette, "Create").clicked() || enter {
                    created = Some(meta.clone());
                }
                close |= quiet(ui, "Cancel").clicked();
            });
        });
        if created.is_some() || close {
            self.draft = None;
        }
        created
    }

    fn mend(&mut self, ctx: &egui::Context, common: &mut Common) {
        let Some(entry) = self.mending.clone() else { return };
        let mut close = false;
        close |= dialog(ctx, "mend-project", "This project needs a repair", 420.0, |ui| {
            ui.label(format!(
                "The file with the details of “{}”, such as its title and author, is damaged or \
                 missing. Your writing is kept in another file, which this leaves alone.",
                entry.meta.display_title()
            ));
            ui.add_space(6.0);
            ui.label(
                "Repairing it restores the details that can still be read. Check the rest \
                 afterwards by clicking the title at the top of the project.",
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if primary(ui, &common.palette, "Repair").clicked() {
                    match common.library.repair(&entry) {
                        Ok(()) => common.say("Repaired. You can open it again."),
                        Err(e) => common.fail(format!("Could not repair it: {e:#}")),
                    }
                    self.entries = common.library.list();
                    close = true;
                }
                if ui.button("Show in folder").clicked() {
                    let _ = open::that_detached(&entry.dir);
                }
                close |= quiet(ui, "Not now").clicked();
            });
        });
        if close {
            self.mending = None;
        }
    }

    fn safety_copies(&mut self, ctx: &egui::Context, common: &mut Common) {
        let Some((entry, copies)) = &self.copies else { return };
        let (mut close, mut back) = (false, None);
        close |= dialog(ctx, "safety-copies", "Safety copies", 460.0, |ui| {
            ui.label(format!(
                "Each day, before your first change, Stoep Writer keeps a copy of “{}” as it was. \
                 The last {COPIES_KEPT} are here.",
                entry.meta.display_title()
            ));
            ui.add_space(4.0);
            ui.weak("Bringing one back adds it as a separate project. This one stays as it is.");
            ui.add_space(10.0);
            if copies.is_empty() {
                ui.label("There are none yet.");
            }
            let room = (ctx.content_rect().height() - 300.0).clamp(80.0, 320.0);
            ScrollArea::vertical().max_height(room).auto_shrink([false, true]).show(ui, |ui| {
                for (day, copy) in copies {
                    row(ui, &day.format("%A, %-d %B %Y").to_string(), |ui| {
                        ui.add_space(12.0);
                        if ui.button("Bring back").clicked() {
                            back = Some(common.library.bring_back(*day, copy));
                        }
                        ui.weak(length(&copy.meta));
                    });
                }
            });
            ui.add_space(14.0);
            close |= quiet(ui, "Done").clicked();
        });
        match back {
            Some(Ok(title)) => {
                common.say(format!("Added “{title}” to your projects"));
                self.entries = common.library.list();
                close = true;
            }
            Some(Err(e)) => common.fail(format!("Could not bring it back: {e:#}")),
            None => {}
        }
        if close {
            self.copies = None;
        }
    }

    fn confirm_delete(&mut self, ctx: &egui::Context, common: &mut Common) {
        let Some(entry) = self.deleting.clone() else { return };
        let mut close = false;
        close |= dialog(ctx, "delete-project", "Move to the recycle bin?", 380.0, |ui| {
            ui.label(format!(
                "“{}” and its notes will leave your library. You can restore them from the \
                 recycle bin until it is emptied.",
                entry.meta.display_title()
            ));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("Move to recycle bin").clicked() {
                    if let Err(e) = common.library.delete(&entry) {
                        common.fail(format!("{e:#}"));
                    }
                    self.entries = common.library.list();
                    close = true;
                }
                close |= quiet(ui, "Keep it").clicked();
            });
        });
        if close {
            self.deleting = None;
        }
    }
}

/// Every shelf there is, in alphabetical order.
fn shelf_names(entries: &[Entry]) -> Vec<String> {
    let shelves = entries.iter().map(|e| &e.meta.shelf).filter(|s| !s.is_empty());
    let mut names: Vec<_> = shelves.cloned().collect();
    names.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    names.dedup();
    names
}

/// Projects by shelf. With the latest first, so is the shelf that it is on.
fn shelves<'a>(entries: &[&'a Entry], sort: Sort) -> Vec<(String, Vec<&'a Entry>)> {
    let mut entries = entries.to_vec();
    if sort == Sort::Title {
        entries.sort_by_cached_key(|e| e.meta.display_title().to_lowercase());
    }
    let mut shelves: Vec<(String, Vec<&Entry>)> = Vec::new();
    for entry in entries {
        match shelves.iter_mut().find(|(name, _)| *name == entry.meta.shelf) {
            Some((_, on_it)) => on_it.push(entry),
            None => shelves.push((entry.meta.shelf.clone(), vec![entry])),
        }
    }
    if sort == Sort::Title {
        shelves.sort_by_cached_key(|(name, _)| (name.is_empty(), name.to_lowercase()));
    }
    shelves
}

/// The name of a shelf, which folds it away.
fn heading(ui: &mut Ui, p: &Palette, shelf: &str, projects: usize, open: bool) -> egui::Response {
    ui.horizontal(|ui| {
        // Nearly in line with the cards below.
        ui.spacing_mut().button_padding.x = 4.0;
        let arrow = egui::IdSalt::new("arrow");
        let name = if shelf.is_empty() { "Not on a shelf" } else { shelf };
        let label = RichText::new(name).font(serif(19.0));
        let button = egui::Button::new((Atom::custom(arrow, vec2(14.0, 10.0)), label));
        let button = button.frame_when_inactive(false).atom_ui(ui);
        if let Some(rect) = button.rect(arrow) {
            let rect = rect.with_max_x(rect.left() + 10.0);
            let points = if open {
                [(0.0, 0.2), (1.0, 0.2), (0.5, 0.85)]
            } else {
                [(0.2, 0.0), (0.85, 0.5), (0.2, 1.0)]
            };
            let points = points.map(|(x, y)| rect.lerp_inside(vec2(x, y))).to_vec();
            ui.painter().add(Shape::convex_polygon(points, p.faint, Stroke::NONE));
        }
        ui.weak(count(projects, "project", "projects"));
        let hint = if open { "Click to fold it away" } else { "Click to unfold it" };
        button.response.on_hover_text(hint)
    })
    .inner
}

fn project_menu(ui: &mut Ui, entry: &Entry, shelves: &[String]) -> Option<Act> {
    let mut act = None;
    if ui.button(if entry.is_damaged { "Repair…" } else { "Open" }).clicked() {
        act = Some(Act::Open);
    }
    if ui.button("Show in folder").clicked() {
        act = Some(Act::Show);
    }
    if !entry.is_damaged {
        if ui.button("Duplicate").clicked() {
            act = Some(Act::Duplicate);
        }
        ui.menu_button("Shelf", |ui| {
            for name in shelves {
                if ui.selectable_label(entry.meta.shelf == *name, name).clicked() {
                    act = Some(Act::Shelve(name.clone()));
                }
            }
            if !shelves.is_empty() {
                ui.separator();
            }
            if ui.button("New shelf…").clicked() {
                act = Some(Act::NewShelf);
            }
            if !entry.meta.shelf.is_empty() && ui.button("Take it off the shelf").clicked() {
                act = Some(Act::Shelve(String::new()));
            }
        });
    }
    if ui.button("Safety copies…").clicked() {
        act = Some(Act::Copies);
    }
    ui.separator();
    if ui.button("Move to recycle bin…").clicked() {
        act = Some(Act::Delete);
    }
    act
}

/// Lets the window be dragged by the top of the screen.
fn handle(ui: &Ui, height: f32) {
    let window = ui.ctx().content_rect();
    frame::handle(ui, window.with_max_y(window.top() + height));
}

/// Exactly where the new project will be, and a way to change that.
fn saved_in(ui: &mut Ui, common: &mut Common, title: &str) {
    let edge = Stroke::new(1.0, common.palette.line);
    let frame = egui::Frame::new().stroke(edge).corner_radius(6);
    frame.inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.weak("This project will be saved in");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Change…").clicked() {
                    common.pick_library();
                }
            });
        });
        let folder = common.library.folder_for(title);
        ui.add(egui::Label::new(folder.display().to_string()).wrap());
        let note = "All your projects share one main folder. Changing it here changes it for all \
                    of them.";
        ui.add(egui::Label::new(RichText::new(note).small().weak()).wrap());
    });
}

/// The language of a project, and any others whose words may turn up in it.
pub fn language_choices(ui: &mut Ui, meta: &mut Meta) {
    let mut main = meta.language();
    let mut others: Vec<_> = meta.languages.iter().copied().skip(1).collect();
    row(ui, "Written in", |ui| {
        let options = Language::ALL.map(|l| (l, l.label()));
        choices(ui, &mut main, &options.into_iter().rev().collect::<Vec<_>>());
    });
    others.retain(|l| *l != main);
    row(ui, "Also allow words in", |ui| {
        for language in Language::ALL.into_iter().rev().filter(|l| *l != main) {
            let on = others.contains(&language);
            let button = ui.selectable_label(on, language.label());
            // Screen readers need to tell these from the row above.
            button.widget_info(|| {
                let name = format!("Also allow {}", language.label());
                WidgetInfo::selected(Role::CheckBox, true, on, name)
            });
            if button.clicked() {
                if on { others.retain(|l| *l != language) } else { others.push(language) }
            }
        }
    });
    others.insert(0, main);
    if others != meta.languages {
        meta.set_languages(others);
    }
}

/// Page size, for books whether to see a manuscript or a paperback, and for
/// prose what to do with titles.
pub fn page_choices(ui: &mut Ui, meta: &mut Meta) -> bool {
    let mut changed = false;
    if meta.medium == Medium::Novel {
        row(ui, "Page style", |ui| {
            let options = [BookFormat::Paperback, BookFormat::Manuscript].map(|f| (f, f.label()));
            changed |= choices(ui, &mut meta.format, &options);
        });
    }
    if meta.medium != Medium::Novel || meta.format == BookFormat::Manuscript {
        row(ui, "Paper", |ui| {
            let options = [Paper::Letter, Paper::A4].map(|x| (x, x.label()));
            changed |= choices(ui, &mut meta.paper, &options);
        });
    }
    if meta.medium == Medium::Prose {
        row(ui, "Each title starts", |ui| {
            let options = [(false, "On the same page"), (true, "On a new page")];
            changed |= choices(ui, &mut meta.title_pages, &options);
        });
        row(ui, "Title page in exports", |ui| {
            let options = [(false, "Leave out"), (true, "Include")];
            changed |= choices(ui, &mut meta.front_page, &options);
        });
    }
    changed
}

fn medium_choice(ui: &mut Ui, common: &Common, on: bool, name: &str, about: &str) -> bool {
    let p = &common.palette;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    let fill = if on {
        p.selection
    } else if response.hovered() {
        p.hover
    } else {
        p.page
    };
    let edge = if on || response.has_focus() { p.accent } else { p.line };
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let at = rect.center();
    ui.painter().text(at - vec2(0.0, 9.0), Align2::CENTER_CENTER, name, serif(20.0), p.ink);
    let small = egui::FontId::proportional(12.0);
    let colour = if on { p.ink } else { p.faint };
    ui.painter().text(at + vec2(0.0, 16.0), Align2::CENTER_CENTER, about, small, colour);
    response.clicked()
}

/// A project as a sheet of paper.
fn card(ui: &mut Ui, common: &Common, entry: &Entry) -> egui::Response {
    let p = &common.palette;
    let meta = &entry.meta;
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    let name = meta.display_title().to_owned();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let lift = ui.ctx().animate_bool(response.id, response.hovered() || response.has_focus()) * 3.0;
    let rect = rect.translate(vec2(0.0, -lift));
    let painter = ui.painter();
    let shadow = egui::Shadow {
        offset: [0, 2 + lift as i8],
        blur: 10 + 2 * lift as u8,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(30, 18, 6, if p.dark { 80 } else { 26 }),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(6)));
    let edge = if response.has_focus() { p.accent } else { p.line };
    painter.rect(rect, CornerRadius::same(6), p.page, Stroke::new(1.0, edge), StrokeKind::Inside);
    // A binding down the left edge tells them apart at a glance.
    let spine = Rect::from_min_max(rect.min, pos2(rect.left() + 5.0, rect.bottom()));
    let colour = match meta.medium {
        Medium::Novel => p.accent,
        Medium::Screenplay => p.grammar,
        Medium::Prose => p.faint,
    };
    painter.rect_filled(spine, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, colour);

    let inner = rect.shrink2(vec2(20.0, 16.0));
    let mut job = egui::text::LayoutJob::simple(name, serif(21.0), p.ink, inner.width());
    job.wrap.max_rows = 3;
    let galley = painter.layout_job(job);
    painter.galley(inner.min, galley, p.ink);
    let small = egui::FontId::proportional(12.0);
    let (about, colour) = if entry.is_damaged {
        ("Needs a repair  ·  Click to see more".to_owned(), p.spelling)
    } else {
        (format!("{}  ·  {}", meta.medium.label(), length(meta)), p.faint)
    };
    let base = inner.left_bottom();
    painter.text(base - vec2(0.0, 17.0), Align2::LEFT_BOTTOM, about, small.clone(), colour);
    painter.text(base, Align2::LEFT_BOTTOM, ago(entry.modified), small, p.faint);
    response.on_hover_text(RichText::new("Right-click for more").small())
}

fn length(meta: &Meta) -> String {
    match (meta.medium, meta.words) {
        (_, 0) => "Nothing written yet".to_owned(),
        (Medium::Screenplay, _) => count(meta.pages, "page", "pages"),
        (Medium::Novel | Medium::Prose, n) => count(n, "word", "words"),
    }
}

fn ago(time: SystemTime) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let s = SystemTime::now().duration_since(time).unwrap_or(Duration::ZERO).as_secs();
    let some = |n: u64, one: &str, many: &str| format!("{} ago", count(n as usize, one, many));
    match s {
        0..MINUTE => "Just now".to_owned(),
        MINUTE..HOUR => some(s / MINUTE, "minute", "minutes"),
        HOUR..DAY => some(s / HOUR, "hour", "hours"),
        _ if s < 30 * DAY => some(s / DAY, "day", "days"),
        _ => {
            let date: chrono::DateTime<chrono::Local> = time.into();
            date.format("%-d %B %Y").to_string()
        }
    }
}
