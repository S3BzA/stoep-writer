//! Spelling and grammar for South African English.
//!
//! Spelling uses the en_ZA dictionary that LibreOffice ships, plus a short
//! list of everyday South African words it lacks. Grammar uses Harper, whose
//! closest dialect is British, with everything that is a matter of taste
//! switched off: a novelist does not need telling to avoid long sentences.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;

use harper_core::linting::{LintGroup, LintKind, Suggestion};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document as Prose};

use crate::model::{Block, BlockKind};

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

pub struct Speller {
    dictionary: spellbook::Dictionary,
    extra: HashSet<String>,
}

struct Word {
    start: usize,
    end: usize,
    text: String,
    /// Followed by an apostrophe, as in walkin’.
    clipped: bool,
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’' | '‘')
}

/// Splits text into words, keeping apostrophes and hyphens inside them.
fn words(chars: &[char]) -> Vec<Word> {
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

impl Speller {
    pub fn new() -> Self {
        let aff = AFF.trim_start_matches('\u{feff}');
        let dic = DIC.trim_start_matches('\u{feff}');
        let dictionary = spellbook::Dictionary::new(aff, dic)
            .unwrap_or_else(|e| panic!("the bundled dictionary is valid: {e}"));
        let extra = EXTRA
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim().to_lowercase())
            .filter(|l| !l.is_empty())
            .collect();
        Self { dictionary, extra }
    }

    fn knows(&self, word: &str, names: &HashSet<String>) -> bool {
        let lower = word.to_lowercase();
        if names.contains(&lower) || self.extra.contains(&lower) {
            return true;
        }
        if self.dictionary.check(word) {
            return true;
        }
        match lower.strip_suffix("'s") {
            Some(stem) => {
                names.contains(stem)
                    || self.extra.contains(stem)
                    || self.dictionary.check(&word[..stem.len()])
            }
            None => false,
        }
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
            && self.dictionary.check(&format!("{}g", text.to_lowercase()))
        {
            return true;
        }
        // well-loved, Cape-to-Cairo
        text.contains('-') && text.split('-').all(|p| p.chars().count() < 2 || self.knows(p, names))
    }

    /// `names` holds the lowercase words to accept besides the dictionary's.
    pub fn check(&self, text: &str, names: &HashSet<String>) -> Vec<Issue> {
        let chars: Vec<char> = text.chars().collect();
        words(&chars)
            .into_iter()
            .filter(|w| !self.accepts(w, names))
            .map(|w| Issue {
                start: w.start,
                end: w.end,
                kind: IssueKind::Spelling,
                message: "Not in the South African English dictionary".into(),
                fixes: Vec::new(),
            })
            .collect()
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        let plain: String = word.chars().map(|c| if is_apostrophe(c) { '\'' } else { c }).collect();
        let mut out = Vec::new();
        self.dictionary.suggest(&plain, &mut out);
        out.truncate(6);
        if word.contains('’') {
            for s in &mut out {
                *s = s.replace('\'', "’");
            }
        }
        out
    }
}

impl Default for Speller {
    fn default() -> Self {
        Self::new()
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
    speller: Arc<OnceLock<Speller>>,
    found: HashMap<u64, Arc<[Issue]>>,
}

impl Proofer {
    /// `wake` is called from the background thread when there is news.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let shared: Shared = Arc::default();
        let speller: Arc<OnceLock<Speller>> = Arc::default();
        let (queue, dictionary) = (shared.clone(), speller.clone());
        thread::Builder::new()
            .name("proofing".into())
            .spawn(move || work(&queue, &dictionary, &wake))
            .expect("the system can start a thread");
        Self { shared, speller, found: HashMap::new() }
    }

    /// Asks for `blocks` to be checked, most urgent first. Anything asked for
    /// earlier and not started yet is dropped.
    pub fn request<'a>(
        &mut self,
        blocks: impl Iterator<Item = &'a Block>,
        names: HashSet<String>,
        grammar: bool,
    ) {
        let mut queue = self.shared.0.lock().unwrap();
        if *queue.names != names || queue.grammar != grammar {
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

    /// Suggestions for a misspelt word; empty until the dictionary is ready.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        self.speller.get().map_or_else(Vec::new, |s| s.suggest(word))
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

fn work(shared: &Shared, dictionary: &OnceLock<Speller>, wake: &dyn Fn()) {
    let speller = dictionary.get_or_init(Speller::new);
    let mut grammar: Option<Grammar> = None;
    let (lock, signal) = &**shared;
    loop {
        let (job, names, with_grammar, generation) = {
            let mut queue = lock.lock().unwrap();
            loop {
                if queue.stop {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    break (job, queue.names.clone(), queue.grammar, queue.generation);
                }
                queue = signal.wait(queue).unwrap();
            }
        };
        let mut issues = speller.check(&job.text, &names);
        let is_prose = matches!(
            job.kind,
            BlockKind::Action
                | BlockKind::Dialogue
                | BlockKind::Paragraph
                | BlockKind::Quote
                | BlockKind::Centred
                | BlockKind::RightAligned
        );
        if with_grammar && is_prose {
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

    fn misspelt(text: &str) -> Vec<String> {
        static SPELLER: OnceLock<Speller> = OnceLock::new();
        let chars: Vec<char> = text.chars().collect();
        SPELLER
            .get_or_init(Speller::new)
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
        let speller = Speller::new();
        assert!(speller.suggest("color").contains(&"colour".to_owned()));
        assert!(speller.suggest("theater").contains(&"theatre".to_owned()));
        assert!(speller.suggest("teh").contains(&"the".to_owned()));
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
        proofer.request(blocks.iter(), HashSet::new(), false);
        for _ in &blocks {
            rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        }
        assert!(proofer.collect());
        assert_eq!(proofer.issues(&blocks[0]).len(), 1);
        assert_eq!(proofer.issues(&blocks[1]).len(), 0);
        proofer.request(blocks.iter(), name_words(["speling"]), false);
        assert_eq!(proofer.issues(&blocks[0]).len(), 0);
        for _ in &blocks {
            rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        }
        proofer.collect();
        assert_eq!(proofer.issues(&blocks[0]).len(), 0);
    }
}
