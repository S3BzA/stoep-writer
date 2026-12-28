//! Preferences, kept in a small text file.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use stoep_core::files::write_atomic;
use stoep_core::fonts::{BOOK_FONT, SCRIPT_FONT};
use stoep_core::language::Language;
use stoep_core::model::Medium;

use crate::share::Look;
use crate::theme::{DarkTone, LightTone, Mode, Palette, Tone};

/// How far pages can be zoomed.
pub const PAGE_ZOOM: RangeInclusive<f32> = 0.5..=3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    In,
    Out,
    Reset,
    /// This many times larger, for a wheel or a touchpad.
    By(f32),
}

impl Zoom {
    /// The new level. In and out go to the next round number.
    pub fn from(self, level: f32, range: &RangeInclusive<f32>) -> f32 {
        let tenths = level * 10.0;
        let level = match self {
            Self::In => ((tenths + 0.01).floor() + 1.0) / 10.0,
            Self::Out => ((tenths - 0.01).ceil() - 1.0) / 10.0,
            Self::Reset => 1.0,
            Self::By(times) => level * times,
        };
        level.clamp(*range.start(), *range.end())
    }
}

/// The order of projects on the first screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    #[default]
    Latest,
    Title,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub light: LightTone,
    pub dark: DarkTone,
    /// Behind the pages: the pattern that goes with the tone, or plain colour.
    pub pattern: bool,
    pub book_font: String,
    pub book_size: f32,
    pub script_font: String,
    pub script_size: f32,
    pub prose_font: String,
    pub prose_size: f32,
    /// Line spacing for book manuscripts.
    pub spacing: f32,
    pub prose_spacing: f32,
    /// How large pages appear; 1.0 is life size.
    pub zoom: f32,
    pub spelling: bool,
    pub grammar: bool,
    pub smart_punctuation: bool,
    /// Keep the line being written in the middle of the screen.
    pub typewriter: bool,
    /// Fade everything but the current paragraph in focus mode.
    pub dim: bool,
    pub sidebar: bool,
    /// Show the formatting guide whenever a book is opened.
    pub guide_on_open: bool,
    /// The same for prose, whose guide has slides of its own.
    pub prose_guide_on_open: bool,
    /// Words to write per day. Zero means no goal.
    pub daily_goal: usize,
    /// The writer's name: greeted on the first screen, and the author of
    /// new projects.
    pub author: String,
    /// The writer has been asked for their name.
    pub welcomed: bool,
    /// Words the writer has taught the spelling checker.
    pub dictionary: Vec<String>,
    /// Where projects live, if not in the usual place.
    pub library: Option<PathBuf>,
    /// What new projects are written in.
    pub languages: Vec<Language>,
    pub sort: Sort,
    /// Shelves whose projects are out of sight.
    pub folded: Vec<String>,
    /// How shared pictures look.
    pub share: Look,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            light: LightTone::default(),
            dark: DarkTone::default(),
            pattern: true,
            book_font: BOOK_FONT.into(),
            book_size: 12.0,
            script_font: SCRIPT_FONT.into(),
            script_size: 12.0,
            prose_font: BOOK_FONT.into(),
            prose_size: 12.0,
            spacing: 2.0,
            prose_spacing: 1.5,
            zoom: 1.0,
            spelling: true,
            grammar: true,
            smart_punctuation: true,
            typewriter: false,
            dim: true,
            sidebar: true,
            guide_on_open: true,
            prose_guide_on_open: true,
            daily_goal: 500,
            author: String::new(),
            welcomed: false,
            dictionary: Vec::new(),
            library: None,
            languages: vec![Language::default()],
            sort: Sort::default(),
            folded: Vec::new(),
            share: Look::default(),
        }
    }
}

impl Settings {
    /// Reads preferences. A damaged file is set aside rather than lost.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        match toml::from_str::<Self>(&text) {
            Ok(mut settings) => {
                settings.tidy();
                settings
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("damaged.toml"));
                Self::default()
            }
        }
    }

    /// Keeps numbers typed into the file by hand within reason.
    fn tidy(&mut self) {
        if self.languages.is_empty() {
            self.languages.push(Language::default());
        }
        let within = |v: f32, lo: f32, hi: f32, or: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { or }
        };
        self.book_size = within(self.book_size, 8.0, 24.0, 12.0);
        self.script_size = within(self.script_size, 8.0, 24.0, 12.0);
        self.prose_size = within(self.prose_size, 8.0, 24.0, 12.0);
        self.spacing = within(self.spacing, 1.0, 3.0, 2.0);
        self.prose_spacing = within(self.prose_spacing, 1.0, 3.0, 1.5);
        self.zoom = within(self.zoom, *PAGE_ZOOM.start(), *PAGE_ZOOM.end(), 1.0);
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_atomic(path, toml::to_string_pretty(self)?.as_bytes())
    }

    pub fn palette(&self, system_is_dark: bool) -> Palette {
        let dark = match self.mode {
            Mode::System => system_is_dark,
            Mode::Light => false,
            Mode::Dark => true,
        };
        let palette = if dark { self.dark.palette() } else { self.light.palette() };
        Palette { pattern: palette.pattern.filter(|_| self.pattern), ..palette }
    }

    pub fn font(&self, medium: Medium) -> (&str, f32) {
        match medium {
            Medium::Screenplay => (&self.script_font, self.script_size),
            Medium::Novel => (&self.book_font, self.book_size),
            Medium::Prose => (&self.prose_font, self.prose_size),
        }
    }

    /// Between lines; 2.0 is double. Screenplays and paperbacks have their own.
    pub fn spacing(&self, medium: Medium) -> f32 {
        if medium == Medium::Prose { self.prose_spacing } else { self.spacing }
    }

    /// Whether projects of this kind open with their guide, if they have one.
    pub fn greets(&mut self, medium: Medium) -> Option<&mut bool> {
        match medium {
            Medium::Novel => Some(&mut self.guide_on_open),
            Medium::Prose => Some(&mut self.prose_guide_on_open),
            Medium::Screenplay => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_moves_in_round_steps() {
        let mut level = 0.5;
        for tenths in 6..=30_u8 {
            level = Zoom::In.from(level, &PAGE_ZOOM);
            assert!((level - f32::from(tenths) / 10.0).abs() < 1e-4, "{level}");
        }
        assert_eq!(Zoom::In.from(level, &PAGE_ZOOM), 3.0);
        for tenths in (5..30_u8).rev() {
            level = Zoom::Out.from(level, &PAGE_ZOOM);
            assert!((level - f32::from(tenths) / 10.0).abs() < 1e-4, "{level}");
        }
        assert_eq!(Zoom::Out.from(level, &PAGE_ZOOM), 0.5);
        assert_eq!(Zoom::In.from(1.234, &PAGE_ZOOM), 1.3);
        assert_eq!(Zoom::Out.from(1.234, &PAGE_ZOOM), 1.2);
        assert_eq!(Zoom::Reset.from(1.234, &PAGE_ZOOM), 1.0);
    }

    #[test]
    fn preferences_survive_and_old_files_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.toml");
        let settings = Settings { zoom: 1.3, mode: Mode::Dark, ..Settings::default() };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);
        std::fs::write(&path, "mode = \"dark\"\nzoom = 99.0\n").unwrap();
        let loaded = Settings::load(&path);
        assert_eq!((loaded.mode, loaded.zoom), (Mode::Dark, 3.0));
        std::fs::write(&path, "not toml at all [").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        assert!(dir.path().join("preferences.damaged.toml").exists());
    }
}
