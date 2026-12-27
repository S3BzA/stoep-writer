//! Small pieces shared by several screens.

use eframe::egui::{self, Align, Color32, Context, Id, Layout, Response, RichText, Ui, vec2};

use crate::theme::{Palette, serif};

/// 12 345, the South African way: a space between thousands.
pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", number(n), if n == 1 { one } else { many })
}

/// A button without a border, for quiet corners of the window.
pub fn quiet(ui: &mut Ui, text: impl Into<RichText>) -> Response {
    ui.add(egui::Button::new(text.into()).frame_when_inactive(false))
}

/// The same, opening a menu.
pub fn quiet_menu(ui: &mut Ui, text: impl Into<RichText>, menu: impl FnOnce(&mut Ui)) -> Response {
    let button = egui::Button::new(text.into()).frame_when_inactive(false);
    egui::containers::menu::MenuButton::from_button(button).ui(ui, menu).0
}

/// An entry in the sidebar: one line across its full width.
pub fn entry(text: impl Into<RichText>, on: bool, width: f32) -> egui::Button<'static> {
    egui::Button::new((text.into(), egui::Atom::grow()))
        .selected(on)
        .frame_when_inactive(on)
        .truncate()
        .min_size(vec2(width, 0.0))
}

/// The one button on a screen that matters most.
pub fn primary(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    let ink = if p.dark { p.desk } else { Color32::WHITE };
    ui.add(egui::Button::new(RichText::new(text).color(ink).strong()).fill(p.accent))
}

pub fn title(text: &str, size: f32) -> RichText {
    RichText::new(text).font(serif(size))
}

/// A centred dialog. Returns true when the writer clicks away or presses Esc.
pub fn dialog(
    ctx: &Context,
    id: &str,
    heading: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    egui::Modal::new(Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(70))
        .frame(egui::Frame::popup(&ctx.global_style()).inner_margin(22))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.label(title(heading, 24.0));
            ui.add_space(10.0);
            body(ui);
        })
        .should_close()
}

/// A row with a label on the left and a control on the right.
pub fn row<R>(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), control).inner
    })
    .inner
}

/// A labelled single-line field across the full width.
pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> Response {
    let name = ui.weak(label);
    let hint = hint.to_owned();
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .margin(vec2(8.0, 6.0))
            .desired_width(f32::INFINITY),
    )
    .labelled_by(name.id)
}

/// Tells screen readers what a field without a visible label is for.
pub fn name_field(field: &Response, name: &str, value: &str) {
    field.widget_info(|| egui::WidgetInfo {
        label: Some(name.to_owned()),
        ..egui::WidgetInfo::text_edit(true, value, value, "")
    });
}

/// Lets the writer pick one of a few options side by side.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    for (option, label) in options {
        if ui.selectable_label(*value == *option, *label).clicked() && *value != *option {
            *value = *option;
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_spaced() {
        assert_eq!(number(0), "0");
        assert_eq!(number(999), "999");
        assert_eq!(number(1234567), "1\u{a0}234\u{a0}567");
        assert_eq!(count(1, "word", "words"), "1 word");
    }
}
