//! Who is in which chapter, and who meets whom.

use std::f32::consts::TAU;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use stoep_core::language::Language;
use stoep_core::project::{Note, NoteKind};
use stoep_core::stats::Text;
use stoep_core::stats::people::{Person, people, unnoted};

use super::shape::number_below;
use super::{Ask, chapter_name, hot, tint, topic};
use crate::theme::{Palette, serif};
use crate::widgets::{count, quiet};

/// The most that fit around the circle.
const CIRCLE: usize = 10;

#[derive(Default)]
pub struct People {
    /// Most often named first, each with the place of their note.
    all: Vec<(usize, Person)>,
    /// Characters with a note who are not in the text yet.
    missing: Vec<String>,
    /// Names without a note.
    noticed: Vec<String>,
}

/// What everybody with a note is called, with the places of the notes.
fn characters(notes: &[Note]) -> impl Iterator<Item = (usize, Vec<String>)> {
    let named = |n: &Note| n.kind == NoteKind::Character && !n.title.trim().is_empty();
    let of_kind = notes.iter().enumerate().filter(move |(_, n)| named(n));
    of_kind.map(|(at, n)| (at, n.called().map(str::to_owned).collect()))
}

impl People {
    pub fn new(
        text: &Text,
        names: &std::collections::HashMap<String, usize>,
        notes: &[Note],
        languages: &[Language],
    ) -> Self {
        let (places, called): (Vec<_>, Vec<_>) = characters(notes).unzip();
        let mut all: Vec<_> = places.into_iter().zip(people(text, &called, languages)).collect();
        all.sort_by_key(|(_, person)| usize::MAX - person.total());
        let missing = all.iter().filter(|(_, p)| p.total() == 0).map(|(_, p)| p.name.clone());
        let missing = missing.collect();
        all.retain(|(_, person)| person.total() > 0);
        let mut noticed = unnoted(names, notes.iter().flat_map(Note::called));
        noticed.truncate(6);
        Self { all, missing, noticed }
    }

    pub fn show(&self, ui: &mut Ui, text: &Text, p: &Palette, asks: &mut Vec<Ask>) {
        topic(
            ui,
            "Who appears where",
            "Everybody with a note under Characters. The stronger the colour, the more often \
             they are named in that chapter.",
        );
        if self.all.is_empty() {
            ui.weak("Nobody with a note is named in the book yet.");
        } else {
            self.grid(ui, text, p, asks);
        }
        if !self.missing.is_empty() {
            ui.add_space(4.0);
            ui.weak(format!("Not in the book by name: {}.", listed(&self.missing)));
        }
        if !self.noticed.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.weak("Named often, but without a note:");
                for name in &self.noticed {
                    let label = RichText::new(format!("+ {name}")).color(p.accent);
                    if quiet(ui, label).on_hover_text("Adds them to your characters").clicked() {
                        asks.push(Ask::AddCharacter(name.clone()));
                    }
                }
            });
        }
        if self.all.len() > 1 {
            topic(
                ui,
                "Who shares chapters",
                "The thicker the line, the more chapters two people are both in. Point at a name \
                 to see only theirs.",
            );
            self.circle(ui, p, asks);
        }
    }

    fn grid(&self, ui: &mut Ui, text: &Text, p: &Palette, asks: &mut Vec<Ask>) {
        const ROW: f32 = 26.0;
        const NUMBERS: f32 = 16.0;
        let numbered = text.chapters.iter().any(|c| c.number.is_some());
        let below = if numbered { NUMBERS } else { 0.0 };
        let size = vec2(ui.available_width(), self.all.len() as f32 * ROW + below);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let names = (rect.width() * 0.24).min(150.0);
        let step = ((rect.width() - names) / text.chapters.len() as f32).min(44.0);
        let gap = (step * 0.12).clamp(0.5, 3.0);
        let most = self.all.iter().flat_map(|(_, p)| &p.named).max().copied().unwrap_or(1) as f32;
        for (row, (note, person)) in self.all.iter().enumerate() {
            let top = rect.top() + row as f32 * ROW;
            let label =
                Rect::from_min_size(pos2(rect.left(), top), vec2(names - 10.0, ROW)).shrink(1.0);
            let about = format!("{}, named {}", person.name, times(person.total()));
            let response = hot(ui, label, Id::unique(("stats-person", row)), &about);
            let ink = if response.hovered() { p.accent } else { p.ink };
            let mut job =
                LayoutJob::simple_singleline(person.name.clone(), FontId::proportional(14.0), ink);
            job.wrap = TextWrapping::truncate_at_width(label.width());
            let galley = ui.painter().layout_job(job);
            let corner = label.left_center() - vec2(0.0, galley.size().y / 2.0);
            ui.painter().galley(corner, galley, ink);
            if response.clicked() {
                asks.push(Ask::OpenNote(*note));
            }
            response.on_hover_ui_at_pointer(|ui| {
                ui.strong(&person.name);
                ui.label(format!(
                    "Named {}, in {} of {}",
                    times(person.total()),
                    person.chapters(),
                    count(text.chapters.len(), "chapter", "chapters")
                ));
                if let Some((first, long)) = person.away().filter(|(_, long)| *long > 1) {
                    let from = chapter_name(text, first);
                    let away = count(long, "chapter", "chapters");
                    ui.label(format!("Away for {away}, from {from}"));
                }
            });
            for (chapter, named) in person.named.iter().enumerate() {
                let left = rect.left() + names + chapter as f32 * step;
                let square = Rect::from_min_size(pos2(left, top), vec2(step, ROW));
                let inside = square.shrink2(vec2(gap, 1.5));
                let round = CornerRadius::same(if step > 12.0 { 4 } else { 1 });
                if *named == 0 {
                    let line = Stroke::new(1.0, p.line);
                    ui.painter().rect_stroke(inside, round, line, StrokeKind::Inside);
                    continue;
                }
                let strength = 0.25 + 0.75 * (*named as f32 / most).sqrt();
                ui.painter().rect_filled(inside, round, tint(p, strength));
                let title = chapter_name(text, chapter);
                let about = format!("{}, {title}, {}", person.name, times(*named));
                let response = hot(ui, square, Id::unique(("stats-named", row, chapter)), &about);
                if response.hovered() {
                    let line = Stroke::new(2.0, p.ink);
                    ui.painter().rect_stroke(inside, round, line, StrokeKind::Inside);
                }
                if response.clicked()
                    && let Some(spot) = person.first[chapter]
                {
                    asks.push(Ask::Show(spot));
                }
                response.on_hover_ui_at_pointer(|ui| {
                    ui.strong(title);
                    ui.label(format!("{}, {}", person.name, times(*named)));
                });
            }
        }
        for chapter in 0..text.chapters.len() {
            let left = rect.left() + names + chapter as f32 * step;
            let column = Rect::from_x_y_ranges(left..=left + step, rect.y_range());
            number_below(ui, text, chapter, step, column, p);
        }
    }

    fn circle(&self, ui: &mut Ui, p: &Palette, asks: &mut Vec<Ask>) {
        let shown = &self.all[..self.all.len().min(CIRCLE)];
        let size = vec2(ui.available_width(), if shown.len() > 5 { 340.0 } else { 260.0 });
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let reach = vec2((rect.width() / 2.0 - 90.0).min(230.0), rect.height() / 2.0 - 26.0);
        // Two people sit beside each other, and more start from the top.
        let turn = if shown.len() == 2 { 0.5 } else { -0.25 };
        let place = |i: usize| -> Pos2 {
            let angle = (i as f32 / shown.len() as f32 + turn) * TAU;
            rect.center() + reach * vec2(angle.cos(), angle.sin())
        };
        let mut faces = Vec::new();
        for (i, (note, person)) in shown.iter().enumerate() {
            let name: String = short(&person.name, 22);
            let galley = ui.painter().layout_no_wrap(name, serif(16.0), p.ink);
            let face = Rect::from_center_size(place(i), galley.size() + vec2(22.0, 12.0));
            let response = hot(
                ui,
                face,
                Id::unique(("stats-face", i)),
                &format!("Who {} is with", person.name),
            );
            if response.clicked() {
                asks.push(Ask::OpenNote(*note));
            }
            faces.push((face, galley, response));
        }
        let pointed = faces.iter().position(|(_, _, response)| response.hovered());
        let shared = |a: usize, b: usize| shown[a].1.shared(&shown[b].1);
        let pairs = || (0..shown.len()).flat_map(|a| (a + 1..shown.len()).map(move |b| (a, b)));
        let most = pairs().map(|(a, b)| shared(a, b)).max().unwrap_or(1).max(1) as f32;
        for (a, b) in pairs() {
            let together = shared(a, b);
            let hidden = pointed.is_some_and(|i| i != a && i != b);
            if together == 0 || hidden {
                continue;
            }
            let part = together as f32 / most;
            let colour = tint(p, if pointed.is_some() { 0.8 } else { 0.25 + 0.4 * part });
            ui.painter().line_segment([place(a), place(b)], Stroke::new(1.0 + 7.0 * part, colour));
        }
        for (i, (face, galley, response)) in faces.into_iter().enumerate() {
            let on = pointed == Some(i);
            let (fill, line) = if on { (p.selection, p.accent) } else { (p.page, p.line) };
            let line = Stroke::new(1.0, line);
            ui.painter().rect(face, CornerRadius::same(8), fill, line, StrokeKind::Inside);
            ui.painter().galley(face.center() - galley.size() / 2.0, galley, Color32::PLACEHOLDER);
            response.on_hover_ui_at_pointer(|ui| {
                ui.strong(&shown[i].1.name);
                let mut others: Vec<(usize, &str)> = (0..shown.len())
                    .filter(|other| *other != i)
                    .map(|other| (shared(i, other), shown[other].1.name.as_str()))
                    .collect();
                others.sort_by_key(|(together, _)| usize::MAX - together);
                for (together, name) in others {
                    ui.label(match together {
                        0 => format!("Never with {name}"),
                        n => format!("{} with {name}", count(n, "chapter", "chapters")),
                    });
                }
            });
        }
        let apart: Vec<(&str, &str)> = pairs()
            .filter(|(a, b)| shared(*a, *b) == 0)
            .map(|(a, b)| (shown[a].1.name.as_str(), shown[b].1.name.as_str()))
            .collect();
        ui.add_space(4.0);
        match &apart[..] {
            [] => {}
            [(a, b)] => {
                ui.label(format!("{a} and {b} are never in the same chapter."));
            }
            _ => {
                let mut pairs: Vec<String> =
                    apart.iter().take(4).map(|(a, b)| format!("{a} and {b}")).collect();
                if apart.len() > 4 {
                    pairs.push(format!("{} more", apart.len() - 4));
                }
                ui.label(format!("Never in the same chapter: {}.", pairs.join(", ")));
            }
        }
        if self.all.len() > CIRCLE {
            ui.weak(format!("These are the {CIRCLE} who are named most."));
        }
    }
}

fn times(n: usize) -> String {
    match n {
        1 => "once".to_owned(),
        2 => "twice".to_owned(),
        n => count(n, "time", "times"),
    }
}

/// Thandi, Pieter and Naledi.
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

pub fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most - 1).collect();
    format!("{}…", kept.trim_end())
}
