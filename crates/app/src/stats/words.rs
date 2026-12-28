//! The words of the book: a cloud of them, those used too often, and how
//! chapters begin and end.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align2, Button, Color32, FontId, Id, Label, Pos2, Rect, Response, RichText, Sense, Ui, Vec2,
    WidgetText, pos2, vec2,
};
use stoep_core::language::Language;
use stoep_core::model::{Block, Document};
use stoep_core::stats::words::Tally;
use stoep_core::stats::{Spot, Text, quote};

use super::people::short;
use super::{Ask, chapter_name, cloud, hot, tint, topic};
use crate::theme::{Palette, serif};
use crate::widgets::{choices, count, number};

/// The most words in the cloud.
const CLOUD: usize = 70;
/// How many chapters show their lines at first.
const FEW: usize = 6;
/// How wide the sheet is when the cloud is at its full size.
const FULL: f32 = 720.0;

/// A word or a phrase, and how often it is used.
pub struct Used {
    pub word: String,
    pub count: usize,
    pub is_name: bool,
}

struct Echo {
    /// The words around it. Every second piece is the word itself.
    pieces: Vec<String>,
    again: Spot,
    chapter: usize,
}

/// Where the words of the cloud are, and for which width.
struct Placed {
    names: bool,
    width: f32,
    pixels: f32,
    words: Vec<(usize, f32, Rect)>,
    all: Rect,
}

pub struct Words {
    often: Vec<Used>,
    crutches: Vec<Used>,
    phrases: Vec<(String, usize, Spot)>,
    echoes: Vec<Echo>,
    /// For each chapter, its first and its last sentence.
    lines: Vec<(usize, [(String, Spot); 2])>,
    placed: Option<Placed>,
    total: usize,
}

/// What the writer chose to see, kept while the text changes.
pub struct Choices {
    pub names: bool,
    last_lines: bool,
    /// The lines of every chapter, not only of the first few.
    all_lines: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self { names: true, last_lines: false, all_lines: false }
    }
}

impl Words {
    pub fn new(text: &Text, tally: &Tally, doc: &Document, languages: &[Language]) -> Self {
        let used = |found: Vec<&stoep_core::stats::words::Entry>, most: usize| {
            let used = found.into_iter().take(most);
            used.map(|e| Used { word: e.word.clone(), count: e.count, is_name: e.is_name })
                .collect()
        };
        let chapter_of = |spot: Spot| {
            text.chapters.iter().rposition(|c| c.block <= spot.block).unwrap_or_default()
        };
        let echoes = tally.echoes(text, 8).into_iter().map(|echo| {
            // From just before the first to just after the second.
            let block = &doc.blocks[echo.again.block];
            let (start, end) =
                around(&block.chars().iter().map(|ch| ch.c).collect::<Vec<_>>(), echo.again);
            let mut pieces = Vec::new();
            let mut at = start;
            let near = echo.first.block == echo.again.block && echo.first.start >= start;
            for word in near.then_some(echo.first).into_iter().chain([echo.again]) {
                pieces.push(piece(block, at, word.start));
                pieces.push(piece(block, word.start, word.end));
                at = word.end;
            }
            pieces.push(piece(block, at, end));
            if start > 0 {
                pieces[0].insert(0, '…');
            }
            if end < block.len() {
                pieces.extend([String::new(), "…".to_owned()]);
            }
            Echo { pieces, again: echo.again, chapter: chapter_of(echo.again) }
        });
        let line = |spot: Spot| (short(&quote(doc, spot), 220), spot);
        let lines = (0..text.chapters.len()).filter_map(|chapter| {
            let of = |s: &&stoep_core::stats::Sentence| s.chapter == chapter;
            let first = text.sentences.iter().find(of)?;
            let last = text.sentences.iter().rfind(of)?;
            Some((chapter, [line(first.spot), line(last.spot)]))
        });
        Self {
            // Enough for a full cloud without the names too.
            often: used(tally.often(), 4 * CLOUD),
            crutches: used(tally.leaned_on(languages), 10),
            phrases: tally.phrases(text, 8),
            echoes: echoes.collect(),
            lines: lines.collect(),
            placed: None,
            total: text.word_count(),
        }
    }

    /// The words of the cloud, most used first.
    pub fn cloud(&self, names: bool) -> impl Iterator<Item = (usize, &Used)> {
        self.often.iter().enumerate().filter(move |(_, w)| names || !w.is_name).take(CLOUD)
    }

    pub fn has_cloud(&self, names: bool) -> bool {
        self.cloud(names).count() >= 5
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        text: &Text,
        chosen: &mut Choices,
        p: &Palette,
        asks: &mut Vec<Ask>,
    ) {
        topic(ui, "Word cloud", "What the book talks about. Click a word to find it in the text.");
        if !self.has_cloud(chosen.names) {
            ui.weak("This needs a few more words.");
        } else {
            self.show_cloud(ui, chosen.names, p, asks);
        }
        ui.checkbox(&mut chosen.names, "Include names");

        topic(ui, "Words you lean on", "Easy to use without noticing. That may be what you want.");
        if self.crutches.is_empty() {
            ui.weak("None that stand out.");
        }
        self.bars(ui, p, asks);

        if !self.phrases.is_empty() {
            topic(ui, "Phrases that come back", "The same words in the same order.");
            ui.horizontal_wrapped(|ui| {
                for (phrase, times, spot) in &self.phrases {
                    let label = format!("{phrase}  {}×", number(*times));
                    if ui.button(label).on_hover_text("Finds every one").clicked() {
                        asks.push(Ask::Find(phrase.clone(), *spot));
                    }
                }
            });
        }
        if !self.echoes.is_empty() {
            topic(ui, "Echoes", "Unusual words that come back within a few lines.");
            for echo in &self.echoes {
                let mut job = LayoutJob::default();
                for (i, piece) in echo.pieces.iter().enumerate() {
                    let ink = if i % 2 == 1 { p.accent } else { p.faint };
                    job.append(piece, 0.0, TextFormat::simple(serif(16.0), ink));
                }
                let link = passage(ui, job).on_hover_text(chapter_name(text, echo.chapter));
                if link.clicked() {
                    asks.push(Ask::Show(echo.again));
                }
            }
        }

        topic(ui, "First and last lines", "How each chapter opens, or how it ends.");
        ui.horizontal(|ui| {
            choices(ui, &mut chosen.last_lines, &[(false, "First lines"), (true, "Last lines")]);
        });
        ui.add_space(6.0);
        let shown = if chosen.all_lines { self.lines.len() } else { FEW };
        for (chapter, lines) in self.lines.iter().take(shown) {
            let (line, spot) = &lines[usize::from(chosen.last_lines)];
            ui.add(Label::new(RichText::new(chapter_name(text, *chapter)).small().weak()));
            let line = RichText::new(line).font(serif(16.0));
            if passage(ui, line).clicked() {
                asks.push(Ask::Show(*spot));
            }
            ui.add_space(4.0);
        }
        if self.lines.len() > FEW {
            let all = format!("Show all {}", self.lines.len());
            let label = if chosen.all_lines { "Show fewer" } else { &all };
            if ui.link(label).clicked() {
                chosen.all_lines = !chosen.all_lines;
            }
        }
    }

    fn show_cloud(&mut self, ui: &mut Ui, names: bool, p: &Palette, asks: &mut Vec<Ask>) {
        let width = ui.available_width();
        let pixels = ui.pixels_per_point();
        let fits = |placed: &Placed| {
            placed.names == names && placed.width == width && placed.pixels == pixels
        };
        if !self.placed.as_ref().is_some_and(fits) {
            let words: Vec<(usize, &Used)> = self.cloud(names).collect();
            let counts: Vec<usize> = words.iter().map(|(_, w)| w.count).collect();
            let sizes = cloud::sizes(&counts, (width / FULL).clamp(0.6, 1.0));
            let boxes: Vec<Vec2> = words
                .iter()
                .zip(&sizes)
                .map(|((_, word), size)| {
                    let word = word.word.clone();
                    let galley = ui.painter().layout_no_wrap(word, serif(*size), p.ink);
                    word_box(galley.size())
                })
                .collect();
            let places = cloud::place(&boxes, width, cloud::FLAT);
            let all = cloud::bounds(&places);
            let placed = words.iter().zip(sizes).zip(places);
            let words = placed.filter_map(|(((i, _), size), at)| Some((*i, size, at?))).collect();
            self.placed = Some(Placed { names, width, pixels, words, all });
        }
        let Some(placed) = &self.placed else { return };
        let size = vec2(width, placed.all.height() + 16.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let middle = pos2(rect.center().x, rect.top() + 8.0 - placed.all.top());
        for (rank, (i, size, at)) in placed.words.iter().enumerate() {
            let used = &self.often[*i];
            let at = at.translate(middle.to_vec2());
            let about = format!("{}, {}", used.word, count(used.count, "time", "times"));
            let response = hot(ui, at, Id::unique(("stats-word", *i)), &about);
            let ink = if response.hovered() { p.ink } else { word_ink(rank, p) };
            if response.hovered() {
                ui.painter().rect_filled(at, 4.0, p.selection);
            }
            write(ui, at.center(), &used.word, *size, ink);
            if response.clicked() {
                asks.push(Ask::Find(used.word.clone(), Spot::default()));
            }
            response.on_hover_text_at_pointer(about);
        }
    }

    fn bars(&self, ui: &mut Ui, p: &Palette, asks: &mut Vec<Ask>) {
        const ROW: f32 = 25.0;
        let most = self.crutches.first().map_or(1, |w| w.count) as f32;
        for (i, used) in self.crutches.iter().enumerate() {
            let size = vec2(ui.available_width(), ROW);
            let (row, _) = ui.allocate_exact_size(size, Sense::hover());
            let about = format!("{}, {}", used.word, count(used.count, "time", "times"));
            let response = hot(ui, row, Id::unique(("stats-crutch", i)), &about);
            let painter = ui.painter();
            if response.hovered() {
                painter.rect_filled(row, 4.0, p.hover);
            }
            let font = FontId::proportional(14.0);
            let left = row.left_center() + vec2(4.0, 0.0);
            painter.text(left, Align2::LEFT_CENTER, &used.word, font, p.ink);
            let room = row.width() - 120.0 - 60.0;
            let long = (used.count as f32 / most * room).max(3.0);
            let bar = Rect::from_center_size(
                pos2(row.left() + 120.0 + long / 2.0, row.center().y),
                vec2(long, 12.0),
            );
            painter.rect_filled(bar, 4.0, tint(p, 0.7));
            let font = FontId::proportional(12.5);
            let end = bar.right_center() + vec2(8.0, 0.0);
            painter.text(end, Align2::LEFT_CENTER, number(used.count), font, p.faint);
            if response.clicked() {
                asks.push(Ask::Find(used.word.clone(), Spot::default()));
            }
            let every = number(self.total / used.count.max(1));
            response.on_hover_text_at_pointer(format!("About once in every {every} words"));
        }
    }
}

/// The room a word needs in a cloud: less than a line of text, which has space
/// for accents and tails, and a little to either side.
pub fn word_box(size: Vec2) -> Vec2 {
    vec2(size.x + 7.0, size.y * 0.74)
}

/// The words used most in the accent, and the rest in ink.
pub fn word_ink(rank: usize, p: &Palette) -> Color32 {
    match rank {
        0..6 => p.accent,
        6..26 => p.ink,
        _ => p.faint,
    }
}

fn write(ui: &Ui, middle: Pos2, word: &str, size: f32, ink: Color32) {
    ui.painter().text(middle, Align2::CENTER_CENTER, word, serif(size), ink);
}

/// Words from the book across the full width, which can be clicked.
pub fn passage(ui: &mut Ui, words: impl Into<WidgetText>) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 0.0;
        ui.add(Button::new(words.into()).frame_when_inactive(false).wrap())
    })
    .inner
}

fn piece(block: &Block, start: usize, end: usize) -> String {
    let in_line = |c: char| if c.is_whitespace() { ' ' } else { c };
    block.chars()[start..end].iter().map(|ch| in_line(ch.c)).collect()
}

/// A few words on either side of a spot, without breaking any.
fn around(chars: &[char], spot: Spot) -> (usize, usize) {
    const BEFORE: usize = 110;
    const AFTER: usize = 30;
    let start = match spot.start.saturating_sub(BEFORE) {
        0 => 0,
        from => {
            let gap = chars[from..spot.start].iter().position(|c| c.is_whitespace());
            gap.map_or(spot.start, |n| from + n + 1)
        }
    };
    let to = (spot.end + AFTER).min(chars.len());
    let end = if to == chars.len() {
        to
    } else {
        let gap = chars[spot.end..to].iter().rposition(|c| c.is_whitespace());
        gap.map_or(spot.end, |n| spot.end + n)
    };
    (start, end)
}
