//! The plan: a mind map of the story. Ideas are cards that can be moved
//! about and joined by lines, and notes can stand among them.

use std::ops::RangeInclusive;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, EventFilter, FontId, Frame, Galley, Id, Key,
    KeyboardShortcut, Margin, Modifiers, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use stoep_core::plan::{Card, Plan};
use stoep_core::project::{NoteKind, Project};

use crate::settings::Zoom;
use crate::theme::{Palette, serif};
use crate::widgets::{primary, quiet, quiet_menu};

/// Widest the text on a card gets, in points at full size.
const TEXT_WIDTH: f32 = 176.0;
const PADDING: Vec2 = vec2(14.0, 10.0);
const SMALLEST: Vec2 = vec2(96.0, 42.0);
const TEXT_SIZE: f32 = 16.0;
/// Radius of the + on a card.
const HANDLE: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Chosen {
    Card(u32),
    Line(u32, u32),
}

/// A card whose words are being typed.
struct Typing {
    id: u32,
    /// The plan as it was, to go back to if nothing is typed.
    before: Plan,
    /// It has had the keyboard.
    begun: bool,
}

/// Something the writer did, carried out once everything is drawn.
enum Act {
    Choose(Option<Chosen>),
    /// Type on an idea, or open a note.
    Open(u32),
    /// At a spot on the screen, or anywhere free in view.
    AddAt(Option<Pos2>),
    AddBeside(u32),
    /// Pulled a line from a card to an empty spot.
    AddJoined(u32, Pos2),
    Join(u32, u32),
    Remove(Chosen),
    Place(usize),
}

/// What the rest of the window has to do.
pub enum Ask {
    OpenNote(usize),
    Leave,
}

/// How far the plan can be zoomed.
pub const PLAN_ZOOM: RangeInclusive<f32> = 0.3..=2.5;

pub struct Planner {
    /// The spot on the plan in the middle of the screen.
    centre: Vec2,
    zoom: f32,
    /// Show the whole plan on the next frame.
    fit: bool,
    chosen: Option<Chosen>,
    typing: Option<Typing>,
    /// A line is being pulled out of this card.
    pulling: Option<u32>,
    undo: Vec<Plan>,
    redo: Vec<Plan>,
    /// Bring this card into view.
    reveal: Option<u32>,
    grab_focus: bool,
    changed: bool,
}

/// A card as it appears on the screen.
struct Face {
    id: u32,
    rect: Rect,
    galley: Arc<Galley>,
    kind: Option<NoteKind>,
    name: String,
}

fn surface() -> Id {
    Id::unique("plan")
}

impl Planner {
    pub fn new() -> Self {
        Self {
            centre: Vec2::ZERO,
            zoom: 1.0,
            fit: true,
            chosen: None,
            typing: None,
            pulling: None,
            undo: Vec::new(),
            redo: Vec::new(),
            reveal: None,
            grab_focus: true,
            changed: false,
        }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Zooms about the middle of the screen.
    pub fn zoom_to(&mut self, zoom: Zoom) {
        self.zoom = zoom.from(self.zoom, &PLAN_ZOOM);
        self.grab_focus = true;
    }

    /// Called whenever the plan comes into view. A new one starts with the
    /// title in the middle.
    pub fn open(&mut self, project: &mut Project) {
        self.fit = true;
        self.grab_focus = true;
        if project.plan.cards.is_empty() {
            project.plan.add(project.meta.display_title(), (0.0, 0.0));
        }
        // With a card chosen, its + shows what to do next.
        if self.chosen.is_none() {
            self.chosen = project.plan.cards.first().map(|c| Chosen::Card(c.id));
        }
    }

    pub fn take_keyboard(&mut self) {
        self.grab_focus = true;
    }

    /// Finishes the card being typed. An empty one is as if never made.
    pub fn finish_typing(&mut self, plan: &mut Plan) {
        let Some(typing) = self.typing.take() else { return };
        self.grab_focus = true;
        let blank = plan.card(typing.id).is_none_or(|c| c.text.trim().is_empty());
        if blank {
            *plan = typing.before;
            self.changed = true;
        } else if *plan != typing.before {
            self.undo.push(typing.before);
            self.redo.clear();
        }
        self.drop_stale_choice(plan);
    }

    fn drop_stale_choice(&mut self, plan: &Plan) {
        let exists = match self.chosen {
            Some(Chosen::Card(id)) => plan.card(id).is_some(),
            Some(Chosen::Line(a, b)) => plan.links.contains(&(a, b)),
            None => true,
        };
        if !exists {
            self.chosen = None;
        }
    }

    /// Call before changing the plan, so that it can be undone.
    fn remember(&mut self, plan: &Plan) {
        self.undo.push(plan.clone());
        self.redo.clear();
        self.changed = true;
    }

    fn go_back(&mut self, plan: &mut Plan, forward: bool) {
        let (from, to) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(other) = from.pop() {
            to.push(std::mem::replace(plan, other));
            self.changed = true;
            self.drop_stale_choice(plan);
        }
    }

    fn type_on(&mut self, id: u32, before: Plan) {
        self.chosen = Some(Chosen::Card(id));
        self.reveal = Some(id);
        self.typing = Some(Typing { id, before, begun: false });
    }

    /// Draws everything. Returns what the window should do, and whether the
    /// plan has changed.
    pub fn show(&mut self, ui: &mut Ui, project: &mut Project, p: &Palette) -> (Vec<Ask>, bool) {
        let mut asks = Vec::new();
        let mut acts = Vec::new();
        self.toolbar(ui, project, p, &mut acts, &mut asks);
        let area = ui.available_rect_before_wrap();
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area));
        ui.set_clip_rect(area.intersect(ui.clip_rect()));
        self.surface(&mut ui, area, project, p, &mut acts);
        for act in acts {
            self.act(act, area, project, &mut asks);
        }
        (asks, std::mem::take(&mut self.changed))
    }

    fn toolbar(
        &mut self,
        ui: &mut Ui,
        project: &mut Project,
        p: &Palette,
        acts: &mut Vec<Act>,
        asks: &mut Vec<Ask>,
    ) {
        Frame::new().inner_margin(Margin::symmetric(14, 4)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let idea = ui.button("+  Idea");
                if idea.on_hover_text("Or double-click anywhere on the plan").clicked() {
                    acts.push(Act::AddAt(None));
                }
                quiet_menu(ui, "+  From notes", |ui| {
                    if project.notes.is_empty() {
                        ui.set_width(220.0);
                        ui.weak("Characters, places and notes from the sidebar can be put here.");
                    }
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for kind in NoteKind::ALL {
                            let of_kind = project.notes.iter().enumerate();
                            for (i, (at, note)) in
                                of_kind.filter(|(_, n)| n.kind == kind).enumerate()
                            {
                                if i == 0 {
                                    ui.weak(kind.label());
                                }
                                if ui.button(named(&note.title)).clicked() {
                                    acts.push(Act::Place(at));
                                    ui.close();
                                }
                            }
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary(ui, p, "Back to writing").clicked() {
                        asks.push(Ask::Leave);
                    }
                    if quiet(ui, "Show all").on_hover_text("Ctrl+0").clicked() {
                        self.fit = true;
                    }
                    let undo = egui::Button::new("Undo").frame_when_inactive(false);
                    let can = self.typing.is_none() && !self.undo.is_empty();
                    if ui.add_enabled(can, undo).on_hover_text("Ctrl+Z").clicked() {
                        self.go_back(&mut project.plan, false);
                    }
                });
            });
        });
    }

    fn to_screen(&self, area: Rect, x: f32, y: f32) -> Pos2 {
        area.center() + (vec2(x, y) - self.centre) * self.zoom
    }

    fn to_plan(&self, area: Rect, at: Pos2) -> (f32, f32) {
        let v = (at - area.center()) / self.zoom + self.centre;
        (v.x, v.y)
    }

    /// Lays out one card around its middle.
    fn face(&self, ui: &Ui, area: Rect, project: &Project, card: &Card, p: &Palette) -> Face {
        let note = card.note.as_deref().and_then(|key| project.note_called(key));
        let note = note.map(|at| &project.notes[at]);
        let name = named(note.map_or(&card.text, |n| &n.title)).to_owned();
        let typing = self.typing.as_ref().is_some_and(|t| t.id == card.id);
        let z = self.zoom;
        let text = if typing { &card.text } else { &name };
        let galley = ui.painter().layout(text.clone(), serif(TEXT_SIZE * z), p.ink, TEXT_WIDTH * z);
        let mut inner = galley.size();
        if typing {
            inner.x = TEXT_WIDTH * z;
        }
        if note.is_some() {
            inner.y += 14.0 * z;
        }
        let size = (inner + 2.0 * PADDING * z).max(SMALLEST * z);
        let rect = Rect::from_center_size(self.to_screen(area, card.x, card.y), size);
        Face { id: card.id, rect, galley, kind: note.map(|n| n.kind), name }
    }

    fn surface(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        project: &mut Project,
        p: &Palette,
        acts: &mut Vec<Act>,
    ) {
        let id = surface();
        let ground = ui.interact(area, id, Sense::click_and_drag());
        ground.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Plan"));
        self.keyboard(ui, project, acts);
        self.look_around(ui, area, &ground, project, p);

        let mut faces: Vec<Face> =
            project.plan.cards.iter().map(|c| self.face(ui, area, project, c, p)).collect();
        if let Some(face) = self.reveal.take().and_then(|id| faces.iter().find(|f| f.id == id)) {
            // A new card must be on the screen, with room for its buttons.
            let view = area.shrink(16.0);
            let want = face.rect.expand2(vec2(2.0 * HANDLE, 40.0));
            let shift =
                (view.min - want.min).max(Vec2::ZERO) + (view.max - want.max).min(Vec2::ZERO);
            if shift != Vec2::ZERO {
                self.centre -= shift / self.zoom;
                faces =
                    project.plan.cards.iter().map(|c| self.face(ui, area, project, c, p)).collect();
            }
        }
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|at| area.contains(*at));
        let under = pointer.and_then(|at| faces.iter().rev().find(|f| f.rect.contains(at)));
        let under = under.map(|f| f.id);

        self.lines(ui, &ground, &faces, &project.plan, p, acts);
        let pulling = self.pulling;
        if let (Some(from), Some(at)) = (pulling, pointer)
            && let Some(face) = faces.iter().find(|f| f.id == from)
        {
            line(ui, face.rect.center(), at, Stroke::new(2.0, p.accent));
        }
        for face in &faces {
            let target = pulling.is_some_and(|from| from != face.id) && under == Some(face.id);
            self.card(ui, face, project, target, p, acts);
        }
        // The + belongs to the card under the pointer, or else the chosen one.
        let near = |f: &&Face| pointer.is_some_and(|at| f.rect.expand(2.0 * HANDLE).contains(at));
        let chosen = self.chosen;
        let hovered = faces.iter().rev().find(near);
        for face in &faces {
            let shown = pulling == Some(face.id)
                || (pulling.is_none()
                    && (chosen == Some(Chosen::Card(face.id))
                        || hovered.is_some_and(|h| h.id == face.id)));
            let typing = self.typing.as_ref().is_some_and(|t| t.id == face.id);
            if shown && !typing {
                self.handle(ui, face, under, p, acts);
            }
        }
        if pulling.is_none() && self.typing.is_none() {
            self.choices(ui, &faces, &project.plan, p, acts);
        }

        if project.plan.cards.len() == 1 && self.typing.is_none() {
            let at = pos2(area.center().x, area.bottom() - 42.0);
            let hint = "Press + on the card to add an idea that belongs to it.\n\
                        Drag the + to another card to join the two.";
            let galley =
                ui.painter().layout(hint.into(), FontId::proportional(13.5), p.faint, 420.0);
            ui.painter().galley(at - vec2(galley.size().x / 2.0, galley.size().y), galley, p.faint);
        }
        if ground.double_clicked()
            && let Some(at) = pointer
        {
            acts.push(Act::AddAt(Some(at)));
        } else if ground.clicked() && !acts.iter().any(|a| matches!(a, Act::Choose(_))) {
            acts.push(Act::Choose(None));
        }
    }

    fn keyboard(&mut self, ui: &Ui, project: &mut Project, acts: &mut Vec<Act>) {
        let id = surface();
        let free = ui.memory(|m| m.allows_interaction(ui.layer_id()));
        if self.grab_focus && self.typing.is_none() && free {
            ui.memory_mut(|m| m.request_focus(id));
            self.grab_focus = !ui.memory(|m| m.has_focus(id));
        }
        if self.typing.is_some() || !ui.memory(|m| m.has_focus(id)) {
            return;
        }
        ui.memory_mut(|m| {
            let keys = EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            m.set_focus_lock_filter(id, keys);
        });
        let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
        let redo = Modifiers::COMMAND | Modifiers::SHIFT;
        if pressed(redo, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
            self.go_back(&mut project.plan, true);
        }
        if pressed(Modifiers::COMMAND, Key::Z) {
            self.go_back(&mut project.plan, false);
        }
        if pressed(Modifiers::COMMAND, Key::Num0) {
            self.fit = true;
        }
        if pressed(Modifiers::COMMAND, Key::Plus) || pressed(Modifiers::COMMAND, Key::Equals) {
            self.zoom_to(Zoom::In);
        }
        if pressed(Modifiers::COMMAND, Key::Minus) {
            self.zoom_to(Zoom::Out);
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            self.chosen = None;
        }
        let Some(chosen) = self.chosen else { return };
        if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            acts.push(Act::Remove(chosen));
        } else if let Chosen::Card(card) = chosen {
            if pressed(Modifiers::NONE, Key::Tab) {
                acts.push(Act::AddBeside(card));
            } else if pressed(Modifiers::NONE, Key::Enter) {
                acts.push(Act::Open(card));
            }
        }
    }

    /// Moving and zooming the view.
    fn look_around(
        &mut self,
        ui: &Ui,
        area: Rect,
        ground: &Response,
        project: &Project,
        p: &Palette,
    ) {
        if ground.dragged() {
            self.centre -= ground.drag_delta() / self.zoom;
            ui.set_cursor_icon(CursorIcon::Grabbing);
        }
        if let Some(at) = ui.input(|i| i.pointer.hover_pos())
            && ui.ui_contains_pointer()
        {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            self.centre -= scroll / self.zoom;
            if zoom != 1.0 {
                // What is under the pointer stays there.
                let (x, y) = self.to_plan(area, at);
                self.zoom = (self.zoom * zoom).clamp(*PLAN_ZOOM.start(), *PLAN_ZOOM.end());
                self.centre = vec2(x, y) - (at - area.center()) / self.zoom;
            }
        }
        if std::mem::take(&mut self.fit) {
            (self.zoom, self.centre) = (1.0, Vec2::ZERO);
            let whole = project
                .plan
                .cards
                .iter()
                .map(|c| self.face(ui, area, project, c, p).rect)
                .reduce(|a, b| a.union(b));
            if let Some(whole) = whole {
                let room = area.shrink2(vec2(28.0, 44.0)).size().max(vec2(80.0, 80.0));
                let zoom = (room / whole.size()).min_elem().clamp(0.3, 1.0);
                self.centre = whole.center() - area.center();
                self.zoom = zoom;
            }
        }
    }

    fn lines(
        &self,
        ui: &Ui,
        ground: &Response,
        faces: &[Face],
        plan: &Plan,
        p: &Palette,
        acts: &mut Vec<Act>,
    ) {
        let middle = |id| faces.iter().find(|f| f.id == id).map(|f| f.rect.center());
        let over_ground = ground.hover_pos();
        for &(a, b) in &plan.links {
            let (Some(from), Some(to)) = (middle(a), middle(b)) else { continue };
            let on = self.chosen == Some(Chosen::Line(a, b));
            let hit = over_ground.is_some_and(|at| {
                let points = curve(from, to);
                points.windows(2).any(|w| distance(at, w[0], w[1]) < 7.0)
            });
            if hit {
                ui.set_cursor_icon(CursorIcon::PointingHand);
                if ground.clicked() {
                    acts.push(Act::Choose(Some(Chosen::Line(a, b))));
                }
            }
            let quiet = p.desk.lerp_to_gamma(p.faint, 0.6);
            let stroke =
                if on || hit { Stroke::new(2.5, p.accent) } else { Stroke::new(1.5, quiet) };
            line(ui, from, to, stroke);
        }
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        face: &Face,
        project: &mut Project,
        target: bool,
        p: &Palette,
        acts: &mut Vec<Act>,
    ) {
        let z = self.zoom;
        let chosen = self.chosen == Some(Chosen::Card(face.id));
        let typing = self.typing.as_ref().is_some_and(|t| t.id == face.id);
        let id = surface().with(face.id);
        let response = ui.interact(face.rect, id, Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &face.name));

        let round = CornerRadius::same((8.0 * z).clamp(3.0, 20.0) as u8);
        let edge = match (chosen || target, response.hovered()) {
            (true, _) => Stroke::new(2.0, p.accent),
            (_, true) => Stroke::new(1.0, p.faint),
            _ => Stroke::new(1.0, p.line),
        };
        let fill = if target { p.selection } else { p.page };
        ui.painter().rect(face.rect, round, fill, edge, StrokeKind::Inside);
        let mut inner = face.rect.shrink2(PADDING * z);
        if let Some(kind) = face.kind {
            // A binding, as on the projects, marks what comes from the notes.
            let colour = if kind == NoteKind::Character { p.accent } else { p.grammar };
            let spine = Rect::from_min_max(
                face.rect.min,
                pos2(face.rect.left() + 5.0 * z, face.rect.bottom()),
            );
            let corners = CornerRadius { ne: 0, se: 0, ..round };
            ui.painter().rect_filled(spine, corners, colour);
            let small = FontId::proportional(11.0 * z);
            let label = kind.singular();
            ui.painter().text(inner.min, Align2::LEFT_TOP, label, small, p.faint);
            inner.min.y += 14.0 * z;
        }
        if typing {
            self.type_card(ui, face.id, inner, &mut project.plan, p, acts);
            return;
        }
        let at = pos2(inner.left(), inner.center().y - face.galley.size().y / 2.0);
        ui.painter().galley(at, face.galley.clone(), p.ink);

        if response.drag_started() {
            self.remember(&project.plan);
            self.chosen = Some(Chosen::Card(face.id));
        }
        if response.dragged()
            && let Some(card) = project.plan.card_mut(face.id)
        {
            let by = response.drag_delta() / z;
            (card.x, card.y) = (card.x + by.x, card.y + by.y);
            self.changed = true;
        }
        if response.drag_stopped()
            && let Some(card) = project.plan.card_mut(face.id)
        {
            (card.x, card.y) = (card.x.round(), card.y.round());
        }
        if response.double_clicked() {
            acts.push(Act::Open(face.id));
        } else if response.clicked() {
            acts.push(Act::Choose(Some(Chosen::Card(face.id))));
        }
        response.context_menu(|ui| {
            if ui.button(open_label(face)).clicked() {
                acts.push(Act::Open(face.id));
            }
            if ui.button("Add a joined idea").clicked() {
                acts.push(Act::AddBeside(face.id));
            }
            ui.separator();
            if ui.button("Remove").clicked() {
                acts.push(Act::Remove(Chosen::Card(face.id)));
            }
        });
    }

    fn type_card(
        &mut self,
        ui: &mut Ui,
        id: u32,
        inner: Rect,
        plan: &mut Plan,
        p: &Palette,
        acts: &mut Vec<Act>,
    ) {
        let (Some(typing), Some(card)) = (&mut self.typing, plan.card_mut(id)) else { return };
        // Enter finishes; Shift+Enter starts a new line.
        let new_line = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);
        let edit = egui::TextEdit::multiline(&mut card.text)
            .id(surface().with(("words", id)))
            .font(serif(TEXT_SIZE * self.zoom))
            .text_color(p.ink)
            .hint_text("Type an idea")
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .desired_rows(1)
            .desired_width(inner.width())
            .return_key(new_line);
        let response = ui.place(inner, edit);
        self.changed |= response.changed();
        // Unlike `Response::has_focus`, this stays true while the writer is
        // in another window, so the card is still open when they return.
        let focused = ui.memory(|m| m.has_focus(response.id));
        if !typing.begun {
            // Keep asking until the keyboard is ours.
            typing.begun = focused;
            response.request_focus();
            ui.request_repaint();
            return;
        }
        let (enter, tab) = ui
            .input(|i| (i.key_pressed(Key::Enter) && !i.modifiers.shift, i.key_pressed(Key::Tab)));
        if enter || !focused {
            response.surrender_focus();
            self.finish_typing(plan);
            // Tab carries on to the next idea, unless there was none here.
            if tab && plan.card(id).is_some() {
                acts.push(Act::AddBeside(id));
            }
        }
    }

    /// The + at the side of a card: click for a new idea, drag to join.
    fn handle(
        &mut self,
        ui: &Ui,
        face: &Face,
        under: Option<u32>,
        p: &Palette,
        acts: &mut Vec<Act>,
    ) {
        // Mostly outside, clear of the words.
        let at = pos2(face.rect.right() + 0.6 * HANDLE, face.rect.center().y);
        let rect = Rect::from_center_size(at, Vec2::splat(2.0 * HANDLE + 4.0));
        let id = surface().with(("join", face.id));
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let name = format!("Add to {}", face.name);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let ink = if p.dark { p.desk } else { egui::Color32::WHITE };
        let radius = if response.hovered() { HANDLE + 1.5 } else { HANDLE };
        ui.painter().circle(at, radius, p.accent, Stroke::new(2.0, p.desk));
        for arm in [vec2(4.5, 0.0), vec2(0.0, 4.5)] {
            ui.painter().line_segment([at - arm, at + arm], Stroke::new(1.8, ink));
        }
        if response.drag_started() {
            self.pulling = Some(face.id);
        }
        if response.drag_stopped() {
            self.pulling = None;
            match (under, response.interact_pointer_pos()) {
                (Some(to), _) if to != face.id => acts.push(Act::Join(face.id, to)),
                (None, Some(to)) => acts.push(Act::AddJoined(face.id, to)),
                _ => {}
            }
        } else if response.clicked() {
            acts.push(Act::AddBeside(face.id));
        }
        response.on_hover_text("Click to add an idea. Drag to another card to join them.");
    }

    /// What can be done with the chosen card or line, right beside it.
    fn choices(&self, ui: &mut Ui, faces: &[Face], plan: &Plan, p: &Palette, acts: &mut Vec<Act>) {
        let find = |id| faces.iter().find(|f| f.id == id);
        let at = match self.chosen {
            Some(Chosen::Card(id)) => find(id).map(|f| f.rect.center_bottom() + vec2(0.0, 22.0)),
            Some(Chosen::Line(a, b)) if plan.links.contains(&(a, b)) => {
                find(a).zip(find(b)).map(|(a, b)| a.rect.center().lerp(b.rect.center(), 0.5))
            }
            _ => None,
        };
        let (Some(at), Some(chosen)) = (at, self.chosen) else { return };
        let label = match chosen {
            Chosen::Card(id) => find(id).map(open_label),
            Chosen::Line(..) => None,
        };
        let width = if label == Some("Open note") { 160.0 } else { 120.0 };
        let rect = Rect::from_center_size(at, vec2(width, 28.0));
        // Clicks between the buttons must not reach the plan.
        ui.interact(rect, surface().with("choices"), Sense::click());
        ui.painter().rect(rect, 6.0, p.page, Stroke::new(1.0, p.line), StrokeKind::Outside);
        let layout =
            egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            match (chosen, label) {
                (Chosen::Card(id), Some(label)) => {
                    if quiet(ui, label).clicked() {
                        acts.push(Act::Open(id));
                    }
                    if quiet(ui, "Remove").clicked() {
                        acts.push(Act::Remove(chosen));
                    }
                }
                _ => {
                    if quiet(ui, "Remove line").clicked() {
                        acts.push(Act::Remove(chosen));
                    }
                }
            }
        });
    }

    fn act(&mut self, act: Act, area: Rect, project: &mut Project, asks: &mut Vec<Ask>) {
        // Anything else ends the typing first.
        self.finish_typing(&mut project.plan);
        self.grab_focus = true;
        let before = project.plan.clone();
        match act {
            Act::Choose(chosen) => self.chosen = chosen,
            Act::Open(id) => {
                let key = project.plan.card(id).and_then(|c| c.note.clone());
                match key.and_then(|key| project.note_called(&key)) {
                    Some(note) => {
                        self.chosen = Some(Chosen::Card(id));
                        self.grab_focus = false;
                        asks.push(Ask::OpenNote(note));
                    }
                    None => self.type_on(id, before),
                }
            }
            Act::AddAt(at) => {
                let at = match at {
                    Some(at) => self.to_plan(area, at),
                    None => project.plan.place_near(self.centre.x, self.centre.y),
                };
                self.changed = true;
                let id = project.plan.add("", at);
                self.type_on(id, before);
            }
            Act::AddBeside(from) => {
                let at = project.plan.place_beside(from);
                self.changed = true;
                let id = project.plan.add("", at);
                project.plan.join(from, id);
                self.type_on(id, before);
            }
            Act::AddJoined(from, to) => {
                self.changed = true;
                let id = project.plan.add("", self.to_plan(area, to));
                project.plan.join(from, id);
                self.type_on(id, before);
            }
            Act::Join(a, b) => {
                self.remember(&before);
                project.plan.join(a, b);
            }
            Act::Remove(chosen) => {
                self.remember(&before);
                match chosen {
                    Chosen::Card(id) => project.plan.remove(id),
                    Chosen::Line(a, b) => project.plan.part(a, b),
                }
                self.chosen = None;
            }
            Act::Place(note) => {
                let key = project.note_key(note);
                let there = project.plan.cards.iter().find(|c| c.note.as_ref() == Some(&key));
                // Each note has one place on the plan.
                let id = match there {
                    Some(card) => card.id,
                    None => {
                        self.remember(&before);
                        let at = project.plan.place_near(self.centre.x, self.centre.y);
                        let title = project.notes[note].title.clone();
                        let id = project.plan.add(&title, at);
                        if let Some(card) = project.plan.card_mut(id) {
                            card.note = Some(key);
                        }
                        id
                    }
                };
                self.chosen = Some(Chosen::Card(id));
                self.reveal = Some(id);
            }
        }
    }
}

fn named(text: &str) -> &str {
    if text.trim().is_empty() { "Untitled" } else { text }
}

fn open_label(face: &Face) -> &'static str {
    if face.kind.is_some() { "Open note" } else { "Edit" }
}

/// Lines leave and arrive sideways, like branches.
fn curve(from: Pos2, to: Pos2) -> Vec<Pos2> {
    let bend = vec2((to.x - from.x) / 2.0, 0.0);
    let (b, c) = (from + bend, to - bend);
    (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let (ab, bc, cd) = (from.lerp(b, t), b.lerp(c, t), c.lerp(to, t));
            ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
        })
        .collect()
}

fn line(ui: &Ui, from: Pos2, to: Pos2, stroke: Stroke) {
    ui.painter().add(Shape::line(curve(from, to), stroke));
}

fn distance(at: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let length = along.length_sq();
    let t = if length > 0.0 { ((at - a).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
    at.distance(a + along * t)
}
