//! Projects on disk. Each is an ordinary folder of plain-text files:
//!
//! ```text
//! My Novel/
//!   project.toml            title, author, page format, goals
//!   manuscript.md           the book (or manuscript.fountain for a script)
//!   notes/characters/*.md   and places/, research/
//!   progress.toml           words written per day
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::files::{safe_name, unused, write_atomic};
use crate::fountain::{self, TitlePage};
use crate::layout::{BookFormat, Paper};
use crate::markdown;
use crate::model::{Document, Medium};

const META: &str = "project.toml";
const PROGRESS: &str = "progress.toml";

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
            Medium::Novel => "manuscript.md",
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
        entries.sort_by(|a, b| b.modified.cmp(&a.modified));
        entries
    }

    pub fn create(&self, meta: Meta) -> Result<Project> {
        let dir = unused(&self.root, &safe_name(&meta.title), "");
        fs::create_dir_all(&dir)
            .with_context(|| format!("could not create the folder {}", dir.display()))?;
        let mut project = Project {
            dir,
            meta,
            notes: Vec::new(),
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
        (start..)
            .map_while(|n| today.checked_sub_days(Days::new(n)))
            .take_while(met)
            .count()
    }
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub struct Project {
    pub dir: PathBuf,
    pub meta: Meta,
    pub notes: Vec<Note>,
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
        };
        let notes = read_notes(dir);
        let project = Self { dir: dir.to_owned(), meta, notes, progress, on_disk: text };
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
            Medium::Novel => markdown::write(doc),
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
                let copy = unused(&self.dir, "manuscript (other version)", &format!(".{extension}"));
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
        trash::delete(&self.notes[at].path).context("could not move the note to the recycle bin")?;
        self.notes.remove(at);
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
    use crate::editor::Editor;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::new(dir.path().join("Scrypted"));
        (dir, library)
    }

    #[test]
    fn projects_are_kept_apart_and_reopen_as_they_were() {
        let (_dir, library) = library();
        assert!(library.list().is_empty());
        for medium in [Medium::Novel, Medium::Screenplay] {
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
        assert_eq!(list.len(), 2);
        assert_ne!(list[0].dir, list[1].dir);
        library.duplicate(&list[0]).unwrap();
        assert_eq!(library.list().len(), 3);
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
