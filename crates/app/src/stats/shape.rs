//! How long the chapters are, how much of them is talking, and where the book
//! speeds up.

use eframe::egui::{
    Align2, CornerRadius, FontId, Id, Mesh, Rect, RichText, Role, Sense, Shape as Drawn, Stroke,
    Ui, WidgetInfo, pos2, vec2,
};
use stoep_core::stats::{Pace, Text};

use super::{Ask, chapter_name, hot, key, percent, tint, topic};
use crate::theme::Palette;
use crate::widgets::count;

/// Room below a chart for the numbers of the chapters.
const NUMBERS: f32 = 18.0;

#[derive(Default)]
pub struct Shape {
    pace: Vec<Pace>,
}

impl Shape {
    pub fn new(text: &Text) -> Self {
        Self { pace: text.pace() }
    }

    pub fn show(&self, ui: &mut Ui, text: &Text, p: &Palette, asks: &mut Vec<Ask>) {
        topic(ui, "Chapters", "How long each one is, and how much of it is people talking.");
        chapters(ui, text, p, asks);
        ui.horizontal(|ui| {
            key(ui, p.accent, "Talking");
            ui.add_space(8.0);
            key(ui, tint(p, 0.35), "Everything else");
        });
        ui.add_space(4.0);
        ui.label(summary(text));

        topic(
            ui,
            "Pace",
            "How long the sentences are from start to end. Short ones read quickly, so the line \
             drops where the book speeds up.",
        );
        if self.pace.is_empty() {
            ui.weak("This needs a few more sentences.");
        } else {
            self.pace(ui, text, p, asks);
        }
    }

    fn pace(&self, ui: &mut Ui, text: &Text, p: &Palette, asks: &mut Vec<Ask>) {
        const HEIGHT: f32 = 110.0;
        let size = vec2(ui.available_width(), HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Pace"));
        let painter = ui.painter();
        let most = self.pace.iter().map(|s| s.length).fold(1.0, f32::max) * 1.1;
        let place = |s: &Pace| {
            pos2(rect.left() + s.at * rect.width(), rect.bottom() - s.length / most * rect.height())
        };
        // Where each chapter starts.
        let whole = text.word_count().max(1) as f32;
        let mut before = 0;
        for chapter in &text.chapters {
            if before > 0 {
                let x = rect.left() + before as f32 / whole * rect.width();
                painter.vline(x, rect.y_range(), Stroke::new(1.0, p.line));
            }
            before += chapter.words;
        }
        let mut below = Mesh::default();
        for (i, step) in self.pace.iter().enumerate() {
            let at = place(step);
            below.colored_vertex(at, tint(p, 0.18));
            below.colored_vertex(pos2(at.x, rect.bottom()), tint(p, 0.18));
            if let Some(i) = (i as u32).checked_sub(1).map(|i| i * 2) {
                below.add_triangle(i, i + 1, i + 2);
                below.add_triangle(i + 1, i + 2, i + 3);
            }
        }
        painter.add(Drawn::mesh(below));
        painter.add(Drawn::line(self.pace.iter().map(place).collect(), Stroke::new(2.0, p.accent)));
        painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.line));

        let Some(at) = response.hover_pos() else { return };
        let part = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let step = &self.pace[(part * (self.pace.len() - 1) as f32).round() as usize];
        let point = place(step);
        painter.vline(point.x, rect.y_range(), Stroke::new(1.0, p.faint));
        painter.circle(point, 4.5, p.accent, Stroke::new(2.0, p.page));
        if response.clicked() {
            asks.push(Ask::GoTo(step.block));
        }
        response.on_hover_ui_at_pointer(|ui| {
            ui.strong(chapter_name(text, step.chapter));
            ui.label(format!("About {:.0} words in a sentence", step.length));
        });
    }
}

fn chapters(ui: &mut Ui, text: &Text, p: &Palette, asks: &mut Vec<Ask>) {
    const HEIGHT: f32 = 150.0;
    let size = vec2(ui.available_width(), HEIGHT + NUMBERS);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let ground = rect.top() + HEIGHT;
    let most = text.chapters.iter().map(|c| c.words).max().unwrap_or(0).max(1) as f32;
    let step = (rect.width() / text.chapters.len() as f32).min(64.0);
    let gap = (step * 0.2).clamp(1.0, 8.0);
    for (i, chapter) in text.chapters.iter().enumerate() {
        let left = rect.left() + i as f32 * step;
        let column = Rect::from_min_max(pos2(left, rect.top()), pos2(left + step, rect.bottom()));
        let name = chapter_name(text, i);
        let words = count(chapter.words, "word", "words");
        let talking = format!("{} talking", percent(chapter.talking()));
        let response =
            hot(ui, column, Id::unique(("stats-chapter", i)), &format!("{name}, {words}"));
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(column, 4.0, p.hover);
        }
        let bar = column.shrink2(vec2(gap / 2.0, 0.0));
        let high = |words: usize| words as f32 / most * (HEIGHT - 4.0);
        let top = ground - high(chapter.words).max(1.0);
        let middle = ground - high(chapter.spoken);
        let round = CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 };
        let part = |top: f32, bottom: f32| {
            Rect::from_min_max(pos2(bar.left(), top), pos2(bar.right(), bottom))
        };
        let (talk, rest) = (ground - middle, middle - top);
        if rest > 1.0 {
            // A thin line of paper keeps the two apart.
            let bottom = if talk > 2.0 { middle - 1.0 } else { ground };
            painter.rect_filled(part(top, bottom), round, tint(p, 0.35));
        }
        if talk > 2.0 {
            let round = if rest > 1.0 { CornerRadius::ZERO } else { round };
            painter.rect_filled(part(middle, ground), round, p.accent);
        }
        number_below(ui, text, i, step, column, p);
        if response.clicked() {
            asks.push(Ask::GoTo(chapter.block));
        }
        response.on_hover_ui_at_pointer(|ui| {
            ui.strong(name);
            ui.label(&words);
            ui.weak(&talking);
        });
    }
    ui.painter().hline(rect.x_range(), ground, Stroke::new(1.0, p.line));
}

/// The number of a chapter under its column, or only some where it is narrow.
pub fn number_below(ui: &Ui, text: &Text, i: usize, step: f32, column: Rect, p: &Palette) {
    let Some(number) = text.chapters[i].number else { return };
    let every = if step >= 18.0 { 1 } else { 5 };
    if number == 1 || number.is_multiple_of(every) {
        ui.painter().text(
            pos2(column.center().x, column.bottom()),
            Align2::CENTER_BOTTOM,
            number,
            FontId::proportional(11.5),
            p.faint,
        );
    }
}

/// The longest and the shortest, in words.
fn summary(text: &Text) -> RichText {
    let written = || text.chapters.iter().enumerate().filter(|(_, c)| c.words > 0);
    let spoken: usize = text.chapters.iter().map(|c| c.spoken).sum();
    let talking = percent(spoken as f32 / text.word_count().max(1) as f32);
    let long = written().max_by_key(|(_, c)| c.words);
    let short = written().min_by_key(|(_, c)| c.words);
    RichText::new(match (long, short) {
        (Some((a, long)), Some((b, short))) if a != b => format!(
            "The longest is {}, with {}. The shortest is {}, with {}. {talking} of the book is \
             talking.",
            chapter_name(text, a),
            count(long.words, "word", "words"),
            chapter_name(text, b),
            count(short.words, "word", "words"),
        ),
        _ => format!("{talking} of it is talking."),
    })
}
