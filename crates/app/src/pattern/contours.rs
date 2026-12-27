//! Lines of equal height over hills that do not exist.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use eframe::egui::{Vec2, vec2};

use super::Dice;

/// About how far hills and hollows are from each other.
const HILLS: f32 = 122.0;
/// How many there are before the land repeats.
const COUNT: (i32, i32) = (16, 10);
pub const TILE: Vec2 = vec2(HILLS * COUNT.0 as f32, HILLS * COUNT.1 as f32);
/// Between the points where the height is measured.
const GRID: f32 = HILLS / 15.0;
/// Lines go on past the edge of the tile, so that they meet the next one.
const MARGIN: f32 = 8.0 * GRID;
/// The climb from one line to the next.
const CLIMB: f32 = 0.115;
/// How many hills away still matter.
const REACH: i32 = 3;

struct Hill {
    /// Within its own square.
    top: Vec2,
    width: f32,
    height: f32,
}

struct Land(Vec<Hill>);

impl Land {
    fn new() -> Self {
        let places = (0..COUNT.1).flat_map(|row| (0..COUNT.0).map(move |column| (column, row)));
        let hill = |(column, row)| {
            let mut dice = Dice::for_place(column, row);
            Hill {
                top: vec2(dice.roll(), dice.roll()),
                width: dice.between(52.0, 145.0),
                height: dice.between(-0.45, 1.05),
            }
        };
        Self(places.map(hill).collect())
    }

    fn height(&self, at: Vec2) -> f32 {
        // Real slopes are never quite round. Whole numbers of bends, so that
        // these repeat as well.
        let turn = at / TILE * TAU;
        let at = at
            + vec2(
                16.0 * (5.0 * turn.y).sin() + 7.0 * (10.0 * turn.y + 5.0 * turn.x).sin(),
                14.0 * (7.0 * turn.x).sin() + 5.0 * (15.0 * turn.x).sin(),
            );
        let (column, row) = ((at.x / HILLS).floor() as i32, (at.y / HILLS).floor() as i32);
        let mut height = 0.0;
        for row in row - REACH..=row + REACH {
            for column in column - REACH..=column + REACH {
                let index = row.rem_euclid(COUNT.1) * COUNT.0 + column.rem_euclid(COUNT.0);
                let hill = &self.0[index as usize];
                let top = (vec2(column as f32, row as f32) + hill.top) * HILLS;
                let far = (at - top).length_sq() / (hill.width * hill.width);
                height += hill.height * (-far).exp();
            }
        }
        height
    }
}

/// One side of a square of the grid: its first corner, and whether it goes
/// down rather than across.
type Side = (usize, usize, bool);

/// The lines over one tile, each with its number, counting upwards.
pub fn lines() -> Vec<(i32, Vec<Vec2>)> {
    let land = Land::new();
    let across = ((TILE.x + 2.0 * MARGIN) / GRID).round() as usize + 1;
    let down = ((TILE.y + 2.0 * MARGIN) / GRID).round() as usize + 1;
    let place =
        |column: usize, row: usize| vec2(column as f32, row as f32) * GRID - Vec2::splat(MARGIN);
    let heights: Vec<f32> = (0..down)
        .flat_map(|row| (0..across).map(move |column| (column, row)))
        .map(|(column, row)| land.height(place(column, row)))
        .collect();
    let height = |column: usize, row: usize| heights[row * across + column];

    // Where each line crosses the squares, as pairs of sides that it joins.
    let mut crossings: BTreeMap<i32, BTreeMap<Side, Vec<Side>>> = BTreeMap::new();
    for row in 0..down - 1 {
        for column in 0..across - 1 {
            let corners =
                [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(c, r)| height(column + c, row + r));
            let low = corners.into_iter().fold(f32::MAX, f32::min);
            let high = corners.into_iter().fold(f32::MIN, f32::max);
            for number in (low / CLIMB).ceil() as i32..=(high / CLIMB).floor() as i32 {
                let level = number as f32 * CLIMB;
                let sides = [
                    (column, row, false),
                    (column + 1, row, true),
                    (column, row + 1, false),
                    (column, row, true),
                ];
                let crossed: Vec<Side> = (0..4)
                    .filter(|i| (corners[*i] < level) != (corners[(i + 1) % 4] < level))
                    .map(|i| sides[i])
                    .collect();
                for [a, b] in crossed.as_chunks().0 {
                    let joins = crossings.entry(number).or_default();
                    joins.entry(*a).or_default().push(*b);
                    joins.entry(*b).or_default().push(*a);
                }
            }
        }
    }

    let mut out = Vec::new();
    for (number, mut joins) in crossings {
        let level = number as f32 * CLIMB;
        let point = |(column, row, downwards): Side| {
            let next = if downwards { (column, row + 1) } else { (column + 1, row) };
            let (a, b) = (height(column, row), height(next.0, next.1));
            let (from, to) = (place(column, row), place(next.0, next.1));
            from + (to - from) * ((level - a) / (b - a)).clamp(0.0, 1.0)
        };
        // Lines that leave the area first, then the ones that go round.
        let ends: Vec<Side> =
            joins.iter().filter(|(_, to)| to.len() == 1).map(|(side, _)| *side).collect();
        let mut starts = ends.into_iter();
        while let Some(start) = starts.next().or_else(|| joins.keys().next().copied()) {
            let mut points = Vec::new();
            let mut side = Some(start);
            while let Some(here) = side {
                let Some(to) = joins.remove(&here) else {
                    // Round and back again.
                    points.push(point(here));
                    break;
                };
                points.push(point(here));
                side = to.iter().copied().find(|s| joins.contains_key(s));
                if side.is_none() && points.len() > 2 && to.contains(&start) {
                    side = Some(start);
                }
            }
            if points.len() > 2 {
                out.push((number, smooth(&points)));
            }
        }
    }
    out
}

/// Rounds off the corners: each point moves a little towards the middle of its
/// neighbours, twice.
fn smooth(points: &[Vec2]) -> Vec<Vec2> {
    let closed = points[0] == points[points.len() - 1];
    let last = points.len() - 1;
    let mut points = points.to_vec();
    for _ in 0..2 {
        points = (0..=last)
            .map(|i| {
                let (before, after) = match i {
                    _ if closed && (i == 0 || i == last) => (points[last - 1], points[1]),
                    _ if i == 0 || i == last => return points[i],
                    _ => (points[i - 1], points[i + 1]),
                };
                points[i] * 0.5 + (before + after) * 0.25
            })
            .collect();
    }
    points
}
