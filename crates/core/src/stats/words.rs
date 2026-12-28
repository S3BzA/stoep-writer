//! The words of a book: which are used most, which too often, and which only
//! once.

use std::collections::{HashMap, HashSet};

use super::people::bare;
use super::{Spot, Text};
use crate::language::Language;

/// Every word, counted.
#[derive(Clone, Debug, Default)]
pub struct Tally {
    pub entries: Vec<Entry>,
    /// For each word of the text, its entry.
    places: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// In small letters, unless it is a name.
    pub word: String,
    pub count: usize,
    pub first: Spot,
    pub is_name: bool,
    /// One of the small words that hold every sentence together.
    pub is_common: bool,
}

/// An unusual word that comes back too soon.
#[derive(Clone, Debug, PartialEq)]
pub struct Echo {
    pub word: String,
    pub first: Spot,
    pub again: Spot,
}

impl Tally {
    /// `names` are the words that are always written with a capital.
    pub fn new(text: &Text, names: &HashMap<String, usize>, languages: &[Language]) -> Self {
        let common: HashSet<&str> = languages.iter().flat_map(|l| lists(*l).common()).collect();
        let names: HashMap<String, &String> =
            names.keys().map(|name| (name.to_lowercase(), name)).collect();
        let mut tally = Self::default();
        let mut known: HashMap<String, usize> = HashMap::new();
        for word in &text.words {
            let lower = bare(&word.text).to_lowercase();
            let at = *known.entry(lower).or_insert_with_key(|lower| {
                let name = names.get(lower);
                tally.entries.push(Entry {
                    word: name.map_or_else(|| lower.clone(), |name| (*name).clone()),
                    count: 0,
                    first: word.spot,
                    is_name: name.is_some(),
                    is_common: common.contains(lower.as_str()) || is_small(lower),
                });
                tally.entries.len() - 1
            });
            tally.entries[at].count += 1;
            tally.places.push(at);
        }
        tally
    }

    /// The words that say what the book is about, most used first.
    pub fn often(&self) -> Vec<&Entry> {
        let mut found: Vec<&Entry> =
            self.entries.iter().filter(|e| !e.is_common && e.count > 1).collect();
        found.sort_by_key(|e| (usize::MAX - e.count, &e.word));
        found
    }

    /// Words that writers reach for without noticing, most used first.
    pub fn leaned_on(&self, languages: &[Language]) -> Vec<&Entry> {
        let crutches: HashSet<&str> =
            languages.iter().flat_map(|l| lists(*l).crutches.split_whitespace()).collect();
        let is_crutch = |e: &&Entry| crutches.contains(e.word.as_str()) && e.count > 2;
        let mut found: Vec<&Entry> = self.entries.iter().filter(is_crutch).collect();
        found.sort_by_key(|e| (usize::MAX - e.count, &e.word));
        found
    }

    /// How many different words there are.
    pub fn different(&self) -> usize {
        self.entries.len()
    }

    /// Words that are in the book only once, the longest first.
    pub fn once(&self) -> Vec<&Entry> {
        let mut found: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| e.count == 1 && !e.is_common && !e.is_name)
            .filter(|e| e.word.chars().all(char::is_alphabetic))
            .collect();
        found.sort_by_key(|e| (usize::MAX - e.word.chars().count(), &e.word));
        found
    }

    /// Runs of words that come back again and again, with how often and where
    /// the first is.
    pub fn phrases(&self, text: &Text, most: usize) -> Vec<(String, usize, Spot)> {
        const LONGEST: usize = 6;
        let mut runs: HashMap<&[usize], (usize, usize)> = HashMap::new();
        for start in 0..text.words.len() {
            for long in 2..=LONGEST {
                let Some(last) = text.words.get(start + long - 1) else { break };
                let before = &text.words[start + long - 2];
                // Only a space between them, so that they can be searched for.
                let follows =
                    last.spot.block == before.spot.block && last.spot.start == before.spot.end + 1;
                if last.sentence != before.sentence || !follows {
                    break;
                }
                if long < 3 {
                    continue;
                }
                let run = runs.entry(&self.places[start..start + long]).or_insert((0, start));
                run.0 += 1;
            }
        }
        // “Shook his head” says something. “One of the” does not.
        let says = |run: &[usize]| {
            let telling = run.iter().filter(|at| {
                let entry = &self.entries[**at];
                !entry.is_common && !entry.is_name
            });
            telling.count() >= if run.len() > 4 { 1 } else { 2 }
        };
        let mut found: Vec<(&[usize], usize, usize)> = runs
            .into_iter()
            .filter(|(run, (count, _))| *count > 2 && says(run))
            .map(|(run, (count, start))| (run, count, start))
            .collect();
        found.sort_by_key(|(run, count, start)| (usize::MAX - count * (run.len() - 1), *start));
        let mut kept: Vec<(&[usize], usize, usize)> = Vec::new();
        for (run, count, start) in found {
            if kept.len() == most {
                break;
            }
            // Not another piece of the same phrase.
            if !kept.iter().any(|(other, ..)| overlap(run, other)) {
                kept.push((run, count, start));
            }
        }
        kept.sort_by_key(|(_, count, start)| (usize::MAX - count, *start));
        kept.into_iter()
            .map(|(run, count, start)| {
                let words = &text.words[start..start + run.len()];
                let spelt: Vec<&str> = run
                    .iter()
                    .zip(words)
                    .map(|(at, word)| {
                        let entry = &self.entries[*at];
                        if entry.is_name || word.text == "I" { &word.text } else { &entry.word }
                    })
                    .map(String::as_str)
                    .collect();
                let spot = Spot { end: words[run.len() - 1].spot.end, ..words[0].spot };
                (spelt.join(" "), count, spot)
            })
            .collect()
    }

    /// Unusual words that are used twice within a few lines, in the order of
    /// the book.
    pub fn echoes(&self, text: &Text, most: usize) -> Vec<Echo> {
        const NEAR: usize = 35;
        let rare = 3 + text.words.len() / 25_000;
        let mut last: HashMap<usize, usize> = HashMap::new();
        let mut found = Vec::new();
        for (at, (word, entry_at)) in text.words.iter().zip(&self.places).enumerate() {
            let entry = &self.entries[*entry_at];
            let unusual = (2..=rare).contains(&entry.count)
                && !entry.is_common
                && !entry.is_name
                && entry.word.chars().count() > 4
                && entry.word.chars().all(char::is_alphabetic);
            if !unusual {
                continue;
            }
            if let Some(before) = last.insert(*entry_at, at)
                && at - before <= NEAR
                // “Never, never” is on purpose.
                && at - before > 2
                && text.words[before].chapter == word.chapter
            {
                let first = text.words[before].spot;
                let echo = Echo { word: entry.word.clone(), first, again: word.spot };
                found.push((entry.count, at - before, at, echo));
            }
        }
        found.sort_by_key(|(count, apart, at, _)| (*count, *apart, *at));
        found.truncate(most);
        found.sort_by_key(|(_, _, at, _)| *at);
        found.into_iter().map(|(.., echo)| echo).collect()
    }
}

/// Whether two runs are pieces of one phrase: one inside the other, or the
/// end of one the start of the other.
fn overlap(a: &[usize], b: &[usize]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let inside = long.windows(short.len()).any(|part| part == short);
    let joins = |a: &[usize], b: &[usize]| (2..short.len()).any(|n| a[a.len() - n..] == b[..n]);
    inside || joins(a, b) || joins(b, a)
}

/// Letters, figures, and short forms such as “didn’t”.
fn is_small(lower: &str) -> bool {
    let shortened = ["n't", "'ll", "'re", "'ve", "'d", "'m", "'t"];
    lower.chars().count() < 3
        || !lower.contains(char::is_alphabetic)
        || shortened.iter().any(|end| lower.ends_with(end))
}

struct Lists {
    common: &'static str,
    crutches: &'static str,
}

impl Lists {
    fn common(&self) -> impl Iterator<Item = &'static str> + use<> {
        self.common.split_whitespace()
    }
}

fn lists(language: Language) -> &'static Lists {
    match language {
        Language::English => &ENGLISH,
        Language::Afrikaans => &AFRIKAANS,
        Language::IsiZulu => &ISIZULU,
    }
}

const ENGLISH: Lists = Lists {
    common: "a about above after again against all along also although always am among an and \
        another any anyone anything are around as asked at away back be because been before behind \
        being below beneath beside between beyond both but by came can cannot come could did do \
        does doing done down during each either else enough even ever every everyone everything \
        few first for from get gets getting go goes going gone got had has have having he her here hers \
        herself him himself his how however i if in inside into is it its itself just knew know \
        last less let like made make many may maybe me might mine more most much must my myself near \
        neither never next no nobody none nor not nothing now of off often on once one ones only \
        onto or other others our ours ourselves out outside over own perhaps put quite rather \
        really said same saw say says see seen shall she should since so some somebody someone \
        something somewhere still such take than that the their theirs them themselves then there \
        these they thing things this those though three through till to together told too took \
        toward towards two under until up upon us very was we well went were what whatever when \
        where whether which while who whole whom whose why will with within without would yet you \
        your yours yourself",
    crutches: "actually almost basically began completely definitely exactly finally glanced \
        grinned heard just knew literally looked maybe nodded only perhaps quickly quite really \
        realised realized seemed shrugged sighed simply slightly slowly smiled somehow somewhat \
        started stared suddenly then thought totally truly turned very watched felt wondered",
};

const AFRIKAANS: Lists = Lists {
    common: "aan af agter al alle alles almal altyd as baie begin binne bo by daar daardie dan \
        dat deur die dink dis dit doen een eers eerste ek elke en enige ensovoorts gaan geen gehad \
        gekom gemaak gesê gevra geweet gewees haar had hê het hier hierdie hoe hoekom hom hul \
        hulle hy iemand iets in is jou jouself jul julle jy kan kom kon kry laat langs lank maak \
        maar meer met mos moes moet my myself na naby nadat net niemand niks nie nog nooit nou of \
        om omdat onder ons ook oor op saam sal sê self se sien sit so sommer sonder soos sou steeds \
        sy syself te teen ter terug terwyl toe tog tot tussen twee uit van vir voor vra waar \
        waarom wanneer want was wat weer weet wees weg wie wil word wou",
    crutches: "amper begin baie eintlik effens frons gedink glimlag gou heeltemal knik kyk miskien \
        net nogal opeens plotseling regtig seker skielik skouers stadig sommer sug toe tog",
};

const ISIZULU: Lists = Lists {
    common: "abanye ake akukho bakhe bakithi bami bathi bese bona bonke cha emva enye esho eyakhe \
        eyami futhi ibe impela ingabe kanje kanjani kant kanti kanye kepha khona kithi kodwa \
        konke kubo kufanele kuhle kukhona kulo kule kuleli kulesi kulokho kulolu kume kuphela \
        kusho kusukela kuthiwa kuye kuze kwabe kwakhe kwakukhona kwami kwathi labo laba lakhe \
        lami lapha lapho lawa lawo leli lelo lena lesi leso lezi lezo lokhu lokho lolo lolu lonke \
        mina naye nakhu nami nalo nani nabo ngaleso ngakho ngalokho ngani ngaphandle ngaphansi \
        ngase ngathi ngenkathi ngesikhathi ngoba ngokuthi nguye njalo nje njenga njengoba nokho \
        noma okwakhe okwami omunye onke phakathi phansi phela phezu phezulu phinde sakhe sami \
        sase sengathi sezwa sonke thina ube ubani ukuba ukuthi ukuze uma uthe uthi wabe wabo \
        wakhe wami wase wathi wena wonke yabo yakhe yami yase yathi yebo yena yini yonke zakhe \
        zami zathi zonke",
    crutches: "cishe futhi impela kakhulu kancane manje mhlawumbe ngempela ngokushesha nje phela",
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown;
    use crate::stats::people::capitalised;
    use crate::stats::quote;

    fn tally(text: &str, language: Language) -> (Text, Tally) {
        let text = Text::read(&markdown::read(text), &[language]);
        let tally = Tally::new(&text, &capitalised(&text), &[language]);
        (text, tally)
    }

    fn words(entries: &[&Entry]) -> Vec<(String, usize)> {
        entries.iter().map(|e| (e.word.clone(), e.count)).collect()
    }

    #[test]
    fn often_used_words_leave_out_the_small_ones() {
        let text = "The river ran, and the River’s stones shone. Then Pieter saw the river. \
                    “It’s Pieter’s,” said Pieter, and he didn’t look. So did Pieter.";
        let (_, found) = tally(text, Language::English);
        let expected = [("Pieter".to_owned(), 4), ("river".to_owned(), 3)];
        assert_eq!(words(&found.often()), expected);
        assert!(found.often()[0].is_name && !found.often()[1].is_name);
        let (_, found) = tally("Die reën en die wind. Die reën het gekom.", Language::Afrikaans);
        assert_eq!(words(&found.often()), [("reën".to_owned(), 2)]);
    }

    #[test]
    fn crutches_and_single_uses_are_counted() {
        let text = "Suddenly it rained. She suddenly just looked. It was suddenly extraordinary.";
        let (_, found) = tally(text, Language::English);
        assert_eq!(words(&found.leaned_on(&[Language::English])), [("suddenly".to_owned(), 3)]);
        let once: Vec<_> = found.once().iter().map(|e| e.word.clone()).collect();
        assert_eq!(once, ["extraordinary", "looked", "rained"]);
        assert_eq!(found.different(), 8);
    }

    #[test]
    fn phrases_are_found_once_and_whole() {
        let text = "He shook his head slowly. One of the dogs left. She shook his head slowly. \
                    One of the cats left. They shook his head. One of the birds left. I went. \
                    Rain fell, again. Rain fell, again. Rain fell, again.";
        let (text, tally) = tally(text, Language::English);
        let found = tally.phrases(&text, 5);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].0.as_str(), found[0].1), ("shook his head", 3));
    }

    #[test]
    fn echoes_are_unusual_words_close_together() {
        let filler = "It was there and then it was not there for them. ".repeat(20);
        let text = format!(
            "The lantern swung. Nobody saw the lantern fall. {filler} A kettle. {filler} The \
             kettle sang. Never, never. Quickly, quickly."
        );
        let doc = markdown::read(&text);
        let (text, tally) = tally(&text, Language::English);
        let found = tally.echoes(&text, 5);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(quote(&doc, found[0].again), "lantern");
        assert!(found[0].first.start < found[0].again.start);
    }
}
