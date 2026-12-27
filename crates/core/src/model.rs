//! The document model: a flat list of blocks, each a paragraph with a role.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Medium {
    Screenplay,
    Novel,
    /// Poems and anything else that wants no rules: every line stays as it
    /// was typed.
    Prose,
}

impl Medium {
    pub fn label(self) -> &'static str {
        match self {
            Self::Screenplay => "Screenplay",
            Self::Novel => "Book",
            Self::Prose => "Prose",
        }
    }

    /// The block kinds a writer can choose from, in menu order.
    pub fn kinds(self) -> &'static [BlockKind] {
        use BlockKind::*;
        match self {
            Self::Screenplay => &[Scene, Action, Character, Parenthetical, Dialogue, Transition],
            Self::Novel => &[Chapter, Section, Paragraph, Quote, SceneBreak],
            Self::Prose => &[Chapter, Section, Paragraph, Centred, RightAligned, Quote, SceneBreak],
        }
    }

    /// What a kind is called here.
    pub fn name_of(self, kind: BlockKind) -> &'static str {
        match (self, kind) {
            (Self::Prose, BlockKind::Chapter) => "Title",
            (Self::Prose, BlockKind::Paragraph) => "Text",
            (Self::Prose, BlockKind::Quote) => "Quote",
            (Self::Prose, BlockKind::SceneBreak) => "Break",
            _ => kind.label(),
        }
    }

    pub fn default_kind(self) -> BlockKind {
        match self {
            Self::Screenplay => BlockKind::Action,
            Self::Novel | Self::Prose => BlockKind::Paragraph,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockKind {
    // Screenplays
    Scene,
    Action,
    Character,
    Parenthetical,
    Dialogue,
    Transition,
    // Books
    Chapter,
    Section,
    Paragraph,
    Quote,
    SceneBreak,
    // Only in prose
    Centred,
    RightAligned,
}

impl BlockKind {
    /// The usual name. [`Medium::name_of`] knows where another one fits.
    pub fn label(self) -> &'static str {
        match self {
            Self::Scene => "Scene heading",
            Self::Action => "Action",
            Self::Character => "Character",
            Self::Parenthetical => "Parenthetical",
            Self::Dialogue => "Dialogue",
            Self::Transition => "Transition",
            Self::Chapter => "Chapter",
            Self::Section => "Subheading",
            Self::Paragraph => "Paragraph",
            Self::Quote => "Letter or quote",
            Self::SceneBreak => "Scene break",
            Self::Centred => "Centred",
            Self::RightAligned => "Right-aligned",
        }
    }

    /// Whether the block is always shown in capitals. The text keeps the
    /// writer's own casing so that changing the kind back loses nothing.
    pub fn is_caps(self) -> bool {
        matches!(self, Self::Scene | Self::Character | Self::Transition)
    }

    /// Whether the block appears in the outline.
    pub fn is_heading(self) -> bool {
        matches!(self, Self::Scene | Self::Chapter | Self::Section)
    }

    /// Whether the block belongs to a speech, below a character's name.
    pub fn is_speech(self) -> bool {
        matches!(self, Self::Dialogue | Self::Parenthetical)
    }
}

/// Bold, italic and underline as a small set of bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style(pub u8);

impl Style {
    pub const PLAIN: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const ITALIC: Self = Self(2);
    pub const UNDERLINE: Self = Self(4);

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
    pub fn toggled(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }
    pub fn both(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
    /// Index of the font face: regular, bold, italic, bold italic.
    pub fn face(self) -> usize {
        (self.0 & 3) as usize
    }
}

/// One styled character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ch {
    pub c: char,
    pub style: Style,
}

pub fn plain(text: &str) -> Vec<Ch> {
    text.chars().map(|c| Ch { c, style: Style::PLAIN }).collect()
}

pub fn to_text(chars: &[Ch]) -> String {
    chars.iter().map(|ch| ch.c).collect()
}

/// Uppercase a single character, leaving alone those that would expand to
/// several (such as ß) so offsets stay valid.
pub fn upper(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);

fn fresh() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct Block {
    pub kind: BlockKind,
    chars: Vec<Ch>,
    /// Unique to this exact content; caches are keyed on it.
    rev: u64,
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.chars == other.chars
    }
}

impl Block {
    pub fn new(kind: BlockKind, text: &str) -> Self {
        Self::styled(kind, plain(text))
    }

    pub fn styled(kind: BlockKind, chars: Vec<Ch>) -> Self {
        Self { kind, chars, rev: fresh() }
    }

    pub fn chars(&self) -> &[Ch] {
        &self.chars
    }

    /// Mutable access to the text. Always marks the block as changed.
    pub fn chars_mut(&mut self) -> &mut Vec<Ch> {
        self.rev = fresh();
        &mut self.chars
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn is_blank(&self) -> bool {
        self.chars.iter().all(|ch| ch.c.is_whitespace())
    }

    pub fn text(&self) -> String {
        to_text(&self.chars)
    }

    /// The text as the reader sees it: in capitals where the kind calls for it.
    pub fn display_text(&self) -> String {
        self.display_chars().iter().map(|ch| ch.c).collect()
    }

    pub fn display_chars(&self) -> Vec<Ch> {
        let caps = self.kind.is_caps();
        self.chars
            .iter()
            .map(|ch| Ch { c: if caps { upper(ch.c) } else { ch.c }, style: ch.style })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub medium: Medium,
    pub blocks: Vec<Block>,
}

impl Document {
    pub fn new(medium: Medium) -> Self {
        let first = match medium {
            Medium::Screenplay => Block::new(BlockKind::Scene, ""),
            Medium::Novel => Block::new(BlockKind::Chapter, "Chapter One"),
            Medium::Prose => Block::new(BlockKind::Paragraph, ""),
        };
        let mut blocks = vec![first];
        if medium == Medium::Novel {
            blocks.push(Block::new(BlockKind::Paragraph, ""));
        }
        Self { medium, blocks }
    }

    /// A document must always have somewhere to put the cursor.
    pub fn from_blocks(medium: Medium, mut blocks: Vec<Block>) -> Self {
        if blocks.is_empty() {
            blocks.push(Block::new(medium.default_kind(), ""));
        }
        Self { medium, blocks }
    }

    pub fn word_count(&self) -> usize {
        self.blocks.iter().map(|b| count_words(b.chars())).sum()
    }

    /// The speaker's name without extensions such as (V.O.).
    pub fn speaker(cue: &Block) -> String {
        let text = cue.display_text();
        text.split('(').next().unwrap_or("").trim().to_owned()
    }

    /// Every character who speaks, in order of appearance.
    pub fn speakers(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for block in self.blocks.iter().filter(|b| b.kind == BlockKind::Character) {
            let name = Self::speaker(block);
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut items: Vec<OutlineItem> = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            if block.kind.is_heading() {
                let level = if block.kind == BlockKind::Section { 1 } else { 0 };
                let title = block.display_text().trim().to_owned();
                items.push(OutlineItem { block: i, level, title, words: 0 });
            } else if let Some(last) = items.last_mut() {
                last.words += count_words(block.chars());
            }
        }
        items
    }

    /// The end (exclusive) of the chapter or scene that starts at `start`.
    pub fn section_end(&self, start: usize) -> usize {
        let kind = self.blocks[start].kind;
        self.blocks[start + 1..]
            .iter()
            .position(|b| match kind {
                BlockKind::Section => b.kind.is_heading(),
                other => b.kind == other,
            })
            .map_or(self.blocks.len(), |n| start + 1 + n)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub block: usize,
    pub level: u8,
    pub title: String,
    pub words: usize,
}

/// Counts words the way word processors do: runs between white space that
/// contain at least one letter or digit. Dashes also separate words.
pub fn count_words(chars: &[Ch]) -> usize {
    let mut count = 0;
    let mut in_word = false;
    for ch in chars {
        if ch.c.is_whitespace() || matches!(ch.c, '—' | '–') {
            in_word = false;
        } else if !in_word && ch.c.is_alphanumeric() {
            in_word = true;
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_like_a_writer_would() {
        assert_eq!(count_words(&plain("It’s a well-known fact — truly.")), 5);
        assert_eq!(count_words(&plain("  * * *  ")), 0);
    }

    #[test]
    fn section_end_stops_at_the_next_peer() {
        use BlockKind::*;
        let b = |k| Block::new(k, "x");
        let doc = Document::from_blocks(
            Medium::Novel,
            vec![b(Chapter), b(Paragraph), b(Section), b(Paragraph), b(Chapter), b(Paragraph)],
        );
        assert_eq!(doc.section_end(0), 4);
        assert_eq!(doc.section_end(2), 4);
        assert_eq!(doc.section_end(4), 6);
    }
}
