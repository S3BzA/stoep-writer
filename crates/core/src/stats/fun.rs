//! How long it takes to read, and which famous book is as long.

/// Words a minute, for most people.
const READING: usize = 240;
const ALOUD: usize = 150;

/// A book many people know, and about how many words it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub title: &'static str,
    pub words: usize,
}

const fn known(title: &'static str, words: usize) -> Known {
    Known { title, words }
}

/// Published counts, which differ a little from one edition to the next.
const SHELF: [Known; 23] = [
    known("The Tale of Peter Rabbit", 1_000),
    known("The Yellow Wallpaper", 6_000),
    known("The Little Prince", 16_500),
    known("The Old Man and the Sea", 27_000),
    known("Animal Farm", 30_000),
    known("Charlotte’s Web", 32_000),
    known("The Lion, the Witch and the Wardrobe", 38_500),
    known("The Great Gatsby", 47_000),
    known("Brave New World", 64_000),
    known("The Catcher in the Rye", 73_500),
    known("Harry Potter and the Philosopher’s Stone", 77_000),
    known("Nineteen Eighty-Four", 89_000),
    known("The Hobbit", 95_000),
    known("To Kill a Mockingbird", 100_000),
    known("Wuthering Heights", 108_000),
    known("Pride and Prejudice", 122_000),
    known("Dracula", 160_000),
    known("Jane Eyre", 184_000),
    known("Moby-Dick", 209_000),
    known("Middlemarch", 316_000),
    known("Anna Karenina", 350_000),
    known("The Lord of the Rings", 480_000),
    known("War and Peace", 587_000),
];

/// Where a book stands on the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// About as long as this one.
    pub like: Option<Known>,
    /// The longest one it has passed.
    pub passed: Option<Known>,
    /// The next one to pass.
    pub next: Option<Known>,
}

pub fn compare(words: usize) -> Place {
    let near = |k: &&Known| k.words.abs_diff(words) * 20 <= k.words;
    let like = SHELF.iter().filter(near).min_by_key(|k| k.words.abs_diff(words));
    let next = SHELF.iter().find(|k| k.words > words && Some(*k) != like);
    let passed = SHELF.iter().rfind(|k| k.words <= words && Some(*k) != like);
    Place { like: like.copied(), passed: passed.copied(), next: next.copied() }
}

/// Minutes to read this many words, and to read them aloud.
pub fn minutes(words: usize) -> (usize, usize) {
    (words.div_ceil(READING), words.div_ceil(ALOUD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn books_stand_in_order() {
        assert!(SHELF.windows(2).all(|pair| pair[0].words < pair[1].words));
        let titles = |words: usize| {
            let place = compare(words);
            [place.like, place.passed, place.next].map(|k| k.map(|k| k.title))
        };
        assert_eq!(titles(10), [None, None, Some("The Tale of Peter Rabbit")]);
        let farm = [Some("Animal Farm"), Some("The Old Man and the Sea"), Some("Charlotte’s Web")];
        assert_eq!(titles(29_500), farm);
        let between = [None, Some("The Great Gatsby"), Some("Brave New World")];
        assert_eq!(titles(55_000), between);
        assert_eq!(titles(900_000), [None, Some("War and Peace"), None]);
    }

    #[test]
    fn reading_takes_time() {
        assert_eq!(minutes(0), (0, 0));
        assert_eq!(minutes(2400), (10, 16));
    }
}
