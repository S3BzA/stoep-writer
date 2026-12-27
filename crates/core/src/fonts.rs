//! Fonts: the two bundled families, whatever is installed on the computer,
//! and the measuring that page layout relies on.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rustybuzz::{Face, UnicodeBuffer};

use crate::model::{Medium, Style};

pub const BOOK_FONT: &str = "EB Garamond";
pub const SCRIPT_FONT: &str = "Courier Prime";

#[derive(Clone, Copy)]
pub struct FaceData {
    pub bytes: &'static [u8],
    pub index: u32,
}

macro_rules! bundled {
    ($name:literal) => {
        [
            bundled!($name, "Regular"),
            bundled!($name, "Bold"),
            bundled!($name, "Italic"),
            bundled!($name, "BoldItalic"),
        ]
    };
    ($name:literal, $face:literal) => {
        FaceData {
            bytes: include_bytes!(concat!("../../../assets/fonts/", $name, "-", $face, ".ttf")),
            index: 0,
        }
    };
}

/// The advance width of each character of a word, in ems.
type Advances = Arc<[f32]>;

/// A family in its four styles, ordered as [`Style::face`] numbers them.
pub struct FontSet {
    pub name: String,
    pub faces: [FaceData; 4],
    shapers: [Face<'static>; 4],
    measured: Mutex<HashMap<(usize, Box<str>), Advances>>,
}

impl FontSet {
    fn new(name: &str, faces: [FaceData; 4]) -> Option<Self> {
        let shaper = |f: FaceData| Face::from_slice(f.bytes, f.index);
        Some(Self {
            name: name.to_owned(),
            faces,
            shapers: [
                shaper(faces[0])?,
                shaper(faces[1])?,
                shaper(faces[2])?,
                shaper(faces[3])?,
            ],
            measured: Mutex::default(),
        })
    }

    pub fn book() -> Self {
        Self::new(BOOK_FONT, bundled!("EBGaramond")).expect("the bundled font is valid")
    }

    pub fn script() -> Self {
        Self::new(SCRIPT_FONT, bundled!("CourierPrime")).expect("the bundled font is valid")
    }

    pub fn default_for(medium: Medium) -> Self {
        match medium {
            Medium::Screenplay => Self::script(),
            Medium::Novel => Self::book(),
        }
    }

    /// Measures a word exactly as it will be drawn, kerning and all.
    pub fn advances(&self, word: &str, style: Style) -> Advances {
        let face = style.face();
        let key = (face, Box::from(word));
        if let Some(found) = self.measured.lock().unwrap().get(&key) {
            return found.clone();
        }
        let shaper = &self.shapers[face];
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(word);
        let glyphs = rustybuzz::shape(shaper, &[], buffer);
        let em = shaper.units_per_em() as f32;

        // Glyphs map to clusters of characters; a ligature's width is shared
        // evenly so the cursor can stand between its letters.
        let mut cluster_width: HashMap<usize, f32> = HashMap::new();
        for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            *cluster_width.entry(info.cluster as usize).or_default() += pos.x_advance as f32 / em;
        }
        let mut widths = vec![0.0; word.chars().count()];
        let starts: Vec<usize> = word
            .char_indices()
            .enumerate()
            .filter(|(_, (byte, _))| cluster_width.contains_key(byte))
            .map(|(i, _)| i)
            .collect();
        let bytes: Vec<usize> = word.char_indices().map(|(b, _)| b).collect();
        for (n, &from) in starts.iter().enumerate() {
            let to = starts.get(n + 1).copied().unwrap_or(widths.len());
            let each = cluster_width[&bytes[from]] / (to - from) as f32;
            widths[from..to].fill(each);
        }
        let widths: Advances = widths.into();
        self.measured.lock().unwrap().insert(key, widths.clone());
        widths
    }

    pub fn width(&self, text: &str, style: Style, size: f32) -> f32 {
        self.advances(text, style).iter().sum::<f32>() * size
    }

    /// Height above and depth below the baseline, in ems.
    pub fn vertical(&self) -> (f32, f32) {
        let face = &self.shapers[0];
        let em = face.units_per_em() as f32;
        (face.ascender() as f32 / em, -face.descender() as f32 / em)
    }

    pub fn has_char(&self, c: char, style: Style) -> bool {
        self.shapers[style.face()].glyph_index(c).is_some()
    }
}

/// Finds and loads fonts by family name.
#[derive(Default)]
pub struct Catalogue {
    system: Option<fontdb::Database>,
    loaded: HashMap<String, Arc<FontSet>>,
}

impl Catalogue {
    fn system(&mut self) -> &fontdb::Database {
        self.system.get_or_insert_with(|| {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            db
        })
    }

    /// Every family available: the bundled pair first, then the computer's.
    pub fn families(&mut self) -> Vec<String> {
        let mut names: Vec<String> = self
            .system()
            .faces()
            .filter_map(|f| f.families.first().map(|(name, _)| name.clone()))
            .filter(|n| !n.starts_with(['@', '.']) && n != BOOK_FONT && n != SCRIPT_FONT)
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names.splice(0..0, [BOOK_FONT.to_owned(), SCRIPT_FONT.to_owned()]);
        names
    }

    /// Loads a family, or `None` if it is not installed or cannot be read.
    pub fn load(&mut self, name: &str) -> Option<Arc<FontSet>> {
        if let Some(found) = self.loaded.get(name) {
            return Some(found.clone());
        }
        let set = match name {
            BOOK_FONT => FontSet::book(),
            SCRIPT_FONT => FontSet::script(),
            _ => self.load_system(name)?,
        };
        let set = Arc::new(set);
        self.loaded.insert(name.to_owned(), set.clone());
        Some(set)
    }

    fn load_system(&mut self, name: &str) -> Option<FontSet> {
        use fontdb::{Family, Query, Style as Slant, Weight};
        let db = self.system();
        // Font data lives as long as the app: a family is loaded once, and
        // only when the writer picks it.
        let mut bytes: HashMap<fontdb::ID, FaceData> = HashMap::new();
        let mut face = |weight, style| {
            let query = Query { families: &[Family::Name(name)], weight, style, ..Query::default() };
            let id = db.query(&query)?;
            if let Some(found) = bytes.get(&id) {
                return Some(*found);
            }
            let data = db.with_face_data(id, |data, index| FaceData {
                bytes: Box::leak(data.to_vec().into_boxed_slice()),
                index,
            })?;
            bytes.insert(id, data);
            Some(data)
        };
        let faces = [
            face(Weight::NORMAL, Slant::Normal)?,
            face(Weight::BOLD, Slant::Normal)?,
            face(Weight::NORMAL, Slant::Italic)?,
            face(Weight::BOLD, Slant::Italic)?,
        ];
        FontSet::new(name, faces)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courier_is_ten_characters_to_the_inch() {
        let font = FontSet::script();
        for style in 0..4 {
            let width = font.width("INT. HOUSE", Style(style), 12.0);
            assert!((width - 72.0).abs() < 0.1, "{width}");
        }
    }

    #[test]
    fn ligatures_still_have_a_width_for_every_letter() {
        let font = FontSet::book();
        for word in ["office", "Thirst", "ffi", "é’n"] {
            let advances = font.advances(word, Style::PLAIN);
            assert_eq!(advances.len(), word.chars().count());
            assert!(advances.iter().all(|w| *w > 0.0), "{word}: {advances:?}");
        }
    }

    #[test]
    fn covers_south_african_languages() {
        for font in [FontSet::book(), FontSet::script()] {
            for c in "êëïôûéáÉšŠ‘’“”—–…ñ".chars() {
                assert!(font.has_char(c, Style::PLAIN), "{} lacks {c}", font.name);
            }
        }
    }
}
