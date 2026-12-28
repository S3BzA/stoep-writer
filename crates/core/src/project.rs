//! Projects on disk. Each is an ordinary folder of plain-text files:
//!
//! ```text
//! My Novel/                 named after its title
//!   project.toml            title, author, page format, goals
//!   manuscript.md           the book (or manuscript.fountain for a script)
//!   notes/characters/*.md   and places/, research/
//!   plan.toml               the mind map, once there is one
//!   comments.toml           what to come back to in the text, once there is any
//!   progress.toml           words written per day
//!   Safety copies/          the project as it was before each day's writing
//! ```

use std::collections::BTreeMap;
use std::fs::{self, DirEntry, File, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::comments::{self, Comment, Comments};
use crate::files::{safe_name, unused, write_atomic};
use crate::fountain::{self, TitlePage};
use crate::language::Language;
use crate::layout::{BookFormat, Paper};
use crate::markdown;
use crate::marks::Mark;
use crate::model::{Block, BlockKind, Document, Medium};
use crate::plan::Plan;
use crate::wordlist::unmarked;

const META: &str = "project.toml";
const PROGRESS: &str = "progress.toml";
const PLAN: &str = "plan.toml";
const COMMENTS: &str = "comments.toml";
const NOTES: &str = "notes";
const COPIES: &str = "Safety copies";
/// How many days of safety copies there are at most.
pub const COPIES_KEPT: usize = 14;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub title: String,
    #[serde(default)]
    pub author: String,
    pub medium: Medium,
    /// "Written by", "Based on the novel by"… for the title page.
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub paper: Paper,
    #[serde(default)]
    pub format: BookFormat,
    /// For prose: whether each title starts a new page.
    #[serde(default = "yes")]
    pub title_pages: bool,
    /// For prose: whether there is a page with the title and the author in
    /// front of an export.
    #[serde(default = "yes")]
    pub front_page: bool,
    /// Target length of the whole work, in words. Zero means none.
    #[serde(default)]
    pub target: usize,
    /// Remembered so the library can show it without opening the manuscript.
    #[serde(default)]
    pub words: usize,
    #[serde(default)]
    pub pages: usize,
    /// Words this project spells in its own way.
    #[serde(default)]
    pub dictionary: Vec<String>,
    /// What it is written in. The first names its chapters.
    #[serde(default = "english")]
    pub languages: Vec<Language>,
    /// Where the first screen lists it. Empty for no shelf.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shelf: String,
}

fn english() -> Vec<Language> {
    vec![Language::English]
}

fn yes() -> bool {
    true
}

impl Meta {
    pub fn new(title: &str, author: &str, medium: Medium) -> Self {
        Self {
            title: title.trim().to_owned(),
            author: author.trim().to_owned(),
            medium,
            credit: if medium == Medium::Screenplay {
                Language::English.credit(medium).into()
            } else {
                String::new()
            },
            contact: String::new(),
            paper: Paper::default(),
            format: BookFormat::default(),
            title_pages: true,
            front_page: true,
            target: 0,
            words: 0,
            pages: 0,
            dictionary: Vec::new(),
            languages: english(),
            shelf: String::new(),
        }
    }

    /// The language that matters most.
    pub fn language(&self) -> Language {
        self.languages.first().copied().unwrap_or_default()
    }

    /// Changes what it is written in, and with it a credit that nobody has
    /// worded in their own way.
    pub fn set_languages(&mut self, languages: Vec<Language>) {
        self.languages = languages;
        if Language::ALL.iter().any(|l| l.credit(self.medium) == self.credit) {
            self.credit = self.language().credit(self.medium).to_owned();
        }
    }

    /// Goes above the name on the title page.
    pub fn credited(&self) -> &str {
        if self.credit.is_empty() { self.language().credit(self.medium) } else { &self.credit }
    }

    /// What a new project holds.
    fn blank(&self) -> Document {
        let mut doc = Document::new(self.medium);
        if self.medium == Medium::Novel {
            doc.blocks[0] = Block::new(BlockKind::Chapter, &self.language().chapter(1));
        }
        doc
    }

    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() { "Untitled" } else { self.title.trim() }
    }

    fn manuscript(&self) -> &'static str {
        manuscript(self.medium)
    }
}

fn manuscript(medium: Medium) -> &'static str {
    match medium {
        Medium::Screenplay => "manuscript.fountain",
        Medium::Novel | Medium::Prose => "manuscript.md",
    }
}

/// A project as listed in the library.
#[derive(Clone, Debug)]
pub struct Entry {
    pub dir: PathBuf,
    pub meta: Meta,
    pub modified: SystemTime,
    /// The file with its details cannot be read. What is in `meta` was guessed
    /// from the rest, and it has to be repaired before it can be opened.
    pub is_damaged: bool,
}

impl Entry {
    /// `None` for folders that are not projects.
    fn read(dir: PathBuf) -> Option<Self> {
        let details = fs::read_to_string(dir.join(META)).ok();
        let details: Option<Meta> = details.and_then(|text| toml::from_str(&text).ok());
        let is_damaged = details.is_none();
        let meta = match details {
            Some(meta) => meta,
            None => salvage(&dir)?,
        };
        let modified = [meta.manuscript(), META]
            .iter()
            .filter_map(|f| fs::metadata(dir.join(f)).ok()?.modified().ok())
            .next()
            .unwrap_or(SystemTime::UNIX_EPOCH);
        Some(Self { dir, meta, modified, is_damaged })
    }

    /// Whether every one of these words is in its title, author or shelf.
    /// Marks on letters do not matter: "more" finds "Môre".
    pub fn matches(&self, words: &str) -> bool {
        let plain = |text: &str| text.to_lowercase().chars().map(unmarked).collect::<String>();
        let Meta { author, shelf, .. } = &self.meta;
        let about = plain(&format!("{} {author} {shelf}", self.meta.display_title()));
        plain(words).split_whitespace().all(|word| about.contains(word))
    }

    /// The project as it was before each day's writing, latest first.
    pub fn safety_copies(&self) -> Vec<(NaiveDate, Self)> {
        let days = days_kept(&self.dir).into_iter();
        days.filter_map(|(day, dir)| Some((day, Self::read(dir)?))).collect()
    }
}

/// What can still be told about a project whose details are damaged or gone.
/// `None` if nothing says that the folder is one.
fn salvage(dir: &Path) -> Option<Meta> {
    let is_script = dir.join(manuscript(Medium::Screenplay)).is_file();
    let text = dir.join(manuscript(Medium::Novel));
    if !(is_script || text.is_file() || dir.join(META).is_file()) {
        return None;
    }
    let damaged = fs::read(dir.join(META)).unwrap_or_default();
    let damaged = String::from_utf8_lossy(&damaged);
    // Each detail has a line to itself, so those that are whole still count.
    let mut details = toml::Table::new();
    for line in damaged.lines() {
        details.extend(toml::from_str::<toml::Table>(line).unwrap_or_default());
    }
    let medium = details.get("medium").and_then(|m| m.clone().try_into().ok());
    let medium = medium.unwrap_or_else(|| {
        if is_script {
            Medium::Screenplay
        } else if fs::read_to_string(text).is_ok_and(|text| markdown::is_prose(&text)) {
            Medium::Prose
        } else {
            Medium::Novel
        }
    });
    let title = dir.file_name().unwrap_or_default().to_string_lossy();
    let mut meta = Meta::new(&title, "", medium);
    for (name, value) in details {
        let mut table = toml::Table::try_from(&meta).ok()?;
        table.insert(name, value);
        // One that makes no sense is left as it usually is.
        meta = table.try_into().unwrap_or(meta);
    }
    Some(meta)
}

fn days_kept(dir: &Path) -> Vec<(NaiveDate, PathBuf)> {
    let Ok(dirs) = fs::read_dir(dir.join(COPIES)) else { return Vec::new() };
    let mut days: Vec<_> = dirs
        .flatten()
        .filter_map(|d| Some((d.file_name().to_str()?.parse().ok()?, d.path())))
        .collect();
    days.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    days
}

/// Copies a project as it is on disk into its own safety copies.
fn keep_copy(dir: &Path, day: NaiveDate) -> Result<()> {
    let copy = dir.join(COPIES).join(day.to_string());
    if copy.exists() {
        return Ok(());
    }
    // Under another name until it is whole.
    let unfinished = dir.join(COPIES).join("unfinished");
    if unfinished.exists() {
        fs::remove_dir_all(&unfinished)?;
    }
    fs::create_dir_all(&unfinished)?;
    let scripts = [Medium::Novel, Medium::Screenplay].map(manuscript);
    for name in [META, PLAN, COMMENTS, PROGRESS].iter().chain(&scripts) {
        if dir.join(name).is_file() {
            fs::copy(dir.join(name), unfinished.join(name))?;
        }
    }
    if dir.join(NOTES).is_dir() {
        copy_dir(&dir.join(NOTES), &unfinished.join(NOTES))?;
    }
    fs::rename(&unfinished, copy)?;
    for (_, old) in days_kept(dir).into_iter().skip(COPIES_KEPT) {
        fs::remove_dir_all(old)?;
    }
    Ok(())
}

/// Takes a project for this window. Fails if another window has it open, since
/// each would keep overwriting what the other saved.
fn claim(dir: &Path) -> Result<Option<File>> {
    // Not in the project itself, where it would be copied and synchronised.
    let claims = std::env::temp_dir().join("Stoep Writer");
    let mut hasher = DefaultHasher::new();
    dir.canonicalize().unwrap_or_else(|_| dir.to_owned()).hash(&mut hasher);
    let name = format!("{:016x}.open", hasher.finish());
    let file = fs::create_dir_all(&claims).and_then(|()| File::create(claims.join(name)));
    // A computer that cannot do this should not keep anybody from writing.
    let Ok(file) = file else { return Ok(None) };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => bail!("it is open in another window of Stoep Writer"),
        Err(TryLockError::Error(_)) => Ok(None),
    }
}

/// The folder that holds all of a writer's projects.
#[derive(Clone, Debug)]
pub struct Library {
    pub root: PathBuf,
}

impl Library {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Every project, most recently written first.
    pub fn list(&self) -> Vec<Entry> {
        let Ok(dirs) = fs::read_dir(&self.root) else { return Vec::new() };
        let mut entries: Vec<Entry> =
            dirs.flatten().filter_map(|dir| Entry::read(dir.path())).collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.modified));
        entries
    }

    /// Where a new project with this title will be kept.
    pub fn folder_for(&self, title: &str) -> PathBuf {
        unused(&self.root, &safe_name(title), "")
    }

    /// Moves every project to another folder, without replacing anything
    /// there. Returns how many moved, and the titles of any that could not.
    pub fn move_all(&self, to: &Path) -> (usize, Vec<String>) {
        let entries = self.list();
        let all = entries.len();
        let left: Vec<String> = entries
            .into_iter()
            .filter(|entry| move_project(&entry.dir, to).is_err())
            .map(|entry| entry.meta.display_title().to_owned())
            .collect();
        (all - left.len(), left)
    }

    pub fn create(&self, meta: Meta) -> Result<Project> {
        let dir = self.folder_for(&meta.title);
        fs::create_dir_all(&dir)
            .with_context(|| format!("could not create the folder {}", dir.display()))?;
        let mut project = Project {
            dir,
            meta,
            notes: Vec::new(),
            plan: Plan::default(),
            comments: Vec::new(),
            comments_on_disk: None,
            progress: Progress::default(),
            on_disk: None,
            copied: None,
            named: String::new(),
            _claim: None,
        };
        project.save_meta()?;
        project.save_document(&project.meta.blank())?;
        Ok(project)
    }

    pub fn duplicate(&self, entry: &Entry) -> Result<()> {
        self.add_copy(entry, format!("{} (copy)", entry.meta.display_title()))
    }

    /// Adds a safety copy as a project of its own, so that it replaces nothing.
    /// Returns what it is called.
    pub fn bring_back(&self, day: NaiveDate, copy: &Entry) -> Result<String> {
        let title = format!("{} ({})", copy.meta.display_title(), day.format("%-d %B"));
        self.add_copy(copy, title.clone())?;
        Ok(title)
    }

    fn add_copy(&self, entry: &Entry, title: String) -> Result<()> {
        let dir = self.folder_for(&title);
        fs::create_dir_all(&dir)?;
        for item in fs::read_dir(&entry.dir)?.flatten().filter(|i| i.file_name() != COPIES) {
            copy_item(&item, &dir)?;
        }
        let meta = Meta { title, ..entry.meta.clone() };
        write_atomic(&dir.join(META), toml::to_string_pretty(&meta)?.as_bytes())
    }

    /// Puts a project on a shelf, or with an empty name on none.
    pub fn put_on_shelf(&self, entry: &Entry, shelf: &str) -> Result<()> {
        // A window that has it open would undo this the next time it saves.
        let _claim = claim(&entry.dir)?;
        let path = entry.dir.join(META);
        let mut meta: Meta = toml::from_str(&fs::read_to_string(&path)?)?;
        meta.shelf = shelf.trim().to_owned();
        write_atomic(&path, toml::to_string_pretty(&meta)?.as_bytes())
    }

    /// Writes the details of a damaged project anew from what is left of them.
    /// The damaged file is kept.
    pub fn repair(&self, entry: &Entry) -> Result<()> {
        let path = entry.dir.join(META);
        // One that is out of reach for now may well be whole.
        if let Err(e) = fs::read(&path)
            && e.kind() != ErrorKind::NotFound
        {
            return Err(e).with_context(|| format!("could not read {}", path.display()));
        }
        let meta = salvage(&entry.dir).context("nothing is left of it")?;
        if path.exists() {
            fs::rename(&path, unused(&entry.dir, "project (damaged)", ".toml"))?;
        }
        write_atomic(&path, toml::to_string_pretty(&meta)?.as_bytes())
    }

    /// Moves a project to the recycle bin, from where it can be restored.
    pub fn delete(&self, entry: &Entry) -> Result<()> {
        if entry.dir.parent() != Some(self.root.as_path()) {
            bail!("that project is not in this library");
        }
        claim(&entry.dir)?;
        trash::delete(&entry.dir).context("could not move the project to the recycle bin")
    }
}

/// Whether a folder is a project or lies inside one.
pub fn is_in_project(folder: &Path) -> bool {
    folder.ancestors().any(|dir| dir.join(META).is_file())
}

fn move_project(dir: &Path, to: &Path) -> Result<()> {
    claim(dir)?;
    fs::create_dir_all(to)?;
    let name = dir.file_name().context("the project has no name")?.to_string_lossy();
    let target = unused(to, &name, "");
    if fs::rename(dir, &target).is_ok() {
        return Ok(());
    }
    // Another drive: copy everything, and only then let go of the original.
    if let Err(e) = copy_dir(dir, &target) {
        // Nothing was there before, so this is only our own half-made copy.
        let _ = fs::remove_dir_all(&target);
        return Err(e);
    }
    // If this fails the project is in both places, which loses nothing.
    let _ = trash::delete(dir);
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for item in fs::read_dir(from)? {
        copy_item(&item?, to)?;
    }
    Ok(())
}

fn copy_item(item: &DirEntry, to: &Path) -> Result<()> {
    let target = to.join(item.file_name());
    if item.file_type()?.is_dir() {
        copy_dir(&item.path(), &target)
    } else {
        fs::copy(item.path(), target)?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    Character,
    Place,
    Research,
}

impl NoteKind {
    pub const ALL: [Self; 3] = [Self::Character, Self::Place, Self::Research];

    pub fn label(self) -> &'static str {
        match self {
            Self::Character => "Characters",
            Self::Place => "Places",
            Self::Research => "Notes",
        }
    }
    pub fn singular(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Place => "place",
            Self::Research => "note",
        }
    }
    fn folder(self) -> &'static str {
        match self {
            Self::Character => "characters",
            Self::Place => "places",
            Self::Research => "research",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub kind: NoteKind,
    pub title: String,
    /// What else a character is called, with commas between.
    pub known_as: String,
    pub body: String,
    path: PathBuf,
}

/// How the line with the other names of a character starts in their file.
const KNOWN_AS: &str = "Also known as:";

impl Note {
    /// The title and any other names.
    pub fn called(&self) -> impl Iterator<Item = &str> {
        let also = self.known_as.split([',', ';', '\n']);
        [self.title.as_str()].into_iter().chain(also).map(str::trim).filter(|n| !n.is_empty())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Words written per day, as the net change in the length of the work.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    #[serde(default)]
    pub days: BTreeMap<NaiveDate, i64>,
    /// Length of the work when it was last counted.
    #[serde(skip)]
    counted: Option<usize>,
}

impl Progress {
    /// Notes the current length. The first call sets the starting point.
    pub fn count(&mut self, words: usize, today: NaiveDate) {
        if let Some(before) = self.counted.replace(words)
            && before != words
        {
            *self.days.entry(today).or_default() += words as i64 - before as i64;
        }
    }

    pub fn on(&self, day: NaiveDate) -> usize {
        self.days.get(&day).copied().unwrap_or(0).max(0) as usize
    }

    /// Days in a row that met the goal. Today counts once it does, and does
    /// not break the streak before it has.
    pub fn streak(&self, goal: usize, today: NaiveDate) -> usize {
        let met = |day: &NaiveDate| self.on(*day) >= goal.max(1);
        let start = if met(&today) { 0 } else { 1 };
        (start..).map_while(|n| today.checked_sub_days(Days::new(n))).take_while(met).count()
    }
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub struct Project {
    pub dir: PathBuf,
    pub meta: Meta,
    pub notes: Vec<Note>,
    pub plan: Plan,
    pub comments: Vec<Comment>,
    comments_on_disk: Option<String>,
    pub progress: Progress,
    /// The manuscript as we last read or wrote it, to notice other programs
    /// changing it.
    on_disk: Option<String>,
    /// The last day on which a safety copy was seen to.
    copied: Option<NaiveDate>,
    /// The title it had when its folder was last seen to.
    named: String,
    /// Tells other windows that the project is open here.
    _claim: Option<File>,
}

/// What happened when saving the manuscript.
#[derive(Debug, PartialEq)]
pub enum Saved {
    Unchanged,
    Written,
    /// Another program had changed the file. Its version was kept here.
    KeptOther(PathBuf),
}

impl Project {
    pub fn open(dir: &Path) -> Result<(Self, Document)> {
        let claim = claim(dir)?;
        let read = |name: &str| {
            let path = dir.join(name);
            fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))
        };
        let meta: Meta = toml::from_str(&read(META)?)
            .with_context(|| format!("{} is damaged", dir.join(META).display()))?;
        let progress =
            read(PROGRESS).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
        let manuscript = dir.join(meta.manuscript());
        // A missing manuscript is a new one; an unreadable one is an error,
        // because carrying on would overwrite it.
        let text = if manuscript.exists() { Some(read(meta.manuscript())?) } else { None };
        let doc = match (&text, meta.medium) {
            (None, _) => meta.blank(),
            (Some(text), Medium::Screenplay) => fountain::read(text),
            (Some(text), Medium::Novel) => markdown::read(text),
            (Some(text), Medium::Prose) => markdown::read_prose(text),
        };
        let notes = read_notes(dir);
        let mut plan: Plan = read_beside(dir, PLAN)?;
        plan.tidy();
        let Comments { mut comments } = read_beside(dir, COMMENTS)?;
        comments::tidy(&mut comments);
        let project = Self {
            dir: dir.to_owned(),
            named: meta.title.clone(),
            meta,
            notes,
            plan,
            comments,
            comments_on_disk: fs::read_to_string(dir.join(COMMENTS)).ok(),
            progress,
            on_disk: text,
            copied: None,
            _claim: claim,
        };
        Ok((project, doc))
    }

    pub fn manuscript_path(&self) -> PathBuf {
        self.dir.join(self.meta.manuscript())
    }

    /// Before the first change of a day, sets aside how the project was. If
    /// that fails, it should not keep the change itself from being saved.
    fn keep_copy(&mut self) {
        self.keep_copy_on(today());
    }

    fn keep_copy_on(&mut self, day: NaiveDate) {
        if self.copied == Some(day) {
            return;
        }
        self.copied = Some(day);
        // There is no use in keeping a page nobody has written on.
        let blank = self.text(&self.meta.blank());
        if self.on_disk.as_ref().is_some_and(|text| *text != blank) || !self.notes.is_empty() {
            let _ = keep_copy(&self.dir, day);
        }
    }

    /// What the manuscript file holds.
    fn text(&self, doc: &Document) -> String {
        match self.meta.medium {
            Medium::Screenplay => {
                let title = TitlePage {
                    title: &self.meta.title,
                    author: &self.meta.author,
                    credit: &self.meta.credit,
                    contact: &self.meta.contact,
                };
                fountain::write(doc, &title)
            }
            Medium::Novel | Medium::Prose => markdown::write(doc),
        }
    }

    pub fn save_document(&mut self, doc: &Document) -> Result<Saved> {
        let text = self.text(doc);
        if self.on_disk.as_ref() == Some(&text) {
            return Ok(Saved::Unchanged);
        }
        self.keep_copy();
        let path = self.manuscript_path();
        let mut result = Saved::Written;
        if path.exists() {
            let current = fs::read_to_string(&path).ok();
            if current != self.on_disk && current.as_ref() != Some(&text) {
                let extension = path.extension().unwrap_or_default().to_string_lossy();
                let copy =
                    unused(&self.dir, "manuscript (other version)", &format!(".{extension}"));
                fs::copy(&path, &copy).context("could not keep the other version")?;
                result = Saved::KeptOther(copy);
            }
        }
        write_atomic(&path, text.as_bytes())?;
        self.on_disk = Some(text);
        Ok(result)
    }

    pub fn save_meta(&self) -> Result<()> {
        write_atomic(&self.dir.join(META), toml::to_string_pretty(&self.meta)?.as_bytes())
    }

    /// Gives the folder the name of the project, if that has changed since it
    /// was opened. A folder that the writer has named is otherwise left alone.
    pub fn rename_folder(&mut self) -> Result<()> {
        if self.meta.title == self.named {
            return Ok(());
        }
        let root = self.dir.parent().context("the project has no folder")?;
        let old = self.dir.file_name().context("the project has no name")?.to_string_lossy();
        let name = safe_name(&self.meta.title);
        let mut target = root.join(&name);
        // Windows takes "karoo" and "Karoo" for the same folder.
        let is_this = target.canonicalize().ok() == self.dir.canonicalize().ok();
        if target.exists() && !is_this {
            let old = old.to_lowercase();
            let number =
                old.strip_prefix(&name.to_lowercase()).and_then(|rest| rest.strip_prefix(' '));
            if number.is_some_and(|n| n.parse::<usize>().is_ok()) {
                target = self.dir.clone();
            } else {
                target = unused(root, &name, "");
            }
        }
        if target != self.dir {
            fs::rename(&self.dir, &target)
                .with_context(|| format!("could not rename the folder {}", self.dir.display()))?;
            for note in &mut self.notes {
                if let Ok(inside) = note.path.strip_prefix(&self.dir) {
                    note.path = target.join(inside);
                }
            }
            self.dir = target;
        }
        self.named = self.meta.title.clone();
        Ok(())
    }

    pub fn save_progress(&self) -> Result<()> {
        write_atomic(&self.dir.join(PROGRESS), toml::to_string(&self.progress)?.as_bytes())
    }

    // ---- Notes -----------------------------------------------------------

    pub fn add_note(&mut self, kind: NoteKind, title: &str) -> Result<usize> {
        self.keep_copy();
        let dir = self.dir.join(NOTES).join(kind.folder());
        fs::create_dir_all(&dir)?;
        let path = unused(&dir, &safe_name(title), ".md");
        self.notes.push(Note {
            kind,
            title: title.trim().to_owned(),
            known_as: String::new(),
            body: String::new(),
            path,
        });
        let at = self.notes.len() - 1;
        self.save_note(at)?;
        Ok(at)
    }

    pub fn save_note(&mut self, at: usize) -> Result<()> {
        self.keep_copy();
        let note = &self.notes[at];
        let mut text = format!("# {}\n\n", note.title.replace('\n', " "));
        if !note.known_as.trim().is_empty() {
            text += &format!("{KNOWN_AS} {}\n\n", note.known_as.replace('\n', " ").trim());
        }
        text += &note.body;
        write_atomic(&note.path, text.as_bytes())
    }

    pub fn delete_note(&mut self, at: usize) -> Result<()> {
        self.keep_copy();
        trash::delete(&self.notes[at].path)
            .context("could not move the note to the recycle bin")?;
        self.forget_note(at);
        Ok(())
    }

    /// Cards that stood for the note stay in the plan as plain ideas, and
    /// comments no longer mention it.
    fn forget_note(&mut self, at: usize) {
        let key = self.note_key(at);
        let note = self.notes.remove(at);
        for card in self.plan.cards.iter_mut().filter(|c| c.note.as_ref() == Some(&key)) {
            card.note = None;
            card.text = note.title.clone();
        }
        self.plan.tidy();
        for comment in &mut self.comments {
            comment.notes.retain(|k| *k != key);
        }
    }

    /// What the plan calls a note: its file, which keeps its name when the
    /// note is given another title.
    pub fn note_key(&self, at: usize) -> String {
        let path = &self.notes[at].path;
        let inside = path.strip_prefix(self.dir.join(NOTES)).unwrap_or(path);
        inside.to_string_lossy().replace('\\', "/")
    }

    pub fn note_called(&self, key: &str) -> Option<usize> {
        (0..self.notes.len()).find(|at| self.note_key(*at) == key)
    }

    pub fn save_plan(&mut self) -> Result<()> {
        self.keep_copy();
        for i in 0..self.plan.cards.len() {
            let at = self.plan.cards[i].note.as_deref().and_then(|key| self.note_called(key));
            if let Some(at) = at {
                self.plan.cards[i].text = self.notes[at].title.clone();
            }
        }
        write_atomic(&self.dir.join(PLAN), toml::to_string_pretty(&self.plan)?.as_bytes())
    }

    /// Writes the comments, and where in the text they now are.
    pub fn save_comments(&mut self, doc: &Document, marks: &[Mark]) -> Result<()> {
        for comment in &mut self.comments {
            if let Some(mark) = marks.iter().find(|m| m.id == comment.id) {
                comment.follow(doc, mark);
            }
        }
        if self.comments.is_empty() && self.comments_on_disk.is_none() {
            return Ok(());
        }
        let text = toml::to_string_pretty(&Comments { comments: self.comments.clone() })?;
        if self.comments_on_disk.as_ref() != Some(&text) {
            self.keep_copy();
            write_atomic(&self.dir.join(COMMENTS), text.as_bytes())?;
            self.comments_on_disk = Some(text);
        }
        Ok(())
    }

    /// Names that should never be marked as misspelt.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.notes
            .iter()
            .filter(|n| n.kind != NoteKind::Research)
            .flat_map(Note::called)
            .chain(self.meta.dictionary.iter().map(String::as_str))
            .chain([self.meta.title.as_str(), self.meta.author.as_str()])
    }
}

/// Reads the plan or the comments. A damaged file is set aside, so that it
/// neither keeps the manuscript from opening nor is overwritten.
fn read_beside<T: Default + DeserializeOwned>(dir: &Path, name: &str) -> Result<T> {
    let path = dir.join(name);
    if !path.exists() {
        return Ok(T::default());
    }
    let text = fs::read_to_string(&path).ok();
    match text.and_then(|text| toml::from_str(&text).ok()) {
        Some(value) => Ok(value),
        None => {
            let stem = name.trim_end_matches(".toml");
            fs::rename(&path, unused(dir, &format!("{stem} (damaged)"), ".toml"))
                .with_context(|| format!("could not read {}", path.display()))?;
            Ok(T::default())
        }
    }
}

fn read_notes(dir: &Path) -> Vec<Note> {
    let mut notes = Vec::new();
    for kind in NoteKind::ALL {
        let Ok(files) = fs::read_dir(dir.join(NOTES).join(kind.folder())) else { continue };
        let mut found: Vec<Note> = files
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .filter_map(|path| {
                let text = fs::read_to_string(&path).ok()?.replace("\r\n", "\n");
                let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
                let (title, body) = match first.strip_prefix("# ") {
                    Some(title) => (title.trim().to_owned(), rest.trim_start_matches('\n')),
                    None => (path.file_stem()?.to_string_lossy().into_owned(), text.as_str()),
                };
                let (line, rest) = body.split_once('\n').unwrap_or((body, ""));
                let also = line.strip_prefix(KNOWN_AS).filter(|_| kind == NoteKind::Character);
                let (known_as, body) = match also {
                    Some(names) => (names.trim(), rest.trim_start_matches('\n')),
                    None => ("", body),
                };
                let (known_as, body) = (known_as.to_owned(), body.to_owned());
                Some(Note { kind, title, known_as, body, path })
            })
            .collect();
        found.sort_by_key(|n| n.title.to_lowercase());
        notes.extend(found);
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{Editor, Pos, Search};

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path().join("Stoep Writer"));
        (dir, library)
    }

    #[test]
    fn projects_are_kept_apart_and_reopen_as_they_were() {
        let (_dir, library) = library();
        assert!(library.list().is_empty());
        for medium in [Medium::Novel, Medium::Screenplay, Medium::Prose] {
            let mut project = library.create(Meta::new("Stoep: a story", "T M", medium)).unwrap();
            let mut ed = Editor::new(Document::new(medium));
            ed.move_to(ed.end(), false);
            ed.type_text("INT. KITCHEN - DAY\nHello there.");
            project.save_document(ed.doc()).unwrap();
            let at = project.add_note(NoteKind::Character, "Thandi / Mokoena").unwrap();
            project.notes[at].body = "Her laugh.\n\n# Not a title".into();
            project.notes[at].known_as = "Tandi, die Baas".into();
            project.save_note(at).unwrap();

            let (again, doc) = Project::open(&project.dir).unwrap();
            assert_eq!(&doc, ed.doc());
            assert_eq!(again.meta, project.meta);
            assert_eq!(again.notes, project.notes);
            let called: Vec<&str> = again.notes[0].called().collect();
            assert_eq!(called, ["Thandi / Mokoena", "Tandi", "die Baas"]);
            assert!(again.names().any(|name| name == "die Baas"));
        }
        let list = library.list();
        assert_eq!(list.len(), 3);
        assert_ne!(list[0].dir, list[1].dir);
        library.duplicate(&list[0]).unwrap();
        assert_eq!(library.list().len(), 4);
    }

    #[test]
    fn a_folder_follows_the_title() {
        let (_dir, library) = library();
        library.create(Meta::new("Heart", "", Medium::Novel)).unwrap();
        let made = library.create(Meta::new("My Angel", "", Medium::Novel)).unwrap();
        let mut dir = made.dir.clone();
        for (title, folder) in [
            ("My Angel", "My Angel"),
            ("my angel", "my angel"),
            ("Heart", "Heart 2"),
            // Still taken, and the number it has will do.
            ("heart", if cfg!(windows) { "Heart 2" } else { "heart" }),
            ("Heart: a story?", "Heart a story"),
            ("", "Untitled"),
        ] {
            let (mut project, _) = Project::open(&dir).unwrap();
            let at = project.add_note(NoteKind::Character, "Thandi").unwrap();
            let key = project.note_key(at);
            project.meta.title = title.into();
            project.save_meta().unwrap();
            project.rename_folder().unwrap();
            assert_eq!(project.dir, library.root.join(folder), "{title}");
            // Everything still goes to the right place.
            assert_eq!(project.note_key(at), key);
            project.save_note(at).unwrap();
            project.save_progress().unwrap();
            assert_eq!(library.list().len(), 2);
            let names: Vec<_> = fs::read_dir(&library.root)
                .unwrap()
                .map(|d| d.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(names.len(), 2, "{names:?}");
            dir = project.dir.clone();
        }

        // One that the writer named is only renamed along with the title.
        let mine = library.root.join("2026 draft");
        fs::rename(&dir, &mine).unwrap();
        let (mut project, _) = Project::open(&mine).unwrap();
        project.rename_folder().unwrap();
        assert!(mine.exists());
    }

    #[test]
    fn projects_are_found_and_put_on_shelves() {
        let (_dir, library) = library();
        let made = library.create(Meta::new("Môre in Kalkbaai", "Thandi M", Medium::Prose));
        let made = made.unwrap();
        let entry = || library.list().remove(0);
        for words in ["", "more", "KALK môre", "thandi baai"] {
            assert!(entry().matches(words), "{words}");
        }
        assert!(!entry().matches("more veld") && !entry().matches("poems"));

        let before = fs::read_to_string(made.dir.join(META)).unwrap();
        assert!(!before.contains("shelf"));
        library.put_on_shelf(&entry(), " Poems ").unwrap();
        assert!(entry().meta.shelf == "Poems" && entry().matches("poems"));
        library.put_on_shelf(&entry(), "").unwrap();
        assert_eq!(fs::read_to_string(made.dir.join(META)).unwrap(), before);
        let _open = Project::open(&made.dir).unwrap();
        assert!(library.put_on_shelf(&entry(), "Poems").is_err());
    }

    #[test]
    fn edits_made_elsewhere_are_never_overwritten_silently() {
        let (_dir, library) = library();
        let mut project = library.create(Meta::new("X", "", Medium::Novel)).unwrap();
        let mut ed = Editor::new(Document::new(Medium::Novel));
        assert_eq!(project.save_document(ed.doc()).unwrap(), Saved::Unchanged);
        fs::write(project.manuscript_path(), "# Written elsewhere\n").unwrap();
        ed.type_text("Mine. ");
        let Saved::KeptOther(copy) = project.save_document(ed.doc()).unwrap() else {
            panic!("the other version should have been noticed");
        };
        assert_eq!(fs::read_to_string(copy).unwrap(), "# Written elsewhere\n");
        ed.type_text("More. ");
        assert_eq!(project.save_document(ed.doc()).unwrap(), Saved::Written);
    }

    #[test]
    fn a_damaged_manuscript_is_an_error_not_a_blank_page() {
        let (_dir, library) = library();
        let project = library.create(Meta::new("X", "", Medium::Novel)).unwrap();
        fs::write(project.manuscript_path(), [0xff, 0xfe, 0x00]).unwrap();
        assert!(Project::open(&project.dir).is_err());
    }

    #[test]
    fn a_project_is_open_in_one_window_at_a_time() {
        let (dir, library) = library();
        let made = library.create(Meta::new("X", "", Medium::Novel)).unwrap();
        let open = Project::open(&made.dir).unwrap();
        let Err(e) = Project::open(&made.dir) else { panic!("it is open already") };
        assert!(e.to_string().contains("another window"));
        let entry = library.list().remove(0);
        assert!(library.delete(&entry).is_err());
        assert_eq!(library.move_all(&dir.path().join("Y")), (0, vec!["X".to_owned()]));
        drop(open);
        Project::open(&made.dir).unwrap();
        assert_eq!(library.move_all(&dir.path().join("Y")), (1, Vec::new()));
    }

    #[test]
    fn damaged_details_are_listed_and_repaired() {
        let (_dir, library) = library();
        for medium in [Medium::Novel, Medium::Screenplay, Medium::Prose] {
            let mut project = library.create(Meta::new("Dust: a story", "T M", medium)).unwrap();
            let mut ed = Editor::new(Document::new(medium));
            ed.move_to(ed.end(), false);
            ed.type_text("INT. KITCHEN - DAY\nHello there.");
            project.save_document(ed.doc()).unwrap();
            let path = project.dir.join(META);
            let whole = fs::read_to_string(&path).unwrap();
            assert!(library.list().iter().all(|e| !e.is_damaged));

            // Cut off in the middle of a line, as by a power cut.
            let cut = &whole[..whole.find("title_pages").unwrap() + 8];
            for (damaged, title, author) in [
                (Some(cut.as_bytes()), "Dust: a story", "T M"),
                (Some(&[0; 64][..]), "Dust a story", ""),
                (None, "Dust a story", ""),
            ] {
                match damaged {
                    Some(bytes) => fs::write(&path, bytes).unwrap(),
                    None => fs::remove_file(&path).unwrap(),
                }
                assert!(Project::open(&project.dir).is_err());
                let list = library.list();
                let entry = list.iter().find(|e| e.is_damaged).expect("still listed");
                library.repair(entry).unwrap();
                let (again, doc) = Project::open(&project.dir).unwrap();
                assert_eq!(again.meta, Meta::new(title, author, medium));
                assert_eq!(&doc, ed.doc());
            }
            let kept = fs::read_to_string(project.dir.join("project (damaged).toml"));
            assert_eq!(kept.unwrap(), cut);
            fs::remove_dir_all(&project.dir).unwrap();
        }
        fs::create_dir_all(library.root.join("Photos")).unwrap();
        assert!(library.list().is_empty(), "other folders are not projects");
    }

    #[test]
    fn a_safety_copy_is_kept_before_each_day() {
        let (_dir, library) = library();
        let mut made = library.create(Meta::new("Dust", "", Medium::Novel)).unwrap();
        let mut ed = Editor::new(Document::new(Medium::Novel));
        ed.move_to(ed.end(), false);
        ed.type_text("A whole chapter.");
        made.save_document(ed.doc()).unwrap();
        assert!(!made.dir.join(COPIES).exists(), "a new project has nothing to keep");
        made.add_note(NoteKind::Character, "Thandi").unwrap();
        made.save_plan().unwrap();
        drop(made);

        let dir = library.list().remove(0).dir;
        let (mut project, _) = Project::open(&dir).unwrap();
        let empty = Document::new(Medium::Novel);
        for _ in 0..2 {
            project.save_document(&empty).unwrap();
            ed.type_text(" More.");
            project.save_document(ed.doc()).unwrap();
        }
        project.save_document(&empty).unwrap();
        let entry = library.list().remove(0);
        let copies = entry.safety_copies();
        assert_eq!(copies.len(), 1, "one for the day, from before it");
        let (day, copy) = &copies[0];
        assert_eq!(*day, today());

        // Bringing it back leaves the project itself alone.
        let title = library.bring_back(*day, copy).unwrap();
        let back = library.list().into_iter().find(|e| e.meta.title == title).unwrap();
        let (back, doc) = Project::open(&back.dir).unwrap();
        assert!(doc.blocks.iter().any(|b| b.text() == "A whole chapter."));
        assert_eq!(back.notes.len(), 1);
        assert_eq!(library.list().len(), 2);
        assert!(!fs::read_to_string(project.manuscript_path()).unwrap().contains("chapter"));

        // Old ones make room, and nothing else in there is touched.
        fs::create_dir(dir.join(COPIES).join("Mine")).unwrap();
        for n in 1..=20 {
            project.keep_copy_on(today() + Days::new(n));
        }
        let days: Vec<_> = entry.safety_copies().into_iter().map(|(day, _)| day).collect();
        assert_eq!(days.len(), COPIES_KEPT);
        assert_eq!(days[0], today() + Days::new(20));
        assert!(dir.join(COPIES).join("Mine").exists());
        library.duplicate(&entry).unwrap();
        let copy = library.list().into_iter().find(|e| e.meta.title == "Dust (copy)").unwrap();
        assert!(copy.safety_copies().is_empty());
    }

    #[test]
    fn a_plan_follows_the_notes_it_shows() {
        let (_dir, library) = library();
        let mut project = library.create(Meta::new("X", "", Medium::Novel)).unwrap();
        let at = project.add_note(NoteKind::Character, "New character").unwrap();
        project.notes[at].title = "Thandi".into();
        project.save_note(at).unwrap();
        let idea = project.plan.add("She comes home", (0.0, 0.0));
        let card = project.plan.add("", (250.0, 0.0));
        project.plan.card_mut(card).unwrap().note = Some(project.note_key(at));
        project.plan.join(idea, card);
        project.save_plan().unwrap();

        let (mut again, _) = Project::open(&project.dir).unwrap();
        assert_eq!(again.plan, project.plan);
        assert_eq!(again.plan.card(card).unwrap().text, "Thandi");
        let key = again.plan.card(card).unwrap().note.clone().unwrap();
        assert_eq!(key, "characters/New character.md");
        assert_eq!(again.note_called(&key), Some(0));
        again.forget_note(0);
        let left = again.plan.card(card).unwrap();
        assert_eq!((left.text.as_str(), &left.note), ("Thandi", &None));
        assert_eq!(again.plan.links.len(), 1);
    }

    #[test]
    fn a_damaged_plan_is_set_aside_and_the_book_still_opens() {
        let (_dir, library) = library();
        let project = library.create(Meta::new("X", "", Medium::Novel)).unwrap();
        for name in ["plan", "comments"] {
            fs::write(project.dir.join(format!("{name}.toml")), "not one [").unwrap();
            let (again, _) = Project::open(&project.dir).unwrap();
            assert_eq!((again.plan, again.comments), (Plan::default(), Vec::new()));
            let kept = project.dir.join(format!("{name} (damaged).toml"));
            assert_eq!(fs::read_to_string(kept).unwrap(), "not one [");
        }
    }

    #[test]
    fn comments_reopen_on_the_same_words_and_stay_out_of_the_text() {
        let (_dir, library) = library();
        for medium in [Medium::Novel, Medium::Screenplay] {
            let mut project = library.create(Meta::new("X", "", medium)).unwrap();
            let mut ed = Editor::new(Document::new(medium));
            project.save_comments(ed.doc(), ed.marks()).unwrap();
            assert!(!project.dir.join(COMMENTS).exists());
            let at = project.add_note(NoteKind::Character, "Thandi").unwrap();
            ed.move_to(ed.end(), false);
            ed.type_text("INT. KITCHEN - DAY\nHello there.\nThe *old* kettle.");
            let kettle = ed.find_all("*old* kettle", Search::default())[0];
            ed.select(Pos::new(kettle.block, kettle.start), Pos::new(kettle.block, kettle.end));
            let mut comment = Comment::new(ed.add_mark().unwrap());
            comment.text = "Which kettle?\nAsk her.".into();
            comment.notes.push(project.note_key(at));
            project.comments.push(comment);
            project.save_document(ed.doc()).unwrap();
            project.save_comments(ed.doc(), ed.marks()).unwrap();

            let (mut again, doc) = Project::open(&project.dir).unwrap();
            assert_eq!(again.comments, project.comments);
            assert_eq!(again.comments[0].locate(&doc), ed.marks()[0]);
            let text = fs::read_to_string(project.manuscript_path()).unwrap();
            assert!(!text.contains("Which"), "{text}");
            again.forget_note(0);
            assert!(again.comments[0].notes.is_empty());
        }
    }

    #[test]
    fn projects_move_together_and_replace_nothing() {
        let (dir, library) = library();
        for title in ["One", "Two"] {
            library.create(Meta::new(title, "", Medium::Novel)).unwrap();
        }
        let elsewhere = Library::new(dir.path().join("Elsewhere"));
        elsewhere.create(Meta::new("One", "Someone else", Medium::Novel)).unwrap();
        assert_eq!(library.move_all(&elsewhere.root), (2, Vec::new()));
        assert!(library.list().is_empty());
        let mut found: Vec<(String, String)> =
            elsewhere.list().into_iter().map(|e| (e.meta.title, e.meta.author)).collect();
        found.sort();
        let expected = [("One", ""), ("One", "Someone else"), ("Two", "")];
        assert_eq!(found, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
        assert!(is_in_project(&elsewhere.root.join("Two").join("notes")));
        assert!(!is_in_project(&elsewhere.root));
    }

    #[test]
    fn progress_counts_net_words_and_streaks() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let mut p = Progress::default();
        p.count(1000, day(1));
        assert_eq!(p.on(day(1)), 0, "opening a book is not writing one");
        p.count(1600, day(1));
        p.count(1500, day(1));
        assert_eq!(p.on(day(1)), 500);
        p.count(2100, day(2));
        assert_eq!(p.streak(500, day(2)), 2);
        assert_eq!(p.streak(500, day(3)), 2, "today is not over yet");
        assert_eq!(p.streak(500, day(4)), 0);
        let text = toml::to_string(&p).unwrap();
        assert_eq!(toml::from_str::<Progress>(&text).unwrap().days, p.days);
    }
}
