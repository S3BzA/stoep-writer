//! The faint patterns on the desk, behind the pages and the first screen.
//! Each suits its colour. One tile of it is drawn and then repeated, so that
//! writing and scrolling cost nothing extra.

mod contours;
mod motifs;

use eframe::egui::epaint::{PathShape, TessellationOptions, Tessellator, Vertex};
use eframe::egui::{
    Color32, ColorImage, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextureHandle,
    TextureOptions, TextureWrapMode, Vec2, vec2,
};

use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// The floor of an old stoep. Look closely and the petals are pen nibs.
    Stoep,
    /// The stars over South Africa.
    Stars,
    Ferns,
    /// Heights on a map.
    Contours,
    Clouds,
    Waves,
    Coral,
    /// A buttoned armchair.
    Leather,
    Blossom,
    Proteas,
}

/// How strong a pattern is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fade {
    Even,
    /// Fainter towards the top, where the buttons of the first screen are.
    Up,
}

/// Covers `area` with the pattern of the palette, if it has one.
pub fn paint(painter: &Painter, area: Rect, p: &Palette, fade: Fade) {
    let Some(pattern) = p.pattern else { return };
    let ctx = painter.ctx();
    let wanted = Look {
        pattern,
        line: p.watermark(),
        desk: p.desk,
        pixels_per_point: ctx.pixels_per_point(),
    };
    let id = Id::unique("desk-pattern");
    let kept: Option<(Look, TextureHandle)> = ctx.data(|d| d.get_temp(id));
    let tile = match kept {
        Some((look, tile)) if look == wanted => tile,
        _ => {
            let options =
                TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
            let image = wanted.draw(ctx.input(|i| i.max_texture_side));
            let tile = ctx.load_texture(
                "desk-pattern",
                ColorImage::new(image.size, image.pixels),
                options,
            );
            ctx.data_mut(|d| d.insert_temp(id, (wanted, tile.clone())));
            tile
        }
    };
    // Placed by the window rather than the area, so that nothing shifts when
    // the sidebar comes and goes.
    let window = ctx.content_rect();
    let pixels = wanted.pixels_per_point;
    let start = (window.center_top().to_vec2() * pixels).round();
    let place = |p: Pos2| ((p.to_vec2() * pixels - start) / tile.resolution_vec2()).to_pos2();
    let mut mesh = Mesh::with_texture(tile.id());
    let colour = |y: f32| match fade {
        Fade::Even => Color32::WHITE,
        Fade::Up => {
            let depth = ((y - window.top()) / window.height()).clamp(0.0, 1.0);
            Color32::WHITE.gamma_multiply(0.35 + 0.65 * depth)
        }
    };
    for corner in [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom()] {
        let (uv, color) = (place(corner), colour(corner.y));
        mesh.vertices.push(Vertex { pos: corner, uv, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// A picture that repeats.
#[derive(Debug, PartialEq)]
struct Tile {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

/// Everything that decides what a pattern looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    pattern: Pattern,
    line: Color32,
    desk: Color32,
    pixels_per_point: f32,
}

impl Look {
    /// One tile of the pattern, which fits against itself on every side.
    fn draw(&self, largest: usize) -> Tile {
        let mut pen = Pen::new(self.line, self.desk);
        let size = motifs::draw(&mut pen, self.pattern);
        // Whole pixels, so that tiles meet without a seam.
        let pixels = |v: f32| ((v * self.pixels_per_point).round() as usize).clamp(1, largest);
        let size_in_pixels = [pixels(size.x), pixels(size.y)];
        let mut image = Tile {
            size: size_in_pixels,
            pixels: vec![self.desk; size_in_pixels[0] * size_in_pixels[1]],
        };
        let scale = vec2(image.size[0] as f32, image.size[1] as f32) / size;
        let options = TessellationOptions::default();
        let mut tessellator = Tessellator::new(self.pixels_per_point, options, [1, 1], Vec::new());
        let mut mesh = Mesh::default();
        for shape in pen.shapes {
            tessellator.tessellate_shape(shape, &mut mesh);
        }
        for corners in mesh.indices.as_chunks().0 {
            fill(
                &mut image,
                corners.map(|i: u32| {
                    let vertex = &mesh.vertices[i as usize];
                    (vertex.pos.to_vec2() * scale, vertex.color)
                }),
            );
        }
        image
    }
}

/// Paints one triangle as a graphics card would.
fn fill(image: &mut Tile, corners: [(Vec2, Color32); 3]) {
    let [(a, _), (b, _), (c, _)] = corners;
    let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
    let whole = cross(b - a, c - a);
    if whole.abs() < 1e-6 {
        return;
    }
    let colours = corners.map(|(_, colour)| colour.to_array().map(f32::from));
    let range = |low: f32, high: f32, size: usize| {
        let bound = |v: f32| v.clamp(0.0, size as f32) as usize;
        bound((low - 0.5).ceil())..bound((high + 0.5).floor())
    };
    let width = image.size[0];
    for y in range(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), image.size[1]) {
        for x in range(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), width) {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            // How near each corner is. On an edge between two triangles, only
            // one of them may count.
            let share = |from: Vec2, to: Vec2| {
                let (side, along) =
                    (cross(to - from, p - from) / whole, (to - from) * whole.signum());
                let ours = along.y < 0.0 || (along.y == 0.0 && along.x > 0.0);
                (side > 0.0 || (side == 0.0 && ours)).then_some(side)
            };
            let (Some(near_a), Some(near_b), Some(near_c)) =
                (share(b, c), share(c, a), share(a, b))
            else {
                continue;
            };
            let over: [f32; 4] = std::array::from_fn(|i| {
                colours[0][i] * near_a + colours[1][i] * near_b + colours[2][i] * near_c
            });
            let pixel = &mut image.pixels[y * width + x];
            let under = pixel.to_array().map(f32::from);
            let [r, g, b, _] = std::array::from_fn(|i| {
                (over[i] + under[i] * (1.0 - over[3] / 255.0)).round() as u8
            });
            *pixel = Color32::from_rgb(r, g, b);
        }
    }
}

/// Draws outlines, moved and turned as needed.
struct Pen {
    stroke: Stroke,
    desk: Color32,
    shapes: Vec<Shape>,
    /// Where zero is, and which way the axes go.
    origin: Pos2,
    axes: [Vec2; 2],
}

impl Pen {
    fn new(line: Color32, desk: Color32) -> Self {
        Self {
            stroke: Stroke::new(1.2, line),
            desk,
            shapes: Vec::new(),
            origin: Pos2::ZERO,
            axes: [vec2(1.0, 0.0), vec2(0.0, 1.0)],
        }
    }

    fn place(&self, p: Vec2) -> Pos2 {
        self.origin + self.axes[0] * p.x + self.axes[1] * p.y
    }

    fn scale(&self) -> f32 {
        self.axes[1].length()
    }

    /// Draws something at `at`, turned clockwise and made larger. A negative
    /// width mirrors it.
    fn at(&mut self, at: Vec2, angle: f32, scale: Vec2, draw: impl FnOnce(&mut Self)) {
        let before = (self.origin, self.axes);
        self.origin = self.place(at);
        let (sin, cos) = angle.sin_cos();
        let [x, y] = self.axes;
        self.axes = [(x * cos + y * sin) * scale.x, (y * cos - x * sin) * scale.y];
        draw(self);
        (self.origin, self.axes) = before;
    }

    /// Turns without moving.
    fn turned(&mut self, angle: f32, draw: impl FnOnce(&mut Self)) {
        self.at(Vec2::ZERO, angle, Vec2::splat(1.0), draw);
    }

    fn line(&mut self, points: &[Vec2]) {
        let points = points.iter().map(|p| self.place(*p)).collect();
        self.shapes.push(Shape::line(points, self.stroke));
    }

    /// Lines written as in an SVG file: M, L, C, Q and Z, with places in full.
    fn path(&mut self, path: &str) {
        self.outline(path, Color32::TRANSPARENT);
    }

    /// The same, hiding what is behind it. Must bulge outwards all round.
    fn cover(&mut self, path: &str) {
        self.outline(path, self.desk);
    }

    fn outline(&mut self, path: &str, fill: Color32) {
        for (points, closed) in flatten(path, self.scale()) {
            let points = points.iter().map(|p| self.place(*p)).collect();
            let stroke = self.stroke.into();
            self.shapes.push(Shape::Path(PathShape { points, closed, fill, stroke }));
        }
    }

    fn ring(&mut self, middle: Vec2, radius: f32) {
        let radius = radius * self.scale();
        self.shapes.push(Shape::circle_stroke(self.place(middle), radius, self.stroke));
    }

    fn dot(&mut self, middle: Vec2, radius: f32, colour: Color32) {
        let radius = radius * self.scale();
        self.shapes.push(Shape::circle_filled(self.place(middle), radius, colour));
    }
}

/// The points along each part of a path, and whether it is closed.
fn flatten(path: &str, scale: f32) -> Vec<(Vec<Vec2>, bool)> {
    let mut parts: Vec<(Vec<Vec2>, bool)> = Vec::new();
    let mut rest = path;
    while let Some(kind) = rest.chars().next() {
        rest = &rest[1..];
        let end = rest.find(|c: char| c.is_ascii_uppercase()).unwrap_or(rest.len());
        let numbers: Vec<f32> =
            rest[..end].split_whitespace().map(|n| n.parse().expect("a number")).collect();
        rest = &rest[end..];
        let to: Vec<Vec2> = numbers.as_chunks().0.iter().map(|[x, y]| vec2(*x, *y)).collect();
        if kind == 'M' {
            parts.push((to, false));
            continue;
        }
        let (points, closed) = parts.last_mut().expect("a path starts with M");
        let from = *points.last().expect("a place to start");
        // Enough steps to look round.
        let steps = |to: &[Vec2]| {
            let mut last = from;
            let far: f32 =
                to.iter().map(|p| (*p - std::mem::replace(&mut last, *p)).length()).sum();
            (far * scale / 4.0).ceil().clamp(3.0, 16.0) as usize
        };
        match kind {
            'L' => points.extend(to),
            'Q' | 'C' => {
                // A curve with one handle is a curve with two.
                let (b, c, d) = match to[..] {
                    [b, end] => {
                        (from + (b - from) * (2.0 / 3.0), end + (b - end) * (2.0 / 3.0), end)
                    }
                    [b, c, end] => (b, c, end),
                    _ => panic!("a curve in {path:?} has the wrong number of places"),
                };
                let steps = steps(&to);
                points.extend((1..=steps).map(|i| {
                    let t = i as f32 / steps as f32;
                    let s = 1.0 - t;
                    from * (s * s * s)
                        + b * (3.0 * s * s * t)
                        + c * (3.0 * s * t * t)
                        + d * (t * t * t)
                }));
            }
            'Z' => {
                *closed = true;
                // Ending where it started would leave a corner of no length.
                if points.len() > 1 && (points[0] - from).length() * scale < 0.01 {
                    points.pop();
                }
            }
            _ => panic!("{kind} in {path:?}"),
        }
    }
    parts
}

/// Numbers that look random but are the same every time.
struct Dice(u32);

impl Dice {
    /// For one place in a pattern.
    fn for_place(column: i32, row: i32) -> Self {
        let mixed =
            (column as u32).wrapping_mul(0x9E37_79B1) ^ (row as u32).wrapping_mul(0x85EB_CA77);
        let mut dice = Self(mixed ^ 0x5EED_1E55);
        dice.roll();
        dice
    }

    /// From zero up to one.
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut x = self.0;
        x = (x ^ (x >> 15)).wrapping_mul(x | 1);
        x ^= x.wrapping_add((x ^ (x >> 7)).wrapping_mul(x | 61));
        ((x ^ (x >> 14)) >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.roll()
    }
}

/// Something repeated in columns and rows until the tile is full.
struct Repeat {
    step: Vec2,
    /// How many columns and rows differ from each other.
    count: (i32, i32),
    /// Every second row is half a step along.
    stagger: bool,
}

impl Repeat {
    fn tile(&self) -> Vec2 {
        self.step * vec2(self.count.0 as f32, self.count.1 as f32)
    }

    /// Every place with its column and row, and the neighbours of the tile
    /// too, since they reach into it.
    fn places(&self) -> impl Iterator<Item = (i32, i32, Vec2)> {
        let (columns, rows) = self.count;
        let (step, stagger) = (self.step, self.stagger);
        (-2..=rows + 1).flat_map(move |row| {
            (-2..=columns + 1).map(move |column| {
                let half = if stagger && row.rem_euclid(2) == 1 { 0.5 } else { 0.0 };
                let at = vec2(column as f32 + half, row as f32) * step;
                (column.rem_euclid(columns), row.rem_euclid(rows), at)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DarkTone, LightTone, Tone};

    fn looks(pixels_per_point: f32) -> impl Iterator<Item = Look> {
        let light = LightTone::NEUTRALS.into_iter().chain(LightTone::COLOURS).map(Tone::palette);
        let dark = DarkTone::NEUTRALS.into_iter().chain(DarkTone::COLOURS).map(Tone::palette);
        light.chain(dark).map(move |p| Look {
            pattern: p.pattern.expect("every tone has a pattern"),
            line: p.watermark(),
            desk: p.desk,
            pixels_per_point,
        })
    }

    #[test]
    fn patterns_are_even_and_never_stronger_than_meant() {
        for look in looks(1.0) {
            let image = look.draw(2048);
            assert!(image == look.draw(2048), "the same every time");
            let [width, height] = image.size;
            let gap = |a: Color32, b: Color32| {
                let [r, g, b2, _] = a.to_array();
                let [x, y, z, _] = b.to_array();
                u32::from(r.abs_diff(x)) + u32::from(g.abs_diff(y)) + u32::from(b2.abs_diff(z))
            };
            let most = gap(look.line, look.desk);
            assert!(image.pixels.iter().all(|p| gap(*p, look.desk) <= most + 3), "{look:?}");
            // Something is drawn wherever one looks.
            const PATCH: usize = 256;
            for (across, down) in (0..width)
                .step_by(PATCH)
                .flat_map(|x| (0..height).step_by(PATCH).map(move |y| (x, y)))
            {
                let mut patch = (0..PATCH * PATCH).map(|i| {
                    let (x, y) = ((across + i % PATCH) % width, (down + i / PATCH) % height);
                    image.pixels[y * width + x]
                });
                assert!(patch.any(|p| p != look.desk), "nothing at {across}, {down}: {look:?}");
            }
        }
    }

    /// Whatever crosses one edge of a tile comes back in at the other.
    #[test]
    fn tiles_meet_without_a_seam() {
        for look in looks(1.25) {
            let image = look.draw(4096);
            let [width, height] = image.size;
            let at = |x: usize, y: usize| i32::from(image.pixels[y * width + x].g());
            let across = |x: usize, next: usize| -> i32 {
                (0..height).map(|y| (at(x, y) - at(next, y)).abs()).sum()
            };
            let down = |y: usize, next: usize| -> i32 {
                (0..width).map(|x| (at(x, y) - at(x, next)).abs()).sum()
            };
            // The step over the seam is no greater than steps elsewhere.
            let most = (0..width - 1).map(|x| across(x, x + 1)).max().unwrap();
            assert!(across(width - 1, 0) <= most, "{look:?}");
            let most = (0..height - 1).map(|y| down(y, y + 1)).max().unwrap();
            assert!(down(height - 1, 0) <= most, "{look:?}");
        }
    }

    #[test]
    fn large_tiles_fit_a_small_graphics_card() {
        for look in looks(3.0) {
            let [width, height] = look.draw(1024).size;
            assert!(width <= 1024 && height <= 1024);
        }
    }

    #[test]
    fn paths_are_read_as_in_a_drawing_program() {
        let parts = flatten("M0 0L10 0L10 10ZM5 5Q10 5 10 10", 1.0);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], (vec![vec2(0.0, 0.0), vec2(10.0, 0.0), vec2(10.0, 10.0)], true));
        assert!(!parts[1].1);
        assert!((*parts[1].0.last().unwrap() - vec2(10.0, 10.0)).length() < 1e-4);
    }
}
