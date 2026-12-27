//! Marks: stretches of text that stay with their words while everything
//! around them, and they themselves, are edited. Comments hang on these.

use crate::editor::Pos;
use crate::model::Block;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub id: u32,
    pub start: Pos,
    pub end: Pos,
    /// The words were deleted and are being rewritten, so what is typed at
    /// the end belongs to the mark.
    pub(crate) growing: bool,
}

impl Mark {
    pub fn new(id: u32, start: Pos, end: Pos) -> Self {
        Self { id, start, end, growing: false }
    }

    /// Whether the marked words have been deleted. The mark keeps the place.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    pub fn contains(&self, pos: Pos) -> bool {
        (self.start..=self.end).contains(&pos)
    }
}

/// Characters of some blocks in a row, with `None` between paragraphs.
fn line_up(blocks: &[Block]) -> Vec<Option<char>> {
    let mut all = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            all.push(None);
        }
        all.extend(block.chars().iter().map(|ch| Some(ch.c)));
    }
    all
}

/// How far along `blocks` a position is, counting a paragraph's end as one.
pub(crate) fn distance(blocks: &[Block], pos: Pos) -> usize {
    blocks[..pos.block].iter().map(|b| b.len() + 1).sum::<usize>() + pos.offset
}

/// The opposite of [`distance`].
pub(crate) fn travel(blocks: &[Block], mut far: usize) -> Pos {
    for (i, block) in blocks.iter().enumerate() {
        if far <= block.len() {
            return Pos::new(i, far);
        }
        far -= block.len() + 1;
    }
    let last = blocks.len().saturating_sub(1);
    Pos::new(last, blocks.get(last).map_or(0, Block::len))
}

/// Moves marks along when the blocks `old`, starting at `at`, are replaced by
/// `new`. The cursor afterwards says which of several equal letters was typed.
pub(crate) fn carry(marks: &mut [Mark], at: usize, old: &[Block], new: &[Block], cursor: Pos) {
    let after = at + old.len();
    let within = |pos: Pos| (at..after).contains(&pos.block);
    let follow = |pos: Pos| {
        if pos.block >= after {
            Pos::new(pos.block - old.len() + new.len(), pos.offset)
        } else {
            pos
        }
    };
    if !marks.iter().any(|m| within(m.start) || within(m.end)) {
        for mark in marks {
            (mark.start, mark.end) = (follow(mark.start), follow(mark.end));
        }
        return;
    }

    let (was, is) = (line_up(old), line_up(new));
    let shortest = was.len().min(is.len());
    let same_end = |from: usize, most: usize| {
        (from..most).take_while(|n| was[was.len() - 1 - n] == is[is.len() - 1 - n]).count()
    };
    // What follows the cursor was there before.
    let behind = match cursor.block.checked_sub(at) {
        None => is.len(),
        Some(b) if b >= new.len() => 0,
        Some(b) => is.len().saturating_sub(distance(new, Pos::new(b, cursor.offset))),
    };
    let mut tail = same_end(0, shortest.min(behind));
    let head = (0..shortest - tail).take_while(|n| was[*n] == is[*n]).count();
    tail += same_end(tail, shortest - head);
    // was[head..gone] became is[head..come].
    let (gone, come) = (was.len() - tail, is.len() - tail);
    let inserted = gone == head;
    let one_paragraph = is[head..come] == [None];

    let land = |far: usize| {
        let pos = travel(new, far);
        Pos::new(at + pos.block, pos.offset)
    };
    let shift = |far: usize| match far {
        far if far <= head => far,
        far if far >= gone => far - gone + come,
        far => far.min(come),
    };
    for mark in marks {
        let far =
            |pos: Pos| within(pos).then(|| distance(old, Pos::new(pos.block - at, pos.offset)));
        let (from, to) = (far(mark.start), far(mark.end));
        let empty = mark.is_empty();
        let at_end = to == Some(gone);
        let grows = at_end && (empty || mark.growing) && !(inserted && one_paragraph);
        mark.start = match from {
            None => follow(mark.start),
            // Text put in front of the marked words is not part of them.
            Some(far) if inserted && far == head && !empty => land(come),
            Some(far) => land(shift(far)),
        };
        mark.end = match to {
            None => follow(mark.end),
            Some(_) if grows => land(come),
            Some(far) => land(shift(far)),
        };
        if empty && !grows {
            mark.end = mark.start;
        }
        mark.end = mark.end.max(mark.start);
        mark.growing = grows && !mark.is_empty();
    }
}
