//! Finds a place for every word of a word cloud.

use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// The smallest and largest letters, for a cloud of its full width.
const SIZES: (f32, f32) = (15.0, 64.0);

/// Wider than it is high, like the words in it.
pub const FLAT: f32 = 0.4;

/// How large to write words that are used this often, compared with the first,
/// which is used most.
pub fn sizes(counts: &[usize], scale: f32) -> Vec<f32> {
    let most = counts.first().copied().unwrap_or(1).max(1) as f32;
    let least = counts.last().copied().unwrap_or(1) as f32;
    let spread = (most.sqrt() - least.sqrt()).max(0.1);
    let (small, large) = SIZES;
    // With few differences, nothing should shout.
    let large = large.min(small + 18.0 * (most - least + 1.0).sqrt());
    let part = |count: usize| ((count as f32).sqrt() - least.sqrt()) / spread;
    counts.iter().map(|c| (small + (large - small) * part(*c)) * scale).collect()
}

/// Puts boxes around the first one, as close as they fit without touching,
/// and no wider than `width`. The middle is at zero. A box that is too wide by
/// itself gets no place. `flat` is how high the cloud is for its width.
pub fn place(boxes: &[Vec2], width: f32, flat: f32) -> Vec<Option<Rect>> {
    let mut placed: Vec<Option<Rect>> = Vec::new();
    for size in boxes {
        if size.x > width {
            placed.push(None);
            continue;
        }
        let mut angle = 0.0_f32;
        let spot = loop {
            let away = angle * 0.9;
            let at = vec2(angle.cos() * away, angle.sin() * away * flat);
            let rect = Rect::from_center_size(Pos2::ZERO + at, *size);
            let fits = rect.left() >= -width / 2.0 && rect.right() <= width / 2.0;
            if fits && !placed.iter().flatten().any(|other| other.intersects(rect)) {
                break rect;
            }
            // Even steps along the spiral.
            angle += 4.0 / (away + 4.0);
        };
        placed.push(Some(spot));
    }
    placed
}

/// The room that all of them need together.
pub fn bounds(placed: &[Option<Rect>]) -> Rect {
    placed.iter().flatten().fold(Rect::NOTHING, |all, rect| all.union(*rect))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stay_apart_and_inside() {
        let boxes: Vec<Vec2> =
            (0..70).map(|i| vec2(220.0 - 2.0 * i as f32, 50.0 - 0.5 * i as f32)).collect();
        let placed = place(&boxes, 600.0, FLAT);
        assert_eq!(placed.iter().flatten().count(), 70);
        for (i, a) in placed.iter().flatten().enumerate() {
            assert!(a.left() >= -300.0 && a.right() <= 300.0);
            for b in placed.iter().flatten().skip(i + 1) {
                assert!(!a.shrink(0.01).intersects(*b), "{a:?} {b:?}");
            }
        }
        let area: f32 = boxes.iter().map(|b| b.x * b.y).sum();
        let all = bounds(&placed);
        assert!(area / all.area() > 0.45, "too loose: {}", area / all.area());
        assert_eq!(place(&[vec2(700.0, 10.0), vec2(10.0, 10.0)], 600.0, FLAT)[0], None);
    }

    #[test]
    fn letters_grow_with_use() {
        let found = sizes(&[100, 50, 2], 1.0);
        assert_eq!((found[0], found[2]), (64.0, 15.0));
        assert!(found[1] > 15.0 && found[1] < 64.0);
        assert!(sizes(&[3, 3], 1.0)[0] < 20.0);
        assert!(sizes(&[], 1.0).is_empty());
    }
}
