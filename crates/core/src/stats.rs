//! What a book looks like from a distance: its chapters, people and words,
//! and how it came to be written.

use crate::language::Language;
use crate::model::{BlockKind, Document, count_words};
use crate::proof::words;

pub mod fun;
pub mod habit;
pub mod people;
mod speech;
pub mod words;

/// The book taken apart once, for everything else to count.
#[derive(Clone, Debug, Default)]
pub struct Text {
    pub chapters: Vec<Chapter>,
    pub sentences: Vec<Sentence>,
    pub words: Vec<Word>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter {
    /// Where it starts.
    pub block: usize,
    pub title: String,
    /// Three, for Chapter Three.
    pub number: Option<usize>,
    pub words: usize,
    /// How many of its words are said by somebody.
    pub spoken: usize,
}

impl Chapter {
    /// Part of it that is talking, from 0 to 1.
    pub fn talking(&self) -> f32 {
        self.spoken as f32 / self.words.max(1) as f32
    }
}

/// A run of characters in one block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spot {
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub chapter: usize,
    pub spot: Spot,
    pub words: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub chapter: usize,
    pub sentence: usize,
    pub spot: Spot,
    pub text: String,
    /// The first of its sentence, so a capital says nothing about it.
    pub opens: bool,
}

/// How long sentences are around one place in the book.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// From 0, the first word, to 1, the last.
    pub at: f32,
    /// Words in a sentence, on average.
    pub length: f32,
    pub chapter: usize,
    pub block: usize,
}

impl Text {
    pub fn read(doc: &Document, languages: &[Language]) -> Self {
        let mut text = Self::default();
        let marks = speech::Marks::used_in(doc);
        let chapters = doc.blocks.iter().filter(|b| b.kind == BlockKind::Chapter).count();
        for (block, b) in doc.blocks.iter().enumerate() {
            if b.kind == BlockKind::Chapter {
                let title = b.display_text().trim().to_owned();
                let number = number_in(&title, languages, chapters);
                text.chapters.push(Chapter { block, title, number, ..Chapter::default() });
                continue;
            }
            if b.kind.is_heading() || b.kind == BlockKind::SceneBreak || b.is_blank() {
                continue;
            }
            if text.chapters.is_empty() {
                let title = "Before the first chapter".to_owned();
                text.chapters.push(Chapter { block, title, ..Chapter::default() });
            }
            let chapter = text.chapters.len() - 1;
            let chars: Vec<char> = b.chars().iter().map(|ch| ch.c).collect();
            let here = &mut text.chapters[chapter];
            here.words += count_words(b.chars());
            // A letter or a poem in quotation marks is not talking.
            if b.kind == BlockKind::Paragraph {
                let mut said = b.chars().to_vec();
                for (ch, spoken) in said.iter_mut().zip(marks.spoken(&chars)) {
                    if !spoken {
                        ch.c = ' ';
                    }
                }
                here.spoken += count_words(&said);
            }

            let mut found = words(&chars).into_iter().peekable();
            for (start, end) in sentences(&chars) {
                let sentence = text.sentences.len();
                let mut opens = true;
                while let Some(word) = found.next_if(|w| w.start < end) {
                    let spot = Spot { block, start: word.start, end: word.end };
                    text.words.push(Word { chapter, sentence, spot, text: word.text, opens });
                    opens = false;
                }
                // Three dots on their own are not much of a sentence.
                if !opens {
                    let words = count_words(&b.chars()[start..end]);
                    let spot = Spot { block, start, end };
                    text.sentences.push(Sentence { chapter, spot, words });
                }
            }
        }
        text
    }

    pub fn word_count(&self) -> usize {
        self.chapters.iter().map(|c| c.words).sum()
    }

    /// Sentence lengths from the first page to the last, evened out so that
    /// they show where the book speeds up. Empty if there is too little text.
    pub fn pace(&self) -> Vec<Pace> {
        const FEWEST: usize = 24;
        if self.sentences.len() < FEWEST {
            return Vec::new();
        }
        // Words before each sentence.
        let mut before = vec![0];
        for sentence in &self.sentences {
            before.push(before.last().unwrap_or(&0) + sentence.words);
        }
        let whole = before[self.sentences.len()].max(1);
        let steps = (self.sentences.len() / 3).clamp(8, 160);
        // Each step looks at a stretch of the book around it.
        let reach = (whole / 50).clamp(60, 1500);
        (0..=steps)
            .map(|step| {
                let at = step as f32 / steps as f32;
                let middle = (at * whole as f32) as usize;
                let first = before.partition_point(|b| *b + reach < middle);
                let last = before.partition_point(|b| *b < middle + reach);
                let first = first.min(self.sentences.len() - 1);
                let last = last.clamp(first + 1, self.sentences.len());
                let here = before.partition_point(|b| *b <= middle).saturating_sub(1);
                let here = &self.sentences[here.min(self.sentences.len() - 1)];
                Pace {
                    at,
                    length: (before[last] - before[first]) as f32 / (last - first) as f32,
                    chapter: here.chapter,
                    block: here.spot.block,
                }
            })
            .collect()
    }
}

/// The words at a spot, on one line.
pub fn quote(doc: &Document, spot: Spot) -> String {
    let chars = doc.blocks.get(spot.block).map(|b| b.chars()).unwrap_or_default();
    let end = spot.end.min(chars.len());
    let text: String = chars[spot.start.min(end)..end].iter().map(|ch| ch.c).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Three, for Chapter Three, Hoofstuk Drie or 3.
fn number_in(title: &str, languages: &[Language], chapters: usize) -> Option<usize> {
    let first = title.split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty())?;
    if let Ok(n) = first.parse() {
        return Some(n);
    }
    let title = title.to_lowercase();
    let is = |name: String| {
        let rest = title.strip_prefix(&name.to_lowercase());
        rest.is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-'))
    };
    (1..=chapters.max(20) + 1).find(|n| {
        languages.iter().chain(&[Language::English]).any(|l| {
            let spelt = l.chapter(*n);
            let figures = spelt.split(' ').next().map(|word| format!("{word} {n}"));
            is(spelt) || figures.is_some_and(is)
        })
    })
}

/// Short forms whose full stop does not end a sentence.
const SHORT: [&str; 18] = [
    "mr", "mrs", "ms", "dr", "prof", "st", "rev", "sgt", "capt", "jr", "sr", "vs", "mnr", "mev",
    "mej", "ds", "bv", "asb",
];

/// Where each sentence starts and ends. The end takes in the marks that close
/// it.
fn sentences(chars: &[char]) -> Vec<(usize, usize)> {
    let closes = |c: char| matches!(c, '”' | '’' | '"' | '\'' | ')' | '»' | '*');
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        if !matches!(chars[i], '.' | '!' | '?' | '…') {
            i += 1;
            continue;
        }
        let stop = i;
        while i < chars.len() && matches!(chars[i], '.' | '!' | '?' | '…') {
            i += 1;
        }
        let single = chars[stop] == '.' && i == stop + 1;
        while i < chars.len() && closes(chars[i]) {
            i += 1;
        }
        if chars.get(i).is_some_and(|c| !c.is_whitespace() && !matches!(c, '—' | '–')) {
            continue;
        }
        // “Stop!” she said.
        let next = chars[i..].iter().find(|c| c.is_alphanumeric());
        if next.is_some_and(|c| c.is_lowercase()) {
            continue;
        }
        if single && next.is_some() {
            let letters = chars[..stop].iter().rev().take_while(|c| c.is_alphabetic()).count();
            let word: String = chars[stop - letters..stop].iter().collect();
            let initial = letters == 1 && word != "I" && chars[stop - 1].is_uppercase();
            if initial || SHORT.contains(&word.to_lowercase().as_str()) {
                continue;
            }
        }
        out.push((start, i));
        start = i;
    }
    if start < chars.len() {
        out.push((start, chars.len()));
    }
    for (start, end) in &mut out {
        *start += chars[*start..*end].iter().take_while(|c| c.is_whitespace()).count();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown;

    fn read(text: &str) -> Text {
        Text::read(&markdown::read(text), &[Language::English])
    }

    #[test]
    fn sentences_end_where_a_reader_would_stop() {
        let split = |text: &str| {
            let chars: Vec<char> = text.chars().collect();
            let found = sentences(&chars);
            found.iter().map(|(a, b)| chars[*a..*b].iter().collect()).collect::<Vec<String>>()
        };
        assert_eq!(split("It rained. Nobody came."), ["It rained.", "Nobody came."]);
        assert_eq!(split("“Stop!” she said. He did."), ["“Stop!” she said.", "He did."]);
        assert_eq!(split("“Stop!” He did."), ["“Stop!”", "He did."]);
        assert_eq!(split("Mr. Botha and J. M. Smit."), ["Mr. Botha and J. M. Smit."]);
        assert_eq!(split("So am I. Really?! Yes"), ["So am I.", "Really?!", "Yes"]);
        assert_eq!(split("It cost R3.50 then… or more."), ["It cost R3.50 then… or more."]);
        assert_eq!(split("   "), [""]);
    }

    #[test]
    fn chapters_know_their_length_and_talking() {
        let text = read(
            "A word before.\n\n# Chapter One\n\n“You came,” she said. Nobody else spoke.\n\n\
             ## Later\n\n* * *\n\n> “A letter,” it said.\n\n# The Long Dry\n",
        );
        let found: Vec<_> =
            text.chapters.iter().map(|c| (&c.title[..], c.number, c.words, c.spoken)).collect();
        let before = ("Before the first chapter", None, 3, 0);
        assert_eq!(found, [before, ("Chapter One", Some(1), 11, 2), ("The Long Dry", None, 0, 0)]);
        assert_eq!(text.word_count(), 14);
        assert_eq!(text.sentences.len(), 4);
        assert_eq!(text.words.iter().filter(|w| w.opens).count(), 4);
    }

    #[test]
    fn numbers_are_read_from_titles() {
        let of = |title: &str| number_in(title, &[Language::Afrikaans], 30);
        assert_eq!(of("Chapter Twenty-One"), Some(21));
        assert_eq!(of("CHAPTER ONE: Rain"), Some(1));
        assert_eq!(of("Chapter 12"), Some(12));
        assert_eq!(of("Hoofstuk Drie"), Some(3));
        assert_eq!(of("7. The road"), Some(7));
        for none in ["Prologue", "", "Rain", "Chapter Onederful"] {
            assert_eq!(of(none), None, "{none}");
        }
    }

    #[test]
    fn pace_follows_the_length_of_sentences() {
        let long = "The wind came over the koppies and the road before the rain did. ".repeat(60);
        let short = "It rained. ".repeat(300);
        let text = read(&format!("# One\n\n{long}\n\n# Two\n\n{short}\n"));
        let pace = text.pace();
        assert_eq!((pace[0].at, pace.last().unwrap().at), (0.0, 1.0));
        assert!((pace[0].length - 13.0).abs() < 0.1, "{:?}", pace[0]);
        assert!((pace.last().unwrap().length - 2.0).abs() < 0.1);
        assert_eq!((pace[0].chapter, pace.last().unwrap().chapter), (0, 1));
        assert!(read("# One\n\nToo little to tell.\n").pace().is_empty());
    }
}
