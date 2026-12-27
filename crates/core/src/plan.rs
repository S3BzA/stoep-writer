//! A story plan: ideas on cards, joined by lines. Kept in `plan.toml`.

use serde::{Deserialize, Serialize};

/// Room a card takes up when finding a free place for another, in points.
const STEP: (f32, f32) = (250.0, 92.0);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: u32,
    /// The idea. For a note, its title when last seen.
    #[serde(default)]
    pub text: String,
    /// The middle of the card.
    pub x: f32,
    pub y: f32,
    /// The note this card stands for, as a path inside the `notes` folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    /// Pairs of cards that are joined.
    pub links: Vec<(u32, u32)>,
    pub cards: Vec<Card>,
}

impl Plan {
    /// Repairs what someone may have edited by hand.
    pub fn tidy(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.cards.retain(|c| {
            (c.note.is_some() || !c.text.trim().is_empty())
                && c.x.is_finite()
                && c.y.is_finite()
                && seen.insert(c.id)
        });
        for (a, b) in std::mem::take(&mut self.links) {
            self.join(a, b);
        }
    }

    pub fn card(&self, id: u32) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn card_mut(&mut self, id: u32) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    pub fn add(&mut self, text: &str, (x, y): (f32, f32)) -> u32 {
        let id = self.cards.iter().map(|c| c.id).max().map_or(1, |n| n.saturating_add(1));
        let (x, y) = (x.round(), y.round());
        self.cards.push(Card { id, text: text.to_owned(), x, y, note: None });
        id
    }

    /// Takes a card and its lines away.
    pub fn remove(&mut self, id: u32) {
        self.cards.retain(|c| c.id != id);
        self.links.retain(|(a, b)| *a != id && *b != id);
    }

    /// Draws a line between two cards, unless there is one.
    pub fn join(&mut self, a: u32, b: u32) {
        let known = self.card(a).is_some() && self.card(b).is_some();
        if known && a != b && !self.links.iter().any(|l| *l == (a, b) || *l == (b, a)) {
            self.links.push((a, b));
        }
    }

    pub fn part(&mut self, a: u32, b: u32) {
        self.links.retain(|l| *l != (a, b) && *l != (b, a));
    }

    fn is_free(&self, x: f32, y: f32) -> bool {
        !self.cards.iter().any(|c| (c.x - x).abs() < STEP.0 * 0.9 && (c.y - y).abs() < STEP.1 * 0.9)
    }

    /// A free place at, or else near, a point.
    pub fn place_near(&self, x: f32, y: f32) -> (f32, f32) {
        (0..)
            .flat_map(|ring: i32| {
                (-ring..=ring)
                    .flat_map(move |row| (-ring..=ring).map(move |column| (row, column)))
                    .filter(move |(row, column)| row.abs().max(column.abs()) == ring)
            })
            .map(|(row, column)| (x + column as f32 * STEP.0, y + row as f32 * STEP.1))
            .find(|(x, y)| self.is_free(*x, *y))
            .expect("there is always room further out")
    }

    /// A free place beside a card for an idea that follows from it. Ideas
    /// grow away from the middle: first beside, then above and below.
    pub fn place_beside(&self, id: u32) -> (f32, f32) {
        let Some(card) = self.card(id) else { return self.place_near(0.0, 0.0) };
        let from = self.links.iter().find_map(|(a, b)| (*b == id).then(|| self.card(*a))?);
        let side = if from.is_some_and(|from| from.x > card.x) { -1.0 } else { 1.0 };
        // The first card spreads both ways, the others only outwards.
        let sides = if from.is_none() { vec![side, -side] } else { vec![side] };
        const ROWS: [f32; 5] = [0.0, -1.0, 1.0, -2.0, 2.0];
        sides
            .into_iter()
            .flat_map(|side| ROWS.map(|row| (card.x + side * STEP.0, card.y + row * STEP.1)))
            .find(|(x, y)| self.is_free(*x, *y))
            .unwrap_or_else(|| self.place_near(card.x + side * STEP.0, card.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ideas_never_land_on_each_other() {
        let mut plan = Plan::default();
        let first = plan.add("Karoo", (0.0, 0.0));
        let mut last = first;
        for i in 0..40 {
            let from = if i % 3 == 0 { last } else { first };
            let at = plan.place_beside(from);
            assert!(plan.is_free(at.0, at.1));
            last = plan.add("Idea", at);
            plan.join(from, last);
            let (x, y) = plan.place_near(0.0, 0.0);
            assert!(plan.is_free(x, y));
        }
        assert_eq!((plan.cards.len(), plan.links.len()), (41, 40));
    }

    #[test]
    fn lines_join_two_different_cards_once() {
        let mut plan = Plan::default();
        let (a, b) = (plan.add("A", (0.0, 0.0)), plan.add("B", (300.0, 0.0)));
        for (from, to) in [(a, b), (b, a), (a, a), (a, 99)] {
            plan.join(from, to);
        }
        assert_eq!(plan.links, [(a, b)]);
        plan.remove(b);
        assert!(plan.links.is_empty());
    }

    #[test]
    fn a_plan_edited_by_hand_is_repaired() {
        let text = "links = [[1, 2], [2, 1], [1, 7]]\n\
            [[cards]]\nid = 1\ntext = \"One\"\nx = 0\ny = 0\n\
            [[cards]]\nid = 2\ntext = \"Two\"\nx = 5\ny = nan\n\
            [[cards]]\nid = 1\ntext = \"Again\"\nx = 0\ny = 0\n";
        let mut plan: Plan = toml::from_str(text).unwrap();
        plan.tidy();
        assert_eq!(plan.cards.len(), 1);
        assert!(plan.links.is_empty());
    }
}
