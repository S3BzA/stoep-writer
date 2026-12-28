//! Spelling for Afrikaans and isiZulu, from the word lists of the Centre for
//! Text Technology at North-West University.
//!
//! No list holds every word of either language. Afrikaans joins words
//! together, and isiZulu builds them from parts, so each has rules for words
//! that are not listed. `tools/word_lists.py` makes the files used here.

use std::collections::{HashMap, HashSet};
use std::io::Read;

use flate2::read::GzDecoder;

const AFRIKAANS: &[u8] = include_bytes!("../../../assets/dictionaries/af.txt.gz");
const AFRIKAANS_EXTRA: &str = include_str!("../../../assets/dictionaries/af_extra.txt");
const ISIZULU: &[u8] = include_bytes!("../../../assets/dictionaries/zu.txt.gz");
const ISIZULU_EXTRA: &str = include_str!("../../../assets/dictionaries/zu_extra.txt");
const ISIZULU_SWAPS: &str = include_str!("../../../assets/dictionaries/zu_swaps.txt");

/// The shortest word that Afrikaans may join to another.
const JOINED: usize = 4;

pub struct WordList {
    /// Ordinary words, in the order of their bytes, one per line.
    text: String,
    starts: Vec<u32>,
    /// Words that need their capitals, by how they look without them.
    capitals: HashMap<String, Vec<String>>,
    /// Accepted but never suggested.
    coarse: HashSet<String>,
    rules: Rules,
}

enum Rules {
    Afrikaans,
    IsiZulu(Box<Swaps>),
}

impl WordList {
    pub fn afrikaans() -> Self {
        Self::read(AFRIKAANS, AFRIKAANS_EXTRA, |_| Rules::Afrikaans)
    }

    pub fn isizulu() -> Self {
        Self::read(ISIZULU, ISIZULU_EXTRA, |list| {
            Rules::IsiZulu(Box::new(Swaps::new(ISIZULU_SWAPS, list)))
        })
    }

    fn read(packed: &[u8], extra: &str, rules: impl FnOnce(&Self) -> Rules) -> Self {
        let mut all = String::new();
        GzDecoder::new(packed).read_to_string(&mut all).expect("the bundled word list is whole");
        let mut parts = all.split("\n\n");
        let mut part = || parts.next().unwrap_or("");
        let (ordinary, capitals, coarse) = (part(), part(), part());
        let mut words: Vec<&str> = ordinary.lines().collect();
        let mut proper: Vec<&str> = capitals.lines().collect();
        for word in extra_words(extra) {
            let is_ordinary = !word.contains(char::is_uppercase);
            if is_ordinary { words.push(word) } else { proper.push(word) }
        }
        words.sort_unstable();
        words.dedup();
        let mut text = String::with_capacity(ordinary.len() + 1024);
        let mut starts = Vec::with_capacity(words.len() + 1);
        for word in words {
            starts.push(text.len() as u32);
            text.push_str(word);
        }
        starts.push(text.len() as u32);
        let mut capitals: HashMap<String, Vec<String>> = HashMap::new();
        for word in proper {
            capitals.entry(word.to_lowercase()).or_default().push(word.to_owned());
        }
        let coarse = coarse.lines().map(str::to_lowercase).collect();
        let mut list = Self { text, starts, capitals, coarse, rules: Rules::Afrikaans };
        list.rules = rules(&list);
        list
    }

    fn word(&self, i: usize) -> &str {
        &self.text[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        (0..self.starts.len() - 1).map(|i| self.word(i))
    }

    /// Whether `word`, in small letters, is listed.
    fn lists(&self, word: &str) -> bool {
        let (mut lo, mut hi) = (0, self.starts.len() - 1);
        while lo < hi {
            let mid = lo.midpoint(hi);
            match self.word(mid).cmp(word) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return true,
            }
        }
        false
    }

    /// Whether `word` is right as it is written, capitals included.
    pub fn knows(&self, word: &str) -> bool {
        let lower = word.to_lowercase();
        let shouted = !word.contains(char::is_lowercase);
        // Any other capital in the middle is a slip, unless it is in a name.
        let is_plain = shouted || !word.chars().skip(1).any(char::is_uppercase);
        if is_plain && (self.lists(&lower) || self.coarse.contains(&lower)) {
            return true;
        }
        if let Some(proper) = self.capitals.get(&lower) {
            let as_listed = |p: &String| p == word || starts_sentence(p, word);
            // Written without its capitals, no rule makes up for that.
            return shouted
                || proper.iter().any(as_listed)
                || matches!(&self.rules, Rules::IsiZulu(swaps) if swaps.is_prefixed_name(word));
        }
        match &self.rules {
            Rules::Afrikaans => self.is_joined(word, &lower),
            Rules::IsiZulu(swaps) => {
                swaps.is_prefixed_name(word) || is_plain && swaps.allow(self, &lower)
            }
        }
    }

    /// kombuisvenster, staatstoelaag, Karoobossie.
    fn is_joined(&self, word: &str, lower: &str) -> bool {
        if word.contains(['-', '\'']) || word.len() != lower.len() {
            return false;
        }
        let first = |part: &str, cut: usize| {
            self.lists(part)
                || self.capitals.get(part).is_some_and(|proper| {
                    proper.iter().any(|p| word.get(..cut).is_some_and(|w| w == p))
                })
        };
        let cuts = lower.char_indices().map(|(at, _)| at).skip(JOINED);
        cuts.filter(|&cut| lower[cut..].chars().count() >= JOINED)
            .filter(|&cut| self.lists(&lower[cut..]))
            .any(|cut| {
                let part = &lower[..cut];
                first(part, cut)
                    // The s that joins many of them.
                    || part.strip_suffix('s').is_some_and(|p| p.chars().count() >= JOINED && self.lists(p))
            })
    }

    /// The start of a word such as i-TV or kwi-Facebook.
    pub fn is_start(&self, part: &str) -> bool {
        match &self.rules {
            Rules::Afrikaans => false,
            Rules::IsiZulu(swaps) => swaps.starts.contains_key(&part.to_lowercase()),
        }
    }

    /// ubab for ubaba, where isiZulu drops the last vowel in speech.
    pub fn knows_shortened(&self, part: &str) -> bool {
        matches!(self.rules, Rules::IsiZulu(_))
            && part.chars().count() > 2
            && ['a', 'e', 'i', 'o', 'u'].iter().any(|vowel| self.knows(&format!("{part}{vowel}")))
    }

    /// The nearest words, best first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        const FURTHEST: f32 = 2.2;
        let lower: Vec<char> = word.to_lowercase().chars().collect();
        // One wrong letter in a short word already makes it another word.
        let furthest = if lower.len() < 5 { 1.2 } else { FURTHEST };
        let mut near: Vec<(f32, String)> = Vec::new();
        // A missing h is the commonest slip in isiZulu: isikhati.
        let h = if matches!(self.rules, Rules::IsiZulu(_)) { 0.5 } else { 1.0 };
        let mut row = Distance { h, ..Default::default() };
        let mut offer = |candidate: &str, shown: &str, extra: f32| {
            if let Some(d) = row.between(&lower, candidate, furthest - extra) {
                near.push((d + extra, shown.to_owned()));
            }
        };
        for listed in self.words() {
            offer(listed, listed, 0.0);
        }
        for (plain, proper) in &self.capitals {
            for name in proper {
                // Only its capitals may be missing.
                offer(plain, name, 0.05);
            }
        }
        if let Rules::IsiZulu(swaps) = &self.rules {
            for candidate in one_change(&lower) {
                if !self.lists(&candidate) && swaps.allow(self, &candidate) {
                    offer(&candidate, &candidate, 0.1);
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let begins = word.chars().next().is_some_and(char::is_uppercase);
        let shouted = word.chars().count() > 1 && !word.contains(char::is_lowercase);
        let mut out: Vec<String> = Vec::new();
        for (_, found) in near {
            let found = if shouted {
                found.to_uppercase()
            } else if begins {
                capitalised(&found)
            } else {
                found
            };
            if !out.contains(&found) {
                out.push(found);
            }
            if out.len() == 6 {
                break;
            }
        }
        out
    }
}

pub fn extra_words(list: &str) -> impl Iterator<Item = &str> {
    list.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty())
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// KwaMashu at the start of a sentence, where it is kwaMashu elsewhere.
fn starts_sentence(listed: &str, word: &str) -> bool {
    listed.starts_with(char::is_lowercase) && capitalised(listed) == word
}

/// Which beginnings and endings of isiZulu words can take each other's place.
struct Swaps {
    starts: HashMap<String, Vec<String>>,
    ends: HashMap<String, Vec<String>>,
    /// Runs of four letters that occur in listed words.
    runs: Vec<bool>,
}

const LONGEST_START: usize = 10;
const LONGEST_END: usize = 6;
/// The least that must be left once the beginning is taken off, or the
/// ending, or both. Less than this could be any word at all.
const STEM: usize = 4;
const STEM_BEFORE_END: usize = 6;
const STEM_BETWEEN: usize = 7;
/// a to z, and the edge of the word.
const LETTERS: usize = 27;

fn letters(word: &str) -> Option<Vec<usize>> {
    let inner = word.bytes().map(|b| b.is_ascii_lowercase().then(|| usize::from(b - b'a')));
    let edge = || std::iter::once(Some(LETTERS - 1));
    edge().chain(inner).chain(edge()).collect()
}

fn runs(letters: &[usize]) -> impl Iterator<Item = usize> {
    letters.windows(4).map(|run| run.iter().fold(0, |n, l| n * LETTERS + l))
}

impl Swaps {
    fn new(pairs: &str, list: &WordList) -> Self {
        let mut starts: HashMap<String, Vec<String>> = HashMap::new();
        let mut ends = starts.clone();
        for (a, b) in pairs.lines().filter_map(|l| l.split_once(' ')) {
            let is_start = a.ends_with('-');
            let map = if is_start { &mut starts } else { &mut ends };
            let bare = |s: &str| s.trim_matches('-').to_owned();
            map.entry(bare(a)).or_default().push(bare(b));
            map.entry(bare(b)).or_default().push(bare(a));
        }
        let mut seen = vec![0_u8; LETTERS.pow(4)];
        for word in list.words().filter_map(letters) {
            for run in runs(&word) {
                seen[run] = seen[run].saturating_add(1);
            }
        }
        Self { starts, ends, runs: seen.iter().map(|n| *n >= 3).collect() }
    }

    fn allow(&self, list: &WordList, word: &str) -> bool {
        let Some(letters) = letters(word) else { return false };
        if !runs(&letters).all(|run| self.runs[run]) {
            return false;
        }
        let mut other = String::new();
        if self.start_fits(list, word, STEM, &mut other) {
            return true;
        }
        for cut in word.len().saturating_sub(LONGEST_END)..=word.len() {
            let (stem, end) = word.split_at(cut);
            if stem.len() < STEM_BEFORE_END {
                continue;
            }
            for swap in self.ends.get(end).into_iter().flatten() {
                let whole = format!("{stem}{swap}");
                if list.lists(&whole) || self.start_fits(list, &whole, STEM_BETWEEN, &mut other) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the word is listed with some other beginning.
    fn start_fits(&self, list: &WordList, word: &str, stem: usize, other: &mut String) -> bool {
        let longest = LONGEST_START.min(word.len().saturating_sub(stem));
        (0..=longest).filter(|_| word.len() >= stem).any(|cut| {
            let (start, rest) = word.split_at(cut);
            self.starts.get(start).into_iter().flatten().any(|swap| {
                other.clear();
                other.push_str(swap);
                other.push_str(rest);
                list.lists(other)
            })
        })
    }

    /// uThandi, kwaMashu, baseThekwini: the capital marks a name, and names
    /// are the writer's business.
    fn is_prefixed_name(&self, word: &str) -> bool {
        // At the start of a sentence, the first letter is a capital too.
        let Some(at) = word.char_indices().skip(1).find(|(_, c)| c.is_uppercase()) else {
            return false;
        };
        let (start, name) = word.split_at(at.0);
        let start = start.to_lowercase();
        start.len() <= LONGEST_START
            && start.ends_with(['a', 'e', 'i', 'o', 'u', 'm', 'n'])
            && name.chars().skip(1).all(char::is_lowercase)
            && name.chars().count() > 1
            && letters(&start).is_some_and(|l| runs(&l[..l.len() - 1]).all(|run| self.runs[run]))
    }
}

/// Everything one slip away from `word`.
fn one_change(word: &[char]) -> Vec<String> {
    let mut out = Vec::new();
    let mut put = |start: &[char], middle: &[char], end: &[char]| {
        out.push(start.iter().chain(middle).chain(end).collect());
    };
    for i in 0..=word.len() {
        let (start, rest) = word.split_at(i);
        for c in 'a'..='z' {
            put(start, &[c], rest);
            if let [_, after @ ..] = rest {
                put(start, &[c], after);
            }
        }
        if let [_, after @ ..] = rest {
            put(start, &[], after);
        }
        if let [a, b, after @ ..] = rest {
            put(start, &[*b, *a], after);
        }
    }
    out
}

/// How far apart two words are, counting likely slips as less than others.
#[derive(Default)]
struct Distance {
    rows: [Vec<f32>; 3],
    /// What a missing h counts for.
    h: f32,
    other: Vec<char>,
}

pub(crate) fn unmarked(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ä' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' => 'y',
        c => c,
    }
}

impl Distance {
    fn between(&mut self, word: &[char], other: &str, furthest: f32) -> Option<f32> {
        const VOWELS: &str = "aeiouy";
        // Bytes are at least as many as letters.
        if other.len() + 2 < word.len() {
            return None;
        }
        self.other.clear();
        self.other.extend(other.chars());
        let other = &self.other;
        if other.len().abs_diff(word.len()) > 2 {
            return None;
        }
        let [before, last, row] = &mut self.rows;
        last.clear();
        last.extend((0..=other.len()).map(|i| i as f32));
        for (i, &a) in word.iter().enumerate() {
            row.clear();
            row.push((i + 1) as f32);
            let mut least = row[0];
            for (j, &b) in other.iter().enumerate() {
                let (x, y) = (unmarked(a), unmarked(b));
                let swap = if a == b {
                    0.0
                } else if x == y {
                    0.3
                } else if VOWELS.contains(x) && VOWELS.contains(y) {
                    0.8
                } else {
                    1.0
                };
                // A letter too many or too few is likelier where it is double.
                let extra = if i > 0 && word[i - 1] == a { 0.6 } else { 1.0 };
                let missing = if j > 0 && other[j - 1] == b {
                    0.6
                } else if b == 'h' {
                    self.h
                } else {
                    1.0
                };
                let mut best = (last[j] + swap).min(last[j + 1] + extra).min(row[j] + missing);
                if i > 0 && j > 0 && a == other[j - 1] && b == word[i - 1] {
                    best = best.min(before[j - 1] + if a == b { 0.0 } else { 0.7 });
                }
                // First letters are seldom wrong.
                if i == 0 && j == 0 && x != y {
                    best += 0.3;
                }
                row.push(best);
                least = least.min(best);
            }
            if least > furthest {
                return None;
            }
            std::mem::swap(before, last);
            std::mem::swap(last, row);
        }
        last.last().copied().filter(|d| *d <= furthest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn afrikaans_joins_words() {
        let list = WordList::afrikaans();
        for word in ["kombuisvenster", "Kombuisvenster", "môre", "MÔRE", "hoendervleispastei"] {
            assert!(list.knows(word), "{word}");
        }
        for word in ["kombuisvenstre", "mōre", "skryfd", "hoendervleispasteii", "kaapstad"] {
            assert!(!list.knows(word), "{word}");
        }
        assert!(list.knows("Kaapstad") && list.knows("KAAPSTAD"));
    }

    #[test]
    fn isizulu_builds_words_from_parts() {
        let list = WordList::isizulu();
        // None of these are listed as they stand.
        for word in ["kumasipala", "zikamasipala", "lwezempilo", "nemiphakathi"] {
            assert!(!list.lists(word), "{word} is listed, so it tests nothing");
            assert!(list.knows(word), "{word}");
        }
        for word in ["uThandi", "UThandi", "kwaMashu", "KwaMashu", "eThekwini", "SAWUBONA"] {
            assert!(list.knows(word), "{word}");
        }
        for word in ["kumasiapla", "umfnaa", "ngiyabnga", "xqzthandi", "sawubOna"] {
            assert!(!list.knows(word), "{word}");
        }
    }

    /// Lists and rules in one place, so that a change to either shows.
    #[test]
    fn stories_are_left_alone() {
        let underlined = |list: &WordList, text: &str| -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric() && !"’-".contains(c))
                .map(|w| w.trim_matches('’').replace('’', "'"))
                .filter(|w| w.chars().count() > 1 && !list.knows(w))
                .collect()
        };
        let afrikaans = "Dit was laat in die middag toe Hannes die ou bakkie voor die plaashuis \
            stilhou. Die stof het nog lank in die lug bly hang. “Jy’s laat,” sê sy ma vanaf die \
            stoep. ’n Hadida skree iewers agter die windpomp. Môre sou hy die begrafnisreëlings \
            tref, die dominee bel, die toebroodjies bestel. Die kinders slaap al lankal, \
            ingekruip onder die lappieskombers, terwyl die nagwind deur die bloekombome suis.";
        assert_eq!(underlined(&WordList::afrikaans(), afrikaans), [""; 0]);
        let isizulu = "Kwakusebusuku lapho uThandi efika ekhaya. Umnyango wawuvuliwe. “Mama?” \
            wabiza, kodwa akekho owaphendula. Wabeka isikhwama sakhe phansi wase engena \
            ekhishini. Itiye lalisashisa etafuleni. Ngaphandle kwakukhala inja, umoya uvunguza \
            emithini. Wahlala phansi, wabheka isithombe sikababa wakhe, wakhala.";
        assert_eq!(underlined(&WordList::isizulu(), isizulu), [""; 0]);
    }

    #[test]
    fn the_nearest_words_come_first() {
        let first = |list: &WordList, word: &str| list.suggest(word).into_iter().next();
        let afrikaans = WordList::afrikaans();
        for (wrong, right) in [
            ("wereld", "wêreld"),
            ("reen", "reën"),
            ("kaapstad", "Kaapstad"),
            ("winkle", "winkel"),
            ("Vrydgag", "Vrydag"),
        ] {
            assert_eq!(first(&afrikaans, wrong).as_deref(), Some(right), "{wrong}");
        }
        let isizulu = WordList::isizulu();
        for (wrong, right) in
            [("ngiyabnga", "ngiyabonga"), ("sawubna", "sawubona"), ("isikhati", "isikhathi")]
        {
            assert_eq!(first(&isizulu, wrong).as_deref(), Some(right), "{wrong}");
        }
        // Rules make suggestions too.
        assert!(isizulu.suggest("kumasiapla").contains(&"kumasipala".to_owned()));
    }
}
