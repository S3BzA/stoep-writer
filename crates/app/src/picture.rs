//! Pictures drawn without the graphics card, so that they come out the same
//! on every computer and can be any size.

use std::io::Cursor;

use anyhow::{Context as _, Result};
use eframe::egui::{Color32, ColorImage, Mesh, Vec2, vec2};
use image::{ImageFormat, RgbImage};

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub size: [usize; 2],
    pub pixels: Vec<Color32>,
}

impl Picture {
    pub fn new(size: [usize; 2], colour: Color32) -> Self {
        Self { size, pixels: vec![colour; size[0] * size[1]] }
    }

    /// Paints shapes, and letters if they come with the `letters` they are
    /// taken from.
    pub fn paint(&mut self, mesh: &Mesh, scale: Vec2, letters: Option<&ColorImage>) {
        for corners in mesh.indices.as_chunks().0 {
            self.fill(
                corners.map(|i: u32| {
                    let vertex = &mesh.vertices[i as usize];
                    (vertex.pos.to_vec2() * scale, vertex.uv.to_vec2(), vertex.color)
                }),
                letters,
            );
        }
    }

    /// Covers the picture with copies of another, one of them in the middle.
    pub fn repeat(&mut self, tile: &Self) {
        let [width, height] = self.size;
        // How far into the tile the picture starts.
        let start = |whole: usize, tile: usize| (tile - (whole / 2) % tile) % tile;
        let from = [start(width, tile.size[0]), start(height, tile.size[1])];
        for y in 0..height {
            let row = (y + from[1]) % tile.size[1] * tile.size[0];
            for x in 0..width {
                self.pixels[y * width + x] = tile.pixels[row + (x + from[0]) % tile.size[0]];
            }
        }
    }

    /// Paints one triangle as a graphics card would.
    fn fill(&mut self, corners: [(Vec2, Vec2, Color32); 3], letters: Option<&ColorImage>) {
        let [a, b, c] = corners.map(|(at, ..)| at);
        let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
        let whole = cross(b - a, c - a);
        if whole.abs() < 1e-6 {
            return;
        }
        let colours = corners.map(|(.., colour)| colour.to_array().map(f32::from));
        let range = |low: f32, high: f32, size: usize| {
            let bound = |v: f32| v.clamp(0.0, size as f32) as usize;
            bound((low - 0.5).ceil())..bound((high + 0.5).floor())
        };
        let width = self.size[0];
        for y in range(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y), self.size[1]) {
            for x in range(a.x.min(b.x).min(c.x), a.x.max(b.x).max(c.x), width) {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                // How near each corner is. On an edge between two triangles,
                // only one of them may count.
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
                let mut over: [f32; 4] = std::array::from_fn(|i| {
                    colours[0][i] * near_a + colours[1][i] * near_b + colours[2][i] * near_c
                });
                if let Some(letters) = letters {
                    let [a, b, c] = corners.map(|(_, from, _)| from);
                    let from = a * near_a + b * near_b + c * near_c;
                    let [across, down] = letters.resolution();
                    let at = |v: f32, size: usize| ((v * size as f32) as usize).min(size - 1);
                    let ink = letters.pixels()[at(from.y, down) * across + at(from.x, across)];
                    for (part, ink) in over.iter_mut().zip(ink.to_array()) {
                        *part *= f32::from(ink) / 255.0;
                    }
                }
                let pixel = &mut self.pixels[y * width + x];
                let under = pixel.to_array().map(f32::from);
                let [r, g, b, _] = std::array::from_fn(|i| {
                    (over[i] + under[i] * (1.0 - over[3] / 255.0)).round() as u8
                });
                *pixel = Color32::from_rgb(r, g, b);
            }
        }
    }

    /// A smaller copy, in which every pixel is the average of those it covers.
    pub fn shrunk(&self, size: [usize; 2]) -> Self {
        // Sideways and then down, since that is much less work.
        let sideways = |from: &Self, to: usize| {
            let [width, height] = from.size;
            let mut out = Self::new([height, to], Color32::BLACK);
            let step = width as f32 / to as f32;
            for x in 0..to {
                let (start, end) = (x as f32 * step, (x + 1) as f32 * step);
                let covered = start as usize..(end.ceil() as usize).min(width);
                for y in 0..height {
                    let mut sum = [0.0; 3];
                    for i in covered.clone() {
                        let part = end.min(i as f32 + 1.0) - start.max(i as f32);
                        let [r, g, b, _] = from.pixels[y * width + i].to_array();
                        for (sum, colour) in sum.iter_mut().zip([r, g, b]) {
                            *sum += part * f32::from(colour);
                        }
                    }
                    let [r, g, b] = sum.map(|sum| (sum / step).round() as u8);
                    // On its side, so that doing it twice does both ways.
                    out.pixels[x * height + y] = Color32::from_rgb(r, g, b);
                }
            }
            out
        };
        sideways(&sideways(self, size[0]), size[1])
    }

    pub fn image(&self) -> ColorImage {
        ColorImage::new(self.size, self.pixels.clone())
    }

    pub fn png(&self) -> Result<Vec<u8>> {
        let bytes = self.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
        let [width, height] = self.size.map(|side| side as u32);
        let image = RgbImage::from_raw(width, height, bytes).context("the picture is empty")?;
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, ImageFormat::Png)?;
        Ok(out.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_copies_keep_their_colours_in_place() {
        let (red, blue) = (Color32::from_rgb(200, 0, 0), Color32::from_rgb(0, 0, 100));
        let mut picture = Picture::new([6, 4], red);
        for y in 2..4 {
            for x in 0..6 {
                picture.pixels[y * 6 + x] = blue;
            }
        }
        assert_eq!(picture.shrunk([3, 2]).pixels, [red, red, red, blue, blue, blue]);
        assert_eq!(picture.shrunk([1, 1]).pixels, [Color32::from_rgb(100, 0, 50)]);
        assert_eq!(picture.shrunk([4, 3]).size, [4, 3]);
        assert_eq!(picture.shrunk([4, 3]).pixels[4], Color32::from_rgb(100, 0, 50));
    }

    #[test]
    fn tiles_repeat_around_the_middle() {
        let mut tile = Picture::new([3, 3], Color32::WHITE);
        tile.pixels[0] = Color32::BLACK;
        let mut picture = Picture::new([10, 8], Color32::WHITE);
        picture.repeat(&tile);
        let black: Vec<usize> = (0..80).filter(|i| picture.pixels[*i] == Color32::BLACK).collect();
        assert!(black.contains(&(4 * 10 + 5)), "the middle");
        assert_eq!(black.len(), 3 * 3);
    }
}
