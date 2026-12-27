//! Projects on disk. Each is an ordinary folder of plain-text files:
//!
//! ```text
//! My Novel/
//!   project.toml            title, author, page format, goals
//!   manuscript.md           the book (or manuscript.fountain for a script)
//!   notes/characters/*.md   and places/, research/
//!   plan.toml               the mind map, once there is one
//!   comments.toml           what to come back to in the text, once there is any
//!   progress.toml           words written per day
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::comments::{self, Comment, Comments};
use crate::files::{safe_name, unused, write_atomic};
use crate::fountain::{self, TitlePage};
use crate::layout::{BookFormat, Paper};
use crate::markdown;
use crate::marks::Mark;
use crate::model::{Document, Medium};
use crate::plan::Plan;

const META: &str = "project.toml";
const PROGRESS: &str = "progress.toml";
const PLAN: &str = "plan.toml";
const COMMENTS: &str = "comments.toml";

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
            credit: if medium == Medium::Screenplay { "Written by".into() } else { String::new() },
            contact: String::new(),
            paper: Paper::default(),
            format: BookFormat::default(),
            title_pages: true,
            front_page: true,
            target: 0,
            words: 0,
            pages: 0,
            dictionary: Vec::new(),
        }
    }

    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() { "Untitled" } else { self.title.trim() }
    }

    fn manuscript(&self) -> &'static str {
        match self.medium {
            Medium::Screenplay => "manuscript.fountain",
            Medium::Novel | Medium::Prose => "manuscript.md",
        }
    }
}

/// A project as listed in the library.
#[derive(Clone, Debug)]
pub struct Entry {
    pub dir: PathBuf,
    pub meta: Meta,
    pub modified: SystemTime,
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
        let mut entries: Vec<Entry> = dirs
            .flatten()
            .filter_map(|dir| {
                let dir = dir.path();
                let meta: Meta = toml::from_str(&fs::read_to_string(dir.join(META)).ok()?).ok()?;
                let modified = [meta.manuscript(), META]
                    .iter()
                    .filter_map(|f| fs::metadata(dir.join(f)).ok()?.modified().ok())
                    .next()
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                Some(Entry { dir, meta, modified })
            })
            .collect();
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
        };
        project.save_meta()?;
        project.save_document(&Document::new(project.meta.medium))?;
        Ok(project)
    }

    pub fn duplicate(&self, entry: &Entry) -> Result<()> {
        let title = format!("{} (copy)", entry.meta.display_title());
        let dir = unused(&self.root, &safe_name(&title), "");
        copy_dir(&entry.dir, &dir)?;
        let meta = Meta { title, ..entry.meta.clone() };
        write_atomic(&dir.join(META), toml::to_string_pretty(&meta)?.as_bytes())
    }

    /// Moves a project to the recycle bin, from where it can be restored.
    pub fn delete(&self, entry: &Entry) -> Result<()> {
        if entry.dir.parent() != Some(self.root.as_path()) {
            bail!("that project is not in this library");
        }
        trash::delete(&entry.dir).context("could not move the project to the recycle bin")
    }
}

/// Whether a folder is a project or lies inside one.
pub fn is_in_project(folder: &Path) -> bool {
    folder.ancestors().any(|dir| dir.join(META).is_file())
}

fn move_project(dir: &Path, to: &Path) -> Result<()> {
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
        let item = item?;
        let target = to.join(item.file_name());
        if item.file_type()?.is_dir() {
            copy_dir(&item.path(), &target)?;
        } else {
            fs::copy(item.path(), target)?;
        }
    }
    Ok(())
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
    pub body: String,
    path: PathBuf,
}

impl Note {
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
            (None, medium) => Document::new(medium),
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
            meta,
            notes,
            plan,
            comments,
            comments_on_disk: fs::read_to_string(dir.join(COMMENTS)).ok(),
            progress,
            on_disk: text,
        };
        Ok((project, doc))
    }

    pub fn manuscript_path(&self) -> PathBuf {
        self.dir.join(self.meta.manuscript())
    }

    pub fn save_document(&mut self, doc: &Document) -> Result<Saved> {
        let text = match self.meta.medium {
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
        };
        if self.on_disk.as_ref() == Some(&text) {
            return Ok(Saved::Unchanged);
        }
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

    pub fn save_progress(&self) -> Result<()> {
        write_atomic(&self.dir.join(PROGRESS), toml::to_string(&self.progress)?.as_bytes())
    }

    // ---- Notes -----------------------------------------------------------

    pub fn add_note(&mut self, kind: NoteKind, title: &str) -> Result<usize> {
        let dir = self.dir.join("notes").join(kind.folder());
        fs::create_dir_all(&dir)?;
        let path = unused(&dir, &safe_name(title), ".md");
        self.notes.push(Note { kind, title: title.trim().to_owned(), body: String::new(), path });
        let at = self.notes.len() - 1;
        self.save_note(at)?;
        Ok(at)
    }

    pub fn save_note(&self, at: usize) -> Result<()> {
        let note = &self.notes[at];
        let text = format!("# {}\n\n{}", note.title.replace('\n', " "), note.body);
        write_atomic(&note.path, text.as_bytes())
    }

    pub fn delete_note(&mut self, at: usize) -> Result<()> {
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
        let inside = path.strip_prefix(self.dir.join("notes")).unwrap_or(path);
        inside.to_string_lossy().replace('\\', "/")
    }

    pub fn note_called(&self, key: &str) -> Option<usize> {
        (0..self.notes.len()).find(|at| self.note_key(*at) == key)
    }

    pub fn save_plan(&mut self) -> Result<()> {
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
            .map(|n| n.title.as_str())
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
        let Ok(files) = fs::read_dir(dir.join("notes").join(kind.folder())) else { continue };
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
                Some(Note { kind, title, body: body.to_owned(), path })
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
    use crate::editor::{Editor, Pos};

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
            project.save_note(at).unwrap();

            let (again, doc) = Project::open(&project.dir).unwrap();
            assert_eq!(&doc, ed.doc());
            assert_eq!(again.meta, project.meta);
            assert_eq!(again.notes, project.notes);
        }
        let list = library.list();
        assert_eq!(list.len(), 3);
        assert_ne!(list[0].dir, list[1].dir);
        library.duplicate(&list[0]).unwrap();
        assert_eq!(library.list().len(), 4);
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
            let kettle = ed.find_all("*old* kettle", true)[0];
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
