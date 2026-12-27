//! The first screen: every project, and the way to start a new one.

use std::time::{Duration, SystemTime};

use eframe::egui::{
    self, Align2, CornerRadius, Margin, Rect, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use stoep_core::layout::{BookFormat, Paper};
use stoep_core::model::Medium;
use stoep_core::project::{Entry, Library, Meta};

use crate::app::Common;
use crate::guides;
use crate::pattern;
use crate::theme::serif;
use crate::widgets::{choices, count, dialog, field, primary, quiet, row, title};

const CARD: egui::Vec2 = vec2(232.0, 168.0);

pub struct LibraryScreen {
    entries: Vec<Entry>,
    search: String,
    draft: Option<Meta>,
    deleting: Option<Entry>,
    /// Help is open, at this topic.
    help: Option<usize>,
}

pub enum Go {
    Open(std::path::PathBuf),
    Create(Meta),
}

impl LibraryScreen {
    pub fn new(library: &Library) -> Self {
        Self {
            entries: library.list(),
            search: String::new(),
            draft: None,
            deleting: None,
            help: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, common: &mut Common) -> Option<Go> {
        let mut go = None;
        let p = common.palette;
        let margin = Margin::symmetric(48, 36);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.desk).inner_margin(margin))
            .show(ui, |ui| {
                pattern::paint(ui.painter(), ui.ctx().content_rect(), &p);
                ui.horizontal(|ui| {
                    ui.label(title("Stoep Writer", 34.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if quiet(ui, "Preferences").clicked() {
                            common.preferences_open = true;
                        }
                        if quiet(ui, "Help").on_hover_text("F1").clicked() {
                            self.help = Some(0);
                        }
                        if !self.entries.is_empty() {
                            if primary(ui, &p, "New project").clicked() {
                                self.start(common);
                            }
                            if self.entries.len() > 6 {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.search)
                                        .hint_text("Find a project")
                                        .desired_width(180.0),
                                );
                            }
                        }
                    });
                });
                ui.add_space(24.0);
                if self.entries.is_empty() {
                    self.welcome(ui, common);
                } else {
                    go = self.cards(ui, common);
                }
            });
        if let Some(meta) = self.new_project(ui.ctx(), common) {
            go = Some(Go::Create(meta));
        }
        self.confirm_delete(ui.ctx(), common);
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

    fn start(&mut self, common: &Common) {
        self.draft = Some(Meta::new("", &common.settings.author, Medium::Novel));
    }

    fn welcome(&mut self, ui: &mut Ui, common: &Common) {
        ui.add_space(ui.available_height() * 0.22);
        ui.vertical_centered(|ui| {
            ui.label(title("Every story starts with an empty page.", 28.0));
            ui.add_space(4.0);
            ui.weak("Start a book or a screenplay. Stoep Writer takes care of the formatting.");
            ui.add_space(18.0);
            if primary(ui, &common.palette, "Start writing").clicked() {
                self.start(common);
            }
        });
    }

    fn cards(&mut self, ui: &mut Ui, common: &mut Common) -> Option<Go> {
        let mut go = None;
        let mut refresh = false;
        let wanted = self.search.to_lowercase();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(18.0, 18.0);
                let mut shown = 0;
                for entry in &self.entries {
                    let name = entry.meta.display_title();
                    if !name.to_lowercase().contains(&wanted) {
                        continue;
                    }
                    shown += 1;
                    let card = card(ui, common, entry);
                    if card.clicked() {
                        go = Some(Go::Open(entry.dir.clone()));
                    }
                    card.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            go = Some(Go::Open(entry.dir.clone()));
                        }
                        if ui.button("Show in folder").clicked()
                            && let Err(e) = open::that_detached(&entry.dir)
                        {
                            common.fail(format!("Could not open the folder: {e}"));
                        }
                        if ui.button("Duplicate").clicked() {
                            match common.library.duplicate(entry) {
                                Ok(()) => refresh = true,
                                Err(e) => common.fail(format!("Could not duplicate it: {e:#}")),
                            }
                        }
                        ui.separator();
                        if ui.button("Move to recycle bin…").clicked() {
                            self.deleting = Some(entry.clone());
                        }
                    });
                }
                if shown == 0 {
                    ui.weak("No project has that name.");
                }
            });
        });
        if refresh {
            self.entries = common.library.list();
        }
        go
    }

    fn new_project(&mut self, ctx: &egui::Context, common: &Common) -> Option<Meta> {
        let mut created = None;
        let mut close = false;
        let meta = self.draft.as_mut()?;
        close |= dialog(ctx, "new-project", "A new project", 420.0, |ui| {
            ui.columns_const(|[book, script]| {
                for (ui, medium, about) in [
                    (book, Medium::Novel, "Novels, novellas, memoirs"),
                    (script, Medium::Screenplay, "Film and television scripts"),
                ] {
                    if medium_choice(ui, common, meta.medium == medium, medium.label(), about) {
                        *meta = Meta {
                            title: std::mem::take(&mut meta.title),
                            ..Meta::new("", &meta.author.clone(), medium)
                        };
                    }
                }
            });
            ui.add_space(10.0);
            let first = field(ui, "Title", &mut meta.title, "Untitled");
            if ui.memory(|m| m.focused().is_none()) {
                first.request_focus();
            }
            ui.add_space(4.0);
            let author = field(ui, "Written by", &mut meta.author, "Your name");
            let enter = first.lost_focus() || author.lost_focus();
            let enter = enter && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(8.0);
            page_choices(ui, meta);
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

/// Page size, and for books whether to see a manuscript or a paperback.
pub fn page_choices(ui: &mut Ui, meta: &mut Meta) -> bool {
    let mut changed = false;
    if meta.medium == Medium::Novel {
        row(ui, "Page style", |ui| {
            let options = [BookFormat::Paperback, BookFormat::Manuscript].map(|f| (f, f.label()));
            changed |= choices(ui, &mut meta.format, &options);
        });
    }
    if meta.medium == Medium::Screenplay || meta.format == BookFormat::Manuscript {
        row(ui, "Paper", |ui| {
            let options = [Paper::Letter, Paper::A4].map(|x| (x, x.label()));
            changed |= choices(ui, &mut meta.paper, &options);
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
    // A binding down the left edge tells books from scripts at a glance.
    let spine = Rect::from_min_max(rect.min, pos2(rect.left() + 5.0, rect.bottom()));
    let colour = if meta.medium == Medium::Novel { p.accent } else { p.grammar };
    painter.rect_filled(spine, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, colour);

    let inner = rect.shrink2(vec2(20.0, 16.0));
    let mut job = egui::text::LayoutJob::simple(name, serif(21.0), p.ink, inner.width());
    job.wrap.max_rows = 3;
    let galley = painter.layout_job(job);
    painter.galley(inner.min, galley, p.ink);
    let small = egui::FontId::proportional(12.0);
    let length = match (meta.medium, meta.words) {
        (_, 0) => "Nothing written yet".to_owned(),
        (Medium::Screenplay, _) => count(meta.pages, "page", "pages"),
        (Medium::Novel, n) => count(n, "word", "words"),
    };
    let about = format!("{}  ·  {length}", meta.medium.label());
    let base = inner.left_bottom();
    painter.text(base - vec2(0.0, 17.0), Align2::LEFT_BOTTOM, about, small.clone(), p.faint);
    painter.text(base, Align2::LEFT_BOTTOM, ago(entry.modified), small, p.faint);
    response.on_hover_text(RichText::new("Right-click for more").small())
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
