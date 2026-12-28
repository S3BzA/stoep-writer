//! The writing surface: draws the pages and turns input into edits.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Event, EventFilter, Id, ImeEvent, Key,
    Modifiers, Painter, Pos2, Rect, Response, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, text::TextFormat, vec2,
};
use stoep_core::editor::{CutMarks, Editor, Match, Pos};
use stoep_core::language::Language;
use stoep_core::layout::{Config, Engine, Layout};
use stoep_core::marks::Mark;
use stoep_core::model::{Block, Medium, Style};
use stoep_core::proof::{Issue, IssueKind, Proofer};

use crate::pattern::{self, Fade};
use crate::settings::Zoom;
use crate::theme::Palette;
use crate::typefaces::page_font;

/// Screen points per typographic point at life size.
const LIFE_SIZE: f32 = 96.0 / 72.0;
const GAP: f32 = 28.0;
const BLINK: f64 = 0.55;

/// The laid-out document, kept in step with the text.
pub struct Sheet {
    engine: Engine,
    config: Config,
    layout: Layout,
    version: u64,
}

impl Sheet {
    pub fn new(editor: &Editor, config: Config) -> Self {
        let mut engine = Engine::default();
        let layout = engine.layout(editor.doc(), &config);
        Self { engine, config, layout, version: editor.version() }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn configure(&mut self, editor: &Editor, config: Config) {
        if self.config != config {
            self.config = config;
            self.layout = self.engine.layout(editor.doc(), &self.config);
            self.version = editor.version();
        }
    }

    /// The layout of the text as it is right now.
    pub fn fresh(&mut self, editor: &Editor) -> &Layout {
        if self.version != editor.version() {
            self.layout = self.engine.layout(editor.doc(), &self.config);
            self.version = editor.version();
        }
        &self.layout
    }
}

/// A comment on the page.
pub struct Remark {
    pub mark: Mark,
    pub text: String,
    pub open: bool,
}

pub struct View<'a> {
    pub remarks: &'a [Remark],
    pub palette: &'a Palette,
    pub zoom: f32,
    /// Fade every paragraph but the current one.
    pub dim: bool,
    pub typewriter: bool,
    pub proofer: Option<&'a Proofer>,
    pub matches: &'a [Match],
    /// Character names from the notes, for completing cues.
    pub names: &'a [String],
    pub languages: &'a [Language],
}

/// Something the writer asked for that the canvas cannot do by itself.
pub enum Ask {
    Learn {
        word: String,
        everywhere: bool,
    },
    Zoom(Zoom),
    /// Comment on the selection.
    Comment,
    /// Make a picture of the selected words, or of those around the cursor.
    Share,
    OpenComment(u32),
}

pub struct Canvas {
    /// Column to aim for when moving up and down past short lines.
    goal_x: Option<f32>,
    follow: bool,
    centre_next: bool,
    moved_at: f64,
    choice: usize,
    /// Text for which the writer has waved suggestions away.
    dismissed: Option<u64>,
    /// Last copy, with its formatting and, if it was cut, its comments.
    clip: Option<(String, Vec<Block>, CutMarks)>,
    /// Where commented words and their signs in the margin were last drawn.
    commented: Vec<(Rect, u32)>,
    signs: Vec<Rect>,
    /// Where the words of the open comment are, and the space around them.
    pub open_at: Option<(Rect, Rect)>,
    /// What the context menu was opened on.
    menu: Option<(usize, Issue, Vec<String>)>,
    grab_focus: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            goal_x: None,
            follow: true,
            centre_next: false,
            moved_at: 0.0,
            choice: 0,
            dismissed: None,
            clip: None,
            commented: Vec::new(),
            signs: Vec::new(),
            open_at: None,
            menu: None,
            grab_focus: true,
        }
    }
}

struct Frame {
    origin: Pos2,
    scale: f32,
    page: Vec2,
}

impl Frame {
    fn page_rect(&self, i: usize) -> Rect {
        let top = self.origin.y + i as f32 * (self.page.y + GAP);
        Rect::from_min_size(pos2(self.origin.x, top), self.page)
    }

    fn to_screen(&self, page: usize, x: f32, y: f32) -> Pos2 {
        self.page_rect(page).min + vec2(x, y) * self.scale
    }

    fn hit(&self, layout: &Layout, at: Pos2) -> Pos {
        let along = (at.y - self.origin.y + GAP / 2.0) / (self.page.y + GAP);
        let page = (along.max(0.0) as usize).min(layout.pages.len() - 1);
        let p = (at - self.page_rect(page).min) / self.scale;
        layout.hit(page, p.x, p.y)
    }
}

fn id() -> Id {
    Id::unique("manuscript")
}

impl Canvas {
    /// Brings the cursor into view but leaves the keyboard where it is.
    pub fn look(&mut self) {
        self.follow = true;
        self.centre_next = true;
    }

    /// Gives the page the keyboard, wherever it is scrolled to.
    pub fn take_keyboard(&mut self) {
        self.grab_focus = true;
    }

    /// Brings the cursor into view and gives the page the keyboard.
    pub fn reveal(&mut self, centre: bool) {
        self.follow = true;
        self.centre_next = centre;
        self.grab_focus = true;
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        editor: &mut Editor,
        sheet: &mut Sheet,
        view: &View,
    ) -> Vec<Ask> {
        let mut asks = Vec::new();
        let id = id();
        let now = ui.input(|i| i.time);
        // Focus does not stick on the frame of a click elsewhere, nor while a
        // dialog is open, so keep asking until it has.
        if self.grab_focus && ui.memory(|m| m.allows_interaction(ui.layer_id())) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        let before = (editor.version(), editor.sel);
        if focused {
            ui.memory_mut(|m| {
                let keys = EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                };
                m.set_focus_lock_filter(id, keys);
            });
            self.keyboard(ui, editor, sheet, view, &mut asks);
        }
        let zoom = ui.input(|i| i.zoom_delta());
        if zoom != 1.0 && ui.ui_contains_pointer() {
            asks.push(Ask::Zoom(Zoom::By(zoom)));
        }
        if before != (editor.version(), editor.sel) {
            self.moved_at = now;
            self.follow = true;
        }

        let scale = LIFE_SIZE * view.zoom;
        let geometry = sheet.fresh(editor).geometry;
        let page = vec2(geometry.width, geometry.height) * scale;
        let pages = sheet.fresh(editor).pages.len();
        let area = ui.available_rect_before_wrap();
        pattern::paint(ui.painter(), area, view.palette, Fade::Even);
        // Typewriter mode needs room to centre the first and last lines.
        let slack = if view.typewriter { area.height() * 0.45 } else { GAP };
        let size = vec2(
            (page.x + 2.0 * GAP).max(area.width()),
            pages as f32 * (page.y + GAP) - GAP + 2.0 * slack,
        );

        ScrollArea::both().id_salt("pages").auto_shrink(false).scroll_source(wheel_only()).show(
            ui,
            |ui| {
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let frame = Frame {
                    origin: pos2(rect.center().x - page.x / 2.0, rect.top() + slack),
                    scale,
                    page,
                };
                let response = ui
                    .interact(rect, id, Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Text);
                response.widget_info(|| {
                    WidgetInfo::labeled(Role::MultilineTextInput, true, "Manuscript")
                });
                self.pointer(ui, &response, editor, sheet, &frame, view, &mut asks);

                let layout = sheet.fresh(editor);
                self.paint(ui, editor, layout, &frame, view, focused, now);
                self.comment_signs(ui, layout, &frame, view, &mut asks);

                let caret = layout.caret(editor.sel.head);
                let top = frame.to_screen(caret.page, caret.x, caret.top);
                let spot = Rect::from_min_size(top, vec2(1.5, caret.height * scale));
                if self.follow {
                    self.follow = false;
                    let centre = view.typewriter || std::mem::take(&mut self.centre_next);
                    let align = centre.then_some(Align::Center);
                    let room = if centre { 0.0 } else { caret.height * scale * 2.0 };
                    ui.scroll_to_rect_animation(
                        spot.expand2(vec2(GAP, room)),
                        align,
                        egui::style::ScrollAnimation::none(),
                    );
                    ui.ctx().request_repaint();
                }
                if focused {
                    ui.output_mut(|o| {
                        o.ime = Some(egui::output::IMEOutput {
                            purpose: egui::IMEPurpose::Normal,
                            rect: ui.clip_rect(),
                            cursor_rect: spot,
                            should_interrupt_composition: false,
                        });
                    });
                    self.offer_completions(ui, editor, view, spot);
                }
            },
        );
        if self.grab_focus {
            self.grab_focus = !ui.memory(|m| m.has_focus(id));
            ui.ctx().request_repaint();
        }
        asks
    }

    // ---- Keyboard --------------------------------------------------------

    fn completions(&self, editor: &Editor, view: &View) -> Vec<String> {
        if editor.medium() != Medium::Screenplay || self.dismissed == Some(editor.version()) {
            return Vec::new();
        }
        editor.completions(view.names, view.languages)
    }

    fn keyboard(
        &mut self,
        ui: &Ui,
        editor: &mut Editor,
        sheet: &mut Sheet,
        view: &View,
        asks: &mut Vec<Ask>,
    ) {
        let events = ui.input(|i| {
            i.filtered_events(&EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            })
        });
        for event in events {
            match event {
                Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => {
                    self.goal_x = None;
                    self.choice = 0;
                    editor.type_text(&text);
                }
                Event::Copy => self.copy(ui, editor),
                Event::Cut => self.cut(ui, editor),
                Event::Paste(text) => self.paste(editor, &text),
                Event::Key { key, pressed: true, modifiers, .. } => {
                    let options = self.completions(editor, view);
                    if !options.is_empty() && modifiers.is_none() {
                        self.choice = self.choice.min(options.len() - 1);
                        match key {
                            Key::ArrowDown => {
                                self.choice = (self.choice + 1) % options.len();
                                continue;
                            }
                            Key::ArrowUp => {
                                self.choice = (self.choice + options.len() - 1) % options.len();
                                continue;
                            }
                            Key::Tab | Key::Enter => {
                                editor.accept_completion(&options[self.choice]);
                                self.dismissed = Some(editor.version());
                                self.choice = 0;
                                continue;
                            }
                            Key::Escape => {
                                self.dismissed = Some(editor.version());
                                continue;
                            }
                            _ => {}
                        }
                    }
                    self.key(key, modifiers, editor, sheet, asks);
                }
                _ => {}
            }
        }
    }

    fn key(
        &mut self,
        key: Key,
        m: Modifiers,
        editor: &mut Editor,
        sheet: &mut Sheet,
        asks: &mut Vec<Ask>,
    ) {
        let head = editor.sel.head;
        let word = if cfg!(target_os = "macos") { m.alt } else { m.command };
        let vertical = matches!(key, Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown);
        if !vertical {
            self.goal_x = None;
        }
        match key {
            Key::ArrowLeft | Key::ArrowRight => {
                let (a, b) = editor.sel.range();
                let to = match (key == Key::ArrowLeft, a != b && !m.shift && !word) {
                    (true, true) => a,
                    (false, true) => b,
                    (true, false) => editor.left(head, word),
                    (false, false) => editor.right(head, word),
                };
                editor.move_to(to, m.shift);
            }
            _ if vertical => {
                let layout = sheet.fresh(editor);
                let line = layout.line_at(head);
                let x = *self.goal_x.get_or_insert_with(|| layout.caret(head).x);
                let step = match key {
                    Key::ArrowUp => -1,
                    Key::ArrowDown => 1,
                    Key::PageUp => -20,
                    _ => 20,
                };
                let target = line as isize + step;
                let to = if target < 0 {
                    Pos::default()
                } else if target as usize >= layout.lines.len() {
                    editor.end()
                } else {
                    layout.nearest(target as usize, x)
                };
                editor.move_to(to, m.shift);
            }
            Key::Home | Key::End => {
                let to = match (key == Key::Home, m.command) {
                    (true, true) => Pos::default(),
                    (false, true) => editor.end(),
                    (home, false) => {
                        let layout = sheet.fresh(editor);
                        let line = layout.line_at(head);
                        if home { layout.line_start(line) } else { layout.line_end(line) }
                    }
                };
                editor.move_to(to, m.shift);
            }
            Key::Enter if m.shift => editor.soft_break(),
            Key::Enter if m.is_none() => editor.enter(),
            Key::Tab if !m.command => editor.tab(m.shift),
            Key::Backspace => editor.backspace(word),
            Key::Delete => editor.delete(word),
            Key::A if m.command => editor.select_all(),
            Key::Z if m.command && m.shift => editor.redo(),
            Key::Z if m.command => editor.undo(),
            Key::Y if m.command => editor.redo(),
            Key::B if m.command => editor.toggle_style(Style::BOLD),
            Key::I if m.command => editor.toggle_style(Style::ITALIC),
            Key::U if m.command => editor.toggle_style(Style::UNDERLINE),
            Key::Plus | Key::Equals if m.command => asks.push(Ask::Zoom(Zoom::In)),
            Key::Minus if m.command => asks.push(Ask::Zoom(Zoom::Out)),
            Key::Num0 if m.command => asks.push(Ask::Zoom(Zoom::Reset)),
            _ if m.command && !m.shift && !m.alt => {
                const DIGITS: [Key; 7] =
                    [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7];
                if let Some(n) = DIGITS.iter().position(|d| *d == key)
                    && let Some(kind) = editor.medium().kinds().get(n)
                {
                    editor.set_kind(*kind);
                }
            }
            _ => {}
        }
    }

    fn copy(&mut self, ui: &Ui, editor: &Editor) {
        let text = editor.selected_text();
        if !text.is_empty() {
            self.clip = Some((text.clone(), editor.selected(), CutMarks::new()));
            ui.ctx().copy_text(text);
        }
    }

    fn cut(&mut self, ui: &Ui, editor: &mut Editor) {
        self.copy(ui, editor);
        let marks = editor.cut();
        if let Some((.., cut)) = &mut self.clip {
            *cut = marks;
        }
    }

    /// Text copied from here keeps its formatting.
    fn paste(&mut self, editor: &mut Editor, text: &str) {
        match &self.clip {
            Some((plain, blocks, marks)) if *plain == text.replace("\r\n", "\n") => {
                editor.insert_cut(blocks.clone(), marks);
            }
            _ => editor.paste(text),
        }
    }

    // ---- Pointer ---------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn pointer(
        &mut self,
        ui: &mut Ui,
        response: &Response,
        editor: &mut Editor,
        sheet: &mut Sheet,
        frame: &Frame,
        view: &View,
        asks: &mut Vec<Ask>,
    ) {
        let at = response.interact_pointer_pos().or(response.hover_pos());
        // The signs in the margin lie on top of the page.
        if at.is_some_and(|at| self.signs.iter().any(|sign| sign.contains(at))) {
            return;
        }
        if let Some(at) = response.hover_pos()
            && let Some((_, id)) = self.commented.iter().find(|(words, _)| words.contains(at))
            && let Some(remark) = view.remarks.iter().find(|r| r.mark.id == *id && !r.open)
            && !remark.text.trim().is_empty()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            response.clone().on_hover_text_at_pointer(remark.text.trim());
        }
        let shift = ui.input(|i| i.modifiers.shift);
        let (pressed, right) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed()));
        if let Some(at) = at {
            let pos = frame.hit(sheet.fresh(editor), at);
            if response.contains_pointer() && pressed {
                response.request_focus();
                editor.move_to(pos, shift);
                self.goal_x = None;
                self.moved_at = ui.input(|i| i.time);
            } else if response.double_clicked() {
                let (a, b) = editor.word_at(pos);
                editor.select(a, b);
            } else if response.triple_clicked() {
                let len = editor.doc().blocks[pos.block].len();
                editor.select(Pos::new(pos.block, 0), Pos::new(pos.block, len));
            } else if response.dragged_by(egui::PointerButton::Primary)
                && response.drag_delta() != Vec2::ZERO
            {
                editor.move_to(pos, true);
                self.follow = !ui.clip_rect().shrink(24.0).contains(at);
            }
            if response.contains_pointer() && right {
                response.request_focus();
                let (a, b) = editor.sel.range();
                if a == b || pos < a || pos > b {
                    editor.move_to(pos, false);
                }
                self.menu = view.proofer.and_then(|proofer| {
                    let block = &editor.doc().blocks[pos.block];
                    let issue = proofer
                        .issues(block)
                        .iter()
                        .find(|i| (i.start..=i.end).contains(&pos.offset))?
                        .clone();
                    let fixes = match issue.kind {
                        IssueKind::Spelling => {
                            let word = block.chars()[issue.start..issue.end].iter().map(|c| c.c);
                            proofer.suggest(&word.collect::<String>(), &block.text())
                        }
                        IssueKind::Grammar => issue.fixes.clone(),
                    };
                    Some((pos.block, issue, fixes))
                });
            }
        }
        response.context_menu(|ui| self.context_menu(ui, editor, asks));
    }

    fn context_menu(&mut self, ui: &mut Ui, editor: &mut Editor, asks: &mut Vec<Ask>) {
        ui.set_min_width(190.0);
        if let Some((block, issue, fixes)) = self.menu.clone() {
            // The text may have changed under an open menu.
            let still_there = editor.doc().blocks.get(block).is_some_and(|b| b.len() >= issue.end);
            if still_there {
                let spelling = issue.kind == IssueKind::Spelling;
                if !spelling {
                    ui.set_max_width(300.0);
                    ui.label(&issue.message);
                }
                if spelling && fixes.is_empty() {
                    ui.weak("No suggestions");
                }
                for fix in &fixes {
                    let label = if fix.is_empty() { "Remove".into() } else { fix.clone() };
                    if ui.button(egui::RichText::new(label).strong()).clicked() {
                        editor.replace_span(block, issue.start, issue.end, fix);
                        ui.close();
                    }
                }
                if spelling {
                    ui.separator();
                    let chars = &editor.doc().blocks[block].chars()[issue.start..issue.end];
                    let word: String = chars.iter().map(|c| c.c).collect();
                    for (label, everywhere) in
                        [("Add to this project", false), ("Add to my dictionary", true)]
                    {
                        if ui.button(label).clicked() {
                            asks.push(Ask::Learn { word: word.clone(), everywhere });
                            ui.close();
                        }
                    }
                }
                ui.separator();
            }
        }
        let has_selection = !editor.sel.is_empty();
        if ui.add_enabled(has_selection, egui::Button::new("Cut")).clicked() {
            self.cut(ui, editor);
            ui.close();
        }
        if ui.add_enabled(has_selection, egui::Button::new("Copy")).clicked() {
            self.copy(ui, editor);
            ui.close();
        }
        if ui.button("Paste").clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            self.grab_focus = true;
            ui.close();
        }
        ui.separator();
        let about = if has_selection { "Add a comment" } else { "Comment on this paragraph" };
        if ui.add(egui::Button::new(about).shortcut_text("Ctrl+M")).clicked() {
            asks.push(Ask::Comment);
            ui.close();
        }
        if ui.button("Share as a picture…").clicked() {
            asks.push(Ask::Share);
            ui.close();
        }
        ui.menu_button("Format as", |ui| {
            let medium = editor.medium();
            for kind in medium.kinds() {
                if ui.selectable_label(editor.kind() == *kind, medium.name_of(*kind)).clicked() {
                    editor.set_kind(*kind);
                    ui.close();
                }
            }
        });
    }

    // ---- Drawing ---------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        ui: &Ui,
        editor: &Editor,
        layout: &Layout,
        frame: &Frame,
        view: &View,
        focused: bool,
        now: f64,
    ) {
        let p = view.palette;
        let painter = ui.painter();
        let clip = ui.clip_rect();
        let here = editor.sel.head.block;
        self.commented.clear();
        for (n, page) in layout.pages.iter().enumerate() {
            let rect = frame.page_rect(n);
            if !clip.intersects(rect.expand(12.0)) {
                continue;
            }
            paint_paper(painter, rect, p);
            for extra in &page.extras {
                let at = frame.to_screen(n, extra.x, extra.baseline);
                let size = extra.size * frame.scale;
                paint_text(ui, painter, at, &extra.text, Style::PLAIN, size, p.faint);
            }
            for i in page.lines.clone() {
                let placed = layout.lines[i];
                let laid = &layout.blocks[placed.block];
                let line = &laid.lines[placed.line];
                let min = frame.to_screen(n, 0.0, placed.top);
                let height = laid.line_height * frame.scale;
                if min.y > clip.bottom() || min.y + height < clip.top() {
                    continue;
                }
                let x = |offset: usize| {
                    let at = offset.clamp(line.range.start, line.range.end) - line.range.start;
                    min.x + line.xs[at] * frame.scale
                };
                let is_last = placed.line + 1 == laid.lines.len();
                let band = |from: usize, to: usize, more: f32, colour: Color32| {
                    let rect = Rect::from_min_max(
                        pos2(x(from), min.y),
                        pos2(x(to) + more, min.y + height),
                    );
                    painter.rect_filled(rect, CornerRadius::same(2), colour);
                    rect
                };
                let this = |at: usize| Pos::new(placed.block, at);
                for r in view.remarks {
                    let from = r.mark.start.max(this(line.range.start));
                    let to = r.mark.end.min(this(line.range.end));
                    if from < to {
                        let strength = if r.open { 0.36 } else { 0.18 };
                        let colour = p.page.lerp_to_gamma(p.accent, strength);
                        let words = band(from.offset, to.offset, 0.0, colour);
                        self.commented.push((words, r.mark.id));
                    }
                }

                for m in view.matches.iter().filter(|m| m.block == placed.block) {
                    if m.start < line.range.end && m.end > line.range.start {
                        band(m.start, m.end, 0.0, p.hover);
                    }
                }
                let (a, b) = editor.sel.range();
                let (from, to) = (
                    Pos::new(placed.block, line.range.start),
                    Pos::new(placed.block, line.range.end),
                );
                if a != b && a <= to && b > from {
                    let start = if a > from { a.offset } else { line.range.start };
                    let end = if b < to { b.offset } else { line.range.end };
                    // Show that the paragraph break is part of the selection.
                    let more = if is_last && b.block > placed.block { 5.0 } else { 0.0 };
                    if end > start || more > 0.0 {
                        band(start, end, more, p.selection);
                    }
                }

                let is_ornament = laid.lines.len() == 1 && line.range.is_empty();
                let ink = if view.dim && placed.block != here {
                    p.ink.lerp_to_gamma(p.page, 0.62)
                } else if is_ornament {
                    p.faint
                } else {
                    p.ink
                };
                let size = laid.size * frame.scale;
                let baseline = placed.top + laid.baseline;
                for run in &line.runs {
                    let at = frame.to_screen(n, run.x, baseline);
                    paint_text(ui, painter, at, &run.text, run.style, size, ink);
                }
                for (from, to) in &line.underlines {
                    let y = baseline + laid.size * 0.12;
                    let ends = [frame.to_screen(n, *from, y), frame.to_screen(n, *to, y)];
                    painter.line_segment(ends, Stroke::new((size * 0.05).max(1.0), ink));
                }

                let Some(proofer) = view.proofer else { continue };
                let block = &editor.doc().blocks[placed.block];
                for issue in proofer.issues(block) {
                    let overlaps = issue.start < line.range.end && issue.end > line.range.start;
                    // Do not call a word wrong while it is still being typed.
                    let being_typed = focused
                        && editor.sel.is_empty()
                        && editor.sel.head == Pos::new(placed.block, issue.end)
                        && now - self.moved_at < 1.5;
                    if overlaps && !being_typed {
                        let colour = match issue.kind {
                            IssueKind::Spelling => p.spelling,
                            IssueKind::Grammar => p.grammar,
                        };
                        let y = min.y + (laid.baseline + laid.size * 0.22) * frame.scale;
                        painter.add(wave(x(issue.start), x(issue.end), y, colour));
                    }
                }
            }
        }

        if focused && ui.input(|i| i.focused) {
            let since = now - self.moved_at;
            let lit = (since / BLINK) as u64 % 2 == 0;
            if lit {
                let caret = layout.caret(editor.sel.head);
                let laid = &layout.blocks[here];
                // Centre the cursor on the letters, not on the line spacing.
                let middle = caret.top + laid.baseline - laid.size * 0.3;
                let half = laid.size * 0.62;
                let top = frame.to_screen(caret.page, caret.x, middle - half);
                let bottom = frame.to_screen(caret.page, caret.x, middle + half);
                painter.line_segment([top, bottom], Stroke::new(1.75, p.accent));
            }
            let next = BLINK - since % BLINK;
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.02)));
        }
    }

    /// A small speech bubble in the margin beside every comment, to open it.
    fn comment_signs(
        &mut self,
        ui: &mut Ui,
        layout: &Layout,
        frame: &Frame,
        view: &View,
        asks: &mut Vec<Ask>,
    ) {
        let p = view.palette;
        let line = |pos: Pos| {
            let caret = layout.caret(pos);
            let top = frame.to_screen(caret.page, caret.x, caret.top);
            (caret.page, Rect::from_min_size(top, vec2(1.0, caret.height * frame.scale)))
        };
        self.signs.clear();
        self.open_at = None;
        for remark in view.remarks {
            let (page, first) = line(remark.mark.start);
            if remark.open {
                let last = line(remark.mark.end).1;
                let words = if last.top() > first.top() + 1.0 {
                    Rect::from_min_max(first.left_top().min(last.left_top()), last.max)
                } else {
                    first.union(last)
                };
                self.open_at = Some((words, ui.clip_rect()));
            }
            // In the margin. When a wide page or an open note leaves that out
            // of sight, at the edge of the window, but never over the text.
            let placed = layout.lines[layout.line_at(remark.mark.start)];
            let ends = layout.blocks[placed.block].lines[placed.line].xs.last();
            let text = frame.to_screen(page, ends.copied().unwrap_or(0.0), 0.0).x;
            let beside = |right: f32| {
                let middle = pos2(right, first.center().y);
                let mut sign = Rect::from_center_size(middle, vec2(22.0, 22.0));
                while self.signs.iter().any(|other| other.intersects(sign.shrink(2.0))) {
                    sign = sign.translate(vec2(-22.0, 0.0));
                }
                sign
            };
            let margin = frame.page_rect(page).right() - 22.0;
            let edge = beside(margin.min(ui.clip_rect().right() - 18.0));
            let sign = if edge.left() > text { edge } else { beside(margin) };
            self.signs.push(sign);
            if !ui.is_rect_visible(sign) {
                continue;
            }
            let response = ui.interact(sign, id().with(("sign", remark.mark.id)), Sense::click());
            let name = format!("Open comment: {}", remark.text.trim());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            let strong = remark.open || response.hovered() || response.has_focus();
            let colour = if strong { p.accent } else { p.page.lerp_to_gamma(p.accent, 0.6) };
            let bubble = Rect::from_center_size(sign.center() - vec2(0.0, 1.5), vec2(14.0, 10.0));
            let painter = ui.painter();
            painter.rect_filled(bubble, CornerRadius::same(3), colour);
            let foot = bubble.left_bottom() + vec2(3.0, -0.5);
            let tail = vec![foot, foot + vec2(5.0, 0.0), foot + vec2(0.0, 4.5)];
            painter.add(Shape::convex_polygon(tail, colour, Stroke::NONE));
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            let response = match remark.text.trim() {
                "" => response,
                text => response.on_hover_text(text),
            };
            if response.clicked() {
                asks.push(Ask::OpenComment(remark.mark.id));
            }
        }
    }

    fn offer_completions(&mut self, ui: &Ui, editor: &mut Editor, view: &View, caret: Rect) {
        let options = self.completions(editor, view);
        if options.is_empty() || !ui.clip_rect().intersects(caret) {
            return;
        }
        self.choice = self.choice.min(options.len() - 1);
        let mut accepted = None;
        egui::Area::new(Id::unique("completions"))
            .order(egui::Order::Foreground)
            .fixed_pos(caret.left_bottom() + vec2(-8.0, 4.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for (i, option) in options.iter().enumerate() {
                        if ui.selectable_label(i == self.choice, option).clicked() {
                            accepted = Some(option.clone());
                        }
                    }
                });
            });
        if let Some(option) = accepted {
            editor.accept_completion(&option);
            self.dismissed = Some(editor.version());
            self.reveal(false);
        }
    }
}

fn wheel_only() -> egui::containers::scroll_area::ScrollSource {
    egui::containers::scroll_area::ScrollSource {
        drag: egui::containers::scroll_area::DragScroll::Never,
        ..Default::default()
    }
}

fn paint_paper(painter: &Painter, rect: Rect, p: &Palette) {
    let shade = if p.dark { 70 } else { 22 };
    let shadow = egui::Shadow {
        offset: [0, 3],
        blur: 14,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(30, 18, 6, shade),
    };
    painter.add(shadow.as_shape(rect, CornerRadius::same(3)));
    painter.rect(
        rect,
        CornerRadius::same(3),
        p.page,
        Stroke::new(1.0, p.line.gamma_multiply(0.7)),
        StrokeKind::Inside,
    );
}

/// Draws text with its baseline at `at`.
fn paint_text(
    ui: &Ui,
    painter: &Painter,
    at: Pos2,
    text: &str,
    style: Style,
    size: f32,
    colour: Color32,
) {
    let format = TextFormat::simple(page_font(style, size), colour);
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    // egui puts whole galleys on whole pixels, which makes the gaps between
    // words uneven. Moving the letters inside the galley keeps them true.
    let ppp = ui.pixels_per_point();
    let x = (at.x * ppp * 4.0).round() / 4.0;
    job.sections[0].leading_space = x.fract() / ppp;
    job.round_output_to_gui = false;
    let galley = painter.layout_job(job);
    let Some(row) = galley.rows.first() else { return };
    let Some(glyph) = row.glyphs.first() else { return };
    let baseline = (at.y * ppp).round() / ppp;
    painter.galley(pos2(x.floor() / ppp, baseline - row.pos.y - glyph.pos.y), galley, colour);
}

fn wave(from: f32, to: f32, y: f32, colour: Color32) -> Shape {
    let mut points = Vec::new();
    let mut x = from;
    let mut up = false;
    while x < to {
        points.push(pos2(x, y + if up { -1.2 } else { 1.2 }));
        up = !up;
        x += 2.4;
    }
    points.push(pos2(to, y + if up { -1.2 } else { 1.2 }));
    Shape::line(points, Stroke::new(1.1, colour))
}
