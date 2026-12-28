//! Preferences. Every change shows at once behind the window.

use eframe::egui::{
    self, Align2, Context, CornerRadius, FontId, Id, Margin, RichText, Role, Sense, Slider, Stroke,
    StrokeKind, Ui, WidgetInfo, vec2,
};
use stoep_core::fonts::{BOOK_FONT, SCRIPT_FONT};
use stoep_core::model::Medium;

use crate::app::Common;
use crate::settings::{PAGE_ZOOM, Settings};
use crate::theme::{DarkTone, LightTone, Mode, Tone, serif};
use crate::widgets::{choices, field, quiet, row};

pub fn show(ctx: &Context, common: &mut Common, medium: Option<Medium>) {
    let mut open = true;
    egui::Window::new(RichText::new("Preferences").font(serif(20.0)))
        .id(Id::unique("preferences"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_size([444.0, ctx.content_rect().height() - 170.0])
        .anchor(Align2::RIGHT_TOP, vec2(-24.0, 56.0))
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                // Leaves room for the scroll bar.
                egui::Frame::new().inner_margin(Margin { right: 14, ..Margin::ZERO }).show(
                    ui,
                    |ui| {
                        ui.set_width(430.0);
                        you(ui, &mut common.settings);
                        appearance(ui, common);
                        fonts(ui, common, medium);
                        writing(ui, &mut common.settings);
                        proofing(ui, &mut common.settings);
                        files(ui, common, medium.is_some());
                    },
                );
            });
        });
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !egui::Popup::is_any_open(ctx);
    if !open || escape {
        common.preferences_open = false;
    }
}

fn section(ui: &mut Ui, name: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(name).font(serif(18.0)));
    ui.add_space(2.0);
}

fn you(ui: &mut Ui, settings: &mut Settings) {
    ui.label(RichText::new("You").font(serif(18.0)));
    field(ui, "Your name", &mut settings.author, "Your name");
    let note = "The author of new projects. Those you already have keep the name they were given.";
    ui.add(egui::Label::new(RichText::new(note).small().weak()).wrap());
}

fn appearance(ui: &mut Ui, common: &mut Common) {
    let settings = &mut common.settings;
    let dark = common.palette.dark;
    section(ui, "Appearance");
    row(ui, "Mode", |ui| {
        let options = [Mode::Dark, Mode::Light, Mode::System].map(|m| (m, m.label()));
        choices(ui, &mut settings.mode, &options);
    });
    row(ui, "Background", |ui| {
        let options = [(false, "Solid colour"), (true, "Pattern")];
        choices(ui, &mut settings.pattern, &options);
    });
    ui.add_space(4.0);
    // Choosing a tone always shows it, even from the other mode.
    ui.weak("Light");
    let mut light = tones(ui, &mut settings.light, LightTone::NEUTRALS, !dark);
    ui.add_space(4.0);
    ui.weak("Dark");
    let mut deep = tones(ui, &mut settings.dark, DarkTone::NEUTRALS, dark);
    ui.add_space(4.0);
    ui.weak("Light colours");
    light |= tones(ui, &mut settings.light, LightTone::COLOURS, !dark);
    ui.add_space(4.0);
    ui.weak("Dark colours");
    deep |= tones(ui, &mut settings.dark, DarkTone::COLOURS, dark);
    if light && dark {
        settings.mode = Mode::Light;
    } else if deep && !dark {
        settings.mode = Mode::Dark;
    }
}

/// A little page in each tone. Only the tone in use is marked. Returns true
/// when one is chosen.
fn tones<T: Tone, const N: usize>(ui: &mut Ui, value: &mut T, all: [T; N], in_use: bool) -> bool {
    let mut chosen = false;
    ui.columns_const(|columns: &mut [Ui; N]| {
        for (ui, tone) in columns.iter_mut().zip(all) {
            let p = tone.palette();
            let size = vec2(ui.available_width(), 53.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let on = in_use && *value == tone;
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, tone.label()));
            let accent = ui.visuals().hyperlink_color;
            let edge = if on || response.has_focus() { accent } else { p.line };
            let width = if on { 2.0 } else { 1.0 };
            let painter = ui.painter();
            painter.rect(
                rect,
                CornerRadius::same(8),
                p.page,
                Stroke::new(width, edge),
                StrokeKind::Inside,
            );
            let at = rect.center();
            painter.text(
                at - vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                tone.label(),
                serif(17.0),
                p.ink,
            );
            let small = FontId::proportional(12.0);
            painter.text(at + vec2(0.0, 14.0), Align2::CENTER_CENTER, tone.hint(), small, p.faint);
            if response.clicked() {
                *value = tone;
                chosen = true;
            }
        }
    });
    chosen
}

fn fonts(ui: &mut Ui, common: &mut Common, medium: Option<Medium>) {
    section(ui, "Fonts");
    let families = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_insert_with(Id::unique("families"), || common.fonts.families()).clone()
    });
    for (which, label, usual) in [
        (Medium::Novel, "Books", BOOK_FONT),
        (Medium::Screenplay, "Screenplays", SCRIPT_FONT),
        (Medium::Prose, "Prose", BOOK_FONT),
    ] {
        let mut chosen = common.settings.font(which).0.to_owned();
        let before = chosen.clone();
        let settings = &mut common.settings;
        let size = match which {
            Medium::Novel => &mut settings.book_size,
            Medium::Screenplay => &mut settings.script_size,
            Medium::Prose => &mut settings.prose_size,
        };
        row(ui, label, |ui| {
            ui.add(
                egui::DragValue::new(size)
                    .range(8.0..=24.0)
                    .speed(0.1)
                    .max_decimals(1)
                    .suffix(" pt"),
            );
            font_menu(ui, which, &families, &mut chosen);
        });
        if chosen != before {
            if common.fonts.load(&chosen).is_none() {
                common.fail(format!("{chosen} cannot be used on the page."));
            } else {
                match which {
                    Medium::Novel => common.settings.book_font = chosen.clone(),
                    Medium::Screenplay => common.settings.script_font = chosen.clone(),
                    Medium::Prose => common.settings.prose_font = chosen.clone(),
                }
            }
        }
        let size = common.settings.font(which).1;
        if which == Medium::Screenplay && (chosen != usual || size != 12.0) {
            ui.label(
                RichText::new(
                    "Producers expect 12 point Courier. With other fonts, a page is no longer \
                     about a minute of screen time.",
                )
                .small()
                .weak(),
            );
            if ui.link("Use Courier Prime, 12 pt").clicked() {
                common.settings.script_font = SCRIPT_FONT.into();
                common.settings.script_size = 12.0;
            }
        }
    }
    let settings = &mut common.settings;
    for (which, label, spacing) in [
        (Medium::Novel, "Manuscript line spacing", &mut settings.spacing),
        (Medium::Prose, "Prose line spacing", &mut settings.prose_spacing),
    ] {
        if medium.is_none_or(|m| m == which) {
            row(ui, label, |ui| {
                let options = [(2.0, "Double"), (1.5, "1.5"), (1.15, "Close")];
                choices(ui, spacing, &options);
            });
        }
    }
}

fn font_menu(ui: &mut Ui, medium: Medium, families: &[String], chosen: &mut String) {
    let search_id = Id::unique(("font-search", medium));
    egui::ComboBox::from_id_salt(("font", medium))
        .selected_text(chosen.as_str())
        .width(190.0)
        .height(320.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut search: String = ui.data_mut(|d| d.get_temp(search_id)).unwrap_or_default();
            let edit = ui.add(egui::TextEdit::singleline(&mut search).hint_text("Find a font"));
            if ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            let wanted = search.to_lowercase();
            for family in families.iter().filter(|f| f.to_lowercase().contains(&wanted)) {
                if ui.selectable_label(chosen == family, family).clicked() {
                    *chosen = family.clone();
                    search.clear();
                    ui.close();
                }
            }
            ui.data_mut(|d| d.insert_temp(search_id, search));
        });
}

fn writing(ui: &mut Ui, settings: &mut Settings) {
    section(ui, "Writing");
    row(ui, "Page size on screen", |ui| {
        let slider = Slider::new(&mut settings.zoom, PAGE_ZOOM)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
            .custom_parser(|s| {
                s.trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)
            });
        ui.add(slider);
    });
    row(ui, "Words to write each day", |ui| {
        ui.add(egui::DragValue::new(&mut settings.daily_goal).range(0..=20_000).speed(10.0));
    });
    ui.checkbox(&mut settings.typewriter, "Keep the current line in the middle of the screen");
    ui.checkbox(&mut settings.dim, "Fade other paragraphs in focus mode");
    ui.checkbox(&mut settings.smart_punctuation, "Curly quotes, long dashes and ellipses in books");
}

fn proofing(ui: &mut Ui, settings: &mut Settings) {
    section(ui, "Spelling and grammar");
    ui.checkbox(&mut settings.spelling, "Check spelling");
    ui.add_enabled_ui(settings.spelling, |ui| {
        ui.checkbox(&mut settings.grammar, "Check grammar in English");
    });
    if !settings.dictionary.is_empty() {
        ui.collapsing("My dictionary", |ui| {
            let mut forget = None;
            ui.horizontal_wrapped(|ui| {
                for (i, word) in settings.dictionary.iter().enumerate() {
                    if ui.button(format!("{word}  ×")).on_hover_text("Forget this word").clicked()
                    {
                        forget = Some(i);
                    }
                }
            });
            if let Some(i) = forget {
                settings.dictionary.remove(i);
            }
        });
    }
}

fn files(ui: &mut Ui, common: &mut Common, writing: bool) {
    section(ui, "Files");
    ui.weak("Projects are kept in");
    ui.add(egui::Label::new(common.library.root.display().to_string()).wrap());
    // Moving the project that is open would pull its folder from under it.
    if writing {
        ui.weak("To change this, first go back to your projects.");
        return;
    }
    ui.horizontal(|ui| {
        if ui.button("Choose another folder…").clicked() {
            common.pick_library();
        }
        if common.settings.library.is_some() && quiet(ui, "Use the usual place").clicked() {
            common.change_library(common.places.library.clone());
        }
    });
}
