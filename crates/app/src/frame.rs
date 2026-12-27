//! The top edge of the window, drawn by the application itself so that it
//! has the colours of everything below it: somewhere to drag the window by,
//! the three window buttons, and edges to resize it with.

use eframe::egui::viewport::ResizeDirection;
use eframe::egui::{
    Area, Color32, Context, CursorIcon, Id, Order, PointerButton, Pos2, Rect, Response, Role,
    Sense, Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportCommand, WidgetInfo, pos2, vec2,
};

use crate::theme::Palette;

/// Whether the window comes without the system's own title bar. Elsewhere
/// the system's looks at home, and other window buttons are usual.
pub const OWN: bool = cfg!(windows);

/// As tall as the bar above a project.
pub const HEIGHT: f32 = 44.0;
const BUTTON: f32 = 44.0;
const BUTTONS: f32 = 3.0 * BUTTON;
/// In a narrow window, the buttons sit in a strip of their own.
const STRIP: f32 = 30.0;
const NARROW: f32 = 960.0;
/// How near the edge the pointer must be to resize the window.
const EDGE: f32 = 4.0;

/// Makes the window small enough for the screen, taskbar included. Expects
/// one that has been centred, since only that tells how large the screen is.
pub fn fit(window: ViewportBuilder) -> ViewportBuilder {
    const TASKBAR: f32 = 48.0;
    const AROUND: f32 = 20.0;
    let (Some(at), Some(size)) = (window.position, window.inner_size) else { return window };
    let free = size + 2.0 * at.to_vec2() - vec2(0.0, TASKBAR);
    let least = window.min_inner_size.unwrap_or_default();
    let size = size.min(free - Vec2::splat(2.0 * AROUND)).max(least);
    let at = ((free - size) / 2.0).max(Vec2::ZERO);
    window.with_inner_size(size).with_position(at.to_pos2())
}

/// The window as the system knows it.
#[cfg(windows)]
pub type System = std::sync::Arc<winit::window::Window>;

/// Gives the thin line that Windows draws around the window our own colour
/// in place of its accent colour. Windows 10 ignores this.
#[cfg(windows)]
pub fn tint(window: &System, p: &Palette) {
    use winit::platform::windows::{Color, WindowExtWindows};
    let line = p.line;
    window.set_border_color(Some(Color::from_rgb(line.r(), line.g(), line.b())));
}

fn is_narrow(ctx: &Context) -> bool {
    ctx.content_rect().width() < NARROW
}

/// The room a bar at the very top must leave at its right end.
pub fn room(ctx: &Context) -> f32 {
    if OWN && !is_narrow(ctx) { BUTTONS } else { 0.0 }
}

/// The height to leave free above such a bar.
pub fn strip(ctx: &Context) -> f32 {
    if OWN && is_narrow(ctx) { STRIP } else { 0.0 }
}

fn is_maximised(ctx: &Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true))
}

fn toggle_size(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximised(ctx)));
}

/// Lets the window be dragged by an empty part of the screen. Comes before
/// whatever is drawn on that part, which then stays clickable.
pub fn handle(ui: &Ui, rect: Rect) {
    if !OWN {
        return;
    }
    let bar = ui.interact(rect, ui.scope_id().with("window-handle"), Sense::click_and_drag());
    if bar.double_clicked() {
        toggle_size(ui.ctx());
    } else if bar.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// The buttons and edges, above everything else on the screen so that the
/// window can be moved or closed whatever else is open.
pub fn show(ctx: &Context, p: &Palette, is_workspace: bool) {
    if !OWN {
        return;
    }
    let window = ctx.content_rect();
    let narrow = is_workspace && is_narrow(ctx);
    let height = if narrow { STRIP } else { HEIGHT };
    let left = window.right() - BUTTONS;
    if ctx.memory(|m| m.top_modal_layer().is_some()) {
        // Behind a dialog, the bar itself is out of reach.
        let bar = Rect::from_min_max(window.min, pos2(left, window.top() + STRIP));
        area(ctx, "window-bar", bar.min, |ui| {
            handle(ui, bar);
            ui.advance_cursor_after_rect(bar);
        });
    }
    area(ctx, "window-buttons", pos2(left, window.top()), |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| buttons(ui, p, height));
    });
    if !is_maximised(ctx) {
        edges(ctx, window);
    }
}

fn area(ctx: &Context, name: &str, at: Pos2, body: impl FnOnce(&mut Ui)) {
    Area::new(Id::unique(name))
        .order(Order::Tooltip)
        .constrain(false)
        .fixed_pos(at)
        .show(ctx, body);
}

fn buttons(ui: &mut Ui, p: &Palette, height: f32) {
    let ctx = ui.ctx().clone();
    let focused = ctx.input(|i| i.focused);
    let maximised = is_maximised(&ctx);
    let mut button = |name: &str| -> (Response, Rect, Stroke) {
        let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, height), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let over = response.hovered() || response.has_focus();
        let closing = over && name == CLOSE;
        let fill = match (closing, over) {
            (true, _) => p.spelling,
            (_, true) => p.hover,
            _ => Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(rect, 0.0, fill);
        let ink = match (closing, focused) {
            (true, _) => p.page,
            (_, true) => p.ink,
            _ => p.faint,
        };
        // On whole pixels, so that thin lines are sharp.
        let sharp = |v: f32| (v * ctx.pixels_per_point()).round() / ctx.pixels_per_point();
        let middle = rect.center();
        let icon = Rect::from_center_size(pos2(sharp(middle.x), sharp(middle.y)), vec2(10.0, 10.0));
        (response, icon, Stroke::new(1.0, ink))
    };

    let (minimise, small, small_ink) = button("Minimise");
    let (resize, large, large_ink) = button(if maximised { "Restore size" } else { "Maximise" });
    let (close, cross, cross_ink) = button(CLOSE);

    let painter = ui.painter();
    painter.hline(small.x_range(), small.center().y, small_ink);
    if maximised {
        // One window in front of another.
        let front = Rect::from_min_max(large.min + vec2(0.0, 2.0), large.max - vec2(2.0, 0.0));
        painter.rect_stroke(front, 1.0, large_ink, StrokeKind::Inside);
        painter.hline(large.left() + 2.5..=large.right(), large.top(), large_ink);
        painter.vline(large.right(), large.top()..=large.bottom() - 2.5, large_ink);
    } else {
        painter.rect_stroke(large, 1.0, large_ink, StrokeKind::Inside);
    }
    painter.line_segment([cross.left_top(), cross.right_bottom()], cross_ink);
    painter.line_segment([cross.right_top(), cross.left_bottom()], cross_ink);

    if minimise.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if resize.clicked() {
        toggle_size(&ctx);
    }
    // Asks the application, which saves first.
    if close.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

const CLOSE: &str = "Close window";

fn edges(ctx: &Context, window: Rect) {
    let Rect { min, max } = window;
    let sides = [
        ("window-top", Rect::from_min_max(min, pos2(max.x, min.y + EDGE))),
        ("window-bottom", Rect::from_min_max(pos2(min.x, max.y - EDGE), max)),
        ("window-left", Rect::from_min_max(min, pos2(min.x + EDGE, max.y))),
        ("window-right", Rect::from_min_max(pos2(max.x - EDGE, min.y), max)),
    ];
    for (name, side) in sides {
        area(ctx, name, side.min, |ui| {
            let edge = ui.allocate_rect(side, Sense::drag());
            let Some(at) = edge.hover_pos().or(edge.interact_pointer_pos()) else { return };
            let Some((direction, cursor)) = direction(window, at) else { return };
            ctx.set_cursor_icon(cursor);
            let pressed = ctx.input(|i| i.pointer.primary_pressed());
            if pressed && edge.is_pointer_button_down_on() {
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
            }
        });
    }
}

/// Which way the window grows when dragged from here. Corners reach a little
/// further along the edges than they do into the window.
fn direction(window: Rect, at: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    const CORNER: f32 = 14.0;
    let near = |a: f32, b: f32, reach: f32| (a - b).abs() <= reach;
    let sides = |reach: f32| {
        [
            near(at.y, window.top(), reach),
            near(at.y, window.bottom(), reach),
            near(at.x, window.left(), reach),
            near(at.x, window.right(), reach),
        ]
    };
    if sides(EDGE) == [false; 4] {
        return None;
    }
    let [top, bottom, left, right] = sides(CORNER);
    use ResizeDirection::*;
    Some(match (top, bottom, left, right) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNorthWest),
        (true, _, _, true) => (NorthEast, CursorIcon::ResizeNorthEast),
        (_, true, true, _) => (SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (North, CursorIcon::ResizeNorth),
        (_, true, ..) => (South, CursorIcon::ResizeSouth),
        (_, _, true, _) => (West, CursorIcon::ResizeWest),
        _ => (East, CursorIcon::ResizeEast),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_opens_within_the_screen() {
        let open = |screen: Vec2| {
            let size = vec2(1240.0, 860.0);
            let centred = ViewportBuilder::default()
                .with_inner_size(size)
                .with_min_inner_size(vec2(720.0, 480.0))
                .with_position(((screen - size) / 2.0).to_pos2());
            let window = fit(centred);
            Rect::from_min_size(window.position.unwrap(), window.inner_size.unwrap())
        };
        let large = open(vec2(2560.0, 1440.0));
        assert_eq!(large.size(), vec2(1240.0, 860.0));
        // A laptop, with everything drawn a quarter larger.
        let laptop = open(vec2(1536.0, 864.0));
        assert!(laptop.top() >= 0.0 && laptop.bottom() <= 864.0 - 48.0, "{laptop:?}");
        assert_eq!(laptop.width(), 1240.0);
        assert_eq!(open(vec2(640.0, 400.0)), Rect::from_min_size(Pos2::ZERO, vec2(720.0, 480.0)));
    }

    #[test]
    fn edges_and_corners_resize_the_right_way() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let way = |x, y| direction(window, pos2(x, y)).map(|(d, _)| d);
        assert_eq!(way(400.0, 1.0), Some(ResizeDirection::North));
        assert_eq!(way(400.0, 599.0), Some(ResizeDirection::South));
        assert_eq!(way(2.0, 300.0), Some(ResizeDirection::West));
        assert_eq!(way(799.0, 300.0), Some(ResizeDirection::East));
        assert_eq!(way(1.0, 10.0), Some(ResizeDirection::NorthWest));
        assert_eq!(way(790.0, 598.0), Some(ResizeDirection::SouthEast));
        assert_eq!(way(10.0, 10.0), None, "a button in the corner can be clicked");
        assert_eq!(way(400.0, 300.0), None);
    }
}
