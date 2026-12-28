//! Who is named in which chapter, and who might deserve a note.

use std::collections::{HashMap, HashSet};

use super::{Spot, Text, Word};
use crate::language::Language;

/// Parts of a name that many people share.
const TITLES: [&str; 46] = [
    "a",
    "an",
    "the",
    "of",
    "and",
    "mr",
    "mrs",
    "ms",
    "miss",
    "dr",
    "prof",
    "professor",
    "sir",
    "lady",
    "lord",
    "king",
    "queen",
    "captain",
    "sergeant",
    "inspector",
    "aunt",
    "uncle",
    "father",
    "mother",
    "brother",
    "sister",
    "old",
    "van",
    "von",
    "der",
    "den",
    "de",
    "du",
    "la",
    "le",
    "mnr",
    "mev",
    "mej",
    "oom",
    "tannie",
    "ouma",
    "oupa",
    "die",
    "umama",
    "ubaba",
    "gogo",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    /// How often they are named in each chapter.
    pub named: Vec<usize>,
    /// Where each chapter first names them.
    pub first: Vec<Option<Spot>>,
}

impl Person {
    pub fn total(&self) -> usize {
        self.named.iter().sum()
    }

    pub fn chapters(&self) -> usize {
        self.named.iter().filter(|n| **n > 0).count()
    }

    /// The longest run of chapters they are missing from between two they are
    /// in: the first of it, and how many.
    pub fn away(&self) -> Option<(usize, usize)> {
        let present: Vec<usize> =
            (0..self.named.len()).filter(|chapter| self.named[*chapter] > 0).collect();
        let gaps = present.windows(2).map(|pair| (pair[0] + 1, pair[1] - pair[0] - 1));
        gaps.filter(|(_, long)| *long > 0).max_by_key(|(first, long)| (*long, usize::MAX - first))
    }

    /// How many chapters name both.
    pub fn shared(&self, other: &Self) -> usize {
        self.named.iter().zip(&other.named).filter(|(a, b)| **a > 0 && **b > 0).count()
    }
}

/// What a word may stand for: “Thandi’s” is Thandi, and so is “uThandi” in
/// isiZulu.
fn stems(word: &str, zulu: bool) -> Vec<String> {
    let mut out = vec![word.to_owned()];
    let plain = word.split_once('\'').map_or(word, |(stem, _)| stem);
    let first = plain.split('-').next().unwrap_or(plain);
    // An isiZulu prefix, which is a capital itself at the start of a
    // sentence. It ends in a vowel, unlike that of McDonald.
    let mut letters = plain.char_indices().skip(1).filter(|_| zulu);
    let inner = letters.find(|(at, c)| *at <= 5 && c.is_uppercase()).map(|(at, _)| at);
    let inner = inner
        .filter(|at| plain[..*at].ends_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']))
        .map(|at| &plain[at..])
        .filter(|rest| rest.chars().skip(1).any(char::is_lowercase));
    out.extend([plain, first].into_iter().chain(inner).map(str::to_owned));
    out.dedup();
    out
}

fn is_capital(word: &str) -> bool {
    word.chars().next().is_some_and(char::is_uppercase)
}

/// Counts how often each of these people is named. The first of their names
/// counts in full and in part, and any others only as they are written: “He
/// Who Must Not Be Named” is not every “he”.
pub fn people(text: &Text, called: &[Vec<String>], languages: &[Language]) -> Vec<Person> {
    let zulu = languages.contains(&Language::IsiZulu);
    let split = |name: &str| -> Vec<String> {
        name.split(|c: char| !(c.is_alphanumeric() || matches!(c, '\'' | '’' | '-')))
            .filter(|part| !part.is_empty())
            .map(|part| part.replace('’', "'").to_lowercase())
            .collect()
    };
    // Every way of writing somebody, from the longest to the shortest.
    let mut ways: HashMap<String, Vec<(Vec<String>, usize)>> = HashMap::new();
    let known: Vec<Vec<Vec<String>>> =
        called.iter().map(|names| names.iter().map(|name| split(name)).collect()).collect();
    for (who, names) in known.iter().enumerate() {
        let mut add = |way: Vec<String>| {
            if let Some(first) = way.first().cloned() {
                ways.entry(first).or_default().push((way, who));
            }
        };
        let Some((own, also)) = names.split_first() else { continue };
        let others: Vec<&Vec<Vec<String>>> =
            known.iter().enumerate().filter(|(i, _)| *i != who).map(|(_, names)| names).collect();
        add(own.clone());
        for name in also.iter().filter(|name| !others.iter().any(|names| names.contains(name))) {
            add(name.clone());
        }
        for part in own.iter().filter(|_| own.len() > 1) {
            let shared = others.iter().any(|names| {
                names.first().is_some_and(|name| name.contains(part))
                    || names.iter().any(|name| name[..] == [part.clone()])
            });
            if !shared && !TITLES.contains(&part.as_str()) && part.chars().count() > 1 {
                add(vec![part.clone()]);
            }
        }
    }
    ways.values_mut().for_each(|ways| ways.sort_by_key(|(way, _)| usize::MAX - way.len()));

    let chapters = text.chapters.len();
    let mut people: Vec<Person> = called
        .iter()
        .map(|names| Person {
            name: names.first().cloned().unwrap_or_default(),
            named: vec![0; chapters],
            first: vec![None; chapters],
        })
        .collect();
    let mut at = 0;
    while at < text.words.len() {
        let here = &text.words[at];
        let found = stems(&here.text, zulu).iter().find_map(|stem| {
            let ways = ways.get(&stem.to_lowercase())?;
            ways.iter().find(|(way, _)| {
                if let [_] = way[..] {
                    // Grace is a person, and grace is not.
                    return is_capital(stem);
                }
                let rest = text.words.get(at + 1..at + way.len()).unwrap_or_default();
                rest.len() + 1 == way.len()
                    && rest.iter().zip(&way[1..]).all(|(word, part)| {
                        word.sentence == here.sentence
                            && stems(&word.text, zulu).iter().any(|s| s.to_lowercase() == *part)
                    })
            })
        });
        match found {
            Some((way, who)) => {
                let person = &mut people[*who];
                person.named[here.chapter] += 1;
                let end = text.words[at + way.len() - 1].spot.end;
                person.first[here.chapter].get_or_insert(Spot { end, ..here.spot });
                at += way.len();
            }
            None => at += 1,
        }
    }
    people
}

/// Words that are always written with a capital, in the middle of a sentence
/// too, with how often: people, places and days.
pub fn capitalised(text: &Text) -> HashMap<String, usize> {
    #[derive(Default)]
    struct Seen {
        small: usize,
        /// With a capital that is not there because a sentence starts.
        chosen: usize,
        all: usize,
        name: String,
    }
    let mut seen: HashMap<String, Seen> = HashMap::new();
    let mut before: Option<&Word> = None;
    for word in &text.words {
        let name = bare(&word.text);
        let entry = seen.entry(name.to_lowercase()).or_default();
        entry.all += 1;
        if !is_capital(name) {
            entry.small += 1;
        } else {
            // A quotation inside a sentence starts with a capital too.
            let follows = before.is_some_and(|b| {
                b.spot.block == word.spot.block && b.spot.end + 1 == word.spot.start
            });
            entry.chosen += usize::from(!word.opens && follows);
            if entry.name.is_empty() || !word.opens {
                entry.name = name.to_owned();
            }
        }
        before = Some(word);
    }
    let is_name = |s: &Seen| s.chosen >= 2 && s.small * 20 <= s.all;
    let shouted = |name: &str| name.chars().all(|c| !c.is_lowercase());
    seen.into_values()
        .filter(|s| is_name(s) && !shouted(&s.name))
        .map(|s| (s.name, s.all))
        .collect()
}

/// Without an ending such as ’s.
pub fn bare(word: &str) -> &str {
    word.strip_suffix("'s").or_else(|| word.strip_suffix("'S")).unwrap_or(word)
}

/// Names that appear often but that nobody has made a note of, most frequent
/// first.
pub fn unnoted<'a>(
    capitalised: &HashMap<String, usize>,
    noted: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    const OFTEN: usize = 5;
    let noted: HashSet<String> = noted
        .into_iter()
        .flat_map(|name| name.split(|c: char| !c.is_alphanumeric()))
        .map(str::to_lowercase)
        .collect();
    let mut found: Vec<(&String, &usize)> = capitalised
        .iter()
        .filter(|(name, n)| {
            let lower = name.to_lowercase();
            **n >= OFTEN
                && !noted.contains(&lower)
                && !TITLES.contains(&lower.as_str())
                && !DATES.contains(&lower.trim_end_matches('s'))
        })
        .collect();
    found.sort_by_key(|(name, n)| (usize::MAX - **n, *name));
    found.into_iter().map(|(name, _)| name.clone()).collect()
}

const DATES: [&str; 40] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "christma",
    "easter",
    "english",
    "afrikaans",
    "god",
    "maandag",
    "dinsdag",
    "woensdag",
    "donderdag",
    "vrydag",
    "saterdag",
    "sondag",
    "januarie",
    "februarie",
    "maart",
    "mei",
    "junie",
    "julie",
    "augustus",
    "oktober",
    "desember",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::Language;
    use crate::markdown;

    fn read(text: &str) -> Text {
        Text::read(&markdown::read(text), &[Language::English])
    }

    fn counted(text: &str, names: &[&str]) -> Vec<Vec<usize>> {
        counted_in(Language::English, text, names)
    }

    /// Other names follow the first after a comma.
    fn counted_in(language: Language, text: &str, names: &[&str]) -> Vec<Vec<usize>> {
        let called: Vec<Vec<String>> =
            names.iter().map(|n| n.split(", ").map(str::to_owned).collect()).collect();
        people(&read(text), &called, &[language]).into_iter().map(|p| p.named).collect()
    }

    #[test]
    fn people_are_known_by_every_form_of_their_name() {
        let text = "# One\n\nThandi Mokoena came. Thandi’s hat fell, and Mokoena laughed.\n\n\
                    # Two\n\nNobody.\n\n# Three\n\nThey saw uThandi, and UThandi saw them.\n";
        let zulu = |names| counted_in(Language::IsiZulu, text, names);
        assert_eq!(zulu(&["Thandi Mokoena"]), [[3, 0, 2]]);
        assert_eq!(zulu(&["thandi"]), [[2, 0, 2]]);
        assert_eq!(counted(text, &["thandi"]), [[2, 0, 0]], "not a prefix in English");
    }

    #[test]
    fn a_name_inside_another_is_somebody_else() {
        let text = "# One\n\nDonald met McDonald and MacDonald.\n";
        for language in [Language::English, Language::IsiZulu] {
            assert_eq!(counted_in(language, text, &["Donald", "Ronald McDonald"]), [[1], [1]]);
        }
    }

    #[test]
    fn people_are_known_by_other_names_too() {
        let text = "# One\n\nTom Riddle left. Lord Voldemort came back, and Voldemort’s snake. \
                    He said nothing. The boss was Tom. Dark clouds came for the Dark Lord. They \
                    feared he who must not be named.\n";
        let tom = "Tom Riddle, Voldemort, Lord Voldemort, the Dark Lord, He Who Must Not Be Named";
        assert_eq!(counted(text, &[tom]), [[6]]);
        assert_eq!(counted(text, &["Tom Riddle, the boss"]), [[3]]);
        // What two people are both called is neither, but a chosen name goes
        // before part of somebody else’s.
        assert_eq!(counted(text, &["Tom, the boss", "Harry, the boss"]), [[2], [0]]);
        assert_eq!(counted("# One\n\nRiddle.\n", &["Tom, Riddle", "Mary Riddle"]), [[1], [0]]);
    }

    #[test]
    fn people_who_share_a_name_are_told_apart() {
        let text = "# One\n\nJan Botha met Sarie Botha. Botha is a common name, said Sarie.\n\n\
                    Ouma slept. Ouma Sannie did not. By the grace of God, Grace came with \
                    the old man, and an old lamp.\n";
        let names = ["Jan Botha", "Sarie Botha", "Ouma", "Ouma Sannie", "Grace", "The Old Man"];
        assert_eq!(counted(text, &names), [[1], [2], [1], [1], [1], [1]]);
        assert_eq!(counted(text, &["", "  "]), [[0], [0]]);
    }

    #[test]
    fn absences_and_meetings_are_noticed() {
        let person = |named: &[usize]| Person {
            name: String::new(),
            named: named.to_vec(),
            first: Vec::new(),
        };
        let thandi = person(&[2, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 0, 0]);
        assert_eq!(thandi.away(), Some((4, 3)), "not counting the end");
        assert_eq!(person(&[0, 1, 1, 0]).away(), None);
        assert_eq!(thandi.shared(&person(&[1, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0])), 2);
        assert_eq!((thandi.total(), thandi.chapters()), (7, 3));
    }

    #[test]
    fn names_are_noticed_without_a_note() {
        let line = "Then Pieter came to Calvinia on Friday. The Dog barked. “You,” said Pieter. ";
        let text = read(&format!("# One\n\n{}\n\nThe dog and the dog slept.\n", line.repeat(6)));
        let found = capitalised(&text);
        assert_eq!(found.get("Pieter"), Some(&12));
        assert!(!found.contains_key("Then") && !found.contains_key("The"));
        assert_eq!(unnoted(&found, ["The town of Calvinia"]), ["Pieter"]);
        let days = [("Sundays".to_owned(), 9), ("Christmas".to_owned(), 9)].into();
        assert!(unnoted(&days, []).is_empty());
    }
}
