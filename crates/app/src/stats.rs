//! The stats of a book: a portrait of it on one long sheet, in which nearly
//! everything can be clicked to go there.

use std::collections::HashMap;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, Response, RichText, Role,
    ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2,
};
use stoep_core::editor::Editor;
use stoep_core::language::Language;
use stoep_core::project::Project;
use stoep_core::stats::people::capitalised;
use stoep_core::stats::words::Tally;
use stoep_core::stats::{Spot, Text};

use crate::pattern::{self, Fade};
use crate::theme::Palette;
use crate::widgets::{count, number, primary, quiet, title};

pub mod cloud;
mod fun;
mod habit;
mod people;
mod shape;
pub mod words;

/// Widest the sheet gets, and what stays free around it.
const SHEET: f32 = 800.0;
const GAP: f32 = 24.0;

/// What the rest of the window has to do.
pub enum Ask {
    Leave,
    /// Show the start of a block.
    GoTo(usize),
    /// Show these words.
    Show(Spot),
    OpenNote(usize),
    AddCharacter(String),
    /// Open the window about the project, with its target.
    Details,
    /// Make a picture of the word cloud.
    Share,
    /// Look for this in the whole book, starting at a spot.
    Find(String, Spot),
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Shape,
    People,
    Words,
    Habit,
    Fun,
}

impl Part {
    const ALL: [Self; 5] = [Self::Shape, Self::People, Self::Words, Self::Habit, Self::Fun];

    /// On its button, and above it on the sheet.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Shape => ("Shape", "The shape of the book"),
            Self::People => ("People", "The people"),
            Self::Words => ("Words", "Your words"),
            Self::Habit => ("Habit", "Your writing habit"),
            Self::Fun => ("Fun", "Just for fun"),
        }
    }
}

#[derive(Default)]
pub struct Stats {
    /// The version of the text and the languages that `text` was read from.
    read: Option<(u64, Vec<Language>)>,
    text: Text,
    /// Words that are always written with a capital, and how often.
    names: HashMap<String, usize>,
    shape: shape::Shape,
    /// The titles of the notes that `people` was worked out from.
    noted: Option<Vec<(String, String)>>,
    people: people::People,
    words: Option<words::Words>,
    chosen: words::Choices,
    fun: Option<fun::Fun>,
    /// Scroll to this part on the next frame.
    go: Option<Part>,
}

/// What a picture of the book shows.
#[derive(Clone)]
pub struct Cloud {
    pub words: Vec<(String, usize)>,
    pub figures: String,
}

impl Stats {
    /// Works out again whatever has changed.
    fn update(&mut self, editor: &Editor, project: &Project) {
        let now = (editor.version(), project.meta.languages.clone());
        if self.read.as_ref() != Some(&now) {
            self.text = Text::read(editor.doc(), &project.meta.languages);
            self.names = capitalised(&self.text);
            let languages = &project.meta.languages;
            let tally = Tally::new(&self.text, &self.names, languages);
            self.shape = shape::Shape::new(&self.text);
            self.fun = Some(fun::Fun::new(&self.text, &tally, editor.doc()));
            self.words = Some(words::Words::new(&self.text, &tally, editor.doc(), languages));
            self.noted = None;
            self.read = Some(now);
        }
        let noted: Vec<_> =
            project.notes.iter().map(|n| (n.title.clone(), n.known_as.clone())).collect();
        if self.noted.as_ref() != Some(&noted) {
            self.people = people::People::new(
                &self.text,
                &self.names,
                &project.notes,
                &project.meta.languages,
            );
            self.noted = Some(noted);
        }
    }

    /// The words for a picture, most used first and with how often, and a line
    /// of figures. `None` if there are too few.
    pub fn picture(&mut self, editor: &Editor, project: &Project) -> Option<Cloud> {
        self.update(editor, project);
        let words = self.words.as_ref().filter(|w| w.has_cloud(self.chosen.names))?;
        let (total, chapters) = (self.text.word_count(), self.text.chapters.len());
        let (minutes, _) = stoep_core::stats::fun::minutes(total);
        Some(Cloud {
            words: words
                .cloud(self.chosen.names)
                .map(|(_, used)| (used.word.clone(), used.count))
                .collect(),
            figures: format!(
                "{}  ·  {}  ·  {} to read",
                count(total, "word", "words"),
                count(chapters, "chapter", "chapters"),
                fun::hours(minutes)
            ),
        })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        editor: &Editor,
        project: &Project,
        p: &Palette,
    ) -> Vec<Ask> {
        self.update(editor, project);
        let mut asks = Vec::new();
        pattern::paint(ui.painter(), ui.available_rect_before_wrap(), p, Fade::Even);
        self.toolbar(ui, p, &mut asks);
        ScrollArea::vertical().id_salt("stats").auto_shrink(false).show(ui, |ui| {
            let room = ui.available_rect_before_wrap();
            let width = (room.width() - 2.0 * GAP).min(SHEET);
            let left = room.center().x - width / 2.0;
            let sheet = Rect::from_x_y_ranges(left..=left + width, room.y_range());
            ui.scope_builder(UiBuilder::new().max_rect(sheet), |ui| {
                let padding = if width < 560.0 { 20 } else { 40 };
                Frame::new()
                    .fill(p.page)
                    .stroke((1.0, p.line))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(padding, 32))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.sheet(ui, project, p, &mut asks);
                    });
                ui.add_space(GAP);
            });
        });
        asks
    }

    fn toolbar(&mut self, ui: &mut Ui, p: &Palette, asks: &mut Vec<Ask>) {
        Frame::new().fill(p.desk).inner_margin(Margin::symmetric(14, 4)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for part in Part::ALL {
                    if quiet(ui, part.names().0).clicked() {
                        self.go = Some(part);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary(ui, p, "Back to writing").clicked() {
                        asks.push(Ask::Leave);
                    }
                });
            });
        });
    }

    fn sheet(&mut self, ui: &mut Ui, project: &Project, p: &Palette, asks: &mut Vec<Ask>) {
        ui.vertical_centered(|ui| {
            ui.label(title(project.meta.display_title(), 32.0));
            let words = self.text.word_count();
            let chapters = self.text.chapters.len();
            ui.weak(if words == 0 {
                "Nothing is written yet. This page fills up as your book does.".to_owned()
            } else {
                format!(
                    "{} in {}",
                    count(words, "word", "words"),
                    count(chapters, "chapter", "chapters")
                )
            });
        });
        if self.text.words.is_empty() {
            return;
        }
        for part in Part::ALL {
            ui.add_space(36.0);
            let heading = ui.label(title(part.names().1, 24.0));
            if self.go == Some(part) {
                self.go = None;
                heading.scroll_to_me(Some(Align::TOP));
            }
            match part {
                Part::Shape => self.shape.show(ui, &self.text, p, asks),
                Part::People => self.people.show(ui, &self.text, p, asks),
                Part::Habit => {
                    let words = self.text.word_count();
                    habit::show(ui, &project.progress, words, project.meta.target, p, asks);
                }
                Part::Fun => {
                    if let (Some(fun), Some(words)) = (&self.fun, &self.words) {
                        let can_share = words.has_cloud(self.chosen.names);
                        fun.show(ui, &self.text, can_share, p, asks);
                    }
                }
                Part::Words => {
                    if let Some(words) = &mut self.words {
                        words.show(ui, &self.text, &mut self.chosen, p, asks);
                    }
                }
            }
        }
    }
}

/// A smaller heading, with a line on what is below it.
fn topic(ui: &mut Ui, name: &str, about: &str) {
    ui.add_space(14.0);
    ui.label(title(name, 18.0));
    if !about.is_empty() {
        ui.add(egui::Label::new(RichText::new(about).weak()).wrap());
    }
    ui.add_space(6.0);
}

/// The lighter shade of the accent, for whatever stands beside it.
fn tint(p: &Palette, strength: f32) -> Color32 {
    p.page.lerp_to_gamma(p.accent, strength)
}

/// Figures side by side, each with a line on what it is.
fn tiles(ui: &mut Ui, tiles: &[(String, String)], p: &Palette) {
    let columns = if ui.available_width() < 480.0 { 2 } else { 3 };
    for row in tiles.chunks(columns) {
        ui.columns(columns, |cells| {
            for (cell, (figure, about)) in cells.iter_mut().zip(row) {
                cell.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(title(figure, 28.0).color(p.accent));
                    ui.add(egui::Label::new(RichText::new(about).weak()).wrap());
                    ui.add_space(10.0);
                });
            }
        });
    }
}

/// Says what a colour means.
fn key(ui: &mut Ui, colour: Color32, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(3), colour);
    ui.label(RichText::new(name).small());
}

/// Part of a chart that can be clicked, and says what it is.
fn hot(ui: &Ui, rect: Rect, id: egui::Id, name: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn percent(part: f32) -> String {
    format!("{}%", number((part * 100.0).round() as usize))
}

fn chapter_name(text: &Text, chapter: usize) -> &str {
    let title = text.chapters[chapter].title.as_str();
    if title.is_empty() { "Untitled" } else { title }
}
