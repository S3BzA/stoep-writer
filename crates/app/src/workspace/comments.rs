//! Comments: what the writer wants to come back to, beside the words it is
//! about, in a list to search and tick off, and among the notes.

use eframe::egui::{
    self, Align, Align2, Button, Context, CornerRadius, Frame, Id, Key, Label, Layout, Margin,
    Modifiers, RichText, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2,
};
use stoep_core::comments::Comment;
use stoep_core::project::NoteKind;

use super::{Showing, Tab, Workspace};
use crate::app::Common;
use crate::canvas::Remark;
use crate::widgets::{count, name_field, primary, quiet, quiet_menu};

/// The comment that is open beside the page.
pub(super) struct Open {
    pub id: u32,
    /// Just made, so it can still be called off.
    fresh: bool,
    grab_focus: bool,
}

/// What was asked for inside the list or the box.
enum Go {
    To(u32),
    Note(usize),
}

impl Workspace {
    /// Comments in the order of the text.
    fn comments_in_order(&self, done: bool) -> Vec<&Comment> {
        let mut all: Vec<&Comment> =
            self.project.comments.iter().filter(|c| c.done == done).collect();
        all.sort_by_key(|c| self.editor.mark(c.id).map(|m| (m.start, m.end)));
        all
    }

    /// What the page shows: everything still to do, and what is open.
    pub(super) fn remarks(&self) -> Vec<Remark> {
        let open = self.comment.as_ref().map(|c| c.id);
        self.project
            .comments
            .iter()
            .filter(|c| !c.done || open == Some(c.id))
            .filter_map(|c| {
                let mark = *self.editor.mark(c.id)?;
                Some(Remark { mark, text: c.text.clone(), open: open == Some(c.id) })
            })
            .collect()
    }

    fn comments_changed(&mut self, ctx: &Context) {
        self.comments_edited_at = Some(ctx.input(|i| i.time));
    }

    /// Starts a comment on the selected words.
    pub(super) fn add_comment(&mut self, ctx: &Context, common: &mut Common) {
        self.turn_to(Showing::Page);
        self.close_comment(ctx);
        let Some(id) = self.editor.add_mark() else {
            return common.say("Select some words first, then add a comment to them.");
        };
        self.project.comments.push(Comment::new(id));
        self.comment = Some(Open { id, fresh: true, grab_focus: true });
        self.canvas.look();
    }

    pub(super) fn open_comment(&mut self, ctx: &Context, id: u32) {
        if self.comment.as_ref().is_none_or(|c| c.id != id) {
            self.close_comment(ctx);
            self.comment = Some(Open { id, fresh: false, grab_focus: false });
        }
    }

    /// Goes to the words a comment is about, and opens it there.
    pub(super) fn go_to_comment(&mut self, ctx: &Context, id: u32) {
        let Some(mark) = self.editor.mark(id).copied() else { return };
        self.turn_to(Showing::Page);
        self.open_comment(ctx, id);
        self.editor.move_to(mark.start, false);
        self.canvas.reveal(true);
    }

    /// The next thing to do after the open comment or the cursor, or the one
    /// before it.
    pub(super) fn step_comments(&mut self, ctx: &Context, back: bool, common: &mut Common) {
        let all: Vec<u32> = self.comments_in_order(false).iter().map(|c| c.id).collect();
        if all.is_empty() {
            return common.say("There are no comments to come back to.");
        }
        let n = all.len();
        let open = self.comment.as_ref().and_then(|open| all.iter().position(|id| *id == open.id));
        let here = self.editor.sel.head;
        let start = |id: &u32| self.editor.mark(*id).map(|m| m.start);
        let at = match (open, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => all.iter().position(|id| start(id) >= Some(here)).unwrap_or(0),
            (None, true) => all.iter().rposition(|id| start(id) < Some(here)).unwrap_or(n - 1),
        };
        self.go_to_comment(ctx, all[at]);
    }

    /// Puts the box away. A comment that says nothing goes with it.
    pub(super) fn close_comment(&mut self, ctx: &Context) {
        let Some(open) = self.comment.take() else { return };
        if self.project.comments.iter().any(|c| c.id == open.id && c.is_blank()) {
            self.remove_comment(ctx, open.id);
        }
    }

    fn remove_comment(&mut self, ctx: &Context, id: u32) {
        self.project.comments.retain(|c| c.id != id);
        self.editor.remove_mark(id);
        self.comments_changed(ctx);
    }

    fn tick(&mut self, ctx: &Context, id: u32, done: bool) {
        if let Some(comment) = self.project.comments.iter_mut().find(|c| c.id == id) {
            comment.done = done;
            self.comments_changed(ctx);
        }
    }

    pub(super) fn open_note(&mut self, ctx: &Context, at: usize, common: &mut Common) {
        match self.save_open_note() {
            Ok(()) => {
                self.note = Some(at);
                // Notes are not shown in focus mode.
                common.set_focus(ctx, false);
            }
            Err(e) => common.fail(format!("Not saved: {e:#}")),
        }
    }

    fn note_name(&self, at: usize) -> String {
        let title = self.project.notes[at].title.trim();
        if title.is_empty() { "Untitled".to_owned() } else { title.to_owned() }
    }

    /// The notes a comment links to that still exist, with their names.
    fn linked(&self, comment: &Comment) -> Vec<(usize, String)> {
        let found = comment.notes.iter().filter_map(|key| self.project.note_called(key));
        found.map(|at| (at, self.note_name(at))).collect()
    }

    fn obey(&mut self, ctx: &Context, go: Option<Go>, common: &mut Common) {
        match go {
            Some(Go::To(id)) => self.go_to_comment(ctx, id),
            Some(Go::Note(at)) => self.open_note(ctx, at, common),
            None => {}
        }
    }

    // ---- Beside the page --------------------------------------------------

    pub(super) fn comment_box(&mut self, ctx: &Context, common: &mut Common) {
        let Some(open) = &self.comment else { return };
        let (id, fresh, grab_focus) = (open.id, open.fresh, open.grab_focus);
        let Some((words, page)) = self.canvas.open_at else { return };
        let Some(i) = self.project.comments.iter().position(|c| c.id == id) else {
            self.comment = None;
            return;
        };
        let p = common.palette;
        let all: Vec<u32> = self.comments_in_order(false).iter().map(|c| c.id).collect();
        let place = all.iter().position(|other| *other == id);
        let linked = self.linked(&self.project.comments[i]);
        let gone = self.editor.mark(id).is_some_and(|m| m.is_empty());
        let mut comment = self.project.comments[i].clone();
        let before = comment.clone();
        let (mut close, mut delete, mut has_focus) = (false, false, false);
        let mut step = None;
        let mut go = None;

        // Below the words, or above them where there is no room.
        let below = words.bottom() + 220.0 < page.bottom() || words.top() - 220.0 < page.top();
        let (pivot, at) = if below {
            (Align2::LEFT_TOP, words.left_bottom() + vec2(-8.0, 6.0))
        } else {
            (Align2::LEFT_BOTTOM, words.left_top() + vec2(-8.0, -6.0))
        };
        egui::Area::new(Id::unique(("comment", id)))
            .order(egui::Order::Middle)
            .pivot(pivot)
            .fixed_pos(at)
            .constrain_to(page.shrink(6.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.horizontal(|ui| {
                        ui.weak(match place {
                            _ if fresh => "New comment".to_owned(),
                            Some(n) => format!("Comment {} of {}", n + 1, all.len()),
                            None => "Done".to_owned(),
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if fresh || all.len() < 2 {
                                return;
                            }
                            for (text, name, tip, back) in [
                                ("›", "Next comment", "Next (F4)", false),
                                ("‹", "Previous comment", "Previous (Shift+F4)", true),
                            ] {
                                let button = quiet(ui, text).on_hover_text(tip);
                                button
                                    .widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                                if button.clicked() {
                                    step = Some(back);
                                }
                            }
                        });
                    });
                    let field = ui.add(
                        egui::TextEdit::multiline(&mut comment.text)
                            .id(Id::unique("comment-text"))
                            .hint_text("What do you want to come back to?")
                            .margin(vec2(8.0, 6.0))
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                    );
                    name_field(&field, "Comment", &comment.text);
                    if grab_focus {
                        field.request_focus();
                    }
                    has_focus = ui.memory(|m| m.has_focus(field.id));
                    close |=
                        has_focus && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
                    if gone {
                        let was = format!("The words have been deleted: “{}”", comment.quote);
                        ui.add(Label::new(RichText::new(was).small().weak()).wrap());
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (at, name) in &linked {
                            let link = Button::new(RichText::new(name).color(p.accent)).small();
                            if ui.add(link).on_hover_text("Open this note").clicked() {
                                go = Some(Go::Note(*at));
                            }
                            let key = self.project.note_key(*at);
                            let unlink = ui.add(Button::new("×").small().frame(false));
                            unlink.widget_info(|| {
                                WidgetInfo::labeled(Role::Button, true, format!("Unlink {name}"))
                            });
                            if unlink.on_hover_text("Unlink").clicked() {
                                comment.notes.retain(|k| *k != key);
                            }
                        }
                        let label = RichText::new("+  Link a note").size(12.5).color(p.accent);
                        quiet_menu(ui, label, |ui| {
                            if let Some(key) = self.pick_note(ui, &comment.notes) {
                                comment.notes.push(key);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        close |= primary(ui, &p, "Save").clicked();
                        if fresh {
                            delete = quiet(ui, "Cancel").clicked();
                            return;
                        }
                        let tick = if comment.done { "Not done yet" } else { "Mark as done" };
                        if ui.button(tick).clicked() {
                            comment.done = !comment.done;
                            close |= comment.done;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            delete = quiet(ui, "Delete").clicked();
                        });
                    });
                });
            });

        if let Some(open) = &mut self.comment
            && has_focus
        {
            open.grab_focus = false;
        }
        if comment != before {
            self.project.comments[i] = comment;
            self.comments_changed(ctx);
        }
        if delete {
            self.comment = None;
            self.remove_comment(ctx, id);
            self.canvas.reveal(false);
        } else if close {
            self.close_comment(ctx);
            self.canvas.reveal(false);
        } else if let Some(back) = step {
            self.step_comments(ctx, back, common);
        }
        self.obey(ctx, go, common);
    }

    /// A menu of every note that is not linked yet.
    fn pick_note(&self, ui: &mut Ui, linked: &[String]) -> Option<String> {
        let mut picked = None;
        ui.set_min_width(170.0);
        if self.project.notes.is_empty() {
            ui.weak("Add characters, places and notes in the sidebar first.");
        }
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for kind in NoteKind::ALL {
                let of_kind = (0..self.project.notes.len())
                    .filter(|at| self.project.notes[*at].kind == kind)
                    .map(|at| (at, self.project.note_key(at)))
                    .filter(|(_, key)| !linked.contains(key));
                for (n, (at, key)) in of_kind.enumerate() {
                    if n == 0 {
                        ui.label(RichText::new(kind.label()).small().weak());
                    }
                    if ui.button(self.note_name(at)).clicked() {
                        picked = Some(key);
                        ui.close();
                    }
                }
            }
        });
        picked
    }

    // ---- The list ---------------------------------------------------------

    pub(super) fn comments_list(&mut self, ui: &mut Ui, common: &mut Common) {
        let p = common.palette;
        let ctx = ui.ctx().clone();
        let add = quiet(ui, RichText::new("+  Add a comment").color(p.accent));
        if add.on_hover_text("About the words you have selected (Ctrl+M)").clicked() {
            self.add_comment(&ctx, common);
        }
        if self.project.comments.iter().all(Comment::is_blank) {
            ui.add_space(4.0);
            let hint = "Select some words on the page and leave yourself a comment about them, \
                        such as “Make this less wordy”. Only you see comments. They are never \
                        printed or exported.";
            ui.add(Label::new(RichText::new(hint).weak()).wrap());
            return;
        }
        ui.add_space(2.0);
        let search = egui::TextEdit::singleline(&mut self.comment_search)
            .hint_text("Find a comment")
            .margin(vec2(8.0, 5.0))
            .desired_width(f32::INFINITY);
        let search = ui.add(search);
        name_field(&search, "Find a comment", &self.comment_search);
        ui.add_space(4.0);

        let wanted = self.comment_search.trim().to_lowercase();
        let matches = |c: &&Comment| {
            [&c.text, &c.quote].iter().any(|t| t.to_lowercase().contains(&wanted))
                || self.linked(c).iter().any(|(_, name)| name.to_lowercase().contains(&wanted))
        };
        let [todo, done] = [false, true].map(|done| {
            let all = self.comments_in_order(done).into_iter();
            all.filter(|c| !c.is_blank()).filter(matches).cloned().collect::<Vec<Comment>>()
        });
        let mut go = None;
        let mut ticked = None;
        if todo.is_empty() && done.is_empty() {
            ui.weak("No comment says that.");
        } else if todo.is_empty() && wanted.is_empty() {
            ui.weak("Nothing left to do.");
        } else if !todo.is_empty() {
            ui.weak(format!("{} to come back to", count(todo.len(), "comment", "comments")));
        }
        for comment in &todo {
            self.card(ui, common, comment, &mut go, &mut ticked);
        }
        if !done.is_empty() {
            ui.add_space(6.0);
            let heading = RichText::new(format!("Done ({})", done.len())).weak();
            // A search looks through these too.
            let open = (!wanted.is_empty()).then_some(true);
            egui::CollapsingHeader::new(heading).id_salt("done").open(open).show_unindented(
                ui,
                |ui| {
                    for comment in &done {
                        self.card(ui, common, comment, &mut go, &mut ticked);
                    }
                },
            );
        }
        if let Some((id, done)) = ticked {
            if done && self.comment.as_ref().is_some_and(|c| c.id == id) {
                self.comment = None;
            }
            self.tick(&ctx, id, done);
        }
        self.obey(&ctx, go, common);
    }

    fn card(
        &self,
        ui: &mut Ui,
        common: &Common,
        comment: &Comment,
        go: &mut Option<Go>,
        ticked: &mut Option<(u32, bool)>,
    ) {
        let p = common.palette;
        let open = self.comment.as_ref().is_some_and(|c| c.id == comment.id);
        let whole = UiBuilder::new().id_salt(("comment", comment.id)).sense(Sense::click());
        let response = ui
            .scope_builder(whole, |ui| {
                let hovered = ui.response().hovered();
                let fill = if hovered && !open { p.hover } else { p.page };
                let edge = if open { p.accent } else { p.line };
                let frame = Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, edge))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 7));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        let mut done = comment.done;
                        let tick = ui.checkbox(&mut done, "");
                        let name = if done { "Mark as not done" } else { "Mark as done" };
                        tick.widget_info(|| {
                            WidgetInfo::selected(Role::CheckBox, true, comment.done, name)
                        });
                        if tick.on_hover_text(name).changed() {
                            *ticked = Some((comment.id, done));
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if !comment.text.trim().is_empty() {
                                let text = RichText::new(comment.text.trim());
                                let text = if comment.done { text.weak() } else { text };
                                ui.add(Label::new(text).wrap());
                            }
                            let gone = self.editor.mark(comment.id).is_none_or(|m| m.is_empty());
                            let quote = RichText::new(format!("“{}”", comment.quote_line()));
                            let quote = quote.size(12.5).color(p.faint);
                            let quote = if gone { quote.strikethrough() } else { quote };
                            ui.add(Label::new(quote).truncate());
                            for (at, name) in self.linked(comment) {
                                let link = RichText::new(name).size(12.5);
                                if ui.link(link).on_hover_text("Open this note").clicked() {
                                    *go = Some(Go::Note(at));
                                }
                            }
                        });
                    });
                });
            })
            .response;
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Button, true, format!("Go to: {}", comment.text.trim()))
        });
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && go.is_none() {
            *go = Some(Go::To(comment.id));
        }
    }

    /// The comments that link to a note, shown with it.
    pub(super) fn comments_about(&mut self, ui: &mut Ui, at: usize, common: &mut Common) {
        let key = self.project.note_key(at);
        let about: Vec<(u32, String)> = self
            .comments_in_order(false)
            .iter()
            .filter(|c| c.notes.contains(&key))
            .map(|c| (c.id, c.text.trim().to_owned()))
            .collect();
        if about.is_empty() {
            return;
        }
        let mut go = None;
        ui.weak("In your comments");
        for (id, text) in about {
            let text = if text.is_empty() { "Untitled".to_owned() } else { text };
            let button = crate::widgets::entry(text, false, ui.available_width());
            if ui.add(button).on_hover_text("Go to the words this is about").clicked() {
                self.tab = Tab::Comments;
                go = Some(Go::To(id));
            }
        }
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        self.obey(&ctx, go, common);
    }
}
