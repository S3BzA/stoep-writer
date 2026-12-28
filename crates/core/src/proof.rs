//! Spelling in every language a project is written in, and grammar for
//! South African English.
//!
//! English spelling uses the en_ZA dictionary that LibreOffice ships, plus a short
//! list of everyday South African words it lacks. Grammar uses Harper, whose
//! closest dialect is British, with everything that is a matter of taste
//! switched off: a novelist does not need telling to avoid long sentences.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;

use harper_core::linting::{LintGroup, LintKind, Suggestion};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document as Prose};

use crate::language::Language;
use crate::model::{Block, BlockKind};
use crate::wordlist::{WordList, extra_words};

const AFF: &str = include_str!("../../../assets/dictionaries/en_ZA.aff");
const DIC: &str = include_str!("../../../assets/dictionaries/en_ZA.dic");
const EXTRA: &str = include_str!("../../../assets/dictionaries/en_ZA_extra.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueKind {
    Spelling,
    Grammar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// Characters the issue covers, within its block.
    pub start: usize,
    pub end: usize,
    pub kind: IssueKind,
    pub message: String,
    /// Ready-made replacements. Spelling suggestions are slower to find, so
    /// they come from [`Speller::suggest`] when somebody asks.
    pub fixes: Vec<String>,
}

/// Spelling for one language.
pub enum Speller {
    English(Box<English>),
    List(WordList),
}

pub struct English {
    dictionary: spellbook::Dictionary,
    extra: HashSet<String>,
}

pub(crate) struct Word {
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// Followed by an apostrophe, as in walkin’.
    clipped: bool,
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘')
}

/// Splits text into words, keeping apostrophes and hyphens inside them.
pub(crate) fn words(chars: &[char]) -> Vec<Word> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() {
            let joins = (is_apostrophe(chars[i]) || chars[i] == '-')
                && chars.get(i + 1).is_some_and(|c| c.is_alphanumeric());
            let is_mark = ('\u{300}'..='\u{36f}').contains(&chars[i]);
            if !(chars[i].is_alphanumeric() || joins || is_mark) {
                break;
            }
            i += 1;
        }
        let text =
            chars[start..i].iter().map(|c| if is_apostrophe(*c) { '\'' } else { *c }).collect();
        let clipped = chars.get(i).is_some_and(|c| is_apostrophe(*c));
        out.push(Word { start, end: i, text, clipped });
    }
    out
}

impl English {
    fn new() -> Self {
        let aff = AFF.trim_start_matches('\u{feff}');
        let dic = DIC.trim_start_matches('\u{feff}');
        let dictionary = spellbook::Dictionary::new(aff, dic)
            .unwrap_or_else(|e| panic!("the bundled dictionary is valid: {e}"));
        let extra = extra_words(EXTRA).map(str::to_lowercase).collect();
        Self { dictionary, extra }
    }

    fn knows(&self, word: &str) -> bool {
        self.dictionary.check(word) || self.extra.contains(&word.to_lowercase())
    }

    fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.dictionary.suggest(word, &mut out);
        out
    }
}

impl Speller {
    /// The one speller for `language`, read in the first time it is needed.
    pub fn of(language: Language) -> &'static Self {
        Self::slot(language).get_or_init(|| match language {
            Language::English => Self::English(Box::new(English::new())),
            Language::Afrikaans => Self::List(WordList::afrikaans()),
            Language::IsiZulu => Self::List(WordList::isizulu()),
        })
    }

    fn slot(language: Language) -> &'static OnceLock<Self> {
        static SPELLERS: [OnceLock<Speller>; 3] = [const { OnceLock::new() }; 3];
        &SPELLERS[language as usize]
    }

    fn knows(&self, word: &str) -> bool {
        match self {
            Self::English(english) => english.knows(word),
            Self::List(list) => list.knows(word),
        }
    }

    fn is_start(&self, part: &str) -> bool {
        matches!(self, Self::List(list) if list.is_start(part))
    }

    fn knows_shortened(&self, part: &str) -> bool {
        matches!(self, Self::List(list) if list.knows_shortened(part))
    }
}

/// Spelling in all the languages of a project at once, since many people mix
/// them, even within a sentence.
pub struct Spelling(Vec<&'static Speller>);

impl Spelling {
    pub fn new(languages: &[Language]) -> Self {
        Self(languages.iter().map(|l| Speller::of(*l)).collect())
    }

    fn knows(&self, word: &str, names: &HashSet<String>) -> bool {
        let is_known = |word: &str| {
            names.contains(&word.to_lowercase()) || self.0.iter().any(|s| s.knows(word))
        };
        is_known(word)
            || ["'s", "'S"].iter().any(|end| word.strip_suffix(end).is_some_and(is_known))
    }

    fn accepts(&self, word: &Word, names: &HashSet<String>) -> bool {
        let text = &word.text;
        if text.chars().count() < 2 || text.chars().any(|c| c.is_ascii_digit()) {
            return true;
        }
        if self.knows(text, names) {
            return true;
        }
        if word.clipped
            && text.to_lowercase().ends_with("in")
            && self.0.iter().any(|s| {
                matches!(s, Speller::English(e) if e.dictionary.check(&format!("{}g", text.to_lowercase())))
            })
        {
            return true;
        }
        // ubab’ uMkhize, sikabab’uMkhize: isiZulu drops a vowel before another.
        let shortened = |part: &str| self.0.iter().any(|s| s.knows_shortened(part));
        if word.clipped && shortened(text)
            || text.split_once('\'').is_some_and(|(a, b)| shortened(a) && self.knows(b, names))
        {
            return true;
        }
        let Some((first, rest)) = text.split_once('-') else { return false };
        // i-SMS, kwi-Facebook: isiZulu puts its beginnings before any word.
        if self.0.iter().any(|s| s.is_start(first))
            && rest.starts_with(char::is_uppercase)
            && !rest.contains('-')
        {
            return true;
        }
        // well-loved, Cape-to-Cairo
        let is_start = |part: &str| part == first && self.0.iter().any(|s| s.is_start(part));
        text.split('-').all(|p| p.chars().count() < 2 || is_start(p) || self.knows(p, names))
    }

    /// `names` holds the lowercase words to accept besides the dictionaries'.
    pub fn check(&self, text: &str, names: &HashSet<String>) -> Vec<Issue> {
        let chars: Vec<char> = text.chars().collect();
        words(&chars)
            .into_iter()
            .filter(|w| !self.accepts(w, names))
            .map(|w| Issue {
                start: w.start,
                end: w.end,
                kind: IssueKind::Spelling,
                message: "Not in the dictionary".into(),
                fixes: Vec::new(),
            })
            .collect()
    }

    /// How many words of `text` each language knows.
    fn known(&self, text: &str) -> Vec<usize> {
        let chars: Vec<char> = text.chars().collect();
        let words = words(&chars);
        self.0.iter().map(|s| words.iter().filter(|w| s.knows(&w.text)).count()).collect()
    }

    /// Replacements for `word`, from the likeliest language of the text
    /// around it first.
    pub fn suggest(&self, word: &str, around: &str) -> Vec<String> {
        let plain: String = word.chars().map(|c| if is_apostrophe(c) { '\'' } else { c }).collect();
        let known = if self.0.len() > 1 { self.known(around) } else { vec![0] };
        let mut order: Vec<usize> = (0..self.0.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(known[*i]));
        let mut out: Vec<String> = Vec::new();
        for (nth, i) in order.into_iter().enumerate() {
            let found = match self.0[i] {
                Speller::English(english) => english.suggest(&plain),
                Speller::List(list) => list.suggest(&plain),
            };
            // The others get a word in too.
            let room = if nth == 0 && self.0.len() > 1 { 4 } else { 6 - out.len().min(6) };
            let fresh: Vec<_> = found.into_iter().filter(|f| !out.contains(f)).take(room).collect();
            out.extend(fresh);
        }
        out.truncate(6);
        if word.contains('’') {
            for s in &mut out {
                *s = s.replace('\'', "’");
            }
        }
        out
    }
}

/// Rules that are wrong here (rand amounts, place names), or that judge
/// style rather than correctness.
const SILENCED: &[&str] = &[
    "SpellCheck",
    "SentenceCapitalization",
    "CurrencyPlacement",
    "UpdatePlaceNames",
    "Regionalisms",
    "SpelledNumbers",
    "LongSentences",
    "UseTitleCase",
    "OxfordComma",
    "NoOxfordComma",
    "AvoidCurses",
    "AvoidContractions",
    "BoringWords",
    "Hedging",
    "FillerWords",
    "Dashes",
    "NumericRangeEnDash",
    "EllipsisLength",
    "UseEllipsisCharacter",
    "QuoteSpacing",
    // Speech that runs over several paragraphs leaves its quotes open.
    "UnclosedQuotes",
    "Spaces",
    "WordPressDotcom",
    "DiscourseMarkers",
    "ExpandTimeShorthands",
    "Oxymorons",
];

/// Plain mistakes that Harper files among its matters of taste.
const MISTAKES: &[&str] = &["ModalOf", "AnA", "AdjectiveDoubleDegree"];

fn is_mistake(kind: LintKind) -> bool {
    matches!(
        kind,
        LintKind::Agreement
            | LintKind::BoundaryError
            | LintKind::Eggcorn
            | LintKind::Grammar
            | LintKind::Malapropism
            | LintKind::Punctuation
            | LintKind::Repetition
            | LintKind::Typo
            | LintKind::Usage
            | LintKind::WordOrder
    )
}

pub struct Grammar {
    rules: LintGroup,
}

impl Grammar {
    pub fn new() -> Self {
        let mut rules = LintGroup::new_curated(FstDictionary::curated(), Dialect::British);
        for rule in SILENCED {
            rules.config.set_rule_enabled(*rule, false);
        }
        Self { rules }
    }

    pub fn check(&mut self, text: &str) -> Vec<Issue> {
        let chars: Vec<char> = text.chars().collect();
        let prose = Prose::new_plain_english_curated(text);
        let by_rule = self.rules.organized_lints(&prose).into_iter();
        let mut lints: Vec<_> = by_rule
            .flat_map(|(rule, lints)| {
                let wanted = MISTAKES.contains(&rule.as_str());
                lints.into_iter().filter(move |l| wanted || is_mistake(l.lint_kind))
            })
            .filter(|l| l.span.start < l.span.end && l.span.end <= chars.len())
            .collect();
        // Where rules overlap, the most important one speaks.
        lints.sort_by_key(|l| (l.priority, l.span.start));
        let mut out: Vec<Issue> = Vec::new();
        for lint in lints {
            let (start, end) = (lint.span.start, lint.span.end);
            if out.iter().any(|o| o.start < end && start < o.end) {
                continue;
            }
            let here: String = chars[start..end].iter().collect();
            let mut fixes: Vec<String> = lint
                .suggestions
                .iter()
                .map(|s| match s {
                    Suggestion::ReplaceWith(with) => with.iter().collect(),
                    Suggestion::InsertAfter(with) => {
                        format!("{here}{}", with.iter().collect::<String>())
                    }
                    Suggestion::Remove => String::new(),
                })
                .collect();
            fixes.truncate(4);
            let message = lint.message.replace('`', "");
            out.push(Issue { start, end, kind: IssueKind::Grammar, message, fixes });
        }
        out.sort_by_key(|i| i.start);
        out
    }
}

impl Default for Grammar {
    fn default() -> Self {
        Self::new()
    }
}

/// Lowercase words from names such as "Thandi Mokoena".
pub fn name_words<'a>(names: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut out = HashSet::new();
    for name in names {
        let chars: Vec<char> = name.chars().collect();
        for word in words(&chars) {
            for part in word.text.split('-') {
                out.insert(part.to_lowercase());
            }
            out.insert(word.text.to_lowercase());
        }
    }
    out
}

struct Job {
    rev: u64,
    kind: BlockKind,
    text: String,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    names: Arc<HashSet<String>>,
    languages: Vec<Language>,
    grammar: bool,
    /// Goes up when old answers no longer apply.
    generation: u64,
    done: Vec<(u64, u64, Arc<[Issue]>)>,
    stop: bool,
}

type Shared = Arc<(Mutex<Queue>, Condvar)>;

/// Checks text on a background thread so that typing never waits for it.
pub struct Proofer {
    shared: Shared,
    languages: Vec<Language>,
    found: HashMap<u64, Arc<[Issue]>>,
}

impl Proofer {
    /// `wake` is called from the background thread when there is news.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let shared: Shared = Arc::default();
        let queue = shared.clone();
        thread::Builder::new()
            .name("proofing".into())
            .spawn(move || work(&queue, &wake))
            .expect("the system can start a thread");
        Self { shared, languages: Vec::new(), found: HashMap::new() }
    }

    /// Asks for `blocks` to be checked, most urgent first. Anything asked for
    /// earlier and not started yet is dropped.
    pub fn request<'a>(
        &mut self,
        blocks: impl Iterator<Item = &'a Block>,
        names: HashSet<String>,
        languages: &[Language],
        grammar: bool,
    ) {
        let mut queue = self.shared.0.lock().unwrap();
        if *queue.names != names || queue.languages != languages || queue.grammar != grammar {
            languages.clone_into(&mut self.languages);
            languages.clone_into(&mut queue.languages);
            queue.names = Arc::new(names);
            queue.grammar = grammar;
            queue.generation += 1;
            queue.done.clear();
            self.found.clear();
        }
        let mut keep = HashMap::new();
        queue.jobs.clear();
        for block in blocks {
            if let Some(known) = self.found.remove(&block.rev()) {
                keep.insert(block.rev(), known);
            } else if !block.is_blank() {
                let text = block.text();
                queue.jobs.push_back(Job { rev: block.rev(), kind: block.kind, text });
            }
        }
        self.found = keep;
        self.shared.1.notify_one();
    }

    /// Takes in finished results. Returns whether there were any.
    pub fn collect(&mut self) -> bool {
        let mut queue = self.shared.0.lock().unwrap();
        let current = queue.generation;
        let mut news = false;
        for (generation, rev, issues) in queue.done.drain(..) {
            if generation == current {
                self.found.insert(rev, issues);
                news = true;
            }
        }
        news
    }

    pub fn issues(&self, block: &Block) -> &[Issue] {
        self.found.get(&block.rev()).map_or(&[], |i| i)
    }

    pub fn is_idle(&self) -> bool {
        let queue = self.shared.0.lock().unwrap();
        queue.jobs.is_empty() && queue.done.is_empty()
    }

    /// Suggestions for a misspelt word within `around`; empty until the
    /// dictionaries are ready.
    pub fn suggest(&self, word: &str, around: &str) -> Vec<String> {
        if self.languages.iter().any(|l| Speller::slot(*l).get().is_none()) {
            return Vec::new();
        }
        Spelling::new(&self.languages).suggest(word, around)
    }
}

impl Drop for Proofer {
    fn drop(&mut self) {
        if let Ok(mut queue) = self.shared.0.lock() {
            queue.stop = true;
        }
        self.shared.1.notify_all();
    }
}

/// Whether English grammar has any business with this text.
fn is_english(text: &str, languages: &[Language]) -> bool {
    if !languages.contains(&Language::English) {
        return false;
    }
    let others: Vec<_> = languages.iter().copied().filter(|l| *l != Language::English).collect();
    if others.is_empty() {
        return true;
    }
    let english = Spelling::new(&[Language::English]).known(text)[0];
    let chars: Vec<char> = text.chars().collect();
    let most = english * 5 >= words(&chars).len() * 4;
    most && Spelling::new(&others).known(text).into_iter().all(|n| n < english)
}

fn work(shared: &Shared, wake: &dyn Fn()) {
    let mut grammar: Option<Grammar> = None;
    let (lock, signal) = &**shared;
    loop {
        let (job, names, languages, with_grammar, generation) = {
            let mut queue = lock.lock().unwrap();
            loop {
                if queue.stop {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    let languages = queue.languages.clone();
                    break (job, queue.names.clone(), languages, queue.grammar, queue.generation);
                }
                queue = signal.wait(queue).unwrap();
            }
        };
        let mut issues = Spelling::new(&languages).check(&job.text, &names);
        let is_prose = matches!(
            job.kind,
            BlockKind::Action
                | BlockKind::Dialogue
                | BlockKind::Paragraph
                | BlockKind::Quote
                | BlockKind::Centred
                | BlockKind::RightAligned
        );
        if with_grammar && is_prose && is_english(&job.text, &languages) {
            let rules = grammar.get_or_insert_with(Grammar::new);
            let spelling = issues.len();
            for issue in rules.check(&job.text) {
                let clash =
                    issues[..spelling].iter().any(|s| s.start < issue.end && issue.start < s.end);
                if !clash {
                    issues.push(issue);
                }
            }
            issues.sort_by_key(|i| i.start);
        }
        let mut queue = lock.lock().unwrap();
        queue.done.push((generation, job.rev, issues.into()));
        drop(queue);
        wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &[Language] = &[Language::English];

    fn misspelt(text: &str) -> Vec<String> {
        misspelt_in(ENGLISH, text)
    }

    fn misspelt_in(languages: &[Language], text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        Spelling::new(languages)
            .check(text, &name_words(["Thandi Mokoena"]))
            .iter()
            .map(|i| chars[i.start..i.end].iter().collect())
            .collect()
    }

    #[test]
    fn south_african_spelling_is_the_standard() {
        let good = "The colour of the harbour; she realised the theatre’s grey centre was organised, \
                    travelled, and well-loved. Practise your defence at the jewellery programme.";
        assert_eq!(misspelt(good), Vec::<String>::new());
        assert_eq!(
            misspelt("color theater gray center traveled jewelry defense"),
            ["color", "theater", "gray", "center", "traveled", "jewelry", "defense"],
        );
        assert_eq!(misspelt("He organized it and realized why."), ["organized", "realized"]);
    }

    #[test]
    fn south_african_words_are_words() {
        let text = "Ag, the braai on the stoep was lekker. The tsotsi left his bakkie by the \
                    robot, past the spaza, the shebeen and the koppie in the veld. Eish, my boet \
                    wore takkies and ate biltong, boerewors, koeksisters, mielie pap and bobotie \
                    with chakalaka. The sangoma spoke of ubuntu. Yebo, gogo. Voetsek! Howzit, bru? \
                    The fynbos, the kloof, the donga, the vlei, the dorp. Load-shedding again. \
                    A gogga in the naartjie. Sjoe. Babelas. Loadshedding. Jol. Muti. Kwaito. Amapiano.";
        assert_eq!(misspelt(text), Vec::<String>::new());
    }

    #[test]
    fn names_and_clipped_words_are_left_alone() {
        assert_eq!(
            misspelt("Mokoena’s dog, Thandi said, was walkin’ on the 3rd."),
            Vec::<String>::new()
        );
        assert_eq!(misspelt("teh dog’s bakkie"), ["teh"]);
    }

    #[test]
    fn suggests_local_spelling() {
        let english = Spelling::new(ENGLISH);
        for (wrong, right) in [("color", "colour"), ("theater", "theatre"), ("teh", "the")] {
            assert!(english.suggest(wrong, "").contains(&right.to_owned()));
        }
    }

    #[test]
    fn languages_mix_within_a_sentence() {
        let text = "“Haai, my kind,” she said. “Ek het gewag. Ngiyabonga, uThandi.”";
        assert_eq!(misspelt_in(&Language::ALL, text), [""; 0]);
        assert!(!misspelt_in(&[Language::Afrikaans], text).is_empty());
        let mixed = "Ngithumele i-SMS ku-Facebook nge-computer.";
        assert_eq!(misspelt_in(&[Language::IsiZulu, Language::English], mixed), [""; 0]);
        let shortened = "Ubab’ uMkhize ukhuluma nobab’uZulu. Umntn’ ukhala.";
        assert_eq!(misspelt_in(&[Language::IsiZulu], shortened), ["Umntn"]);
        assert_eq!(misspelt_in(&[Language::Afrikaans], "Ma-hulle se kar. ’n Ou man."), [""; 0]);
        assert_eq!(misspelt_in(&[Language::Afrikaans], "Hy het verlede week gekom teh."), ["teh"]);
    }

    #[test]
    fn suggestions_suit_the_language_around_them() {
        let both = Spelling::new(&[Language::English, Language::Afrikaans]);
        let first = |word: &str, around: &str| both.suggest(word, around).swap_remove(0);
        assert_eq!(first("winkle", "Sy loop na die winkle toe."), "winkel");
        assert_eq!(first("teh", "She ran back to teh house again."), "the");
    }

    #[test]
    fn english_grammar_leaves_other_languages_alone() {
        assert!(is_english("She walked to the the door.", &Language::ALL));
        assert!(is_english("Ek is moeg.", ENGLISH));
        assert!(!is_english("Hy was in die water.", &Language::ALL));
        assert!(!is_english("Umfana uhamba ekhaya.", &Language::ALL));
        assert!(!is_english("She walked.", &[Language::Afrikaans]));
    }

    fn grammar(text: &str) -> Vec<(String, Vec<String>)> {
        let chars: Vec<char> = text.chars().collect();
        Grammar::new()
            .check(text)
            .into_iter()
            .map(|i| (chars[i.start..i.end].iter().collect(), i.fixes))
            .collect()
    }

    #[test]
    fn finds_basic_grammar_mistakes() {
        for text in [
            "She walked to the the door.",
            "He could of been a doctor.",
            "It was an book about birds.",
            "Their is a storm coming tonight.",
            "Its a cold day.",
            "The dog wagged it's tail.",
            "He don't know.",
            "They was late.",
            "He was more taller than me.",
        ] {
            assert!(!grammar(text).is_empty(), "missed: {text}");
        }
    }

    #[test]
    fn leaves_good_prose_alone() {
        for text in [
            "“Is that you?” she asked. He paid R50 for the bakkie’s petrol — too much, he thought.",
            "‘Ja,’ said Pieter, ‘the robots were out again.’",
            "She had been walking since dawn, and the veld was grey and endless, and nobody came.",
            "He looked at the mountain. Blue. Always blue.",
            "The colour drained from her face… and then she laughed.",
        ] {
            assert_eq!(grammar(text), vec![], "{text}");
        }
    }

    /// A poem is checked one line at a time.
    #[test]
    fn leaves_lines_of_poetry_alone() {
        let lines = [
            "the rain, and then",
            "and nothing",
            "of the dust that",
            "I carried home",
            ", or so she said",
            "blue. blue. blue",
            "a slow",
            "of all we were, and are",
            "who walks the veld at night",
            "Where the acacia leans",
            "and I, and you",
            "— stillness",
            "to have been the",
            "She sings of rain; she sings",
            "o wind",
            "were we",
            "because the",
            "no moon no moon",
            "a",
            "the light is",
            "will not",
        ];
        for line in lines {
            assert_eq!(grammar(line), [], "{line}");
        }
    }

    #[test]
    fn background_checking_answers_and_forgets() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut proofer = Proofer::new(move || {
            let _ = tx.send(());
        });
        let blocks = [
            Block::new(BlockKind::Paragraph, "A speling mistake."),
            Block::new(BlockKind::Paragraph, "All good here."),
        ];
        proofer.request(blocks.iter(), HashSet::new(), ENGLISH, false);
        for _ in &blocks {
            rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        }
        assert!(proofer.collect());
        assert_eq!(proofer.issues(&blocks[0]).len(), 1);
        assert_eq!(proofer.issues(&blocks[1]).len(), 0);
        proofer.request(blocks.iter(), name_words(["speling"]), ENGLISH, false);
        assert_eq!(proofer.issues(&blocks[0]).len(), 0);
        for _ in &blocks {
            rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        }
        proofer.collect();
        assert_eq!(proofer.issues(&blocks[0]).len(), 0);
    }
}
