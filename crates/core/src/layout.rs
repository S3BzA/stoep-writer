//! Page layout. This is where a screenplay or a manuscript gets its shape:
//! the screen and the PDF both draw exactly what is computed here.
//!
//! All measurements are in points, 72 to the inch, from the top left corner.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::editor::Pos;
use crate::fonts::FontSet;
use crate::model::{Block, BlockKind, Ch, Document, Medium, Style};

const INCH: f32 = 72.0;
const MM: f32 = INCH / 25.4;
/// Forgiveness for rounding when text exactly fills its space.
const SLACK: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

impl Paper {
    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "US Letter",
        }
    }
    fn size(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0 * MM, 297.0 * MM),
            Self::Letter => (8.5 * INCH, 11.0 * INCH),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BookFormat {
    /// Double spaced with wide margins, as agents and publishers ask for.
    #[default]
    Manuscript,
    /// Justified on a small page, as readers will see it.
    Paperback,
}

impl BookFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Manuscript => "Manuscript",
            Self::Paperback => "Paperback",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub medium: Medium,
    pub paper: Paper,
    pub format: BookFormat,
    pub font: Arc<FontSet>,
    pub font_size: f32,
    /// Line spacing for manuscripts and prose; 2.0 is double.
    pub spacing: f32,
    /// Whether each title in prose starts a new page.
    pub title_pages: bool,
    pub title: String,
    pub author: String,
}

impl PartialEq for Config {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.font, &other.font)
            && self.medium == other.medium
            && self.paper == other.paper
            && self.format == other.format
            && self.font_size == other.font_size
            && self.spacing == other.spacing
            && self.title_pages == other.title_pages
            && self.title == other.title
            && self.author == other.author
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Config {
    pub fn is_paperback(&self) -> bool {
        self.medium == Medium::Novel && self.format == BookFormat::Paperback
    }

    fn is_prose(&self) -> bool {
        self.medium == Medium::Prose
    }

    pub fn geometry(&self) -> Geometry {
        let (width, height) = self.paper.size();
        if self.medium == Medium::Screenplay {
            // Text is always six inches wide, so a line breaks in the same
            // place on A4 as on US Letter.
            let left = 1.5 * INCH;
            return Geometry {
                width,
                height,
                top: INCH,
                bottom: INCH,
                left,
                right: width - left - 6.0 * INCH,
            };
        }
        if self.is_paperback() {
            // B-format, the usual size for fiction in South Africa and the UK.
            let (width, height) = (129.0 * MM, 198.0 * MM);
            let (top, bottom, side) = (17.0 * MM, 20.0 * MM, 16.0 * MM);
            return Geometry { width, height, top, bottom, left: side, right: side };
        }
        Geometry { width, height, top: INCH, bottom: INCH, left: INCH, right: INCH }
    }

    /// Size of ordinary text on the page.
    pub fn text_size(&self) -> f32 {
        if self.is_paperback() { self.font_size * 0.875 } else { self.font_size }
    }

    pub fn line_height(&self) -> f32 {
        match self.medium {
            // Six lines to the inch at 12 point.
            Medium::Screenplay => self.font_size,
            Medium::Novel if self.is_paperback() => self.text_size() * 1.3,
            Medium::Novel | Medium::Prose => self.font_size * 1.15 * self.spacing,
        }
    }

    fn shape(&self, kind: BlockKind, first: bool) -> Shape {
        let g = self.geometry();
        let text_width = g.width - g.left - g.right;
        let line = self.line_height();
        let size = self.text_size();
        let body = Shape {
            x: g.left,
            width: text_width,
            indent: 0.0,
            align: Align::Left,
            size,
            line,
            style: Style::PLAIN,
        };
        let at = |x: f32, width: f32| Shape { x: x * INCH, width: width * INCH, ..body };
        match kind {
            BlockKind::Scene | BlockKind::Action => body,
            BlockKind::Character => at(3.7, 3.3),
            BlockKind::Parenthetical => at(3.1, 2.4),
            BlockKind::Dialogue => at(2.5, 3.5),
            BlockKind::Transition | BlockKind::RightAligned => {
                Shape { align: Align::Right, ..body }
            }
            BlockKind::Chapter => {
                let size = size * 1.4;
                let align = if self.is_prose() { Align::Left } else { Align::Centre };
                Shape { size, line: line.max(size * 1.2), align, ..body }
            }
            BlockKind::Section => Shape { style: Style::ITALIC, size: size * 1.1, ..body },
            BlockKind::SceneBreak | BlockKind::Centred => Shape { align: Align::Centre, ..body },
            BlockKind::Paragraph if self.is_prose() => body,
            BlockKind::Paragraph => {
                let indent = if self.is_paperback() { size * 1.4 } else { 0.5 * INCH };
                let align = if self.is_paperback() { Align::Justify } else { Align::Left };
                Shape { indent: if first { 0.0 } else { indent }, align, ..body }
            }
            BlockKind::Quote => {
                let inset = if self.is_paperback() { size * 1.4 } else { 0.5 * INCH };
                Shape { x: g.left + inset, width: text_width - 2.0 * inset, ..body }
            }
        }
    }

    /// Space above a block, in points.
    fn gap(&self, above: Option<BlockKind>, kind: BlockKind) -> f32 {
        let line = self.line_height();
        let Some(above) = above else { return 0.0 };
        if self.is_prose() {
            // Only headings bring space. The rest is up to the writer.
            return line
                * match (above, kind) {
                    (_, BlockKind::Chapter) => 1.0,
                    (BlockKind::Chapter, _) | (_, BlockKind::Section) => 0.5,
                    _ => 0.0,
                };
        }
        match kind {
            BlockKind::Parenthetical | BlockKind::Dialogue => {
                if above == BlockKind::Character || above.is_speech() { 0.0 } else { line }
            }
            BlockKind::Scene | BlockKind::Action | BlockKind::Character | BlockKind::Transition => {
                line
            }
            BlockKind::Section => line,
            BlockKind::Quote if above != BlockKind::Quote => line * 0.5,
            _ => match above {
                BlockKind::Chapter => line * 1.5,
                BlockKind::Quote => line * 0.5,
                _ => 0.0,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Right,
    Centre,
    Justify,
}

#[derive(Clone, Copy)]
struct Shape {
    x: f32,
    width: f32,
    indent: f32,
    align: Align,
    size: f32,
    line: f32,
    style: Style,
}

/// A word, or part of one, in a single style.
#[derive(Clone, Debug)]
pub struct Run {
    pub x: f32,
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Debug)]
pub struct Line {
    /// The characters on this line, including any trailing space.
    pub range: Range<usize>,
    /// Horizontal position of each character, plus the end of the last.
    pub xs: Vec<f32>,
    pub runs: Vec<Run>,
    pub underlines: Vec<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct BlockLayout {
    pub lines: Vec<Line>,
    pub size: f32,
    pub line_height: f32,
    /// From the top of a line to its baseline.
    pub baseline: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub block: usize,
    pub line: usize,
    pub top: f32,
}

/// Text the layout adds by itself, such as page numbers and (MORE).
#[derive(Clone, Debug)]
pub struct Extra {
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub lines: Range<usize>,
    pub extras: Vec<Extra>,
}

pub struct Layout {
    pub geometry: Geometry,
    pub blocks: Vec<Arc<BlockLayout>>,
    pub lines: Vec<Placed>,
    pub pages: Vec<Page>,
    /// Index into `lines` of each block's first line.
    first: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub page: usize,
    pub x: f32,
    pub top: f32,
    pub height: f32,
}

impl Layout {
    pub fn line(&self, i: usize) -> &Line {
        let placed = &self.lines[i];
        &self.blocks[placed.block].lines[placed.line]
    }

    pub fn page_of(&self, line: usize) -> usize {
        self.pages.partition_point(|p| p.lines.end <= line).min(self.pages.len() - 1)
    }

    /// The line a position sits on. At a soft wrap that is the later line.
    pub fn line_at(&self, pos: Pos) -> usize {
        let block = pos.block.min(self.blocks.len() - 1);
        let lines = &self.blocks[block].lines;
        let n = lines.partition_point(|l| l.range.end <= pos.offset).min(lines.len() - 1);
        self.first[block] + n
    }

    pub fn caret(&self, pos: Pos) -> Caret {
        let i = self.line_at(pos);
        let line = self.line(i);
        let at = pos.offset.saturating_sub(line.range.start).min(line.xs.len() - 1);
        Caret {
            page: self.page_of(i),
            x: line.xs[at],
            top: self.lines[i].top,
            height: self.blocks[self.lines[i].block].line_height,
        }
    }

    /// The last position on a line that still shows on that line.
    pub fn line_end(&self, i: usize) -> Pos {
        let placed = self.lines[i];
        let line = self.line(i);
        let is_last = placed.line + 1 == self.blocks[placed.block].lines.len();
        let end = if is_last { line.range.end } else { line.range.end.max(1) - 1 };
        Pos::new(placed.block, end.max(line.range.start))
    }

    pub fn line_start(&self, i: usize) -> Pos {
        Pos::new(self.lines[i].block, self.line(i).range.start)
    }

    /// The position on line `i` nearest to `x`.
    pub fn nearest(&self, i: usize, x: f32) -> Pos {
        let line = self.line(i);
        let last = self.line_end(i).offset - line.range.start;
        let mut best = 0;
        for n in 0..=last {
            if (line.xs[n] - x).abs() < (line.xs[best] - x).abs() {
                best = n;
            }
        }
        Pos::new(self.lines[i].block, line.range.start + best)
    }

    /// The position nearest to a point on a page.
    pub fn hit(&self, page: usize, x: f32, y: f32) -> Pos {
        let page = &self.pages[page.min(self.pages.len() - 1)];
        let distance = |i: &usize| {
            let top = self.lines[*i].top;
            let bottom = top + self.blocks[self.lines[*i].block].line_height;
            (top - y).max(y - bottom).max(0.0)
        };
        let line = page
            .lines
            .clone()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or(page.lines.start.min(self.lines.len() - 1));
        self.nearest(line, x)
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    rev: u64,
    kind: BlockKind,
    first: bool,
    contd: bool,
}

/// Lays out documents, remembering every paragraph that has not changed.
#[derive(Default)]
pub struct Engine {
    config: Option<Config>,
    cache: HashMap<Key, Arc<BlockLayout>>,
}

impl Engine {
    pub fn layout(&mut self, doc: &Document, config: &Config) -> Layout {
        if self.config.as_ref() != Some(config) {
            self.cache.clear();
            self.config = Some(config.clone());
        }
        let continued = continued_cues(doc);
        let mut old = std::mem::take(&mut self.cache);
        let mut blocks = Vec::with_capacity(doc.blocks.len());
        for (i, block) in doc.blocks.iter().enumerate() {
            let above = i.checked_sub(1).map(|j| doc.blocks[j].kind);
            let first = above.is_none_or(|k| !matches!(k, BlockKind::Paragraph));
            let key = Key { rev: block.rev(), kind: block.kind, first, contd: continued[i] };
            let laid = old
                .remove(&key)
                .or_else(|| self.cache.get(&key).cloned())
                .unwrap_or_else(|| Arc::new(lay_block(block, config, first, continued[i])));
            blocks.push(laid.clone());
            self.cache.insert(key, laid);
        }
        Paginator::new(doc, config, blocks).run()
    }
}

/// Marks cues where the same character carries on after some action, which
/// get "(CONT'D)" after the name.
fn continued_cues(doc: &Document) -> Vec<bool> {
    let mut last: Option<String> = None;
    doc.blocks
        .iter()
        .map(|block| match block.kind {
            BlockKind::Character => {
                let name = Document::speaker(block);
                let already = block.display_text().contains("CONT");
                let again = !name.is_empty() && last.as_deref() == Some(name.as_str()) && !already;
                last = Some(name);
                again
            }
            BlockKind::Scene | BlockKind::Transition => {
                last = None;
                false
            }
            _ => false,
        })
        .collect()
}

pub const CONTD: &str = "(CONT’D)";
const ORNAMENT: &str = "*   *   *";

fn measure(chars: &[Ch], size: f32, font: &FontSet) -> Vec<f32> {
    let mut widths = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let end = run_end(chars, i, chars.len());
        if chars[i].c == '\n' {
            widths.push(0.0);
        } else {
            let text: String = chars[i..end].iter().map(|ch| ch.c).collect();
            widths.extend(font.advances(&text, chars[i].style).iter().map(|w| w * size));
        }
        i = end;
    }
    widths
}

/// The end of the word, or the stretch of space, that starts at `i`.
fn run_end(chars: &[Ch], i: usize, limit: usize) -> usize {
    if chars[i].c == '\n' {
        return i + 1;
    }
    let same = |ch: &Ch| {
        ch.c != '\n'
            && ch.c.is_whitespace() == chars[i].c.is_whitespace()
            && ch.style == chars[i].style
    };
    i + chars[i..limit].iter().take_while(|ch| same(ch)).count()
}

fn break_lines(chars: &[Ch], widths: &[f32], indent: f32, width: f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut x = indent;
    let mut opportunity = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].c;
        if c == '\n' {
            lines.push(start..i + 1);
            start = i + 1;
            (x, opportunity) = (0.0, None);
            i += 1;
            continue;
        }
        if !c.is_whitespace() && x + widths[i] > width + SLACK && i > start {
            let at = opportunity.unwrap_or(i);
            lines.push(start..at);
            start = at;
            (x, opportunity) = (0.0, None);
            i = at;
            continue;
        }
        x += widths[i];
        i += 1;
        let next_is_word = chars.get(i).is_some_and(|ch| ch.c.is_alphanumeric());
        if c.is_whitespace() || (matches!(c, '-' | '—' | '–') && next_is_word) {
            opportunity = Some(i);
        }
    }
    lines.push(start..chars.len());
    lines
}

fn lay_block(block: &Block, config: &Config, first: bool, contd: bool) -> BlockLayout {
    let font = &config.font;
    let shape = config.shape(block.kind, first);
    let chars: Vec<Ch> = block
        .display_chars()
        .into_iter()
        .map(|ch| Ch { c: ch.c, style: ch.style.with(shape.style) })
        .collect();
    let widths = measure(&chars, shape.size, font);
    let ranges = break_lines(&chars, &widths, shape.indent, shape.width);
    let last = ranges.len() - 1;
    let space = font.width(" ", Style::PLAIN, shape.size);

    let mut lines = Vec::with_capacity(ranges.len());
    for (n, range) in ranges.into_iter().enumerate() {
        let shown = chars[range.clone()]
            .iter()
            .rposition(|ch| !ch.c.is_whitespace())
            .map_or(range.start, |p| range.start + p + 1);
        let indent = if n == 0 { shape.indent } else { 0.0 };
        let content: f32 = widths[range.start..shown].iter().sum();
        let free = (shape.width - indent - content).max(0.0);
        let mut stretch = 0.0;
        let mut x = shape.x + indent;
        match shape.align {
            Align::Left => {}
            Align::Right => x += free,
            Align::Centre => x += free / 2.0,
            Align::Justify => {
                let gaps = chars[range.start..shown].iter().filter(|c| c.c.is_whitespace()).count();
                let ends_here = n == last || chars[range.end - 1].c == '\n';
                if !ends_here && gaps > 0 {
                    stretch = free / gaps as f32;
                }
            }
        }
        let left = x;
        let mut xs = Vec::with_capacity(range.len() + 1);
        for i in range.clone() {
            xs.push(x);
            x += widths[i] + if chars[i].c.is_whitespace() && i < shown { stretch } else { 0.0 };
        }
        xs.push(x);

        let mut runs = Vec::new();
        let mut underlines: Vec<(f32, f32)> = Vec::new();
        let mut i = range.start;
        while i < shown {
            let end = run_end(&chars, i, shown);
            let (from, to) = (xs[i - range.start], xs[end - range.start]);
            let style = chars[i].style;
            if style.has(Style::UNDERLINE) {
                match underlines.last_mut() {
                    Some(prev) if (prev.1 - from).abs() < 0.01 => prev.1 = to,
                    _ => underlines.push((from, to)),
                }
            }
            if !chars[i].c.is_whitespace() {
                let text = chars[i..end].iter().map(|ch| ch.c).collect();
                runs.push(Run { x: from, text, style });
            }
            i = end;
        }

        // Things the reader sees that the writer never has to type.
        let mut add = |x: f32, text: &str| {
            runs.push(Run { x, text: text.to_owned(), style: shape.style });
        };
        match block.kind {
            BlockKind::Parenthetical => {
                if n == 0 {
                    add(left - font.width("(", shape.style, shape.size), "(");
                }
                if n == last {
                    add(xs[shown - range.start], ")");
                }
            }
            BlockKind::Character if contd && n == last => {
                add(xs[shown - range.start] + space, CONTD);
            }
            BlockKind::SceneBreak => {
                let width = font.width(ORNAMENT, Style::PLAIN, shape.size);
                add(left - width / 2.0, ORNAMENT);
            }
            _ => {}
        }
        lines.push(Line { range, xs, runs, underlines });
    }
    BlockLayout {
        lines,
        size: shape.size,
        line_height: shape.line,
        baseline: baseline(font, shape.size, shape.line),
    }
}

fn baseline(font: &FontSet, size: f32, line: f32) -> f32 {
    let (above, below) = font.vertical();
    (line - (above + below) * size) / 2.0 + above * size
}

struct Paginator<'a> {
    doc: &'a Document,
    config: &'a Config,
    geometry: Geometry,
    bottom: f32,
    blocks: Vec<Arc<BlockLayout>>,
    lines: Vec<Placed>,
    first: Vec<usize>,
    pages: Vec<Page>,
    y: f32,
    /// Nothing has been placed on the current page yet.
    fresh: bool,
    /// The cue that the current speech belongs to.
    cue: Option<usize>,
}

impl<'a> Paginator<'a> {
    fn new(doc: &'a Document, config: &'a Config, blocks: Vec<Arc<BlockLayout>>) -> Self {
        let geometry = config.geometry();
        Self {
            doc,
            config,
            geometry,
            bottom: geometry.height - geometry.bottom + SLACK,
            blocks,
            lines: Vec::new(),
            first: Vec::new(),
            pages: vec![Page::default()],
            y: geometry.top,
            fresh: true,
            cue: None,
        }
    }

    fn run(mut self) -> Layout {
        for i in 0..self.blocks.len() {
            self.first.push(self.lines.len());
            self.block(i);
        }
        self.pages.last_mut().expect("there is always a page").lines.end = self.lines.len();
        self.furniture();
        Layout {
            geometry: self.geometry,
            blocks: self.blocks,
            lines: self.lines,
            pages: self.pages,
            first: self.first,
        }
    }

    fn kind(&self, i: usize) -> Option<BlockKind> {
        self.doc.blocks.get(i).map(|b| b.kind)
    }

    fn new_page(&mut self) {
        let at = self.lines.len();
        self.pages.last_mut().expect("there is always a page").lines.end = at;
        self.pages.push(Page { lines: at..at, extras: Vec::new() });
        self.y = self.geometry.top;
        self.fresh = true;
    }

    fn place(&mut self, block: usize, lines: Range<usize>) {
        let height = self.blocks[block].line_height;
        for line in lines {
            self.lines.push(Placed { block, line, top: self.y });
            self.y += height;
            self.fresh = false;
        }
    }

    /// Whether a speech goes on after block `i`.
    fn speech_goes_on(&self, i: usize) -> bool {
        self.doc.blocks[i].kind.is_speech() && self.kind(i + 1).is_some_and(BlockKind::is_speech)
    }

    /// The least height that must fit below the current position for block
    /// `i` to start on this page rather than the next.
    fn least(&self, i: usize, depth: usize) -> f32 {
        let laid = &self.blocks[i];
        let n = laid.lines.len() as f32;
        let own = n * laid.line_height;
        let kind = self.doc.blocks[i].kind;
        let keeps_with_next = match kind {
            BlockKind::Character | BlockKind::Parenthetical => {
                self.kind(i + 1).is_some_and(BlockKind::is_speech)
            }
            // Nor may a heading be left alone with an empty line.
            kind => {
                kind.is_heading()
                    || (depth > 0 && self.config.is_prose() && self.doc.blocks[i].is_blank())
            }
        };
        if keeps_with_next {
            if depth < 6 && i + 1 < self.blocks.len() {
                let gap = self.config.gap(Some(kind), self.doc.blocks[i + 1].kind);
                return own + gap + self.least(i + 1, depth + 1);
            }
            return own;
        }
        let is_dialogue = kind == BlockKind::Dialogue;
        if n <= 3.0 {
            own + if self.speech_goes_on(i) { laid.line_height } else { 0.0 }
        } else {
            laid.line_height * if is_dialogue { 3.0 } else { 2.0 }
        }
    }

    /// Ends a page in the middle of a speech.
    fn break_speech(&mut self) {
        let Some(cue) = self.cue else { return self.new_page() };
        let shape = self.config.shape(BlockKind::Character, false);
        let drop = baseline(&self.config.font, shape.size, shape.line);
        let extra = |top: f32, text: String| Extra {
            x: shape.x,
            baseline: top + drop,
            size: shape.size,
            text,
        };
        let more = extra(self.y, "(MORE)".to_owned());
        self.pages.last_mut().expect("there is always a page").extras.push(more);
        self.new_page();
        let name = Document::speaker(&self.doc.blocks[cue]);
        let again = extra(self.y, format!("{name} {CONTD}"));
        self.pages.last_mut().expect("there is always a page").extras.push(again);
        self.y += shape.line;
        self.fresh = false;
    }

    fn block(&mut self, i: usize) {
        let kind = self.doc.blocks[i].kind;
        let above = i.checked_sub(1).and_then(|j| self.kind(j));
        if !kind.is_speech() {
            self.cue = (kind == BlockKind::Character).then_some(i);
        }
        if kind == BlockKind::Chapter && self.config.is_prose() && self.config.title_pages {
            if !self.fresh {
                self.new_page();
            }
        } else if kind == BlockKind::Chapter && !self.config.is_prose() {
            // Chapters open on a new page, part of the way down.
            if !self.fresh {
                self.new_page();
            }
            let g = self.geometry;
            self.y += (g.height - g.top - g.bottom) * 0.2;
        } else if !self.fresh {
            let gap = self.config.gap(above, kind);
            if self.y + gap + self.least(i, 0) > self.bottom {
                if above == Some(BlockKind::Dialogue) && kind.is_speech() {
                    self.break_speech();
                } else {
                    self.new_page();
                }
            } else {
                self.y += gap;
            }
        }

        let laid = self.blocks[i].clone();
        let height = laid.line_height;
        let total = laid.lines.len();
        let in_speech = kind == BlockKind::Dialogue && self.cue.is_some();
        let mut done = 0;
        while done < total {
            let left = total - done;
            let reserve = if self.speech_goes_on(i) { height } else { 0.0 };
            if self.y + left as f32 * height + reserve <= self.bottom {
                self.place(i, done..total);
                return;
            }
            // Split so that neither page is left with a lonely line.
            let more = if in_speech { height } else { 0.0 };
            let room = ((self.bottom - self.y - more) / height).floor().max(0.0) as usize;
            let mut take = room.min(left.saturating_sub(2));
            if take < 2 && !self.fresh && self.y > self.geometry.top + height * 1.5 {
                take = 0;
            } else if take == 0 {
                take = room.clamp(1, left);
            }
            self.place(i, done..done + take);
            done += take;
            if done < total {
                if in_speech && (take > 0 || kind_above_is_speech(above)) {
                    self.break_speech();
                } else {
                    self.new_page();
                }
            }
        }
    }

    /// Running heads and page numbers.
    fn furniture(&mut self) {
        let g = self.geometry;
        let font = &self.config.font;
        let size = self.config.text_size();
        let right = g.width - g.right;
        let total = self.pages.len();
        for (i, page) in self.pages.iter_mut().enumerate() {
            let number = i + 1;
            let opens_chapter = self
                .lines
                .get(page.lines.start)
                .is_some_and(|l| self.doc.blocks[l.block].kind == BlockKind::Chapter);
            let mut add = |text: String, x: f32, baseline: f32| {
                page.extras.push(Extra { x, baseline, size, text });
            };
            match self.config.medium {
                Medium::Screenplay if number > 1 => {
                    let text = format!("{number}.");
                    let x = right - font.width(&text, Style::PLAIN, size);
                    add(text, x, 0.5 * INCH + size);
                }
                Medium::Screenplay => {}
                Medium::Prose if total == 1 => {}
                Medium::Novel | Medium::Prose
                    if self.config.is_paperback() || self.config.is_prose() =>
                {
                    let text = number.to_string();
                    let x = (g.width - font.width(&text, Style::PLAIN, size)) / 2.0;
                    add(text, x, g.height - g.bottom / 2.0);
                }
                Medium::Novel if number > 1 || !opens_chapter => {
                    let surname = self.config.author.split_whitespace().next_back().unwrap_or("");
                    let title = self.config.title.trim();
                    let text = [surname, title, &number.to_string()]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" / ");
                    let x = right - font.width(&text, Style::PLAIN, size);
                    add(text, x, 0.5 * INCH + size * 0.5);
                }
                Medium::Novel | Medium::Prose => {}
            }
        }
    }
}

fn kind_above_is_speech(above: Option<BlockKind>) -> bool {
    above.is_some_and(BlockKind::is_speech)
}

#[cfg(test)]
mod tests {
    use super::*;
    use BlockKind::*;

    pub fn config(medium: Medium) -> Config {
        Config {
            medium,
            paper: Paper::Letter,
            format: BookFormat::Manuscript,
            font: Arc::new(FontSet::default_for(medium)),
            font_size: 12.0,
            spacing: 2.0,
            title_pages: true,
            title: "Stoep".into(),
            author: "Thandi Mokoena".into(),
        }
    }

    fn lay(blocks: Vec<Block>, config: &Config) -> Layout {
        Engine::default().layout(&Document::from_blocks(config.medium, blocks), config)
    }

    fn lines(layout: &Layout, block: usize) -> usize {
        layout.blocks[block].lines.len()
    }

    #[test]
    fn prose_stays_as_it_was_typed() {
        let mut c = config(Medium::Prose);
        let poem = |text| Block::new(Paragraph, text);
        let blocks = vec![
            Block::new(Chapter, "Rain"),
            poem("one"),
            poem(""),
            poem("two"),
            Block::new(Centred, "mid"),
            Block::new(RightAligned, "end"),
            Block::new(Chapter, "Sun"),
        ];
        let layout = lay(blocks.clone(), &c);
        let line = c.line_height();
        let top = |block: usize| layout.caret(Pos::new(block, 0)).top;
        let x = |block: usize| layout.caret(Pos::new(block, 0)).x;
        // A title sits at the top, and lines follow without spaces or indents.
        assert_eq!(top(0), layout.geometry.top);
        assert!((top(3) - top(1) - 2.0 * line).abs() < 0.01);
        assert_eq!((x(1), x(3)), (layout.geometry.left, layout.geometry.left));
        let end = layout.caret(Pos::new(4, 3)).x;
        assert!((x(4) + end - layout.geometry.width).abs() < 0.01, "in the middle");
        let end = layout.caret(Pos::new(5, 3)).x;
        assert!((end - layout.geometry.width + layout.geometry.right).abs() < 0.01);
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.pages[0].extras[0].text, "1");
        c.title_pages = false;
        let layout = lay(blocks, &c);
        assert_eq!(layout.pages.len(), 1);
        assert!(layout.pages[0].extras.is_empty(), "one page needs no number");
    }

    #[test]
    fn screenplay_elements_sit_where_readers_expect() {
        let c = config(Medium::Screenplay);
        let layout = lay(
            vec![
                Block::new(Scene, "int. stoep - day"),
                Block::new(Action, &"x".repeat(60)),
                Block::new(Character, "Thandi"),
                Block::new(Parenthetical, "softly"),
                Block::new(Dialogue, &"y".repeat(35)),
                Block::new(Transition, "cut to:"),
            ],
            &c,
        );
        let x = |b: usize| layout.blocks[b].lines[0].xs[0] / INCH;
        assert_eq!(x(0), 1.5);
        assert!((x(2) - 3.7).abs() < 0.001);
        assert!((x(3) - 3.1).abs() < 0.001);
        assert_eq!(x(4), 2.5);
        let end = layout.blocks[5].lines[0].xs.last().unwrap() / INCH;
        assert!((end - 7.5).abs() < 0.01, "transitions end at the right margin: {end}");
        assert_eq!((lines(&layout, 1), lines(&layout, 4)), (1, 1), "60 and 35 characters fit");
        assert_eq!(layout.blocks[0].lines[0].runs[0].text, "INT.");
        let paren: String =
            layout.blocks[3].lines[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(paren, "softly()");
        // Cue, parenthetical and dialogue touch; everything else has a blank line.
        let top = |b: usize| layout.lines[layout.first[b]].top;
        assert_eq!(top(3) - top(2), 12.0);
        assert_eq!(top(2) - top(1), 24.0);
    }

    #[test]
    fn a_letter_page_holds_54_lines() {
        let c = config(Medium::Screenplay);
        let layout = lay(vec![Block::new(Action, &"word\n".repeat(200))], &c);
        assert_eq!(layout.pages[0].lines.len(), 54);
        assert_eq!(layout.pages[1].extras[0].text, "2.");
    }

    #[test]
    fn long_speeches_carry_more_and_contd() {
        let c = config(Medium::Screenplay);
        let layout = lay(
            vec![
                Block::new(Action, &"line\n".repeat(44)),
                Block::new(Character, "THANDI (O.S.)"),
                Block::new(Dialogue, &"some words to say ".repeat(40)),
            ],
            &c,
        );
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.pages[0].extras[0].text, "(MORE)");
        assert_eq!(layout.pages[1].extras[0].text, format!("THANDI {CONTD}"));
        let more = &layout.pages[0].extras[0];
        assert!(more.baseline < 10.0 * INCH, "(MORE) stays inside the margin");
    }

    #[test]
    fn same_speaker_after_action_is_continued() {
        let blocks = |second: &str| {
            vec![
                Block::new(Character, "JO"),
                Block::new(Dialogue, "Hi."),
                Block::new(Action, "Beat."),
                Block::new(Character, second),
                Block::new(Dialogue, "Bye."),
            ]
        };
        let c = config(Medium::Screenplay);
        let last = |l: &Layout| l.blocks[3].lines[0].runs.last().unwrap().text.clone();
        assert_eq!(last(&lay(blocks("jo"), &c)), CONTD);
        assert_eq!(last(&lay(blocks("SAM"), &c)), "SAM");
    }

    #[test]
    fn chapters_start_new_pages_and_first_lines_are_flush() {
        let c = config(Medium::Novel);
        let layout = lay(
            vec![
                Block::new(Chapter, "One"),
                Block::new(Paragraph, "First."),
                Block::new(Paragraph, "Second."),
                Block::new(SceneBreak, ""),
                Block::new(Paragraph, "Third."),
                Block::new(Chapter, "Two"),
            ],
            &c,
        );
        let x = |b: usize| layout.blocks[b].lines[0].xs[0];
        assert_eq!(x(1), INCH);
        assert_eq!(x(2), 1.5 * INCH);
        assert_eq!(x(4), INCH);
        assert_eq!(layout.pages.len(), 2);
        assert_eq!(layout.caret(Pos::new(5, 0)).page, 1);
        assert_eq!(layout.pages[1].extras[0].text, "Mokoena / Stoep / 2");
    }

    #[test]
    fn paperback_lines_are_justified() {
        let c = Config { format: BookFormat::Paperback, ..config(Medium::Novel) };
        let layout = lay(vec![Block::new(Paragraph, &"the wind off the bay ".repeat(20))], &c);
        let g = layout.geometry;
        let block = &layout.blocks[0];
        for line in &block.lines[..block.lines.len() - 1] {
            let end = line.runs.last().unwrap();
            let width = c.font.width(&end.text, end.style, block.size);
            assert!((end.x + width - (g.width - g.right)).abs() < 0.1);
        }
    }

    /// Whatever the text, every line lands on a page exactly once, in order,
    /// inside the margins, and every position can be found again by clicking.
    #[test]
    fn pages_are_sound_for_random_documents() {
        let mut seed = 11u64;
        let mut rand = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for round in 0..60 {
            let medium = [Medium::Novel, Medium::Screenplay, Medium::Prose][round % 3];
            let mut c = config(medium);
            c.title_pages = round % 5 < 3;
            c.paper = [Paper::A4, Paper::Letter][round / 2 % 2];
            c.format = [BookFormat::Manuscript, BookFormat::Paperback][round / 4 % 2];
            let blocks: Vec<Block> = (0..80)
                .map(|_| {
                    let kind = medium.kinds()[rand(medium.kinds().len())];
                    let words = if kind.is_heading() { 3 } else { [0, 5, 60, 400][rand(4)] };
                    let text = "some well-known words, unbroken ".repeat(words / 5 + 1);
                    let text: String = text.chars().take(words * 6).collect();
                    Block::new(kind, if kind == SceneBreak { "" } else { &text })
                })
                .collect();
            let layout = lay(blocks, &c);
            let mut at = 0;
            for page in &layout.pages {
                assert_eq!(page.lines.start, at);
                at = page.lines.end;
                let mut y = 0.0;
                for i in page.lines.clone() {
                    let placed = layout.lines[i];
                    let height = layout.blocks[placed.block].line_height;
                    assert!(placed.top >= y, "lines never overlap");
                    y = placed.top + height;
                    assert!(y <= layout.geometry.height - layout.geometry.bottom + 1.0, "{y}");
                }
            }
            assert_eq!(at, layout.lines.len());
            let total: usize = layout.blocks.iter().map(|b| b.lines.len()).sum();
            assert_eq!(total, layout.lines.len());
            for _ in 0..200 {
                let block = rand(layout.blocks.len());
                let len = layout.blocks[block].lines.last().unwrap().range.end;
                let pos = Pos::new(block, rand(len + 1));
                let caret = layout.caret(pos);
                let hit = layout.hit(caret.page, caret.x, caret.top + caret.height / 2.0);
                let back = layout.caret(hit);
                assert_eq!((back.page, back.top), (caret.page, caret.top));
                assert!(
                    (back.x - caret.x).abs() < 0.01
                        || pos.offset > layout.line_end(layout.line_at(pos)).offset
                );
            }
        }
    }
}
