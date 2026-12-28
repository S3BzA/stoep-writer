//! Things nobody needs to know about a book, and everybody wants to.

use eframe::egui::{RichText, Ui};
use stoep_core::model::Document;
use stoep_core::stats::fun::{compare, minutes};
use stoep_core::stats::words::Tally;
use stoep_core::stats::{Spot, Text, quote};

use super::people::short;
use super::words::passage;
use super::{Ask, chapter_name, tiles, topic};
use crate::theme::{Palette, serif};
use crate::widgets::{count, number, primary};

pub struct Fun {
    words: usize,
    different: usize,
    longest: Option<Longest>,
    /// How many words are used only once, and the longest of them.
    once: usize,
    rare: Vec<(String, Spot)>,
}

struct Longest {
    text: String,
    words: usize,
    chapter: usize,
    spot: Spot,
}

impl Fun {
    pub fn new(text: &Text, tally: &Tally, doc: &Document) -> Self {
        let longest = text.sentences.iter().rev().max_by_key(|s| s.words);
        let once = tally.once();
        Self {
            words: text.word_count(),
            different: tally.different(),
            longest: longest.map(|s| Longest {
                text: short(&quote(doc, s.spot), 600),
                words: s.words,
                chapter: s.chapter,
                spot: s.spot,
            }),
            once: once.len(),
            rare: once.iter().take(14).map(|e| (e.word.clone(), e.first)).collect(),
        }
    }

    /// `can_share` is whether there are enough words for a cloud.
    pub fn show(
        &self,
        ui: &mut Ui,
        text: &Text,
        can_share: bool,
        p: &Palette,
        asks: &mut Vec<Ask>,
    ) {
        ui.add_space(10.0);
        let (read, aloud) = minutes(self.words);
        let figures = [
            (hours(read), "to read".to_owned()),
            (hours(aloud), "to read aloud".to_owned()),
            (number(self.different), "different words".to_owned()),
        ];
        tiles(ui, &figures, p);
        ui.label(shelf(self.words));

        if let Some(longest) = &self.longest {
            let about = format!(
                "{}, in {}.",
                count(longest.words, "word", "words"),
                chapter_name(text, longest.chapter)
            );
            topic(ui, "Your longest sentence", &about);
            let sentence = RichText::new(&longest.text).font(serif(16.0));
            if passage(ui, sentence).clicked() {
                asks.push(Ask::Show(longest.spot));
            }
        }
        if self.once > 0 {
            let few = self.once == self.rare.len();
            let about = format!(
                "The whole book uses {} a single time.{}",
                count(self.once, "word", "words"),
                if few { "" } else { " These are the longest of them." }
            );
            topic(ui, "Used only once", &about);
            ui.horizontal_wrapped(|ui| {
                for (word, spot) in &self.rare {
                    if ui.button(RichText::new(word).font(serif(15.0))).clicked() {
                        asks.push(Ask::Show(*spot));
                    }
                }
            });
        }
        if can_share {
            topic(
                ui,
                "Show it off",
                "Your word cloud and a few figures as a picture to post. If you leave names out \
                 of the cloud, they are not in the picture either.",
            );
            if primary(ui, p, "Share as a picture").clicked() {
                asks.push(Ask::Share);
            }
        }
    }
}

/// 45 min, or 2 h 5 min.
pub fn hours(minutes: usize) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Compares it with a book everybody knows.
fn shelf(words: usize) -> String {
    let place = compare(words);
    let first = match (place.like, place.passed) {
        (Some(like), _) => format!("That is about as long as {}.", like.title),
        (None, Some(passed)) => format!("That is longer than {}.", passed.title),
        (None, None) => "Every book starts somewhere.".to_owned(),
    };
    match place.next {
        Some(next) => {
            let more = next.words - words;
            // The counts are not exact, so neither is this.
            let more =
                if more > 2000 { more.div_ceil(1000) * 1000 } else { more.div_ceil(100) * 100 };
            format!("{first} Next is {}, in about {} more words.", next.title, number(more))
        }
        None => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_told_in_words() {
        assert_eq!((hours(0), hours(59)), ("0 min".to_owned(), "59 min".to_owned()));
        assert_eq!((hours(120), hours(125)), ("2 h".to_owned(), "2 h 5 min".to_owned()));
        assert_eq!(
            shelf(30_100),
            "That is about as long as Animal Farm. Next is Charlotte’s Web, in about 1\u{a0}900 \
             more words."
        );
        assert_eq!(
            shelf(12),
            "Every book starts somewhere. Next is The Tale of Peter Rabbit, in about 1\u{a0}000 \
             more words."
        );
        assert_eq!(shelf(2_000_000), "That is longer than War and Peace.");
    }
}
