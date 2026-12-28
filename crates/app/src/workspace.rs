//! An open project: the page, with the outline and notes around it.

use std::ops::{Range, RangeInclusive};
use std::path::Path;

use anyhow::Result;
use chrono::Days;
use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    self, Align, Atom, Button, Context, CornerRadius, Frame, Id, IdSalt, Key, Layout, Margin,
    Modifiers, Panel, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use stoep_core::editor::{Editor, Match, Pos, Search};
use stoep_core::export::{Format, export};
use stoep_core::files::{safe_name, write_atomic};
use stoep_core::layout::Config;
use stoep_core::model::{Block, BlockKind, Document, Medium, OutlineItem};
use stoep_core::project::{NoteKind, Project, Saved, today};
use stoep_core::proof::{Proofer, name_words};

use crate::app::Common;
use crate::canvas::{Ask, Canvas, Sheet, View};
use crate::frame;
use crate::guides;
use crate::library::{OWN_AUTHOR, language_choices, page_choices};
use crate::planner::{self, PLAN_ZOOM, Planner};
use crate::settings::{PAGE_ZOOM, Zoom};
use crate::share::Share;
use crate::stats::{self, Stats};
use crate::theme::{Palette, serif};
use crate::typefaces;
use crate::widgets::{count, dialog, entry, field, number, primary, quiet, quiet_menu, title};

mod comments;

/// Seconds of quiet before the text is saved or checked.
const SAVE_AFTER: f64 = 1.5;
const CHECK_AFTER: f64 = 0.35;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Outline,
    Notes,
    Comments,
}

/// What takes up the middle of the window.
#[derive(Clone, Copy, PartialEq)]
enum Showing {
    Page,
    Plan,
    Stats,
}

struct Find {
    query: String,
    with: String,
    how: Search,
    replacing: bool,
    matches: Vec<Match>,
    /// What `matches` was computed for.
    seen: Option<(u64, String, Search)>,
    grab_focus: bool,
}

pub struct Workspace {
    project: Project,
    editor: Editor,
    sheet: Sheet,
    canvas: Canvas,
    proofer: Proofer,
    tab: Tab,
    outline: Vec<OutlineItem>,
    words: usize,
    names: Vec<String>,
    /// Version the outline and word count belong to.
    counted: Option<u64>,
    saved: u64,
    checked: Option<(u64, u64)>,
    /// Goes up when the words the checker should accept change.
    vocabulary: u64,
    edited_at: f64,
    seen_version: u64,
    save_failed: bool,
    note: Option<usize>,
    note_edited_at: Option<f64>,
    planner: Planner,
    stats: Stats,
    showing: Showing,
    plan_edited_at: Option<f64>,
    comment: Option<comments::Open>,
    comment_search: String,
    comments_edited_at: Option<f64>,
    /// A new note is waiting for its name.
    naming: bool,
    details: bool,
    exporting: bool,
    sharing: Option<Share>,
    /// The cheat sheet or the slides, and which slide.
    guide: Option<usize>,
    find: Option<Find>,
}

impl Workspace {
    pub fn new(ctx: &Context, project: Project, mut doc: Document, common: &mut Common) -> Self {
        // After a bare chapter heading, the next thing to write is its text.
        if doc.medium == Medium::Novel
            && doc.blocks.last().is_some_and(|b| b.kind == BlockKind::Chapter)
        {
            doc.blocks.push(Block::new(BlockKind::Paragraph, ""));
        }
        let marks = project.comments.iter().map(|c| c.locate(&doc)).collect();
        let mut editor = Editor::new(doc);
        editor.set_marks(marks);
        editor.move_to(editor.end(), false);
        let config = config(&project, common);
        let sheet = Sheet::new(&editor, config);
        let waker = ctx.clone();
        let mut workspace = Self {
            sheet,
            canvas: Canvas::default(),
            proofer: Proofer::new(move || waker.request_repaint()),
            tab: Tab::Outline,
            outline: Vec::new(),
            words: 0,
            names: Vec::new(),
            counted: None,
            saved: editor.version(),
            checked: None,
            vocabulary: 0,
            edited_at: f64::NEG_INFINITY,
            seen_version: editor.version(),
            save_failed: false,
            note: None,
            note_edited_at: None,
            planner: Planner::new(),
            stats: Stats::default(),
            showing: Showing::Page,
            plan_edited_at: None,
            comment: None,
            comment_search: String::new(),
            comments_edited_at: None,
            naming: false,
            details: false,
            exporting: false,
            sharing: None,
            guide: common.settings.greets(project.meta.medium).is_some_and(|on| *on).then_some(0),
            find: None,
            project,
            editor,
        };
        workspace.recount();
        workspace.canvas.reveal(true);
        workspace
    }

    pub fn medium(&self) -> Medium {
        self.project.meta.medium
    }

    /// Only books have them.
    fn has_stats(&self) -> bool {
        self.medium() == Medium::Novel
    }

    pub fn title(&self) -> &str {
        self.project.meta.display_title()
    }

    fn recount(&mut self) {
        if self.counted == Some(self.editor.version()) {
            return;
        }
        self.counted = Some(self.editor.version());
        self.outline = self.editor.doc().outline();
        self.words = self.editor.doc().word_count();
        self.project.progress.count(self.words, today());
        self.names = self
            .project
            .notes
            .iter()
            .filter(|n| n.kind == NoteKind::Character)
            .map(|n| n.title.clone())
            .collect();
    }

    // ---- Saving and checking ----------------------------------------------

    /// Writes everything that has changed.
    pub fn save(&mut self) -> Result<Saved> {
        self.save_failed = true;
        self.recount();
        self.save_open_note()?;
        if self.plan_edited_at.is_some() {
            self.project.save_plan()?;
            self.plan_edited_at = None;
        }
        let saved = self.project.save_document(self.editor.doc())?;
        self.project.save_comments(self.editor.doc(), self.editor.marks())?;
        self.comments_edited_at = None;
        let pages = self.sheet.fresh(&self.editor).pages.len();
        let meta = &mut self.project.meta;
        if (meta.words, meta.pages) != (self.words, pages) {
            (meta.words, meta.pages) = (self.words, pages);
            self.project.save_meta()?;
        }
        if saved != Saved::Unchanged {
            self.project.save_progress()?;
        }
        self.saved = self.editor.version();
        self.save_failed = false;
        Ok(saved)
    }

    /// Lets the folder follow the title, once nothing is left to be saved.
    pub fn rename_folder(&mut self) -> Result<()> {
        self.project.rename_folder()
    }

    fn save_open_note(&mut self) -> Result<()> {
        if self.note_edited_at.is_some()
            && let Some(at) = self.note
        {
            self.project.save_note(at)?;
            self.note_edited_at = None;
        }
        Ok(())
    }

    fn save_and_tell(&mut self, common: &mut Common) -> bool {
        match self.save() {
            Ok(Saved::KeptOther(path)) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                common.say_file(
                    format!("Another program had changed this manuscript. Its version was kept as “{name}”."),
                    path,
                );
                true
            }
            Ok(_) => true,
            Err(e) => {
                common.fail(format!("Not saved: {e:#}"));
                false
            }
        }
    }

    fn background(&mut self, ctx: &Context, common: &mut Common) {
        let now = ctx.input(|i| i.time);
        if self.seen_version != self.editor.version() {
            self.seen_version = self.editor.version();
            self.edited_at = now;
        }
        let quiet_for = now - self.edited_at;
        self.recount();

        let unsaved = self.saved != self.editor.version();
        // After a failure, wait a while before trying again.
        let patience = if self.save_failed { 15.0 } else { SAVE_AFTER };
        let left_window = ctx.input(|i| !i.focused) && !self.save_failed;
        let beside = [self.note_edited_at, self.plan_edited_at, self.comments_edited_at];
        let ready = beside.iter().flatten().any(|t| now - t >= patience || left_window);
        if (unsaved && (quiet_for >= patience || left_window)) || ready {
            if !self.save_and_tell(common) {
                self.edited_at = now;
                for edited in [
                    &mut self.note_edited_at,
                    &mut self.plan_edited_at,
                    &mut self.comments_edited_at,
                ] {
                    *edited = edited.map(|_| now);
                }
            }
        } else if self.is_unsaved() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }

        self.proofer.collect();
        let settings = &common.settings;
        let wanted = (self.editor.version(), self.vocabulary * 4 + u64::from(settings.grammar) * 2);
        if settings.spelling && self.checked != Some(wanted) {
            if quiet_for >= CHECK_AFTER {
                self.checked = Some(wanted);
                let names = name_words(
                    self.project
                        .names()
                        .chain(settings.dictionary.iter().map(String::as_str))
                        .chain(self.editor.doc().speakers().iter().map(String::as_str)),
                );
                // Check around the cursor first, then outwards.
                let blocks = &self.editor.doc().blocks;
                let here = self.editor.sel.head.block;
                let after = blocks[here..].iter().map(Some);
                let mut before = blocks[..here].iter().rev();
                let nearest = after
                    .chain(std::iter::repeat(None))
                    .take(blocks.len())
                    .flat_map(|b| [b, before.next()])
                    .flatten();
                let languages = &self.project.meta.languages;
                self.proofer.request(nearest, names, languages, settings.grammar);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
    }

    fn is_unsaved(&self) -> bool {
        self.saved != self.editor.version()
            || self.note_edited_at.is_some()
            || self.plan_edited_at.is_some()
            || self.comments_edited_at.is_some()
    }

    // ---- The plan and the stats -------------------------------------------

    fn turn_to(&mut self, showing: Showing) {
        if self.showing == showing {
            return;
        }
        if self.showing == Showing::Plan {
            self.planner.finish_typing(&mut self.project.plan);
        }
        self.showing = showing;
        if showing == Showing::Page {
            self.canvas.reveal(true);
        } else {
            self.comment = None;
            self.find = None;
        }
        if showing == Showing::Plan {
            self.planner.open(&mut self.project);
        }
    }

    /// Goes there, or back to the page from there.
    fn toggle(&mut self, showing: Showing) {
        self.turn_to(if self.showing == showing { Showing::Page } else { showing });
    }

    fn show_stats(&mut self, ui: &mut Ui, common: &mut Common) {
        let p = common.palette;
        for ask in self.stats.show(ui, &self.editor, &self.project, &p) {
            match ask {
                stats::Ask::Leave => self.turn_to(Showing::Page),
                stats::Ask::GoTo(block) => {
                    self.turn_to(Showing::Page);
                    self.editor.move_to(Pos::new(block, 0), false);
                    self.canvas.reveal(true);
                }
                stats::Ask::Show(spot) => {
                    self.turn_to(Showing::Page);
                    let at = |offset| Pos::new(spot.block, offset);
                    self.editor.select(at(spot.start), at(spot.end));
                    self.canvas.reveal(true);
                }
                stats::Ask::Find(words, from) => {
                    self.turn_to(Showing::Page);
                    self.editor.move_to(Pos::new(from.block, from.start), false);
                    self.open_find(false);
                    if let Some(find) = &mut self.find {
                        find.query = words;
                        find.how.whole_words = true;
                    }
                    self.update_matches();
                    self.step_matches(1);
                }
                stats::Ask::Share => self.share(common),
                stats::Ask::Details => self.details = true,
                stats::Ask::OpenNote(at) => self.open_note(ui.ctx(), at, common),
                stats::Ask::AddCharacter(name) => {
                    match self.project.add_note(NoteKind::Character, &name) {
                        Ok(_) => {
                            self.vocabulary += 1;
                            self.counted = None;
                            common.say(format!("Added {name} to your characters"));
                        }
                        Err(e) => common.fail(format!("Could not add it: {e:#}")),
                    }
                }
            }
        }
    }

    fn show_plan(&mut self, ui: &mut Ui, common: &mut Common) {
        let (asks, changed) = self.planner.show(ui, &mut self.project, &common.palette);
        if changed {
            self.plan_edited_at = Some(ui.input(|i| i.time));
        }
        for ask in asks {
            match ask {
                planner::Ask::Leave => self.turn_to(Showing::Page),
                planner::Ask::OpenNote(at) => self.open_note(ui.ctx(), at, common),
            }
        }
    }

    // ---- The screen -------------------------------------------------------

    /// Returns true when the writer goes back to the library.
    pub fn show(&mut self, ui: &mut Ui, common: &mut Common) -> bool {
        let ctx = ui.ctx().clone();
        let mut leave = false;
        self.editor.smart_punctuation =
            common.settings.smart_punctuation && self.medium() != Medium::Screenplay;
        self.sheet.configure(&self.editor, config(&self.project, common));
        self.shortcuts(&ctx, common);

        let p = common.palette;
        let bar = Frame::new().fill(p.desk).inner_margin(Margin::symmetric(14, 8));
        if !common.focus {
            Panel::top("bar").frame(bar).show_separator_line(false).show(ui, |ui| {
                let strip = frame::strip(&ctx);
                let window = ctx.content_rect();
                frame::handle(ui, window.with_max_y(window.top() + strip + frame::HEIGHT));
                ui.add_space(strip);
                let mut rest = ui.available_rect_before_wrap();
                rest.max.x -= frame::room(&ctx);
                ui.scope_builder(UiBuilder::new().max_rect(rest), |ui| {
                    leave = self.top_bar(ui, common);
                });
            });
            Panel::bottom("status")
                .frame(bar.inner_margin(Margin::symmetric(14, 5)))
                .show_separator_line(false)
                .show(ui, |ui| self.status(ui, common));
            if common.settings.sidebar {
                Panel::left("sidebar")
                    .frame(Frame::new().fill(p.desk).inner_margin(Margin::symmetric(12, 6)))
                    .show_separator_line(false)
                    .default_size(230.0)
                    .size_range(170.0..=380.0)
                    .show(ui, |ui| self.sidebar(ui, common));
            }
            if self.note.is_some() {
                Panel::right("note")
                    .frame(Frame::new().fill(p.page).inner_margin(Margin::same(16)))
                    .default_size(300.0)
                    .size_range(220.0..=520.0)
                    .show(ui, |ui| self.note_panel(ui, common));
            }
        }
        if self.find.is_some() {
            Panel::top("find")
                .frame(bar.inner_margin(Margin::symmetric(14, 6)))
                .show_separator_line(false)
                .show(ui, |ui| self.find_bar(ui, common));
        }
        self.update_matches();

        egui::CentralPanel::no_frame().frame(Frame::new().fill(p.desk)).show(ui, |ui| {
            match self.showing {
                Showing::Page => {}
                Showing::Plan => return self.show_plan(ui, common),
                Showing::Stats => return self.show_stats(ui, common),
            }
            let remarks = self.remarks();
            let view = View {
                remarks: &remarks,
                palette: &p,
                zoom: common.settings.zoom,
                dim: common.focus && common.settings.dim,
                typewriter: common.settings.typewriter || common.focus,
                proofer: common.settings.spelling.then_some(&self.proofer),
                matches: self.find.as_ref().map_or(&[], |f| &f.matches),
                names: &self.names,
                languages: &self.project.meta.languages,
            };
            let before = self.editor.sel;
            let asks = self.canvas.show(ui, &mut self.editor, &mut self.sheet, &view);
            let sel = self.editor.sel;
            for ask in asks {
                self.answer(&ctx, ask, common);
            }
            // Going elsewhere in the text puts the comment away.
            if let Some(open) = &self.comment
                && sel != before
                && self.editor.mark(open.id).is_none_or(|m| !m.contains(sel.head))
            {
                self.close_comment(&ctx);
            }
            self.comment_box(&ctx, common);
        });

        self.details_dialog(&ctx, common);
        self.export_dialog(&ctx, common);
        if let Some(share) = &mut self.sharing
            && !share.show(&ctx, common)
        {
            self.sharing = None;
            self.canvas.reveal(false);
        }
        self.show_guide(&ctx, common);
        self.background(&ctx, common);
        leave && self.save_and_tell(common)
    }

    fn answer(&mut self, ctx: &Context, ask: Ask, common: &mut Common) {
        match ask {
            Ask::Comment => self.add_comment(ctx, common),
            Ask::Share => self.share(common),
            Ask::OpenComment(id) => self.open_comment(ctx, id),
            Ask::Zoom(zoom) => {
                common.settings.zoom = zoom.from(common.settings.zoom, &PAGE_ZOOM);
                self.canvas.reveal(false);
            }
            Ask::Learn { word, everywhere } => {
                let list = if everywhere {
                    &mut common.settings.dictionary
                } else {
                    &mut self.project.meta.dictionary
                };
                if !list.contains(&word) {
                    list.push(word);
                    list.sort_by_key(|w| w.to_lowercase());
                }
                self.vocabulary += 1;
                if !everywhere && let Err(e) = self.project.save_meta() {
                    common.fail(format!("Could not remember that word: {e:#}"));
                }
            }
        }
    }

    fn shortcuts(&mut self, ctx: &Context, common: &mut Common) {
        let pressed = |m: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(m, key));
        if pressed(Modifiers::COMMAND, Key::S) && self.save_and_tell(common) {
            common.say("Saved");
        }
        if pressed(Modifiers::COMMAND, Key::F) {
            self.open_find(false);
        }
        if pressed(Modifiers::COMMAND, Key::H) {
            self.open_find(true);
        }
        if pressed(Modifiers::COMMAND, Key::E) {
            self.exporting = true;
        }
        if pressed(Modifiers::COMMAND, Key::Backslash) {
            common.settings.sidebar = !common.settings.sidebar;
        }
        if pressed(Modifiers::COMMAND, Key::M) {
            self.add_comment(ctx, common);
        }
        // Shift first, since a plain F4 would match it too.
        if pressed(Modifiers::SHIFT, Key::F4) {
            self.step_comments(ctx, true, common);
        } else if pressed(Modifiers::NONE, Key::F4) {
            self.step_comments(ctx, false, common);
        }
        if pressed(Modifiers::NONE, Key::F2) && !common.focus {
            self.toggle(Showing::Plan);
        }
        if pressed(Modifiers::NONE, Key::F3) && !common.focus && self.has_stats() {
            self.toggle(Showing::Stats);
        }
        if pressed(Modifiers::NONE, Key::F11) {
            self.turn_to(Showing::Page);
            common.set_focus(ctx, !common.focus);
            self.canvas.reveal(true);
        }
        if pressed(Modifiers::NONE, Key::F1) {
            self.toggle_guide();
        }
        let medium = self.medium();
        if medium != Medium::Screenplay
            && let Some(slide) = &mut self.guide
        {
            guides::turn_slides(ctx, medium, slide);
        }
        // Esc first closes what is open on top, then leaves focus mode.
        let busy = self.details
            || self.exporting
            || self.sharing.is_some()
            || self.guide.is_some()
            || common.preferences_open
            || egui::Popup::is_any_open(ctx);
        if !busy && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.showing == Showing::Stats {
                self.turn_to(Showing::Page);
            } else if self.comment.is_some() {
                self.close_comment(ctx);
                self.canvas.reveal(false);
            } else if self.find.take().is_some() {
                self.canvas.reveal(false);
            } else if common.focus {
                common.set_focus(ctx, false);
                self.canvas.reveal(true);
            }
        }
    }

    fn top_bar(&mut self, ui: &mut Ui, common: &mut Common) -> bool {
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = quiet(ui, "‹  Projects").clicked();
            let toggle = sidebar_button(ui, &common.palette, common.settings.sidebar);
            if toggle.clicked() {
                common.settings.sidebar = !common.settings.sidebar;
            }
            let left = toggle.rect.right();
            let mut right = left;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                quiet_menu(ui, "More", |ui| self.more(ui, common));
                if quiet(ui, "Export").clicked() {
                    self.exporting = true;
                }
                if quiet(ui, "Share").on_hover_text("A picture of your words to post").clicked() {
                    self.share(common);
                }
                if quiet(ui, "Focus").on_hover_text("Only the page (F11)").clicked() {
                    self.turn_to(Showing::Page);
                    common.set_focus(ui.ctx(), true);
                    self.canvas.reveal(true);
                }
                let planning = self.showing == Showing::Plan;
                let plan = Button::new("Plan").selected(planning).frame_when_inactive(planning);
                let plan = ui.add(plan);
                right = plan.rect.left();
                if plan.on_hover_text("A mind map of your story (F2)").clicked() {
                    self.toggle(Showing::Plan);
                }
            });
            // The title sits in the middle of the window, or as near to that as
            // the buttons allow. It is never wider than it needs to be, since
            // the window can be dragged by what is left.
            let name = self.project.meta.display_title().to_owned();
            let galley =
                ui.painter().layout_no_wrap(name.clone(), serif(18.0), egui::Color32::WHITE);
            let name = RichText::new(name).font(serif(18.0));
            let bar = ui.max_rect();
            let (left, right) = (left + 16.0, (right - 16.0).max(left + 56.0));
            let width = (galley.size().x + 24.0).min(420.0).min(right - left);
            let middle = ui.ctx().content_rect().center().x;
            let middle = middle.clamp(left + width / 2.0, right - width / 2.0);
            let spot =
                Rect::from_center_size(pos2(middle, bar.center().y), vec2(width, bar.height()));
            let button = Button::new(name).frame_when_inactive(false).truncate();
            if ui.place(spot, button).on_hover_text("Title page, format and target").clicked() {
                self.details = true;
            }
        });
        leave
    }

    /// What is needed less often than the rest of the top bar.
    fn more(&mut self, ui: &mut Ui, common: &mut Common) {
        let item = |ui: &mut Ui, name: &str, keys: &str| {
            ui.add(Button::new(name).shortcut_text(keys)).clicked()
        };
        if item(ui, "Find and replace", "Ctrl+H") {
            self.open_find(true);
        }
        if self.has_stats() && item(ui, "Stats", "F3") {
            self.toggle(Showing::Stats);
        }
        if item(ui, guides::name(self.medium()), "F1") {
            self.toggle_guide();
        }
        if item(ui, "About this project", "") {
            self.details = true;
        }
        ui.separator();
        if item(ui, "Preferences", "Ctrl+,") {
            common.preferences_open = !common.preferences_open;
        }
    }

    fn status(&mut self, ui: &mut Ui, common: &mut Common) {
        ui.horizontal(|ui| {
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(12.5));
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(12.5));
            if self.showing == Showing::Stats {
                ui.weak("Click a part of a chart to go there. F3 brings you back.");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.saved_or_not(ui, common);
                });
                return;
            }
            if self.showing == Showing::Plan {
                let ideas = self.project.plan.cards.len();
                ui.weak(count(ideas, "card", "cards"));
                ui.weak("·");
                ui.weak("Double-click to add or edit. Drag to move.");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(zoom) = zoom_buttons(ui, self.planner.zoom(), &PLAN_ZOOM) {
                        self.planner.zoom_to(zoom);
                    }
                    ui.weak("·");
                    self.saved_or_not(ui, common);
                });
                return;
            }
            let kind = self.editor.kind();
            let medium = self.medium();
            let menu = quiet_menu(ui, medium.name_of(kind), |ui| {
                for (i, k) in medium.kinds().iter().enumerate() {
                    let button = Button::new(medium.name_of(*k))
                        .selected(*k == kind)
                        .shortcut_text(format!("Ctrl+{}", i + 1));
                    if ui.add(button).clicked() {
                        self.editor.set_kind(*k);
                        self.canvas.reveal(false);
                        ui.close();
                    }
                }
            });
            menu.on_hover_text("What this paragraph is");

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(zoom) = zoom_buttons(ui, common.settings.zoom, &PAGE_ZOOM) {
                    self.answer(ui.ctx(), Ask::Zoom(zoom), common);
                }
                ui.weak("·");
                self.saved_or_not(ui, common);
                ui.weak("·");
                self.goal(ui, common);
                ui.weak("·");
                let layout = self.sheet.fresh(&self.editor);
                let page = layout.caret(self.editor.sel.head).page + 1;
                ui.weak(format!("Page {} of {}", number(page), number(layout.pages.len())));
                ui.weak("·");
                let chosen: usize = self
                    .editor
                    .selected()
                    .iter()
                    .map(|b| stoep_core::model::count_words(b.chars()))
                    .sum();
                let words = if chosen > 0 {
                    format!("{} of {}", number(chosen), count(self.words, "word", "words"))
                } else {
                    count(self.words, "word", "words")
                };
                // The last to be placed, so it gives way in a small window.
                ui.add(egui::Label::new(RichText::new(words).weak()).truncate());
            });
        });
    }

    fn saved_or_not(&self, ui: &mut Ui, common: &Common) {
        ui.label(if self.save_failed {
            RichText::new("Not saved").color(common.palette.spelling)
        } else if self.is_unsaved() {
            RichText::new("Saving…").weak()
        } else {
            RichText::new("Saved").weak()
        });
    }

    fn goal(&mut self, ui: &mut Ui, common: &mut Common) {
        let p = common.palette;
        let goal = common.settings.daily_goal;
        let done = self.project.progress.on(today());
        let text = if goal > 0 {
            format!("{} / {} today", number(done), number(goal))
        } else {
            format!("{} today", number(done))
        };
        let met = goal > 0 && done >= goal;
        let text = RichText::new(text).color(if met { p.grammar } else { p.faint });
        quiet_menu(ui, text, |ui| {
            ui.set_width(250.0);
            ui.label(title("Progress", 18.0));
            self.fortnight(ui, common);
            if goal > 0 {
                let streak = self.project.progress.streak(goal, today());
                if streak > 0 {
                    ui.weak(format!("{} in a row on target", count(streak, "day", "days")));
                }
            }
            let target = self.project.meta.target;
            if target > 0 {
                ui.add_space(6.0);
                let part = self.words as f32 / target as f32;
                ui.add(egui::ProgressBar::new(part.min(1.0)).desired_height(6.0).fill(p.accent));
                ui.weak(format!(
                    "{} of {} words, {:.0}%",
                    number(self.words),
                    number(target),
                    (part * 100.0).floor()
                ));
            }
            ui.add_space(6.0);
            crate::widgets::row(ui, "Words a day", |ui| {
                let goal = &mut common.settings.daily_goal;
                ui.add(egui::DragValue::new(goal).range(0..=20_000).speed(10.0));
            });
        });
    }

    /// The last fourteen days as small bars, with the goal as a line.
    fn fortnight(&self, ui: &mut Ui, common: &Common) {
        let p = common.palette;
        let goal = common.settings.daily_goal;
        let days: Vec<usize> = (0..14)
            .rev()
            .filter_map(|n| today().checked_sub_days(Days::new(n)))
            .map(|d| self.project.progress.on(d))
            .collect();
        let most = days.iter().copied().max().unwrap_or(0).max(goal).max(1) as f32;
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        let step = rect.width() / 14.0;
        for (i, words) in days.iter().enumerate() {
            let height = (*words as f32 / most * rect.height()).max(2.0);
            let left = rect.left() + i as f32 * step;
            let bar = Rect::from_min_max(
                pos2(left + 2.0, rect.bottom() - height),
                pos2(left + step - 2.0, rect.bottom()),
            );
            let met = goal > 0 && *words >= goal;
            ui.painter().rect_filled(bar, 2.0, if met { p.accent } else { p.line });
        }
        if goal > 0 {
            let y = rect.bottom() - goal as f32 / most * rect.height();
            ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, p.faint));
        }
        if let Some(at) = response.hover_pos() {
            let i = (((at.x - rect.left()) / step) as usize).min(13);
            let day = today() - Days::new(13 - i as u64);
            response.on_hover_text(format!(
                "{}: {}",
                day.format("%-d %B"),
                count(days[i], "word", "words")
            ));
        }
    }

    // ---- Sidebar ----------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui, common: &mut Common) {
        ui.horizontal_wrapped(|ui| {
            // All three fit beside each other in the usual width.
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 8.0;
            let tabs =
                [(Tab::Outline, "Outline"), (Tab::Notes, "Notes"), (Tab::Comments, "Comments")];
            for (tab, name) in tabs {
                if ui.selectable_label(self.tab == tab, name).clicked() {
                    self.tab = tab;
                    // So that the writer can go on typing.
                    if self.showing == Showing::Plan {
                        self.planner.take_keyboard();
                    } else {
                        self.canvas.take_keyboard();
                    }
                }
            }
        });
        ui.add_space(6.0);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.tab {
            Tab::Outline => self.outline_list(ui, common),
            Tab::Notes => self.notes_list(ui, common),
            Tab::Comments => self.comments_list(ui, common),
        });
    }

    fn outline_list(&mut self, ui: &mut Ui, common: &Common) {
        let p = common.palette;
        let here = self.editor.sel.head.block;
        let current = self.outline.iter().rposition(|item| item.block <= here);
        let mut go = None;
        let mut shift: Option<(usize, usize)> = None;
        let mut number_of = 0;
        ui.spacing_mut().item_spacing.y = 1.0;
        for (i, item) in self.outline.iter().enumerate() {
            let name = if item.title.is_empty() { "Untitled" } else { &item.title };
            let mut text = RichText::new(name);
            if item.title.is_empty() {
                text = text.italics().color(p.faint);
            }
            if self.medium() == Medium::Screenplay && item.level == 0 {
                number_of += 1;
                text = RichText::new(format!("{number_of}  {name}")).size(12.5);
            }
            if item.level > 0 {
                text = text.size(12.5).color(p.faint);
            }
            let response = ui
                .horizontal(|ui| {
                    ui.add_space(item.level as f32 * 14.0);
                    let button = entry(text, current == Some(i), ui.available_width());
                    ui.add(button.sense(Sense::click_and_drag()))
                })
                .inner;
            let end = self.editor.doc().section_end(item.block);
            if response.clicked() {
                go = Some(item.block);
            }
            response.dnd_set_drag_payload(item.block);
            if let Some(held) = response.dnd_hover_payload::<usize>()
                && *held != item.block
            {
                // Dropping on the lower half puts it after this one.
                let below = ui
                    .input(|input| input.pointer.interact_pos())
                    .is_some_and(|at| at.y > response.rect.center().y);
                let y = if below { response.rect.bottom() } else { response.rect.top() };
                ui.painter().hline(response.rect.x_range(), y, Stroke::new(2.0, p.accent));
                if let Some(held) = response.dnd_release_payload::<usize>() {
                    shift = Some((*held, if below { end } else { item.block }));
                }
            }
            response.context_menu(|ui| {
                let peers: Vec<usize> = self
                    .outline
                    .iter()
                    .filter(|o| o.level == item.level)
                    .map(|o| o.block)
                    .collect();
                let at = peers.iter().position(|b| *b == item.block).unwrap_or(0);
                if ui.add_enabled(at > 0, Button::new("Move up")).clicked() {
                    shift = Some((item.block, peers[at - 1]));
                }
                if ui.add_enabled(at + 1 < peers.len(), Button::new("Move down")).clicked() {
                    shift = Some((item.block, self.editor.doc().section_end(peers[at + 1])));
                }
            });
            response.on_hover_text(count(item.words, "word", "words"));
        }
        if self.outline.is_empty() {
            ui.weak(match self.medium() {
                Medium::Novel => "Chapters appear here.",
                Medium::Screenplay => "Scenes appear here.",
                Medium::Prose => "Titles appear here.",
            });
        }
        ui.add_space(8.0);
        let label = match self.medium() {
            Medium::Novel => "+  Chapter",
            Medium::Screenplay => "+  Scene",
            Medium::Prose => "+  Title",
        };
        if quiet(ui, RichText::new(label).color(p.accent)).clicked() {
            self.turn_to(Showing::Page);
            let chapters = self.outline.iter().filter(|o| o.level == 0).count();
            match self.medium() {
                Medium::Novel => {
                    let name = self.project.meta.language().chapter(chapters + 1);
                    self.editor.add_section(&name);
                }
                Medium::Screenplay | Medium::Prose => self.editor.add_section(""),
            }
            self.canvas.reveal(true);
        }
        if let Some((from, to)) = shift {
            self.turn_to(Showing::Page);
            self.editor.move_section(from, to);
            self.canvas.reveal(true);
        }
        if let Some(block) = go {
            self.turn_to(Showing::Page);
            self.editor.move_to(Pos::new(block, 0), false);
            self.canvas.reveal(true);
        }
    }

    fn notes_list(&mut self, ui: &mut Ui, common: &mut Common) {
        let p = common.palette;
        ui.spacing_mut().item_spacing.y = 1.0;
        let mut open = None;
        let mut add = None;
        for kind in NoteKind::ALL {
            ui.label(RichText::new(kind.label()).font(serif(16.0)));
            for (i, note) in self.project.notes.iter().enumerate().filter(|(_, n)| n.kind == kind) {
                let name = if note.title.trim().is_empty() { "Untitled" } else { &note.title };
                let on = self.note == Some(i);
                if ui.add(entry(name, on, ui.available_width())).clicked() {
                    open = Some(i);
                }
            }
            let label =
                RichText::new(format!("+  Add a {}", kind.singular())).size(12.5).color(p.accent);
            if quiet(ui, label).clicked() {
                add = Some(kind);
            }
            ui.add_space(12.0);
        }
        if (open.is_some() || add.is_some())
            && let Err(e) = self.save_open_note()
        {
            return common.fail(format!("Not saved: {e:#}"));
        }
        if open.is_some() {
            self.note = open;
        }
        if let Some(kind) = add {
            match self.project.add_note(kind, &format!("New {}", kind.singular())) {
                Ok(at) => {
                    self.note = Some(at);
                    self.naming = true;
                    self.vocabulary += 1;
                    self.counted = None;
                }
                Err(e) => common.fail(format!("Could not add it: {e:#}")),
            }
        }
    }

    fn note_panel(&mut self, ui: &mut Ui, common: &mut Common) {
        let Some(at) = self.note else { return };
        let mut save = false;
        let mut delete = false;
        ui.horizontal(|ui| {
            ui.weak(self.project.notes[at].kind.label());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                save = primary(ui, &common.palette, "Save").clicked();
                delete = quiet(ui, "Delete").on_hover_text("Moves it to the recycle bin").clicked();
            });
        });
        let note = &mut self.project.notes[at];
        let name = ui.add(
            egui::TextEdit::singleline(&mut note.title)
                .font(serif(22.0))
                .hint_text("Name")
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY),
        );
        // As on the page, keep asking for the keyboard until it is ours. Then
        // select the stand-in name, ready to be typed over.
        if self.naming {
            if name.has_focus() {
                self.naming = false;
                let mut state = TextEditState::load(ui.ctx(), name.id).unwrap_or_default();
                let all = CCursorRange::select_all_str(&note.title);
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), name.id);
            } else {
                name.request_focus();
            }
            ui.ctx().request_repaint();
        }
        let mut changed = name.changed();
        let renamed = changed;
        let mut known = false;
        if note.kind == NoteKind::Character {
            let also = egui::TextEdit::singleline(&mut note.known_as)
                .hint_text("Also known as: nicknames, with commas")
                .text_color(common.palette.faint)
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY);
            known = ui
                .add(also)
                .on_hover_text(
                    "Other names, with commas between. The stats count each just as you write it, \
                     and none is marked as misspelt.",
                )
                .changed();
            changed |= known;
            ui.add_space(4.0);
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.comments_about(ui, at, common);
            let note = &mut self.project.notes[at];
            let body = egui::TextEdit::multiline(&mut note.body)
                .font(serif(17.0))
                .hint_text("Anything worth remembering…")
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY)
                .desired_rows(20);
            changed |= ui.add(body).changed();
        });
        if changed {
            self.note_edited_at = Some(ui.input(|i| i.time));
        }
        if renamed || known {
            // The plan shows the name too.
            if renamed && !self.project.plan.cards.is_empty() {
                self.plan_edited_at = self.note_edited_at;
            }
            self.vocabulary += 1;
            self.counted = None;
        }
        if delete {
            match self.project.delete_note(at) {
                Ok(()) => {
                    self.note = None;
                    self.note_edited_at = None;
                    if !self.project.plan.cards.is_empty() {
                        self.plan_edited_at = Some(ui.input(|i| i.time));
                    }
                    if !self.project.comments.is_empty() {
                        self.comments_edited_at = Some(ui.input(|i| i.time));
                    }
                    self.counted = None;
                    common.say("Moved to the recycle bin");
                }
                Err(e) => common.fail(format!("{e:#}")),
            }
        } else if save {
            match self.save_open_note() {
                Ok(()) => {
                    self.note = None;
                    common.say("Saved. Click its name in the sidebar to open it again.");
                }
                Err(e) => common.fail(format!("Not saved: {e:#}")),
            }
            if self.showing == Showing::Plan {
                self.planner.take_keyboard();
            } else {
                self.canvas.reveal(false);
            }
        }
    }

    // ---- Finding ----------------------------------------------------------

    fn open_find(&mut self, replacing: bool) {
        self.turn_to(Showing::Page);
        let selected = self.editor.selected();
        let query = match &selected[..] {
            [one] if one.len() < 80 => one.text(),
            _ => self.find.as_ref().map(|f| f.query.clone()).unwrap_or_default(),
        };
        let with = self.find.take().map(|f| f.with).unwrap_or_default();
        self.find = Some(Find {
            query,
            with,
            how: Search::default(),
            replacing,
            matches: Vec::new(),
            seen: None,
            grab_focus: true,
        });
    }

    fn update_matches(&mut self) {
        let Some(find) = &mut self.find else { return };
        let key = (self.editor.version(), find.query.clone(), find.how);
        if find.seen.as_ref() != Some(&key) {
            find.matches = self.editor.find_all(&find.query, find.how);
            find.seen = Some(key);
        }
    }

    /// Selects the next match after the cursor, or the one before it.
    fn step_matches(&mut self, step: isize) {
        let Some(find) = &self.find else { return };
        if find.matches.is_empty() {
            return;
        }
        let here = self.editor.sel.head;
        let (start, _) = self.editor.sel.range();
        let n = find.matches.len();
        let i = if step > 0 {
            find.matches.iter().position(|m| Pos::new(m.block, m.start) >= here).unwrap_or(0)
        } else {
            find.matches.iter().rposition(|m| Pos::new(m.block, m.start) < start).unwrap_or(n - 1)
        };
        let m = find.matches[i];
        self.editor.select(Pos::new(m.block, m.start), Pos::new(m.block, m.end));
        self.canvas.look();
    }

    fn find_bar(&mut self, ui: &mut Ui, common: &mut Common) {
        let Some(find) = &mut self.find else { return };
        let mut step: Option<isize> = None;
        let mut close = false;
        let (mut replace, mut replace_all) = (false, false);
        let (start, end) = self.editor.sel.range();
        let current = find
            .matches
            .iter()
            .position(|m| (Pos::new(m.block, m.start), Pos::new(m.block, m.end)) == (start, end));
        // In a small window it takes a second line.
        let wide = ui.available_width() > if find.replacing { 960.0 } else { 640.0 };
        let bar = |ui: &mut Ui| {
            let query = ui.add(
                egui::TextEdit::singleline(&mut find.query)
                    .id(Id::unique("find-query"))
                    .hint_text("Find")
                    .desired_width(200.0),
            );
            if std::mem::take(&mut find.grab_focus) {
                query.request_focus();
            }
            if query.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                step = Some(if ui.input(|i| i.modifiers.shift) { -1 } else { 1 });
                query.request_focus();
            }
            if find.replacing {
                ui.add(
                    egui::TextEdit::singleline(&mut find.with)
                        .hint_text("Replace with")
                        .desired_width(200.0),
                );
                replace = ui.add_enabled(current.is_some(), Button::new("Replace")).clicked();
                replace_all =
                    ui.add_enabled(!find.matches.is_empty(), Button::new("Replace all")).clicked();
            }
            let any = !find.matches.is_empty();
            if ui.add_enabled(any, Button::new("‹")).on_hover_text("Previous").clicked() {
                step = Some(-1);
            }
            if ui.add_enabled(any, Button::new("›")).on_hover_text("Next").clicked() {
                step = Some(1);
            }
            ui.checkbox(&mut find.how.match_case, "Match case");
            ui.checkbox(&mut find.how.whole_words, "Whole words");
            if !find.query.is_empty() {
                ui.weak(match (current, find.matches.len()) {
                    (_, 0) => "Nothing found".to_owned(),
                    (Some(i), n) => format!("{} of {}", number(i + 1), number(n)),
                    (None, n) => count(n, "match", "matches"),
                });
            }
            if wide {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = quiet(ui, "Close").clicked();
                });
            } else {
                close = quiet(ui, "Close").clicked();
            }
        };
        if wide {
            ui.horizontal(bar);
        } else {
            ui.horizontal_wrapped(bar);
        }
        if replace && let Some(i) = current {
            let m = find.matches[i];
            self.editor.replace_span(m.block, m.start, m.end, &find.with);
            step = Some(1);
        }
        if replace_all {
            let n = self.editor.replace_all(&find.query, find.how, &find.with);
            common.say(format!("Replaced {}. Ctrl+Z undoes it.", count(n, "match", "matches")));
        }
        self.update_matches();
        if let Some(step) = step {
            self.step_matches(step);
        }
        if close {
            self.find = None;
            self.canvas.reveal(false);
        }
    }

    // ---- Dialogs ----------------------------------------------------------

    fn details_dialog(&mut self, ctx: &Context, common: &mut Common) {
        if !self.details {
            return;
        }
        let before = self.project.meta.clone();
        let meta = &mut self.project.meta;
        let mut done = false;
        done |= dialog(ctx, "details", "About this project", 420.0, |ui| {
            // In a small window this part scrolls, so that the button stays.
            let room = (ctx.content_rect().height() - 160.0).max(120.0);
            // At its full height at once, rather than growing into it.
            ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                field(ui, "Title", &mut meta.title, "Untitled");
                field(ui, "Written by", &mut meta.author, "Your name");
                ui.label(RichText::new(OWN_AUTHOR).small().weak());
                let usual = meta.language().credit(meta.medium);
                field(ui, "Credit on the title page", &mut meta.credit, usual);
                ui.weak("Contact details on the title page");
                ui.add(
                    egui::TextEdit::multiline(&mut meta.contact)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Email, phone, agent"),
                );
                ui.add_space(6.0);
                language_choices(ui, meta);
                page_choices(ui, meta);
                crate::widgets::row(ui, "Target length in words", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut meta.target).range(0..=2_000_000).speed(100.0),
                    );
                });
                if !meta.dictionary.is_empty() {
                    ui.collapsing("Words added to this project", |ui| {
                        let mut forget = None;
                        ui.horizontal_wrapped(|ui| {
                            for (i, word) in meta.dictionary.iter().enumerate() {
                                if ui.button(format!("{word}  ×")).clicked() {
                                    forget = Some(i);
                                }
                            }
                        });
                        if let Some(i) = forget {
                            meta.dictionary.remove(i);
                        }
                    });
                }
            });
            ui.add_space(12.0);
            done |= primary(ui, &common.palette, "Done").clicked();
        });
        if self.project.meta != before {
            self.vocabulary += 1;
        }
        if done {
            self.details = false;
            self.canvas.reveal(false);
            // The Fountain title page repeats these, so save the text too.
            if let Err(e) = self.project.save_meta() {
                common.fail(format!("Not saved: {e:#}"));
            } else {
                self.save_and_tell(common);
            }
        }
    }

    fn export_dialog(&mut self, ctx: &Context, common: &mut Common) {
        if !self.exporting {
            return;
        }
        let mut chosen = None;
        let (mut close, mut share) = (false, false);
        close |= dialog(ctx, "export", "Export", 400.0, |ui| {
            for format in Format::all_for(self.medium()) {
                ui.horizontal(|ui| {
                    if ui.add_sized([110.0, 32.0], Button::new(format.label())).clicked() {
                        chosen = Some(*format);
                    }
                    ui.add(egui::Label::new(RichText::new(format.description()).weak()).wrap());
                });
            }
            ui.horizontal(|ui| {
                share = ui.add_sized([110.0, 32.0], Button::new("Picture")).clicked();
                let about = "A few lines to share online";
                ui.add(egui::Label::new(RichText::new(about).weak()).wrap());
            });
            ui.add_space(10.0);
            close |= quiet(ui, "Cancel").clicked();
        });
        if let Some(format) = chosen {
            let name = safe_name(self.project.meta.display_title());
            let path = rfd::FileDialog::new()
                .set_file_name(format!("{name}.{}", format.extension()))
                .add_filter(format.label(), &[format.extension()])
                .save_file();
            if let Some(path) = path {
                close = true;
                match self.export(format, &path) {
                    Ok(()) => {
                        let file =
                            path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        common.say_file(format!("Exported {file}"), path);
                    }
                    Err(e) => common.fail(format!("Could not export: {e:#}")),
                }
            }
        }
        if close || share {
            self.exporting = false;
            self.canvas.reveal(false);
        }
        if share {
            self.share(common);
        }
    }

    /// Opens the window for making a picture of the selected words. Without
    /// any, it is of the poem, paragraph or speech with the cursor.
    fn share(&mut self, common: &mut Common) {
        if self.showing == Showing::Stats {
            return self.share_stats(common);
        }
        let blocks = &self.editor.doc().blocks;
        let here = self.editor.sel.head.block;
        let medium = self.medium();
        let mut chosen = self.editor.selected();
        if chosen.is_empty() {
            chosen = blocks[passage(blocks, here, medium)].to_vec();
        }
        let start = self.editor.sel.range().0.block;
        let meta = &self.project.meta;
        // A poem has a title of its own, unless that is in the picture.
        let title = if medium == Medium::Prose {
            let is_title = |b: &&Block| b.kind == BlockKind::Chapter && !b.is_blank();
            if chosen.iter().any(|b| is_title(&b)) {
                String::new()
            } else {
                let above = blocks[..=start].iter().rfind(is_title);
                above.map_or_else(|| meta.title.clone(), Block::display_text)
            }
        } else {
            meta.title.clone()
        };
        let name = self.shared_name(common);
        let page = common.font(medium);
        let definitions = typefaces::definitions(&page, &page, None);
        self.sharing = Share::new(chosen, medium, &title, &name, definitions, common);
        if self.sharing.is_none() {
            common.say("Select the words you want to share first.");
            self.canvas.reveal(false);
        }
    }

    /// The same for a picture of the word cloud.
    fn share_stats(&mut self, common: &mut Common) {
        let Some(cloud) = self.stats.picture(&self.editor, &self.project) else {
            return common.say("Write a little more first, so that there are words to show.");
        };
        let name = self.shared_name(common);
        let page = common.font(self.medium());
        let definitions = typefaces::definitions(&page, &page, None);
        let title = &self.project.meta.title;
        self.sharing = Some(Share::of_book(cloud, title, &name, definitions, common));
    }

    /// Who a picture says it is by.
    fn shared_name(&self, common: &Common) -> String {
        let names = [&self.project.meta.author, &common.settings.author];
        names.into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_default()
    }

    fn toggle_guide(&mut self) {
        self.guide = if self.guide.is_some() { None } else { Some(0) };
        self.canvas.reveal(false);
    }

    fn show_guide(&mut self, ctx: &Context, common: &mut Common) {
        let Some(slide) = &mut self.guide else { return };
        let medium = self.project.meta.medium;
        let open = match medium {
            // The cheat sheet stays beside the page. Esc closes it.
            Medium::Screenplay => {
                guides::cheat_sheet(ctx, common)
                    && !(ctx.input(|i| i.key_pressed(Key::Escape))
                        && !egui::Popup::is_any_open(ctx))
            }
            Medium::Novel | Medium::Prose => guides::show_slides(ctx, common, medium, slide),
        };
        if !open {
            self.toggle_guide();
        }
    }

    fn export(&self, format: Format, path: &Path) -> Result<()> {
        let bytes = export(format, self.editor.doc(), self.sheet.config(), &self.project.meta)?;
        write_atomic(path, &bytes)
    }
}

/// A little window with its sidebar, filled in while that is showing.
fn sidebar_button(ui: &mut Ui, p: &Palette, on: bool) -> Response {
    let icon = IdSalt::new("sidebar");
    let button = Button::new(Atom::custom(icon, vec2(17.0, 13.0))).frame_when_inactive(false);
    let button = button.atom_ui(ui);
    if let Some(rect) = button.rect(icon) {
        let side = rect.with_max_x(rect.left() + 6.0);
        if on {
            ui.painter().rect_filled(side, CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 }, p.faint);
        }
        let line = Stroke::new(1.2, p.ink);
        ui.painter().rect_stroke(rect, 3, line, StrokeKind::Middle);
        ui.painter().vline(side.right(), rect.y_range(), line);
    }
    let name = if on { "Hide sidebar" } else { "Show sidebar" };
    button.response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    button.response.on_hover_text(format!("{name} (Ctrl+\\)"))
}

fn config(project: &Project, common: &mut Common) -> Config {
    let meta = &project.meta;
    let font = common.font(meta.medium);
    Config {
        medium: meta.medium,
        paper: meta.paper,
        format: meta.format,
        font,
        font_size: common.settings.font(meta.medium).1,
        spacing: common.settings.spacing(meta.medium),
        title_pages: meta.title_pages,
        title: meta.title.clone(),
        author: meta.author.clone(),
    }
}

/// What to share when nothing is selected: the whole poem, a paragraph, or a
/// speech with the name above it.
fn passage(blocks: &[Block], here: usize, medium: Medium) -> Range<usize> {
    match medium {
        Medium::Prose => {
            let is_title = |b: &Block| b.kind == BlockKind::Chapter;
            let start = blocks[..=here].iter().rposition(is_title).unwrap_or(0);
            let length = blocks[start + 1..].iter().position(is_title);
            start..length.map_or(blocks.len(), |n| start + 1 + n)
        }
        Medium::Screenplay
            if blocks[here].kind.is_speech() || blocks[here].kind == BlockKind::Character =>
        {
            let start = blocks[..=here].iter().rposition(|b| !b.kind.is_speech()).unwrap_or(0);
            let length = blocks[start + 1..].iter().position(|b| !b.kind.is_speech());
            start..length.map_or(blocks.len(), |n| start + 1 + n)
        }
        _ => here..here + 1,
    }
}

/// Smaller, the level, larger, and back to life size. Laid out from the
/// right.
fn zoom_buttons(ui: &mut Ui, level: f32, range: &RangeInclusive<f32>) -> Option<Zoom> {
    let mut zoom = None;
    let mut button = |ui: &mut Ui, text: &str, name: &'static str, tip: &str, to: Zoom| {
        let on = (to.from(level, range) - level).abs() > 0.001;
        let button = Button::new(text).frame_when_inactive(false);
        let response = ui.add_enabled(on, button).on_hover_text(tip);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
        if response.clicked() {
            zoom = Some(to);
        }
    };
    button(ui, "Reset", "Reset zoom", "Back to 100%", Zoom::Reset);
    button(ui, "+", "Zoom in", "Larger (Ctrl and +)", Zoom::In);
    // Always as wide, so that the buttons stay under the pointer.
    let percent = RichText::new(format!("{:.0}%", level * 100.0)).weak();
    ui.add_sized([34.0, ui.available_height()], egui::Label::new(percent));
    button(ui, "−", "Zoom out", "Smaller (Ctrl and −)", Zoom::Out);
    zoom
}
