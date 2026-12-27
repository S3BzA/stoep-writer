//! The watermark behind the first screen: the patterned floor tiles of an old
//! stoep. Look closely and the petals are pen nibs.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use crate::theme::Palette;

/// Width of one tile, in points.
const TILE: f32 = 132.0;

/// One tile as lines and dots around its middle.
struct Motif {
    closed: Vec<Vec<Vec2>>,
    open: Vec<[Vec2; 2]>,
    rings: Vec<(Vec2, f32)>,
}

/// Points along a curve that starts at `a`, leans towards `b` and `c`, and
/// ends at `d`.
fn curve(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> impl Iterator<Item = Vec2> {
    const STEPS: usize = 8;
    (0..STEPS).map(move |i| {
        let t = i as f32 / STEPS as f32;
        let s = 1.0 - t;
        a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
    })
}

/// A shape that is the same on both sides, from its left side alone.
fn mirrored(left: Vec<Vec2>, end: Vec2) -> Vec<Vec2> {
    let right: Vec<Vec2> = left[1..].iter().rev().map(|p| vec2(-p.x, p.y)).collect();
    left.into_iter().chain([end, vec2(-end.x, end.y)]).chain(right).collect()
}

fn motif() -> Motif {
    // Drawn pointing down from the middle, then turned.
    let nib = {
        let (tip, shoulder, base) = (vec2(0.0, 0.07), vec2(0.078, 0.27), vec2(0.045, 0.41));
        let mut side: Vec<Vec2> = curve(tip, vec2(0.02, 0.15), vec2(0.07, 0.2), shoulder).collect();
        side.extend(curve(shoulder, vec2(0.083, 0.32), vec2(0.05, 0.35), base));
        mirrored(side, base)
    };
    let leaf = {
        let (near, far) = (vec2(0.0, 0.15), vec2(0.0, 0.47));
        let side = curve(near, vec2(0.07, 0.24), vec2(0.07, 0.36), far).collect();
        mirrored(side, far)
    };
    let mut out = Motif { closed: Vec::new(), open: Vec::new(), rings: Vec::new() };
    for quarter in 0..4 {
        let angle = quarter as f32 * std::f32::consts::FRAC_PI_2;
        let turn = |p: Vec2, by: f32| {
            let (sin, cos) = by.sin_cos();
            vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * TILE
        };
        out.closed.push(nib.iter().map(|p| turn(*p, angle)).collect());
        out.open.push([turn(vec2(0.0, 0.07), angle), turn(vec2(0.0, 0.235), angle)]);
        out.rings.push((turn(vec2(0.0, 0.25), angle), 0.015 * TILE));
        let between = angle + std::f32::consts::FRAC_PI_4;
        out.closed.push(leaf.iter().map(|p| turn(*p, between)).collect());
        // A quarter of the diamond that four tiles share at their corners.
        let corner = vec2(0.5, 0.5);
        out.open.push([turn(corner - vec2(0.1, 0.0), angle), turn(corner - vec2(0.0, 0.1), angle)]);
    }
    out.rings.push((Vec2::ZERO, 0.03 * TILE));
    out
}

/// Covers `area` with tiles, fading out towards the top where the buttons are.
pub fn paint(painter: &Painter, area: Rect, p: &Palette) {
    let motif = motif();
    let painter = painter.with_clip_rect(area);
    let (across, down) =
        ((area.width() / TILE).ceil() as i32, (area.height() / TILE).ceil() as i32);
    // Centred, so that both sides are cut alike.
    let first = pos2(
        area.center().x - (across - 1) as f32 * TILE / 2.0,
        area.bottom() - (down as f32 - 0.5) * TILE,
    );
    let mut shapes = Vec::new();
    for row in 0..down {
        for column in 0..across {
            let middle: Pos2 = first + vec2(column as f32, row as f32) * TILE;
            let depth = ((middle.y - area.top()) / area.height()).clamp(0.0, 1.0);
            let colour: Color32 = p.desk.lerp_to_gamma(p.watermark(), 0.35 + 0.65 * depth);
            let stroke = Stroke::new(1.2, colour);
            for points in &motif.closed {
                let points = points.iter().map(|v| middle + *v).collect();
                shapes.push(Shape::closed_line(points, stroke));
            }
            for ends in &motif.open {
                shapes.push(Shape::line_segment(ends.map(|v| middle + v), stroke));
            }
            for (at, radius) in &motif.rings {
                shapes.push(Shape::circle_stroke(middle + *at, *radius, stroke));
            }
        }
    }
    painter.extend(shapes);
}
