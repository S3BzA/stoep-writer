//! The days on which the book was written.

use chrono::{Datelike, Days, NaiveDate};
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use stoep_core::project::{Progress, today};
use stoep_core::stats::habit::{Finish, Habit, finish};

use super::{Ask, tint, topic};
use crate::theme::Palette;
use crate::widgets::{count, number};

pub fn show(
    ui: &mut Ui,
    progress: &Progress,
    words: usize,
    target: usize,
    p: &Palette,
    asks: &mut Vec<Ask>,
) {
    let habit = Habit::new(progress);
    topic(
        ui,
        "The past year",
        "A square for each day. The stronger the colour, the more you wrote.",
    );
    calendar(ui, progress, habit.as_ref(), p);
    let Some(habit) = habit else {
        ui.weak("Your first square is filled in as soon as you write something.");
        return;
    };

    topic(ui, "Records", &format!("Since {}.", long(habit.since)));
    let mut tiles = vec![
        (count(habit.days, "day", "days"), "of writing in all".to_owned()),
        (number(habit.average), "words on a writing day, on average".to_owned()),
    ];
    if let Some((day, words)) = habit.best {
        let about = format!("words on your best day, {}", long(day));
        tiles.insert(0, (number(words), about));
    }
    let (run, last) = habit.run;
    if run > 1 {
        let about = format!("in a row, your longest run, up to {}", long(last));
        tiles.push((count(run, "day", "days"), about));
    }
    if let Some(weekday) = habit.weekday {
        let name = (0..7).filter_map(|n| last.checked_sub_days(Days::new(n)));
        let name = name.into_iter().find(|d| d.weekday() == weekday);
        if let Some(day) = name {
            tiles.push((day.format("%A").to_string(), "is your favourite day to write".to_owned()));
        }
    }
    super::tiles(ui, &tiles, p);

    topic(ui, "Finish date", "");
    if target == 0 {
        ui.horizontal(|ui| {
            ui.weak("Set a target length to see when you might get there.");
            if ui.link("Set a target").clicked() {
                asks.push(Ask::Details);
            }
        });
        return;
    }
    let goal = count(target, "word", "words");
    ui.label(match finish(progress, words, target, today()) {
        Finish::Reached => {
            RichText::new(format!("You have reached your target of {goal}. Well done!"))
        }
        Finish::On(day, pace) => RichText::new(format!(
            "At about {} a day, which is your pace over the last month, you reach {goal} on {}.",
            count(pace.max(1), "word", "words"),
            long(day),
        )),
        Finish::Unknown => RichText::new(format!(
            "Write on a few more days, and you can see when you might reach {goal}."
        ))
        .weak(),
    });
}

fn long(day: NaiveDate) -> String {
    day.format("%-d %B %Y").to_string()
}

fn shade(level: usize, p: &Palette) -> Color32 {
    match level {
        0 => p.page,
        n => tint(p, [0.25, 0.45, 0.7, 1.0][n.min(4) - 1]),
    }
}

fn square(ui: &Ui, rect: Rect, level: usize, p: &Palette) {
    let round = CornerRadius::same(3);
    ui.painter().rect_filled(rect, round, shade(level, p));
    if level == 0 {
        ui.painter().rect_stroke(rect, round, Stroke::new(1.0, p.line), StrokeKind::Inside);
    }
}

/// A column for each week, from Monday to Sunday, and this week last.
fn calendar(ui: &mut Ui, progress: &Progress, habit: Option<&Habit>, p: &Palette) {
    const DAYS: f32 = 34.0;
    const MONTHS: f32 = 18.0;
    let room = ui.available_width() - DAYS;
    let step = (room / 53.0).clamp(12.0, 15.0);
    // A small window shows fewer weeks rather than specks.
    let weeks = ((room / step + 0.01) as u64).min(53);
    let size = vec2(ui.available_width(), MONTHS + 7.0 * step);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The past year, day by day"));
    let today = today();
    let monday = today - Days::new(u64::from(today.weekday().num_days_from_monday()));
    let start = monday - Days::new((weeks - 1) * 7);
    let place = |day: NaiveDate| {
        let n = (day - start).num_days() as f32;
        let (week, weekday) = ((n / 7.0).floor(), n % 7.0);
        let at = pos2(rect.left() + DAYS + week * step, rect.top() + MONTHS + weekday * step);
        Rect::from_min_size(at, vec2(step, step))
    };
    let font = FontId::proportional(11.0);
    for (n, name) in [(0, "Mon"), (2, "Wed"), (4, "Fri")] {
        let at = pos2(rect.left(), rect.top() + MONTHS + (n as f32 + 0.5) * step);
        ui.painter().text(at, Align2::LEFT_CENTER, name, font.clone(), p.faint);
    }
    let level = |day: NaiveDate| {
        let words = progress.days.get(&day).copied().unwrap_or(0);
        (words, habit.map_or(0, |h| h.level(words)))
    };
    let mut named = rect.left();
    for day in start.iter_days().take_while(|day| *day <= today) {
        let spot = place(day);
        square(ui, spot.shrink(1.0), level(day).1, p);
        // A month is named above its first whole week.
        if day.day() <= 7 && day.weekday().num_days_from_monday() == 0 && spot.left() >= named {
            let at = pos2(spot.left() + 1.0, rect.top());
            let name = day.format("%b").to_string();
            ui.painter().text(at, Align2::LEFT_TOP, name, font.clone(), p.faint);
            named = spot.left() + 30.0;
        }
    }
    if let Some(at) = response.hover_pos() {
        let shown = start.iter_days().take_while(|day| *day <= today);
        if let Some(day) = shown.into_iter().find(|day| place(*day).contains(at)) {
            let line = Stroke::new(1.5, p.ink);
            let spot = place(day).shrink(1.0);
            ui.painter().rect_stroke(spot, CornerRadius::same(3), line, StrokeKind::Outside);
            let (words, _) = level(day);
            let size = count(words.unsigned_abs() as usize, "word", "words");
            response.on_hover_ui_at_pointer(|ui| {
                ui.strong(day.format("%A, %-d %B %Y").to_string());
                ui.label(match words {
                    0 => "Nothing".to_owned(),
                    1.. => size,
                    _ => format!("{size} shorter"),
                });
            });
        }
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add_space(DAYS);
        ui.label(RichText::new("Less ").small().weak());
        for level in 0..=4 {
            let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            square(ui, rect, level, p);
        }
        ui.label(RichText::new(" More").small().weak());
    });
}
