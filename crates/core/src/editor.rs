//! Editing: cursor, selection, undo, and the rules that format as you type.
//!
//! Every change goes through [`Editor::replace`], so undo is always complete.

use unicode_segmentation::UnicodeSegmentation;

use crate::language::Language;
use crate::marks::{self, Mark};
use crate::model::{Block, BlockKind, Ch, Document, Medium, Style, plain, to_text};
use crate::smart;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(block: usize, offset: usize) -> Self {
        Self { block, offset }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn at(pos: Pos) -> Self {
        Self { anchor: pos, head: pos }
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
    pub fn range(&self) -> (Pos, Pos) {
        if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) }
    }
}

struct Change {
    at: usize,
    removed: Vec<Block>,
    inserted: Vec<Block>,
    before: Selection,
    after: Selection,
    /// Set while consecutive keystrokes may still join this step.
    typing: bool,
    /// Where the marks in the changed blocks were, and where they went.
    marks_before: Vec<Mark>,
    marks_after: Vec<Mark>,
}

/// How to look for something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub match_case: bool,
    /// Rain, but not the rain in train.
    pub whole_words: bool,
}

/// A stretch of text matching a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

pub struct Editor {
    doc: Document,
    pub sel: Selection,
    /// Style for the next typed character when toggled without a selection.
    pending: Option<Style>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    version: u64,
    /// Curly quotes, long dashes and ellipses while typing.
    pub smart_punctuation: bool,
    marks: Vec<Mark>,
    /// Never used twice, so that undo cannot mistake one mark for another.
    next_mark: u32,
}

/// Marks that went onto the clipboard with their words: which, and from
/// where to where in the text that was cut.
pub type CutMarks = Vec<(u32, usize, usize)>;

/// What Tab puts at the start of a line of prose. Spaces this wide are kept by
/// every format, while ordinary ones may be closed up.
const INDENT: &str = "\u{2003}\u{2003}";

const UNDO_LIMIT: usize = 2000;

impl Editor {
    pub fn new(doc: Document) -> Self {
        let smart_punctuation = doc.medium != Medium::Screenplay;
        Self {
            doc,
            sel: Selection::default(),
            pending: None,
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
            smart_punctuation,
            marks: Vec::new(),
            next_mark: 1,
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Goes up with every change to the text.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn medium(&self) -> Medium {
        self.doc.medium
    }

    pub fn current(&self) -> &Block {
        &self.doc.blocks[self.sel.head.block]
    }

    pub fn kind(&self) -> BlockKind {
        self.current().kind
    }

    pub fn end(&self) -> Pos {
        let block = self.doc.blocks.len() - 1;
        Pos::new(block, self.doc.blocks[block].len())
    }

    pub fn clamp(&self, pos: Pos) -> Pos {
        let block = pos.block.min(self.doc.blocks.len() - 1);
        Pos::new(block, pos.offset.min(self.doc.blocks[block].len()))
    }

    // ---- Selection -------------------------------------------------------

    pub fn move_to(&mut self, pos: Pos, extend: bool) {
        self.sel.head = self.clamp(pos);
        if !extend {
            self.sel.anchor = self.sel.head;
        }
        self.pending = None;
        self.settle_down();
    }

    pub fn select(&mut self, anchor: Pos, head: Pos) {
        self.sel = Selection { anchor: self.clamp(anchor), head: self.clamp(head) };
        self.pending = None;
        self.settle_down();
    }

    /// The writer has gone somewhere else.
    fn settle_down(&mut self) {
        self.break_undo_group();
        for mark in &mut self.marks {
            mark.growing = false;
        }
    }

    pub fn select_all(&mut self) {
        self.select(Pos::default(), self.end());
    }

    pub fn word_at(&self, pos: Pos) -> (Pos, Pos) {
        let text = self.doc.blocks[pos.block].text();
        let mut start = 0;
        for word in text.split_word_bounds() {
            let end = start + word.chars().count();
            if pos.offset < end {
                return (Pos::new(pos.block, start), Pos::new(pos.block, end));
            }
            start = end;
        }
        (Pos::new(pos.block, start), Pos::new(pos.block, start))
    }

    pub fn left(&self, pos: Pos, word: bool) -> Pos {
        if pos.offset == 0 {
            return match pos.block.checked_sub(1) {
                Some(b) => Pos::new(b, self.doc.blocks[b].len()),
                None => pos,
            };
        }
        let before = to_text(&self.doc.blocks[pos.block].chars()[..pos.offset]);
        let step = if word {
            let mut n = 0;
            for piece in before.split_word_bounds().rev() {
                n += piece.chars().count();
                if piece.chars().any(char::is_alphanumeric) {
                    break;
                }
            }
            n
        } else {
            before.graphemes(true).next_back().map_or(0, |g| g.chars().count())
        };
        Pos::new(pos.block, pos.offset - step)
    }

    pub fn right(&self, pos: Pos, word: bool) -> Pos {
        let block = &self.doc.blocks[pos.block];
        if pos.offset >= block.len() {
            return if pos.block + 1 < self.doc.blocks.len() {
                Pos::new(pos.block + 1, 0)
            } else {
                pos
            };
        }
        let after = to_text(&block.chars()[pos.offset..]);
        let step = if word {
            let mut n = 0;
            let mut seen_word = false;
            for piece in after.split_word_bounds() {
                let is_space = piece.chars().all(char::is_whitespace);
                if seen_word && !is_space {
                    break;
                }
                seen_word |= !is_space;
                n += piece.chars().count();
            }
            n
        } else {
            after.graphemes(true).next().map_or(0, |g| g.chars().count())
        };
        Pos::new(pos.block, pos.offset + step)
    }

    /// The selected text, split into blocks.
    pub fn selected(&self) -> Vec<Block> {
        let (a, b) = self.sel.range();
        if a == b {
            return Vec::new();
        }
        (a.block..=b.block)
            .map(|i| {
                let block = &self.doc.blocks[i];
                let from = if i == a.block { a.offset } else { 0 };
                let to = if i == b.block { b.offset } else { block.len() };
                Block::styled(block.kind, block.chars()[from..to].to_vec())
            })
            .collect()
    }

    pub fn selected_text(&self) -> String {
        // In prose, an empty line is a block of its own.
        let gap = if self.medium() == Medium::Novel { "\n\n" } else { "\n" };
        self.selected().iter().map(Block::display_text).collect::<Vec<_>>().join(gap)
    }

    // ---- The one way to change the document ------------------------------

    fn replace(&mut self, from: usize, to: usize, new: Vec<Block>, after: Pos) {
        self.replace_as(from, to, new, Selection::at(after), false);
    }

    fn replace_as(
        &mut self,
        from: usize,
        to: usize,
        mut new: Vec<Block>,
        after: Selection,
        typing: bool,
    ) {
        // An ornament never holds text; whatever ends up in one is prose.
        for block in &mut new {
            if block.kind == BlockKind::SceneBreak && !block.is_empty() {
                block.kind = BlockKind::Paragraph;
            }
        }
        let before = self.sel;
        let removed: Vec<Block> = self.doc.blocks.splice(from..to, new.iter().cloned()).collect();
        if self.doc.blocks.is_empty() {
            // Undo removes exactly what it inserted, so the stand-in block
            // has to be part of the recorded change.
            let stand_in = Block::new(self.doc.medium.default_kind(), "");
            self.doc.blocks.push(stand_in.clone());
            return self.finish(Change {
                at: from,
                removed,
                inserted: vec![stand_in],
                before,
                after: Selection::default(),
                typing: false,
                marks_before: Vec::new(),
                marks_after: Vec::new(),
            });
        }
        self.finish(Change {
            at: from,
            removed,
            inserted: new,
            before,
            after,
            typing,
            marks_before: Vec::new(),
            marks_after: Vec::new(),
        });
    }

    fn finish(&mut self, mut change: Change) {
        let old: Vec<Mark> = self.marks.clone();
        let cursor = change.after.range().1;
        marks::carry(&mut self.marks, change.at, &change.removed, &change.inserted, cursor);
        self.clamp_marks();
        let blocks = change.at..change.at + change.removed.len();
        for (old, new) in old.iter().zip(&self.marks) {
            if blocks.contains(&old.start.block) || blocks.contains(&old.end.block) {
                change.marks_before.push(*old);
                change.marks_after.push(*new);
            }
        }
        self.sel = change.after;
        self.sel.anchor = self.clamp(self.sel.anchor);
        self.sel.head = self.clamp(self.sel.head);
        self.version += 1;
        self.redo.clear();
        if change.typing
            && let Some(last) = self.undo.last_mut()
            && last.typing
            && last.at == change.at
            && last.inserted.len() == change.removed.len()
        {
            last.inserted = change.inserted;
            last.after = change.after;
            last.marks_after = change.marks_after;
            return;
        }
        self.undo.push(change);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
    }

    pub fn break_undo_group(&mut self) {
        if let Some(last) = self.undo.last_mut() {
            last.typing = false;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(mut change) = self.undo.pop() {
            // Marks may have been made since, on words that now go away.
            self.note_places(change.at, change.inserted.len(), &mut change.marks_after);
            let range = change.at..change.at + change.inserted.len();
            self.doc.blocks.splice(range, change.removed.iter().cloned());
            self.sel = change.before;
            let cursor = change.before.range().1;
            marks::carry(&mut self.marks, change.at, &change.inserted, &change.removed, cursor);
            self.put_back(&change.marks_before);
            self.redo.push(Change { typing: false, ..change });
            self.pending = None;
            self.version += 1;
        }
    }

    pub fn redo(&mut self) {
        if let Some(mut change) = self.redo.pop() {
            self.note_places(change.at, change.removed.len(), &mut change.marks_before);
            let range = change.at..change.at + change.removed.len();
            self.doc.blocks.splice(range, change.inserted.iter().cloned());
            self.sel = change.after;
            let cursor = change.after.range().1;
            marks::carry(&mut self.marks, change.at, &change.removed, &change.inserted, cursor);
            self.put_back(&change.marks_after);
            self.undo.push(change);
            self.pending = None;
            self.version += 1;
        }
    }

    // ---- Marks -----------------------------------------------------------

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub fn mark(&self, id: u32) -> Option<&Mark> {
        self.marks.iter().find(|m| m.id == id)
    }

    /// Starts with these marks, as when a project is opened.
    pub fn set_marks(&mut self, marks: Vec<Mark>) {
        self.next_mark = marks.iter().map(|m| m.id).max().unwrap_or(0).saturating_add(1);
        self.marks = marks;
        self.clamp_marks();
    }

    /// Marks the selected words, or without a selection the paragraph the
    /// cursor is in. There may be nothing there to mark.
    pub fn add_mark(&mut self) -> Option<u32> {
        let here = self.sel.head.block;
        let (a, b) = if self.sel.is_empty() {
            (Pos::new(here, 0), Pos::new(here, self.current().len()))
        } else {
            self.sel.range()
        };
        // Leave out blank space around the words.
        let blocks = &self.doc.blocks;
        let all = (a.block..=b.block).flat_map(|i| {
            let from = if i == a.block { a.offset } else { 0 };
            let to = if i == b.block { b.offset } else { blocks[i].len() };
            (from..to).map(move |o| Pos::new(i, o))
        });
        let mut words = all.filter(|p| !blocks[p.block].chars()[p.offset].c.is_whitespace());
        let first = words.next()?;
        let last = words.next_back().unwrap_or(first);
        let id = self.next_mark;
        self.next_mark += 1;
        self.marks.push(Mark::new(id, first, Pos::new(last.block, last.offset + 1)));
        Some(id)
    }

    pub fn remove_mark(&mut self, id: u32) {
        self.marks.retain(|m| m.id != id);
    }

    fn clamp_marks(&mut self) {
        for i in 0..self.marks.len() {
            let Mark { start, end, .. } = self.marks[i];
            let start = self.clamp(start);
            self.marks[i].start = start;
            self.marks[i].end = self.clamp(end).max(start);
        }
    }

    /// Brings a list of places up to date for the marks in some blocks.
    fn note_places(&self, at: usize, blocks: usize, places: &mut Vec<Mark>) {
        let within = at..at + blocks;
        for mark in &self.marks {
            if within.contains(&mark.start.block) || within.contains(&mark.end.block) {
                places.retain(|p| p.id != mark.id);
                places.push(*mark);
            }
        }
    }

    /// Returns marks to places they are known to have been. Those that have
    /// been removed since stay away.
    fn put_back(&mut self, places: &[Mark]) {
        for mark in &mut self.marks {
            if let Some(place) = places.iter().find(|p| p.id == mark.id) {
                *mark = Mark { growing: false, ..*place };
            }
        }
        self.clamp_marks();
    }

    /// Says better than a comparison of the text could where the last change
    /// took some marks.
    fn redirect(&mut self, before: &[Mark], after: &[Mark]) {
        self.put_back(after);
        let Some(change) = self.undo.last_mut() else { return };
        for (list, known) in [(&mut change.marks_before, before), (&mut change.marks_after, after)]
        {
            list.retain(|m| known.iter().all(|k| k.id != m.id));
            list.extend_from_slice(known);
        }
    }

    /// Deletes the selected text, and says which marks went with it.
    pub fn cut(&mut self) -> CutMarks {
        let (a, b) = self.sel.range();
        let base = marks::distance(&self.doc.blocks, a);
        let far = |pos| marks::distance(&self.doc.blocks, pos) - base;
        let cut = self
            .marks
            .iter()
            .filter(|m| !m.is_empty() && a <= m.start && m.end <= b)
            .map(|m| (m.id, far(m.start), far(m.end)))
            .collect();
        self.delete_selection();
        cut
    }

    /// Pastes what was cut, with its marks unless they have been used since.
    pub fn insert_cut(&mut self, blocks: Vec<Block>, cut: &CutMarks) {
        let start = self.sel.range().0;
        let before: Vec<Mark> = self
            .marks
            .iter()
            .filter(|m| m.is_empty() && cut.iter().any(|(id, ..)| *id == m.id))
            .copied()
            .collect();
        let ornament = blocks.first().is_some_and(|b| b.kind == BlockKind::SceneBreak);
        self.insert_blocks(blocks);
        // An ornament pasted into a line goes below it.
        let base =
            marks::distance(&self.doc.blocks, start) + usize::from(ornament && start.offset > 0);
        let place = |far| marks::travel(&self.doc.blocks, base + far);
        let after: Vec<Mark> = cut
            .iter()
            .filter(|(id, ..)| before.iter().any(|m| m.id == *id))
            .map(|(id, from, to)| Mark::new(*id, place(*from), place(*to)))
            .collect();
        self.redirect(&before, &after);
    }

    // ---- Typing ----------------------------------------------------------

    /// The style a character typed now would have.
    pub fn typing_style(&self) -> Style {
        if let Some(style) = self.pending {
            return style;
        }
        let (pos, _) = self.sel.range();
        let chars = self.doc.blocks[pos.block].chars();
        let near = if self.sel.is_empty() { pos.offset.checked_sub(1) } else { Some(pos.offset) };
        near.and_then(|i| chars.get(i)).map_or(Style::PLAIN, |ch| ch.style)
    }

    /// Text typed at the keyboard. Formats as it goes.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' | '\r' => self.enter(),
                c if c.is_control() => {}
                c => self.type_char(c),
            }
        }
    }

    fn type_char(&mut self, c: char) {
        let style = self.typing_style();
        if !self.sel.is_empty() {
            self.delete_selection();
        }
        let pos = self.sel.head;
        let block = &self.doc.blocks[pos.block];

        // A scene break is an ornament; writing continues below it.
        if block.kind == BlockKind::SceneBreak {
            self.sel = Selection::at(Pos::new(pos.block, 0));
            self.enter();
            return self.type_char(c);
        }
        // Parentheses are drawn by the layout, so typing them just moves in
        // and out of the parenthetical.
        if c == '(' && block.kind == BlockKind::Dialogue && block.is_empty() {
            return self.set_kind(BlockKind::Parenthetical);
        }
        if block.kind == BlockKind::Parenthetical {
            if c == '(' && block.is_empty() {
                return;
            }
            if c == ')' && pos.offset == block.len() {
                return self.enter();
            }
        }

        let mut block = block.clone();
        let mut offset = pos.offset;
        let mut insert = c;
        if self.smart_punctuation {
            let before: Vec<char> = block.chars()[..offset].iter().map(|ch| ch.c).collect();
            if !c.is_alphabetic()
                && let Some(back) = smart::leading_apostrophe(&before)
            {
                block.chars_mut()[offset - back].c = '’';
            }
            let smart = smart::punctuation(&before, c);
            block.chars_mut().drain(offset - smart.eat..offset);
            offset -= smart.eat;
            insert = smart.insert;
        }
        block.chars_mut().insert(offset, Ch { c: insert, style });

        // Each new word starts a new undo step.
        let starts_word = !c.is_whitespace()
            && offset.checked_sub(1).is_none_or(|i| block.chars()[i].c.is_whitespace());
        if starts_word {
            self.break_undo_group();
        }
        let after = Selection::at(Pos::new(pos.block, offset + 1));
        self.replace_as(pos.block, pos.block + 1, vec![block], after, true);
        self.pending = None;
        self.format_as_you_type(c);
    }

    /// Recognises what the writer is starting from what they have typed.
    fn format_as_you_type(&mut self, typed: char) {
        let pos = self.sel.head;
        let block = &self.doc.blocks[pos.block];
        if pos.offset != block.len() && typed != ' ' {
            return;
        }
        match block.kind {
            BlockKind::Action if matches!(typed, '.' | ' ' | '/') => {
                let text = block.text();
                let upper = text.to_uppercase();
                let starts = ["INT.", "EXT.", "EST.", "I/E.", "INT/", "EXT/", "I/E "];
                // Without the full stop, only capitals are a clear signal:
                // "ext " may be a word, "EXT " is not.
                let bare = ["INT ", "EXT "].contains(&text.as_str());
                if bare || starts.contains(&upper.as_str()) {
                    self.set_kind(BlockKind::Scene);
                }
            }
            BlockKind::Action if typed == ':' => {
                let text = block.text();
                let is_caps = !text.chars().any(char::is_lowercase);
                if is_caps && text.ends_with(" TO:") {
                    self.set_kind(BlockKind::Transition);
                }
            }
            BlockKind::Paragraph | BlockKind::Chapter | BlockKind::Section | BlockKind::Quote
                if typed == ' ' =>
            {
                let kind = match to_text(&block.chars()[..pos.offset]).as_str() {
                    "# " => BlockKind::Chapter,
                    "## " => BlockKind::Section,
                    "> " => BlockKind::Quote,
                    _ => return,
                };
                let mut block = block.clone();
                block.chars_mut().drain(..pos.offset);
                block.kind = kind;
                self.break_undo_group();
                self.replace(pos.block, pos.block + 1, vec![block], Pos::new(pos.block, 0));
            }
            _ => {}
        }
    }

    /// Inserts a line break without starting a new paragraph.
    pub fn soft_break(&mut self) {
        let new_line = self.medium() == Medium::Prose && !self.kind().is_heading();
        if new_line || self.kind() == BlockKind::SceneBreak {
            return self.enter();
        }
        let style = self.typing_style();
        self.insert_blocks(vec![Block::styled(self.kind(), vec![Ch { c: '\n', style }])]);
    }

    pub fn enter(&mut self) {
        if !self.sel.is_empty() {
            self.delete_selection();
        }
        self.break_undo_group();
        let pos = self.sel.head;
        let block = &self.doc.blocks[pos.block];
        let kind = block.kind;
        use BlockKind::*;

        let prose = self.medium() == Medium::Prose;
        if prose && block.is_empty() && matches!(kind, Paragraph | Centred | RightAligned) {
            // An empty line is only that, as many times as the writer likes.
            return self.split_into(kind);
        }
        if block.is_empty() {
            match kind {
                // Nothing to end; an empty line means "back to description".
                Action | Scene => return,
                Character | Parenthetical | Dialogue | Transition => return self.set_kind(Action),
                Section | Quote | Chapter | Centred | RightAligned => {
                    return self.set_kind(Paragraph);
                }
                // A blank line between paragraphs is a scene break.
                Paragraph => {
                    let after_text = pos.block > 0
                        && !matches!(self.doc.blocks[pos.block - 1].kind, SceneBreak | Chapter);
                    if after_text {
                        let new = vec![Block::new(SceneBreak, ""), Block::new(Paragraph, "")];
                        self.replace(pos.block, pos.block + 1, new, Pos::new(pos.block + 1, 0));
                    }
                    return;
                }
                SceneBreak => {}
            }
        }
        let text = block.text();
        let text = text.trim();
        if kind == Paragraph && (matches!(text, "***" | "* * *") || text == "#" && !prose) {
            let new = vec![Block::new(SceneBreak, ""), Block::new(Paragraph, "")];
            return self.replace(pos.block, pos.block + 1, new, Pos::new(pos.block + 1, 0));
        }

        // At the very start, push the block down instead of splitting it.
        if pos.offset == 0 && !block.is_empty() {
            let above = if prose && kind.is_heading() { Paragraph } else { kind };
            let new = vec![Block::new(above, ""), block.clone()];
            return self.replace(pos.block, pos.block + 1, new, Pos::new(pos.block + 1, 0));
        }

        let next = match kind {
            Scene => Action,
            Action => Action,
            Character => Dialogue,
            Parenthetical => Dialogue,
            Dialogue if pos.offset < block.len() => Dialogue,
            Dialogue => Action,
            Transition => Scene,
            Chapter | Section | Paragraph | SceneBreak => Paragraph,
            Quote | Centred | RightAligned => kind,
        };
        self.split_into(next);
    }

    fn split_into(&mut self, next: BlockKind) {
        let pos = self.sel.head;
        let mut first = self.doc.blocks[pos.block].clone();
        let at = pos.offset.min(first.len());
        let rest = first.chars_mut().split_off(at);
        let rest = Block::styled(next, rest);
        self.replace(pos.block, pos.block + 1, vec![first, rest], Pos::new(pos.block + 1, 0));
    }

    /// Tab moves between screenplay elements, and indents lines in prose.
    /// Books indent themselves, so there it does nothing.
    pub fn tab(&mut self, back: bool) {
        use BlockKind::*;
        match self.medium() {
            Medium::Screenplay => {}
            Medium::Novel => return,
            Medium::Prose => return self.indent(back),
        }
        let pos = self.sel.head;
        let block = self.current();
        if block.is_empty() {
            const CYCLE: [BlockKind; 4] = [Action, Character, Transition, Scene];
            let next = match block.kind {
                Dialogue => Parenthetical,
                Parenthetical => Dialogue,
                kind => {
                    let i = CYCLE.iter().position(|k| *k == kind).unwrap_or(0);
                    CYCLE[(i + if back { CYCLE.len() - 1 } else { 1 }) % CYCLE.len()]
                }
            };
            self.set_kind(next);
        } else if !back && pos.offset == block.len() {
            let next = match block.kind {
                Character | Dialogue => Parenthetical,
                Parenthetical => Dialogue,
                Scene => Action,
                Action => Character,
                Transition => Scene,
                other => other,
            };
            self.break_undo_group();
            self.split_into(next);
        }
    }

    fn indent(&mut self, back: bool) {
        let wide = INDENT.chars().count();
        if !back && self.sel.is_empty() {
            if self.kind() != BlockKind::SceneBreak {
                let style = self.typing_style();
                let indent = INDENT.chars().map(|c| Ch { c, style }).collect();
                self.insert_blocks(vec![Block::styled(self.kind(), indent)]);
            }
            return;
        }
        let (a, b) = self.sel.range();
        let mut sel = self.sel;
        let mut new = self.doc.blocks[a.block..=b.block].to_vec();
        for (i, block) in new.iter_mut().enumerate() {
            let ends =
                [&mut sel.anchor, &mut sel.head].into_iter().filter(|p| p.block == a.block + i);
            if back {
                let spaces = block.chars().iter().take(wide);
                let n = spaces.take_while(|ch| ch.c.is_whitespace()).count();
                if n > 0 {
                    block.chars_mut().drain(..n);
                    ends.for_each(|p| p.offset = p.offset.saturating_sub(n));
                }
            } else if !block.is_blank() {
                block.chars_mut().splice(0..0, plain(INDENT));
                // From the start of a line, its new indent is selected too.
                ends.filter(|p| p.offset > 0).for_each(|p| p.offset += wide);
            }
        }
        self.break_undo_group();
        self.replace_as(a.block, b.block + 1, new, sel, false);
    }

    // ---- Deleting --------------------------------------------------------

    pub fn delete_selection(&mut self) {
        let (a, b) = self.sel.range();
        if a == b {
            return;
        }
        self.break_undo_group();
        self.delete_range(a, b);
    }

    fn delete_range(&mut self, a: Pos, b: Pos) {
        let mut first = self.doc.blocks[a.block].clone();
        let tail = self.doc.blocks[b.block].chars()[b.offset..].to_vec();
        first.chars_mut().truncate(a.offset);
        // What survives decides the kind: if nothing of the first block is
        // left, the text that moves up keeps its own formatting.
        if a.offset == 0 && !tail.is_empty() {
            first.kind = self.doc.blocks[b.block].kind;
        }
        first.chars_mut().extend(tail);
        self.replace(a.block, b.block + 1, vec![first], a);
    }

    pub fn backspace(&mut self, word: bool) {
        if !self.sel.is_empty() {
            return self.delete_selection();
        }
        let pos = self.sel.head;
        let block = self.current();
        if pos.offset == 0 {
            // First undo special formatting, then join with the line above.
            let above = pos.block.checked_sub(1).map(|i| self.doc.blocks[i].kind);
            let special = match block.kind {
                BlockKind::Paragraph => false,
                // One line of several that belong together.
                BlockKind::Centred | BlockKind::RightAligned => above != Some(block.kind),
                _ => self.medium() != Medium::Screenplay,
            };
            if special {
                return self.set_kind(BlockKind::Paragraph);
            }
            let Some(above) = pos.block.checked_sub(1) else { return };
            if self.doc.blocks[above].kind == BlockKind::SceneBreak {
                self.break_undo_group();
                return self.replace(above, pos.block, Vec::new(), Pos::new(above, 0));
            }
        }
        let indent = INDENT.chars().count();
        let indented = self.medium() == Medium::Prose
            && pos.offset >= indent
            && to_text(&block.chars()[pos.offset - indent..pos.offset]) == INDENT;
        let from = if indented && !word {
            Pos::new(pos.block, pos.offset - indent)
        } else {
            self.left(pos, word)
        };
        if from != pos {
            self.erase(from, pos);
        }
    }

    pub fn delete(&mut self, word: bool) {
        if !self.sel.is_empty() {
            return self.delete_selection();
        }
        let pos = self.sel.head;
        if pos.offset == self.current().len()
            && self.doc.blocks.get(pos.block + 1).is_some_and(|b| b.kind == BlockKind::SceneBreak)
        {
            self.break_undo_group();
            return self.replace(pos.block + 1, pos.block + 2, Vec::new(), pos);
        }
        let to = self.right(pos, word);
        if to != pos {
            self.erase(pos, to);
        }
    }

    fn erase(&mut self, a: Pos, b: Pos) {
        if a.block != b.block {
            self.break_undo_group();
        }
        self.delete_range(a, b);
    }

    // ---- Formatting ------------------------------------------------------

    pub fn set_kind(&mut self, kind: BlockKind) {
        let (a, b) = self.sel.range();
        let new: Vec<Block> = self.doc.blocks[a.block..=b.block]
            .iter()
            .map(|block| {
                let mut block = block.clone();
                if kind == BlockKind::SceneBreak {
                    block = Block::new(kind, "");
                }
                block.kind = kind;
                block
            })
            .collect();
        self.break_undo_group();
        // Turning text into an ornament would delete it, so the ornament goes
        // on its own line instead.
        if kind == BlockKind::SceneBreak
            && self.doc.blocks[a.block..=b.block].iter().any(|b| !b.is_blank())
        {
            let at = b.block + 1;
            let new = vec![Block::new(kind, ""), Block::new(BlockKind::Paragraph, "")];
            return self.replace(at, at, new, Pos::new(at + 1, 0));
        }
        let sel = self.sel;
        self.replace_as(a.block, b.block + 1, new, sel, false);
    }

    pub fn toggle_style(&mut self, style: Style) {
        if self.sel.is_empty() {
            self.pending = Some(self.typing_style().toggled(style));
            return;
        }
        let (a, b) = self.sel.range();
        let all =
            self.selected().iter().all(|block| block.chars().iter().all(|c| c.style.has(style)));
        let mut new = self.doc.blocks[a.block..=b.block].to_vec();
        for (i, block) in new.iter_mut().enumerate() {
            let from = if i == 0 { a.offset } else { 0 };
            let to = if a.block + i == b.block { b.offset } else { block.len() };
            for ch in &mut block.chars_mut()[from..to] {
                ch.style = if all { ch.style.without(style) } else { ch.style.with(style) };
            }
        }
        self.break_undo_group();
        let sel = self.sel;
        self.replace_as(a.block, b.block + 1, new, sel, false);
    }

    // ---- Inserting whole pieces ------------------------------------------

    /// Pastes styled blocks at the cursor, replacing any selection.
    pub fn insert_blocks(&mut self, mut new: Vec<Block>) {
        if new.is_empty() {
            return;
        }
        let (a, b) = self.sel.range();
        self.break_undo_group();
        let head = &self.doc.blocks[a.block];
        let tail = self.doc.blocks[b.block].chars()[b.offset..].to_vec();
        // Ornaments cannot join the text around them, so they get neighbours
        // that can.
        let is_break = |b: Option<&Block>| b.is_some_and(|b| b.kind == BlockKind::SceneBreak);
        if a.offset > 0 && is_break(new.first()) {
            new.insert(0, Block::new(head.kind, ""));
        }
        if is_break(new.last()) {
            new.push(Block::new(BlockKind::Paragraph, ""));
        }
        // Pasting into existing text keeps that text's formatting; pasting
        // several blocks onto an empty line brings its own.
        if a.offset > 0 || new.len() == 1 {
            new[0].kind = head.kind;
        }
        let lead = head.chars()[..a.offset].to_vec();
        new[0].chars_mut().splice(0..0, lead);
        let last = new.len() - 1;
        let caret = Pos::new(a.block + last, new[last].len());
        new[last].chars_mut().extend(tail);
        self.replace(a.block, b.block + 1, new, caret);
    }

    /// Pastes plain text, working out what each paragraph is.
    pub fn paste(&mut self, text: &str) {
        let tab = if self.medium() == Medium::Prose { INDENT } else { " " };
        let text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', tab);
        if self.kind() == BlockKind::SceneBreak {
            self.enter();
        }
        if !text.trim_end_matches('\n').contains('\n') {
            let line = text.trim_end_matches('\n');
            return self.insert_blocks(vec![Block::styled(self.kind(), plain(line))]);
        }
        let blocks = match self.medium() {
            Medium::Screenplay => crate::fountain::parse(&text),
            Medium::Novel => {
                // Paragraphs may be separated by blank lines or by single ones.
                let gap = if text.contains("\n\n") { "\n\n" } else { "\n" };
                text.split(gap)
                    .map(|p| p.trim().replace('\n', " "))
                    .filter(|p| !p.is_empty())
                    .map(|p| match p.as_str() {
                        "***" | "* * *" | "#" => Block::new(BlockKind::SceneBreak, ""),
                        p => Block::new(BlockKind::Paragraph, p),
                    })
                    .collect()
            }
            // Every line as it is, in the shape of the line it goes into.
            Medium::Prose => {
                let kind =
                    if self.kind().is_heading() { BlockKind::Paragraph } else { self.kind() };
                let text = text.strip_suffix('\n').unwrap_or(&text);
                text.split('\n')
                    .map(|line| match line.trim() {
                        "***" | "* * *" => Block::new(BlockKind::SceneBreak, ""),
                        _ => Block::new(kind, line.trim_end()),
                    })
                    .collect()
            }
        };
        self.insert_blocks(blocks);
    }

    /// Replaces part of one block, keeping the style of what was there.
    pub fn replace_span(&mut self, block: usize, start: usize, end: usize, with: &str) {
        let mut new = self.doc.blocks[block].clone();
        let end = end.min(new.len());
        let start = start.min(end);
        let style = new.chars().get(start).map_or(Style::PLAIN, |c| c.style);
        new.chars_mut().splice(start..end, with.chars().map(|c| Ch { c, style }));
        self.break_undo_group();
        let after = Pos::new(block, start + with.chars().count());
        self.replace(block, block + 1, vec![new], after);
    }

    /// Adds a chapter or scene after the one that contains the cursor.
    pub fn add_section(&mut self, title: &str) {
        let kind = match self.medium() {
            Medium::Screenplay => BlockKind::Scene,
            Medium::Novel | Medium::Prose => BlockKind::Chapter,
        };
        if self.medium() == Medium::Prose && self.doc.blocks.iter().all(Block::is_blank) {
            // The first title belongs at the very top.
            self.break_undo_group();
            let caret = Pos::new(0, title.chars().count());
            let new = vec![Block::new(kind, title)];
            return self.replace(0, self.doc.blocks.len(), new, caret);
        }
        let here = self.sel.head.block;
        let at = self.doc.blocks[here + 1..]
            .iter()
            .position(|b| b.kind == kind)
            .map_or(self.doc.blocks.len(), |n| here + 1 + n);
        self.break_undo_group();
        let mut new = vec![Block::new(kind, title)];
        let mut caret = Pos::new(at, title.chars().count());
        // Chapters come with a name, so that writing can go on below it.
        if self.medium() == Medium::Novel {
            new.push(Block::new(BlockKind::Paragraph, ""));
            caret = Pos::new(at + 1, 0);
        }
        self.replace(at, at, new, caret);
    }

    /// Moves the chapter or scene starting at `from` so that it sits before
    /// the block `to` (or at the end, when `to` is the block count).
    pub fn move_section(&mut self, from: usize, to: usize) {
        let end = self.doc.section_end(from);
        if (from..=end).contains(&to) {
            return;
        }
        self.break_undo_group();
        let (lo, hi) = (from.min(to), end.max(to));
        let mut span = self.doc.blocks[lo..hi].to_vec();
        let landing = if to < from {
            span.rotate_right(end - from);
            to
        } else {
            span.rotate_left(end - from);
            to - (end - from)
        };
        let before = self.marks.clone();
        self.replace(lo, hi, span, Pos::new(landing, 0));
        let size = end - from;
        let moved = |pos: Pos| {
            let block = match pos.block {
                b if (from..end).contains(&b) => landing + b - from,
                b if to < from && (to..from).contains(&b) => b + size,
                b if to >= end && (end..to).contains(&b) => b - size,
                b => b,
            };
            Pos::new(block, pos.offset)
        };
        let after: Vec<Mark> = before
            .iter()
            .map(|m| {
                let (start, end) = (moved(m.start), moved(m.end));
                // A mark over the edge of the section keeps its beginning.
                let edge = Pos::new(start.block, self.doc.blocks[start.block].len());
                Mark::new(m.id, start, if end < start { edge } else { end })
            })
            .collect();
        self.redirect(&before, &after);
    }

    // ---- Searching -------------------------------------------------------

    pub fn find_all(&self, query: &str, how: Search) -> Vec<Match> {
        let fold = |c: char| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            c if how.match_case => c,
            c => c.to_lowercase().next().unwrap_or(c),
        };
        let needle: Vec<char> = query.chars().map(fold).collect();
        let mut found = Vec::new();
        if needle.is_empty() {
            return found;
        }
        for (block, b) in self.doc.blocks.iter().enumerate() {
            let hay: Vec<char> = b.chars().iter().map(|ch| fold(ch.c)).collect();
            let mut i = 0;
            while i + needle.len() <= hay.len() {
                let end = i + needle.len();
                let joined = |at: usize| {
                    let sides = [at.checked_sub(1).map(|i| hay[i]), hay.get(at).copied()];
                    sides.into_iter().all(|c| c.is_some_and(char::is_alphanumeric))
                };
                let whole = !(joined(i) || joined(end));
                if hay[i..end] == needle[..] && (whole || !how.whole_words) {
                    found.push(Match { block, start: i, end: i + needle.len() });
                    i += needle.len();
                } else {
                    i += 1;
                }
            }
        }
        found
    }

    /// Replaces every match as a single undo step. Returns how many.
    pub fn replace_all(&mut self, query: &str, how: Search, with: &str) -> usize {
        let found = self.find_all(query, how);
        let (Some(first), Some(last)) = (found.first(), found.last()) else { return 0 };
        let (lo, hi) = (first.block, last.block + 1);
        let mut span = self.doc.blocks[lo..hi].to_vec();
        for m in found.iter().rev() {
            let chars = span[m.block - lo].chars_mut();
            let style = chars[m.start].style;
            chars.splice(m.start..m.end, with.chars().map(|c| Ch { c, style }));
        }
        self.break_undo_group();
        let before = self.marks.clone();
        self.replace(lo, hi, span, Pos::new(lo, 0));
        let size = with.chars().count();
        let moved = |pos: Pos, is_end: bool| {
            let mut offset = 0;
            let mut seen = 0;
            for m in found.iter().filter(|m| m.block == pos.block && m.start < pos.offset) {
                offset += m.start - seen + size;
                seen = m.end;
            }
            if seen <= pos.offset {
                return Pos::new(pos.block, offset + pos.offset - seen);
            }
            // The edge was inside a match, so the whole of it comes along.
            Pos::new(pos.block, if is_end { offset } else { offset - size })
        };
        let after: Vec<Mark> = before
            .iter()
            .map(|m| Mark::new(m.id, moved(m.start, false), moved(m.end, true)))
            .collect();
        self.redirect(&before, &after);
        found.len()
    }

    // ---- Suggestions while typing ----------------------------------------

    /// Ways to finish the current cue or scene heading. Each entry is the
    /// complete new text of the block.
    pub fn completions(&self, known_names: &[String], languages: &[Language]) -> Vec<String> {
        let block = self.current();
        if !self.sel.is_empty() || self.sel.head.offset != block.len() || block.is_empty() {
            return Vec::new();
        }
        let typed = block.display_text();
        let mut options: Vec<String> = Vec::new();
        let mut offer = |s: String| {
            if s.len() > typed.len() && s.starts_with(&typed) && !options.contains(&s) {
                options.push(s);
            }
        };
        let others = || {
            let here = self.sel.head.block;
            self.doc.blocks.iter().enumerate().filter(move |(i, _)| *i != here).map(|(_, b)| b)
        };
        match block.kind {
            BlockKind::Character => {
                for b in others().filter(|b| b.kind == BlockKind::Character) {
                    offer(Document::speaker(b));
                }
                for name in known_names {
                    offer(name.to_uppercase());
                }
            }
            BlockKind::Scene => {
                if let Some((place, _)) = typed.rsplit_once(" - ") {
                    for time in languages.iter().flat_map(|l| l.times()) {
                        offer(format!("{place} - {time}"));
                    }
                } else {
                    for b in others().filter(|b| b.kind == BlockKind::Scene) {
                        let text = b.display_text();
                        let place = text.rsplit_once(" - ").map_or(text.as_str(), |(p, _)| p);
                        offer(place.trim().to_owned());
                    }
                }
            }
            _ => {}
        }
        options.truncate(6);
        options
    }

    pub fn accept_completion(&mut self, text: &str) {
        let block = self.sel.head.block;
        let len = self.current().len();
        self.replace_span(block, 0, len, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BlockKind::*;

    const EXACT: Search = Search { match_case: true, whole_words: false };

    fn script() -> Editor {
        Editor::new(Document::new(Medium::Screenplay))
    }

    fn novel() -> Editor {
        Editor::new(Document::from_blocks(Medium::Novel, vec![]))
    }

    fn shape(ed: &Editor) -> Vec<(BlockKind, String)> {
        ed.doc().blocks.iter().map(|b| (b.kind, b.text())).collect()
    }

    fn s(kind: BlockKind, text: &str) -> (BlockKind, String) {
        (kind, text.to_owned())
    }

    #[test]
    fn a_scene_can_be_typed_without_touching_the_mouse() {
        let mut ed = script();
        ed.type_text("int. stoep - day\nThandi waits.");
        ed.tab(false);
        ed.type_text("thandi\n(softly)You came.\n");
        ed.type_text("CUT TO:\next. veld - night");
        assert_eq!(
            shape(&ed),
            vec![
                s(Scene, "int. stoep - day"),
                s(Action, "Thandi waits."),
                s(Character, "thandi"),
                s(Parenthetical, "softly"),
                s(Dialogue, "You came."),
                s(Transition, "CUT TO:"),
                s(Scene, "ext. veld - night"),
            ]
        );
    }

    #[test]
    fn scene_headings_are_recognised_in_action() {
        let mut ed = Editor::new(Document::from_blocks(Medium::Screenplay, vec![]));
        ed.type_text("ext. beach");
        assert_eq!(shape(&ed), vec![s(Scene, "ext. beach")]);
        let mut ed = Editor::new(Document::from_blocks(Medium::Screenplay, vec![]));
        ed.type_text("Interesting. He goes INT. now");
        assert_eq!(ed.kind(), Action);
    }

    #[test]
    fn blank_line_becomes_a_scene_break() {
        let mut ed = novel();
        ed.type_text("One.\n\nTwo.");
        assert_eq!(shape(&ed), vec![s(Paragraph, "One."), s(SceneBreak, ""), s(Paragraph, "Two.")]);
        // Backspace at the start of "Two." removes the ornament.
        ed.move_to(Pos::new(2, 0), false);
        ed.backspace(false);
        assert_eq!(shape(&ed), vec![s(Paragraph, "One."), s(Paragraph, "Two.")]);
    }

    #[test]
    fn markdown_habits_work() {
        let mut ed = novel();
        ed.type_text("# The Karoo\nDust.");
        assert_eq!(shape(&ed), vec![s(Chapter, "The Karoo"), s(Paragraph, "Dust.")]);
    }

    #[test]
    fn undo_and_redo_restore_everything() {
        let mut ed = novel();
        ed.type_text("Hello world\nagain");
        let done = shape(&ed);
        let mut steps = 0;
        while ed.can_undo() {
            ed.undo();
            steps += 1;
        }
        assert_eq!(shape(&ed), vec![s(Paragraph, "")]);
        assert_eq!(steps, 4, "two words, a new paragraph, one word");
        while ed.can_redo() {
            ed.redo();
        }
        assert_eq!(shape(&ed), done);
    }

    /// The words under a mark.
    fn marked(ed: &Editor, id: u32) -> String {
        let mark = ed.mark(id).unwrap();
        let mut copy = Editor::new(ed.doc().clone());
        copy.select(mark.start, mark.end);
        copy.selected_text()
    }

    /// Selects the first place these words are, and marks it.
    fn mark(ed: &mut Editor, words: &str) -> u32 {
        select(ed, words);
        ed.add_mark().unwrap()
    }

    fn select(ed: &mut Editor, words: &str) {
        let m = ed.find_all(words, EXACT)[0];
        ed.select(Pos::new(m.block, m.start), Pos::new(m.block, m.end));
    }

    #[test]
    fn marks_stay_with_their_words() {
        let mut ed = novel();
        ed.type_text("The old kettle sang.\nNobody moved.");
        let id = mark(&mut ed, "kettle");
        let start = ed.mark(id).unwrap().start;
        // Text on either side is not part of it.
        ed.move_to(start, false);
        ed.type_text("blue ");
        assert_eq!(marked(&ed, id), "kettle");
        ed.move_to(ed.mark(id).unwrap().end, false);
        ed.type_text("s");
        assert_eq!(marked(&ed, id), "kettle");
        // Text inside is, even among the same letters.
        let inside = ed.mark(id).unwrap().start;
        ed.move_to(Pos::new(inside.block, inside.offset + 3), false);
        ed.type_text("t");
        assert_eq!(marked(&ed, id), "ketttle");
        ed.move_to(Pos::new(0, 0), false);
        ed.type_text("Before.");
        ed.enter();
        assert_eq!((marked(&ed, id).as_str(), ed.mark(id).unwrap().start.block), ("ketttle", 1));
        let inside = ed.mark(id).unwrap().start;
        ed.move_to(Pos::new(inside.block, inside.offset + 3), false);
        ed.enter();
        assert_eq!(marked(&ed, id), "ket\n\nttle");
        ed.set_kind(Quote);
        ed.select_all();
        ed.toggle_style(Style::BOLD);
        assert_eq!(marked(&ed, id), "ket\n\nttle");
        while ed.mark(id).unwrap().start != start || marked(&ed, id) != "kettle" {
            assert!(ed.can_undo());
            ed.undo();
        }
        while ed.can_redo() {
            ed.redo();
        }
        assert_eq!(marked(&ed, id), "ket\n\nttle");
    }

    #[test]
    fn a_mark_moves_to_the_words_that_replace_its_own() {
        let mut ed = novel();
        ed.type_text("It was, in a manner of speaking, rather hot. She waited.");
        let id = mark(&mut ed, "It was, in a manner of speaking, rather hot.");
        ed.type_text("It was hot -- \"very.\"");
        assert_eq!(marked(&ed, id), "It was hot — “very.”");
        // Until the writer goes elsewhere.
        ed.move_to(ed.end(), false);
        ed.type_text(" Rain.");
        ed.move_to(ed.mark(id).unwrap().end, false);
        ed.type_text(" Dry.");
        assert_eq!(marked(&ed, id), "It was hot — “very.”");
        select(&mut ed, "It was hot — “very.” Dry. She");
        ed.backspace(false);
        assert!(ed.mark(id).unwrap().is_empty());
        ed.undo();
        assert_eq!(marked(&ed, id), "It was hot — “very.”");
    }

    #[test]
    fn marks_travel_with_cut_text_and_moved_chapters() {
        let mut ed = novel();
        ed.type_text("# One\nThe kettle sang.\n# Two\nRain fell.\nMore rain.");
        let kettle = mark(&mut ed, "kettle");
        let rain = mark(&mut ed, "Rain fell");
        ed.move_section(2, 0);
        assert_eq!((marked(&ed, kettle), marked(&ed, rain)), ("kettle".into(), "Rain fell".into()));
        assert_eq!(ed.mark(rain).unwrap().start.block, 1);
        ed.undo();
        ed.redo();
        assert_eq!((marked(&ed, kettle), marked(&ed, rain)), ("kettle".into(), "Rain fell".into()));
        ed.move_section(0, 5);
        assert_eq!((marked(&ed, kettle), marked(&ed, rain)), ("kettle".into(), "Rain fell".into()));

        select(&mut ed, "The kettle sang.");
        let blocks = ed.selected();
        let cut = ed.cut();
        assert!(ed.mark(kettle).unwrap().is_empty());
        ed.move_to(ed.end(), false);
        ed.type_text(" Then: ");
        ed.insert_cut(blocks.clone(), &cut);
        assert_eq!(marked(&ed, kettle), "kettle");
        // A second paste is only a copy.
        let there = *ed.mark(kettle).unwrap();
        ed.insert_cut(blocks, &cut);
        assert_eq!(ed.mark(kettle), Some(&there));
        ed.undo();
        ed.undo();
        assert!(ed.mark(kettle).unwrap().is_empty());
        ed.redo();
        assert_eq!(marked(&ed, kettle), "kettle");
    }

    #[test]
    fn marks_keep_up_with_replacing_everywhere() {
        let mut ed = novel();
        ed.type_text("rain on rain, and rain again.\nMore rain here.");
        let first = mark(&mut ed, "rain, and");
        let last = mark(&mut ed, "here");
        assert_eq!(ed.replace_all("rain", EXACT, "hail and wind"), 4);
        assert_eq!(marked(&ed, first), "hail and wind, and");
        assert_eq!(marked(&ed, last), "here");
        ed.undo();
        assert_eq!(
            (marked(&ed, first).as_str(), marked(&ed, last).as_str()),
            ("rain, and", "here")
        );
        ed.redo();
        assert_eq!(marked(&ed, first), "hail and wind, and");
    }

    #[test]
    fn blank_space_cannot_be_marked() {
        let mut ed = novel();
        assert_eq!(ed.add_mark(), None);
        ed.type_text("One.\n\nTwo. ");
        ed.select(Pos::new(0, 4), Pos::new(2, 0));
        assert_eq!(ed.add_mark(), None);
        ed.select_all();
        let all = ed.add_mark().unwrap();
        assert_eq!(marked(&ed, all), "One.\n\n\n\nTwo.");
        ed.move_to(ed.end(), false);
        let paragraph = ed.add_mark().unwrap();
        assert_eq!(marked(&ed, paragraph), "Two.");
    }

    /// Thousands of edits at random: marks always point at real places, words
    /// that were not touched stay marked, and undo returns every mark.
    #[test]
    fn marks_survive_any_editing() {
        let mut seed = 7_u64;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        };
        for round in 0..60 {
            let mut ed = novel();
            ed.type_text("# One\naaaa KEEP aaaa bbb\nabab abab\n\n# Two\nbbbb aa.\nab");
            let keep = mark(&mut ed, "KEEP");
            for word in ["abab abab", "bbbb", "aa KEEP aa"] {
                mark(&mut ed, word);
            }
            let start = ed.marks().to_vec();
            while ed.can_undo() && round % 2 == 0 {
                ed.undo();
            }
            while ed.can_redo() {
                ed.redo();
            }
            if round % 2 == 1 {
                ed.undo = Vec::new();
            }
            let base = ed.undo.len();
            let first = ed.marks().to_vec();
            if round % 2 == 1 {
                assert_eq!(first, start);
            }
            for _ in 0..80 {
                let block = random(ed.doc().blocks.len());
                let offset = random(ed.doc().blocks[block].len() + 1);
                let place = Pos::new(block, offset);
                let other = ed.right(ed.right(place, random(2) == 0), random(2) == 0);
                let own = *ed.mark(keep).unwrap();
                // Leave the marked word itself alone.
                if other >= own.start && place <= own.end {
                    continue;
                }
                match random(9) {
                    0 | 1 => {
                        ed.move_to(place, false);
                        ed.type_text(["a", "b a", "ab"][random(3)]);
                    }
                    2 => {
                        ed.select(place, other);
                        ed.type_text("a");
                    }
                    3 => {
                        ed.move_to(place, false);
                        ed.enter();
                    }
                    4 => {
                        ed.select(place, other);
                        ed.delete_selection();
                    }
                    5 => {
                        ed.select(other, place);
                        ed.toggle_style(Style::ITALIC);
                    }
                    6 => {
                        ed.select(place, other);
                        let blocks = ed.selected();
                        let cut = ed.cut();
                        ed.insert_cut(blocks, &cut);
                    }
                    7 => {
                        ed.replace_all("ab", EXACT, "ba");
                    }
                    _ => {
                        let headings: Vec<usize> = (ed.doc().outline().iter())
                            .filter(|o| o.level == 0)
                            .map(|o| o.block)
                            .collect();
                        if !headings.is_empty() {
                            let from = headings[random(headings.len())];
                            let to = headings[random(headings.len())];
                            ed.move_section(from, to);
                        }
                    }
                }
                assert_eq!(marked(&ed, keep), "KEEP");
                for m in ed.marks() {
                    assert!(m.start <= m.end && ed.clamp(m.end) == m.end, "{m:?}");
                }
            }
            let places = |ed: &Editor| -> Vec<(Pos, Pos)> {
                ed.marks().iter().map(|m| (m.start, m.end)).collect()
            };
            let last = places(&ed);
            while ed.undo.len() > base {
                ed.undo();
            }
            assert_eq!(places(&ed), first.iter().map(|m| (m.start, m.end)).collect::<Vec<_>>());
            while ed.can_redo() {
                ed.redo();
            }
            assert_eq!(places(&ed), last);
        }
    }

    #[test]
    fn deleting_everything_leaves_a_usable_document() {
        let mut ed = novel();
        ed.type_text("One.\nTwo.");
        ed.select_all();
        ed.backspace(false);
        assert_eq!(shape(&ed), vec![s(Paragraph, "")]);
        ed.undo();
        assert_eq!(shape(&ed), vec![s(Paragraph, "One."), s(Paragraph, "Two.")]);
    }

    #[test]
    fn styles_toggle_over_a_selection_and_while_typing() {
        let mut ed = novel();
        ed.type_text("plain ");
        ed.toggle_style(Style::ITALIC);
        ed.type_text("slanted");
        assert_eq!(ed.current().chars()[8].style, Style::ITALIC);
        assert_eq!(ed.current().chars()[2].style, Style::PLAIN);
        ed.select_all();
        ed.toggle_style(Style::BOLD);
        assert!(ed.current().chars().iter().all(|c| c.style.has(Style::BOLD)));
        ed.toggle_style(Style::BOLD);
        assert!(ed.current().chars().iter().all(|c| !c.style.has(Style::BOLD)));
    }

    #[test]
    fn sections_move_both_ways() {
        let titles = |ed: &Editor| -> Vec<String> {
            ed.doc().outline().iter().map(|o| o.title.clone()).collect()
        };
        let mut ed = novel();
        ed.type_text("# A\na\n");
        ed.type_text("# B\nb\n");
        ed.type_text("# C\nc");
        assert_eq!(titles(&ed), ["A", "B", "C"]);
        ed.move_section(4, 0);
        assert_eq!(titles(&ed), ["C", "A", "B"]);
        assert_eq!(ed.sel.head, Pos::new(0, 0));
        ed.move_section(0, 6);
        assert_eq!(titles(&ed), ["A", "B", "C"]);
        assert_eq!(ed.sel.head, Pos::new(4, 0));
        assert_eq!(ed.doc().blocks[5].text(), "c");
    }

    #[test]
    fn names_and_places_complete() {
        let mut ed = script();
        ed.type_text("INT. KITCHEN - DAY\nx");
        ed.tab(false);
        ed.type_text("THANDI (V.O.)\nHi.\n");
        ed.tab(false);
        ed.type_text("t");
        assert_eq!(ed.completions(&["Tumi".into()], &[Language::English]), ["THANDI", "TUMI"]);
        ed.accept_completion("THANDI");
        assert_eq!(ed.current().text(), "THANDI");
        ed.type_text("\nYes.\nint. k");
        assert_eq!(ed.completions(&[], &[Language::English]), ["INT. KITCHEN"]);
    }

    #[test]
    fn find_ignores_case_and_quote_style() {
        let mut ed = novel();
        ed.type_text("It's here. IT'S gone.");
        assert_eq!(ed.find_all("it's", Search::default()).len(), 2);
        assert_eq!(ed.find_all("It's", EXACT).len(), 1);
        let whole = Search { whole_words: true, ..Search::default() };
        assert_eq!((ed.find_all("it", whole).len(), ed.find_all("i", whole).len()), (2, 0));
        assert_eq!(ed.replace_all("it's", Search::default(), "That is"), 2);
        assert_eq!(ed.current().text(), "That is here. That is gone.");
        ed.undo();
        assert_eq!(ed.current().text(), "It’s here. IT’S gone.");
    }

    #[test]
    fn paste_understands_paragraphs() {
        let mut ed = novel();
        ed.type_text("Start ");
        ed.paste("one\r\n\r\ntwo\r\nstill two\r\n\r\n***\r\n\r\nthree");
        assert_eq!(
            shape(&ed),
            vec![
                s(Paragraph, "Start one"),
                s(Paragraph, "two still two"),
                s(SceneBreak, ""),
                s(Paragraph, "three"),
            ]
        );
    }

    #[test]
    fn a_scene_break_never_swallows_text() {
        let mut ed = novel();
        ed.type_text("Keep me");
        ed.set_kind(SceneBreak);
        assert_eq!(ed.doc().blocks[0].text(), "Keep me");
        assert_eq!(ed.doc().blocks[1].kind, SceneBreak);
    }

    fn prose(text: &str) -> Editor {
        let mut ed = Editor::new(Document::new(Medium::Prose));
        ed.type_text(text);
        ed
    }

    fn texts(ed: &Editor) -> Vec<(BlockKind, String)> {
        ed.doc().blocks.iter().map(|b| (b.kind, b.text())).collect()
    }

    #[test]
    fn prose_keeps_every_line_and_empty_line() {
        let poem = "Rain\n\n\nagain\n  and more";
        let mut ed = prose(poem);
        assert!(ed.doc().blocks.iter().all(|b| b.kind == Paragraph));
        ed.select_all();
        assert_eq!(ed.selected_text(), poem);
        let mut other = prose("");
        other.paste(poem);
        assert_eq!(texts(&other), texts(&ed));
        // Only an explicit break is one.
        assert_eq!(texts(&prose("a\n***\nb"))[1], (SceneBreak, String::new()));
        assert_eq!(texts(&prose("#\nb"))[0], (Paragraph, "#".into()));
        // Shift+Enter is a new line like any other.
        ed.move_to(ed.end(), false);
        ed.soft_break();
        assert_eq!(ed.doc().blocks.len(), 6);
    }

    #[test]
    fn prose_lines_keep_their_place_on_the_page() {
        let mut ed = prose("");
        ed.set_kind(Centred);
        ed.type_text("one\n\ntwo");
        assert!(ed.doc().blocks.iter().all(|b| b.kind == Centred));
        // At the start of a line, backspace joins it to the one above…
        ed.move_to(Pos::new(2, 0), false);
        ed.backspace(false);
        assert_eq!(texts(&ed), [(Centred, "one".into()), (Centred, "two".into())]);
        // …but at the start of the first, it is ordinary text again.
        ed.move_to(Pos::new(0, 0), false);
        ed.backspace(false);
        assert_eq!(ed.doc().blocks[0].kind, Paragraph);
    }

    #[test]
    fn tab_indents_prose() {
        let mut ed = prose("");
        ed.tab(false);
        ed.type_text("in");
        assert_eq!(ed.doc().blocks[0].text(), format!("{INDENT}in"));
        ed.move_to(Pos::new(0, 2), false);
        ed.backspace(false);
        assert_eq!(ed.doc().blocks[0].text(), "in");
        ed.move_to(ed.end(), false);
        ed.type_text("\n\nout");
        ed.select_all();
        ed.tab(false);
        let indented = format!("{INDENT}in\n\n{INDENT}out");
        assert_eq!(ed.selected_text(), indented);
        ed.tab(true);
        assert_eq!(ed.selected_text(), "in\n\nout");
        ed.undo();
        ed.select_all();
        assert_eq!(ed.selected_text(), indented);
    }

    #[test]
    fn titles_are_added_to_prose() {
        let mut ed = prose("");
        ed.add_section("");
        ed.type_text("Rain\nfalls");
        assert_eq!(texts(&ed), [(Chapter, "Rain".into()), (Paragraph, "falls".into())]);
        ed.add_section("");
        assert_eq!(ed.kind(), Chapter);
        assert_eq!(ed.doc().outline().len(), 2);
    }

    /// Random edits must never panic, and undoing them all must lead back to
    /// exactly where we started.
    #[test]
    fn random_editing_is_fully_reversible() {
        for medium in [Medium::Novel, Medium::Screenplay, Medium::Prose] {
            let mut seed = 0x2545_F491_4F6C_DD1Du64;
            let mut rand = |n: usize| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % n as u64) as usize
            };
            for _ in 0..60 {
                let mut ed = Editor::new(Document::new(medium));
                ed.smart_punctuation = true;
                let start = shape(&ed);
                for _ in 0..120 {
                    let block = rand(ed.doc().blocks.len());
                    let pos = Pos::new(block, rand(ed.doc().blocks[block].len() + 1));
                    match rand(14) {
                        0 => ed.move_to(pos, false),
                        1 => ed.move_to(pos, true),
                        2 => ed.backspace(rand(2) == 0),
                        3 => ed.delete(rand(2) == 0),
                        4 => ed.enter(),
                        5 => ed.tab(rand(2) == 0),
                        6 => ed.set_kind(medium.kinds()[rand(medium.kinds().len())]),
                        7 => ed.toggle_style(Style(1 << rand(3))),
                        8 => ed.paste("# x\n\n\tJO\nhello ’n\n\n* * *"),
                        9 => ed.soft_break(),
                        10 => {
                            let outline = ed.doc().outline();
                            if !outline.is_empty() {
                                let from = outline[rand(outline.len())].block;
                                ed.move_section(from, rand(ed.doc().blocks.len() + 1));
                            }
                        }
                        _ => ed.type_text(["a", "b c", "'n ", "(", ")", "INT. ", "--"][rand(7)]),
                    }
                    let ornaments = ed.doc().blocks.iter().filter(|b| b.kind == SceneBreak);
                    assert!(ornaments.into_iter().all(Block::is_empty));
                    assert_eq!(ed.sel.head, ed.clamp(ed.sel.head));
                    assert_eq!(ed.sel.anchor, ed.clamp(ed.sel.anchor));
                }
                let end = shape(&ed);
                while ed.can_undo() {
                    ed.undo();
                }
                assert_eq!(shape(&ed), start);
                while ed.can_redo() {
                    ed.redo();
                }
                assert_eq!(shape(&ed), end);
            }
        }
    }
}
