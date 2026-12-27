//! What each pattern is made of.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use eframe::egui::{Shape, Stroke, Vec2, vec2};

use super::{Dice, Pattern, Pen, Repeat, contours};

const SAME: Vec2 = Vec2::splat(1.0);

/// Draws one tile, and returns its size.
pub fn draw(pen: &mut Pen, pattern: Pattern) -> Vec2 {
    let (repeat, motif): (Repeat, fn(&mut Pen, &Repeat)) = match pattern {
        Pattern::Contours => {
            for (number, points) in contours::lines() {
                // Every fifth is heavier, as on a map.
                pen.stroke.width = if number % 5 == 0 { 2.0 } else { 1.0 };
                pen.line(&points);
            }
            return contours::TILE;
        }
        Pattern::Stoep => {
            (Repeat { step: vec2(132.0, 132.0), count: (1, 1), stagger: false }, stoep)
        }
        Pattern::Stars => (Repeat { step: SKY, count: (1, 1), stagger: false }, stars),
        Pattern::Ferns => {
            (Repeat { step: vec2(118.0, 118.0), count: (1, 2), stagger: true }, ferns)
        }
        Pattern::Clouds => {
            (Repeat { step: vec2(176.0, 96.0), count: (6, 6), stagger: true }, clouds)
        }
        Pattern::Waves => (Repeat { step: vec2(88.0, 22.0), count: (1, 2), stagger: true }, waves),
        Pattern::Coral => {
            (Repeat { step: vec2(150.0, 128.0), count: (7, 6), stagger: true }, coral)
        }
        Pattern::Leather => {
            (Repeat { step: vec2(76.0, 42.0), count: (1, 2), stagger: true }, leather)
        }
        Pattern::Blossom => {
            (Repeat { step: vec2(132.0, 98.0), count: (6, 6), stagger: true }, blossom)
        }
        Pattern::Proteas => {
            (Repeat { step: vec2(118.0, 112.0), count: (2, 2), stagger: true }, proteas)
        }
    };
    motif(pen, &repeat);
    repeat.tile()
}

/// One of two, taking turns.
fn turns(column: i32, row: i32) -> bool {
    (column + row).rem_euclid(2) == 0
}

fn stoep(pen: &mut Pen, repeat: &Repeat) {
    const TILE: f32 = 132.0;
    for (_, _, at) in repeat.places() {
        pen.at(at + vec2(0.0, 0.4 * TILE), 0.0, Vec2::splat(TILE), |pen| {
            pen.ring(Vec2::ZERO, 0.03);
            for quarter in 0..4 {
                let angle = quarter as f32 * FRAC_PI_2;
                pen.turned(angle, |pen| {
                    pen.path(
                        "M0 .07C.02 .15 .07 .2 .078 .27C.083 .32 .05 .35 .045 .41L-.045 .41\
                         C-.05 .35 -.083 .32 -.078 .27C-.07 .2 -.02 .15 0 .07Z",
                    );
                    pen.path("M0 .07L0 .235");
                    pen.ring(vec2(0.0, 0.25), 0.015);
                    // A quarter of the diamond that four tiles share.
                    pen.path("M.4 .5L.5 .4");
                });
                pen.turned(angle + FRAC_PI_4, |pen| {
                    pen.path("M0 .15C.07 .24 .07 .36 0 .47C-.07 .36 -.07 .24 0 .15Z");
                });
            }
        });
    }
}

/// Stars by their true places in the sky: right ascension and declination in
/// degrees, and how bright they are (less is brighter).
struct Constellation {
    /// In the patch of sky that repeats.
    at: Vec2,
    /// Points on the screen for each degree.
    scale: f32,
    /// Half a turn for those seen to the north from South Africa.
    turn: f32,
    stars: &'static [(f32, f32, f32)],
    lines: &'static [(usize, usize)],
}

/// Laid out so that the best known are beside the page while writing.
const SKY: Vec2 = vec2(1360.0, 900.0);

const CONSTELLATIONS: [Constellation; 6] = [
    // The Southern Cross and the two Pointers.
    Constellation {
        at: vec2(-440.0, 170.0),
        scale: 14.0,
        turn: 0.5,
        stars: &[
            (186.65, -63.10, 0.8),
            (191.93, -59.69, 1.3),
            (187.79, -57.11, 1.6),
            (183.79, -58.75, 2.8),
            (185.34, -60.40, 3.6),
            (219.90, -60.83, 0.0),
            (210.96, -60.37, 0.6),
        ],
        lines: &[(0, 2), (1, 3)],
    },
    // Orion, upside down as he is here.
    Constellation {
        at: vec2(655.0, 200.0),
        scale: 8.6,
        turn: PI - 0.25,
        stars: &[
            (88.79, 7.41, 0.5),
            (81.28, 6.35, 1.6),
            (83.00, -0.30, 2.2),
            (84.05, -1.20, 1.7),
            (85.19, -1.94, 1.8),
            (86.94, -9.67, 2.1),
            (78.63, -8.20, 0.1),
            (83.82, -5.91, 2.8),
            (83.78, 9.93, 3.4),
        ],
        lines: &[(0, 1), (0, 4), (1, 2), (2, 3), (3, 4), (4, 5), (2, 6), (5, 6), (0, 8), (1, 8)],
    },
    // The Scorpion.
    Constellation {
        at: vec2(-430.0, 540.0),
        scale: 7.6,
        turn: 0.35,
        stars: &[
            (241.36, -19.81, 2.6),
            (240.08, -22.62, 2.3),
            (239.71, -26.11, 2.9),
            (245.30, -25.59, 2.9),
            (247.35, -26.43, 1.0),
            (248.97, -28.22, 2.8),
            (252.54, -34.29, 2.3),
            (252.97, -38.05, 3.0),
            (253.65, -42.36, 3.6),
            (258.04, -43.24, 3.3),
            (264.33, -43.00, 1.9),
            (266.90, -40.13, 3.0),
            (265.62, -39.03, 2.4),
            (263.40, -37.10, 1.6),
        ],
        lines: &[
            (0, 1),
            (1, 2),
            (1, 3),
            (3, 4),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 8),
            (8, 9),
            (9, 10),
            (10, 11),
            (11, 12),
            (12, 13),
        ],
    },
    // The Great Dog, with Sirius.
    Constellation {
        at: vec2(650.0, 560.0),
        scale: 9.0,
        turn: PI + 0.3,
        stars: &[
            (101.29, -16.72, -1.0),
            (95.67, -17.96, 2.0),
            (105.76, -23.83, 3.0),
            (107.10, -26.39, 1.8),
            (104.66, -28.97, 1.5),
            (111.02, -29.30, 2.4),
        ],
        lines: &[(0, 1), (0, 2), (2, 3), (3, 4), (3, 5)],
    },
    // The Archer, better known as the Teapot.
    Constellation {
        at: vec2(110.0, 640.0),
        scale: 9.0,
        turn: 0.15,
        stars: &[
            (276.04, -34.38, 1.8),
            (275.25, -29.83, 2.7),
            (276.99, -25.42, 2.8),
            (271.45, -30.42, 3.0),
            (281.41, -26.99, 3.2),
            (283.82, -26.30, 2.0),
            (286.74, -27.67, 3.3),
            (285.65, -29.88, 2.6),
        ],
        lines: &[
            (0, 1),
            (1, 2),
            (0, 3),
            (1, 3),
            (2, 4),
            (1, 4),
            (4, 5),
            (5, 6),
            (6, 7),
            (4, 7),
            (0, 7),
        ],
    },
    // The Southern Triangle.
    Constellation {
        at: vec2(100.0, 270.0),
        scale: 9.0,
        turn: -0.4,
        stars: &[(252.17, -69.03, 1.9), (238.79, -63.43, 2.8), (229.73, -68.68, 2.9)],
        lines: &[(0, 1), (1, 2), (0, 2)],
    },
];

fn stars(pen: &mut Pen, repeat: &Repeat) {
    for (column, row, at) in repeat.places() {
        for c in &CONSTELLATIONS {
            constellation(pen, at + c.at, c);
        }
        // Dust between them.
        let mut dice = Dice::for_place(column, row);
        for _ in 0..340 {
            let place = at + vec2(dice.roll() - 0.5, dice.roll()) * SKY;
            pen.dot(place, dice.between(0.6, 1.4), pen.stroke.color);
        }
    }
}

fn constellation(pen: &mut Pen, at: Vec2, c: &Constellation) {
    let count = c.stars.len() as f32;
    let middle = c.stars.iter().fold(Vec2::ZERO, |sum, s| sum + vec2(s.0, s.1)) / count;
    let squeeze = middle.y.to_radians().cos();
    pen.at(at, c.turn, SAME, |pen| {
        // East is to the left when north is up.
        let places: Vec<Vec2> = (c.stars.iter())
            .map(|s| vec2((middle.x - s.0) * squeeze, middle.y - s.1) * c.scale)
            .collect();
        for (a, b) in c.lines {
            let (a, b) = (places[*a], places[*b]);
            let gap = (b - a).normalized() * 8.0;
            if (b - a).length() > 21.0 {
                pen.line(&[a + gap, b - gap]);
            }
        }
        for (place, star) in places.iter().zip(c.stars) {
            sparkle(pen, *place, (6.8 - 1.15 * star.2).clamp(2.8, 7.4));
        }
    });
}

/// A star with four long points, drawn upright whichever way the sky is turned.
fn sparkle(pen: &mut Pen, at: Vec2, radius: f32) {
    let middle = pen.place(at);
    let colour = pen.stroke.color;
    let core = radius * 0.3;
    // Two thin diamonds across each other, since a star is not a round shape.
    for long in [vec2(radius, 0.0), vec2(0.0, radius)] {
        let wide = vec2(long.y, long.x) * (core / radius);
        let points = [long, wide, -long, -wide].map(|v| middle + v).to_vec();
        pen.shapes.push(Shape::convex_polygon(points, colour, Stroke::NONE));
    }
}

fn ferns(pen: &mut Pen, repeat: &Repeat) {
    for (_, row, at) in repeat.places() {
        let way = if row.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
        pen.at(at + vec2(0.0, 84.0), way * 0.35, vec2(way, 1.0) * 0.72, frond);
        // A young leaf, still curled up.
        pen.at(at + vec2(way * 60.0, 78.0), 0.0, vec2(way, 1.0) * 0.85, |pen| {
            let mut curl: Vec<Vec2> =
                (0..36).map(|i| i as f32 * 0.31).map(|t| Vec2::angled(t) * t).collect();
            curl.extend([vec2(8.6, 5.0), vec2(6.5, 13.0), vec2(3.8, 22.0), vec2(2.0, 34.0)]);
            pen.line(&curl);
        });
    }
}

fn frond(pen: &mut Pen) {
    const LEAVES: usize = 20;
    let (mut at, mut lean) = (Vec2::ZERO, 0.0_f32);
    let mut stem = vec![at];
    let mut leaves = Vec::new();
    for i in 0..LEAVES {
        lean += 0.75 / LEAVES as f32;
        at += vec2(lean.sin(), -lean.cos()) * 7.5;
        stem.push(at);
        if i >= 3 {
            let along = (i - 3) as f32 / (LEAVES - 2) as f32;
            let young = if i < 6 { 0.62 + 0.1 * (i - 2) as f32 } else { 1.0 };
            leaves.push((at, lean, 31.0 * (1.0 - along).powf(0.8) * young + 3.0));
        }
    }
    pen.line(&stem);
    for (at, lean, long) in leaves {
        for side in [-1.0, 1.0] {
            pen.at(at, lean + side * 1.12, vec2(1.0, long / 30.0), |pen| {
                pen.path("M0 0C3 -9 2.6 -22 0 -30C-2.6 -22 -3 -9 0 0Z");
            });
        }
    }
}

fn clouds(pen: &mut Pen, repeat: &Repeat) {
    for (column, row, place) in repeat.places() {
        let mut dice = Dice::for_place(column, row);
        let large = (column + 2 * row).rem_euclid(3) != 0;
        let at = place + vec2(dice.between(-10.0, 10.0), 48.0 + dice.between(-6.0, 6.0));
        let scale = if large { 1.2 } else { 0.92 };
        pen.at(at, 0.0, vec2(if dice.roll() < 0.5 { -1.0 } else { 1.0 }, 1.0) * scale, |pen| {
            pen.path(
                "M-34 0C-50 0 -54 -20 -37 -23C-38 -42 -10 -48 -2 -33C8 -46 32 -40 30 -23\
                 C48 -24 50 0 34 0Z",
            );
            pen.path("M-24 -22C-20 -29 -10 -29 -6 -23M10 -25C13 -31 21 -31 24 -26");
        });
        if turns(column, row) {
            for (at, scale) in [(vec2(86.0, -40.0), 0.85), (vec2(106.0, -28.0), 0.62)] {
                pen.at(place + vec2(0.0, 48.0) + at, -0.15, SAME * scale, swallow);
            }
        }
    }
}

fn swallow(pen: &mut Pen) {
    pen.path("M-14 -5C-8 -9 -3 -6 0 0C3 -6 8 -9 14 -5");
}

fn waves(pen: &mut Pen, repeat: &Repeat) {
    const RADIUS: f32 = 44.0;
    // Each wave is partly behind the three in front of it.
    let front = [vec2(-RADIUS, RADIUS / 2.0), vec2(RADIUS, RADIUS / 2.0), vec2(0.0, RADIUS)];
    let mut arcs: Vec<Vec<Vec2>> = Vec::new();
    for part in [1.0, 0.72, 0.44] {
        let mut seen = Vec::new();
        const STEPS: usize = 48;
        for i in 0..=STEPS {
            let point = Vec2::angled(PI + PI * i as f32 / STEPS as f32) * RADIUS * part;
            if front.iter().all(|f| (point - *f).length() >= RADIUS - 0.5) {
                seen.push(point);
            } else if seen.len() > 1 {
                arcs.push(std::mem::take(&mut seen));
            } else {
                seen.clear();
            }
        }
        if seen.len() > 1 {
            arcs.push(seen);
        }
    }
    for (_, _, at) in repeat.places() {
        for arc in &arcs {
            let arc: Vec<Vec2> = arc.iter().map(|p| *p + at).collect();
            pen.line(&arc);
        }
    }
}

struct Branch {
    from: Vec2,
    to: Vec2,
    width: f32,
}

impl Branch {
    /// How far a point is from the skin; less than zero inside.
    fn distance(&self, p: Vec2) -> f32 {
        let along = self.to - self.from;
        let t = ((p - self.from).dot(along) / along.length_sq()).clamp(0.0, 1.0);
        (p - self.from - along * t).length() - self.width / 2.0
    }

    /// Round the branch and its two rounded ends.
    fn skin(&self) -> impl Iterator<Item = Vec2> {
        const ROUND: usize = 7;
        let along = self.to - self.from;
        let angle = along.angle();
        let end = move |middle: Vec2, from: f32| {
            (0..=ROUND).map(move |i| {
                middle + Vec2::angled(from + PI * i as f32 / ROUND as f32) * self.width / 2.0
            })
        };
        // Points along the sides, to notice where other branches leave.
        let side = move |from: Vec2, to: Vec2| {
            let steps = ((to - from).length() / 1.5).ceil() as usize;
            (1..steps).map(move |i| from + (to - from) * (i as f32 / steps as f32))
        };
        let out = Vec2::angled(angle + FRAC_PI_2) * self.width / 2.0;
        end(self.to, angle - FRAC_PI_2)
            .chain(side(self.to + out, self.from + out))
            .chain(end(self.from, angle + FRAC_PI_2))
            .chain(side(self.from - out, self.to - out))
            .chain([self.to - out])
    }
}

/// The outline of one coral, growing up from zero.
fn one_coral(dice: &mut Dice) -> Vec<Vec<Vec2>> {
    let mut branches = Vec::new();
    let lean = dice.between(-0.12, 0.12);
    for (angle, long) in [(-0.62, 21.0), (0.0, 25.0), (0.62, 21.0)] {
        let angle = angle + lean + dice.between(-0.1, 0.1);
        grow(&mut branches, dice, Vec2::ZERO, angle, long, 11.0, 3);
    }
    let mut outline = Vec::new();
    for (i, branch) in branches.iter().enumerate() {
        let hidden = |p: Vec2| {
            branches.iter().enumerate().any(|(j, other)| i != j && other.distance(p) < -0.05)
        };
        let mut seen: Vec<Vec2> = Vec::new();
        for point in branch.skin() {
            if !hidden(point) {
                // One long stretch needs no points along the way.
                if let [.., a, b] = seen[..]
                    && (b - a).normalized().dot((point - b).normalized()) > 0.9999
                {
                    seen.pop();
                }
                seen.push(point);
            } else if !seen.is_empty() {
                outline.push(std::mem::take(&mut seen));
            }
        }
        outline.push(seen);
    }
    outline.retain(|line| line.len() > 1);
    outline
}

fn coral(pen: &mut Pen, repeat: &Repeat) {
    let kinds: Vec<_> = (0..7).map(|kind| one_coral(&mut Dice::for_place(kind, 7))).collect();
    for (column, row, at) in repeat.places() {
        let mut dice = Dice::for_place(column, row);
        let kind = &kinds[(column + 3 * row).rem_euclid(7) as usize];
        let foot = at + vec2(dice.between(-8.0, 8.0), 112.0 + dice.between(-6.0, 6.0));
        let mirrored = if dice.roll() < 0.5 { -1.0 } else { 1.0 };
        pen.at(foot, 0.0, vec2(mirrored, 1.0), |pen| {
            for line in kind {
                pen.line(line);
            }
        });
    }
}

fn grow(
    out: &mut Vec<Branch>,
    dice: &mut Dice,
    from: Vec2,
    angle: f32,
    long: f32,
    width: f32,
    more: usize,
) {
    let to = from + vec2(angle.sin(), -angle.cos()) * long;
    out.push(Branch { from, to, width });
    if more == 0 {
        return;
    }
    for side in [-1.0, 1.0] {
        let angle = angle + side * dice.between(0.26, 0.52);
        // Now and then a branch stops short, as a knob.
        let (more, long) = if dice.roll() < 0.22 {
            (0, long * 0.5)
        } else {
            (more - 1, long * dice.between(0.72, 0.9))
        };
        grow(out, dice, to, angle, long, width * 0.86, more);
    }
}

fn leather(pen: &mut Pen, repeat: &Repeat) {
    for (_, _, at) in repeat.places() {
        pen.at(at + vec2(0.0, 12.0), 0.0, SAME, |pen| {
            for side in [-1.0, 1.0] {
                pen.at(Vec2::ZERO, 0.0, vec2(side, 1.0), |pen| {
                    pen.path("M5 5C15 11 27 23 33 37M7 2C20 10 30 21 36 34");
                });
            }
            pen.ring(Vec2::ZERO, 5.0);
            pen.ring(Vec2::ZERO, 2.2);
            pen.path("M0 8L0 17M-3 8L-5 14M3 8L5 14");
        });
    }
}

fn blossom(pen: &mut Pen, repeat: &Repeat) {
    for (column, row, at) in repeat.places() {
        let mut dice = Dice::for_place(column, row);
        let scale = if turns(column, row) { 1.0 } else { 0.72 };
        pen.at(at + vec2(0.0, 25.0), dice.between(0.0, TAU), SAME * scale, |pen| {
            for petal in 0..5 {
                pen.turned(petal as f32 * TAU / 5.0, |pen| {
                    pen.path("M0 -4C-13 -10 -12 -25 -4 -28L0 -24L4 -28C12 -25 13 -10 0 -4Z");
                    pen.path("M0 -6L0 -13");
                    pen.ring(vec2(0.0, -14.5), 1.3);
                });
            }
            pen.ring(Vec2::ZERO, 2.5);
        });
        for petal in [vec2(56.0, 14.0), vec2(74.0, 58.0), vec2(36.0, 72.0)] {
            let jitter = vec2(dice.between(-5.0, 5.0), dice.between(-4.0, 4.0));
            pen.at(at + petal + jitter, dice.between(0.0, TAU), SAME * 0.8, |pen| {
                pen.path("M0 10C-9 4 -9 -8 -2 -10L0 -7L2 -10C9 -8 9 4 0 10Z");
            });
        }
    }
}

fn proteas(pen: &mut Pen, repeat: &Repeat) {
    for (column, row, at) in repeat.places() {
        let lean = if turns(column, row) { 0.12 } else { -0.12 };
        pen.at(at + vec2(0.0, 60.0), lean, SAME * 0.88, protea);
    }
}

fn protea(pen: &mut Pen) {
    pen.path("M-2 0L-2.6 40L1.4 40L2 0");
    for side in [-1.0, 1.0] {
        pen.at(vec2(0.0, 30.0), 0.0, vec2(side, 1.0), |pen| {
            pen.cover("M1 0C10 -2 28 -10 33 -28C18 -27 6 -16 1 0Z");
            pen.path("M1 0Q14 -9 25 -21");
        });
    }
    // The pointed leaves round the flower, from the back to the front, with
    // the middle of it between them.
    let fan = |pen: &mut Pen, angles: &[f32], long: f32, wide: f32| {
        for angle in angles.iter().flat_map(|a| [-a, *a]).skip(usize::from(angles[0] == 0.0)) {
            let long = long - angle.abs() * 5.0;
            pen.at(Vec2::ZERO, angle, vec2(wide / 6.0, long / 60.0), |pen| {
                pen.cover("M-2.7 0C-6 -27 -6 -48 0 -60C6 -48 6 -27 2.7 0Z");
            });
        }
    };
    fan(pen, &[0.82, 0.58, 0.34, 0.11], 60.0, 6.5);
    pen.cover("M-19 -14C-22 -34 -11 -46 0 -47C11 -46 22 -34 19 -14Z");
    for i in -3..=3 {
        let i = i as f32;
        pen.path(&format!("M{} -14Q{} -32 {} {}", i * 5.2, i * 6.4, i * 2.6, i.abs() * 1.6 - 46.0));
    }
    fan(pen, &[0.95, 0.7, 0.46, 0.22], 37.0, 6.0);
    fan(pen, &[0.0], 37.0, 6.0);
    fan(pen, &[0.85, 0.45], 19.0, 5.5);
    fan(pen, &[0.0], 19.0, 5.5);
}
