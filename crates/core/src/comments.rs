//! Things the writer wants to come back to, each about some words in the
//! text. Kept in `comments.toml`, so that they are never part of the work.

use serde::{Deserialize, Serialize};

use crate::editor::Pos;
use crate::marks::Mark;
use crate::model::{Document, to_text};

/// Enough of the text to find it again.
const QUOTE: usize = 200;

/// A paragraph, counting only those with something in them, since empty ones
/// are not kept in the file. Then a character in it.
type Place = (usize, usize);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: u32,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub done: bool,
    /// Notes this is about, as paths inside the `notes` folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// How the words it is about begin, or began before they were deleted.
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    from: Place,
    #[serde(default)]
    to: Place,
}

/// What the file holds.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Comments {
    pub comments: Vec<Comment>,
}

fn place(doc: &Document, pos: Pos) -> Place {
    let before = doc.blocks[..pos.block].iter().filter(|b| !b.is_blank()).count();
    (before, if doc.blocks[pos.block].is_blank() { 0 } else { pos.offset })
}

fn find(doc: &Document, (paragraph, offset): Place) -> Pos {
    let mut written = doc.blocks.iter().enumerate().filter(|(_, b)| !b.is_blank());
    match written.nth(paragraph) {
        Some((block, b)) => Pos::new(block, offset.min(b.len())),
        None => {
            let last = doc.blocks.len() - 1;
            Pos::new(last, doc.blocks[last].len())
        }
    }
}

/// The first of the words between two places, from one paragraph.
fn quote(doc: &Document, start: Pos, end: Pos) -> String {
    let chars = doc.blocks[start.block].chars();
    let to = if end.block == start.block { end.offset } else { chars.len() };
    to_text(&chars[start.offset..to.min(start.offset + QUOTE)])
}

impl Comment {
    pub fn new(id: u32) -> Self {
        Self { id, ..Self::default() }
    }

    /// Whether it says nothing yet.
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty() && self.notes.is_empty()
    }

    /// The quote on one line, for a list.
    pub fn quote_line(&self) -> String {
        self.quote.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Remembers where the mark is.
    pub fn follow(&mut self, doc: &Document, mark: &Mark) {
        (self.from, self.to) = (place(doc, mark.start), place(doc, mark.end));
        if !mark.is_empty() {
            self.quote = quote(doc, mark.start, mark.end);
        }
    }

    /// Finds the words again, even when the text was changed elsewhere. If
    /// they are gone, the mark is empty and keeps the place.
    pub fn locate(&self, doc: &Document) -> Mark {
        let (start, end) = (find(doc, self.from), find(doc, self.to));
        if self.from >= self.to || self.quote.trim().is_empty() {
            return Mark::new(self.id, start, start);
        }
        if start < end && quote(doc, start, end) == self.quote {
            return Mark::new(self.id, start, end);
        }
        let wanted: Vec<char> = self.quote.trim().chars().collect();
        let found = doc.blocks.iter().enumerate().filter_map(|(i, block)| {
            let chars = block.chars();
            let offset = chars
                .windows(wanted.len())
                .position(|w| w.iter().map(|ch| ch.c).eq(wanted.iter().copied()))?;
            Some(Pos::new(i, offset))
        });
        let Some(at) = found.min_by_key(|p| p.block.abs_diff(start.block)) else {
            return Mark::new(self.id, start, start);
        };
        let least = Pos::new(at.block, at.offset + wanted.len());
        let block = at.block + (self.to.0 - self.from.0);
        let end = if block == at.block {
            Pos::new(block, at.offset + (self.to.1 - self.from.1))
        } else {
            Pos::new(block, self.to.1)
        };
        let block = end.block.min(doc.blocks.len() - 1);
        let end = Pos::new(block, end.offset.min(doc.blocks[block].len()));
        Mark::new(self.id, at, end.max(least))
    }
}

/// Repairs what someone may have edited by hand, and drops comments that were
/// never written.
pub(crate) fn tidy(comments: &mut Vec<Comment>) {
    let mut seen = std::collections::HashSet::new();
    comments.retain(|c| !c.is_blank() && seen.insert(c.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use crate::model::{Block, BlockKind, Medium};

    fn doc(paragraphs: &[&str]) -> Document {
        let blocks = paragraphs.iter().map(|p| Block::new(BlockKind::Paragraph, p)).collect();
        Document::from_blocks(Medium::Novel, blocks)
    }

    fn about(doc: &Document, start: Pos, end: Pos) -> Comment {
        let mut comment = Comment::new(1);
        comment.follow(doc, &Mark::new(1, start, end));
        comment
    }

    fn words(doc: &Document, mark: &Mark) -> String {
        let mut ed = Editor::new(doc.clone());
        ed.select(mark.start, mark.end);
        ed.selected_text()
    }

    #[test]
    fn words_are_found_again_after_changes_elsewhere() {
        let before = doc(&["One.", "", "The kettle sang.", "Three."]);
        let comment = about(&before, Pos::new(2, 4), Pos::new(2, 10));
        assert_eq!(comment.quote, "kettle");
        // Empty paragraphs are not saved.
        for (paragraphs, expected) in [
            (&["One.", "The kettle sang.", "Three."][..], "kettle"),
            (&["A", "B", "Kettles.", "One.", "Her old kettle sang."][..], "kettle"),
            (&["One.", "The pot sang.", "Three."][..], ""),
            (&[""][..], ""),
        ] {
            let after = doc(paragraphs);
            assert_eq!(words(&after, &comment.locate(&after)), expected, "{paragraphs:?}");
        }
    }

    #[test]
    fn a_comment_can_be_about_several_paragraphs() {
        let before = doc(&["One two.", "Three.", "Four five."]);
        let comment = about(&before, Pos::new(0, 4), Pos::new(2, 4));
        let after = doc(&["New.", "One two.", "Three.", "Four five."]);
        for doc in [before, after] {
            assert_eq!(words(&doc, &comment.locate(&doc)), "two.\n\nThree.\n\nFour");
        }
    }
}
