//! Drives the real application without a window: clicks its buttons, types on
//! its pages, and checks what ends up on the screen and on disk.
//!
//! Set `STOEP_SHOTS` to a folder to get pictures of every screen.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, TouchPhase, Vec2, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use stoep_writer::app::{App, Places};
use tempfile::TempDir;

struct Rig {
    screen: Harness<'static, App>,
    home: TempDir,
}

const CTRL: Modifiers = Modifiers::COMMAND;

impl Rig {
    fn new() -> Self {
        Self::sized(vec2(1240.0, 860.0))
    }

    fn sized(size: Vec2) -> Self {
        Self::at(tempfile::tempdir().unwrap(), size)
    }

    fn at(home: TempDir, size: Vec2) -> Self {
        let app = App::new(Places::inside(home.path().to_owned()));
        let mut screen = Harness::builder()
            .with_size(size)
            .with_pixels_per_point(1.0)
            .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
        screen.run_steps(4);
        Self { screen, home }
    }

    /// Closes the application and opens it again with the same files.
    fn restart(self) -> Self {
        let Self { screen, home } = self;
        drop(screen);
        Self::at(home, vec2(1240.0, 860.0))
    }

    fn settle(&mut self) {
        self.screen.run_steps(5);
    }

    fn click(&mut self, label: &str) {
        self.screen.get_by_label(label).click();
        self.settle();
    }

    fn has(&self, label: &str) -> bool {
        self.screen.query_all_by_label_contains(label).next().is_some()
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.screen.key_press_modifiers(modifiers, key);
        self.settle();
    }

    /// Types as a keyboard would, one key at a time.
    fn write(&mut self, text: &str) {
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.screen.key_press(Key::Enter);
            }
            for c in line.chars() {
                self.screen.event(Event::Text(c.to_string()));
            }
        }
        self.settle();
    }

    fn start(&mut self, medium: &str, title: &str) {
        self.click("Start writing");
        self.click(medium);
        // The title has the keyboard from the start.
        self.write(title);
        self.click("Create");
        assert!(self.has("Export"), "the project is open");
    }

    fn folder(&self, title: &str) -> PathBuf {
        self.home.path().join("Projects").join(title)
    }

    fn manuscript(&mut self, title: &str) -> String {
        self.key(CTRL, Key::S);
        let folder = self.folder(title);
        ["manuscript.md", "manuscript.fountain"]
            .iter()
            .find_map(|name| std::fs::read_to_string(folder.join(name)).ok())
            .unwrap_or_else(|| panic!("no manuscript in {}", folder.display()))
    }

    fn shot(&mut self, name: &str) {
        let Some(folder) = std::env::var_os("STOEP_SHOTS") else { return };
        std::fs::create_dir_all(&folder).unwrap();
        self.settle();
        let image = self.screen.render().unwrap();
        image.save(Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }

    /// Gives the background checker time to answer.
    fn wait_for(&mut self, what: &str, mut ready: impl FnMut(&mut Self) -> bool) {
        for _ in 0..400 {
            if ready(self) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("waited too long for {what}");
    }
}

const STORY: &str = "The wind came over the koppies before the rain did, and Thandi knew \
    better than anyone what it carried. She set the kettle on the stove and waited.\n\
    \"You came,\" she said, when the bakkie's door finally closed.\n\
    \"I said I would.\" Pieter stood on the stoep with his hat in his hands -- older, she \
    thought, and thinner...\n\nIn the morning the veld was green.";

fn story(rig: &mut Rig) {
    rig.key(CTRL, Key::A);
    rig.write("# The Long Dry\n");
    rig.write(STORY);
    rig.write("\n# Rain\nIt rained for three days.");
}

#[test]
fn a_book_from_the_first_click_to_the_file() {
    let mut rig = Rig::new();
    rig.shot("01-welcome");
    rig.click("Start writing");
    rig.shot("02-new-project");
    rig.click("Cancel");
    rig.start("Book", "Karoo");
    rig.shot("03-empty-book");
    story(&mut rig);
    rig.shot("04-book-light");
    let text = rig.manuscript("Karoo");
    assert_eq!(
        text,
        "# The Long Dry\n\n\
         The wind came over the koppies before the rain did, and Thandi knew better than anyone \
         what it carried. She set the kettle on the stove and waited.\n\n\
         “You came,” she said, when the bakkie’s door finally closed.\n\n\
         “I said I would.” Pieter stood on the stoep with his hat in his hands — older, she \
         thought, and thinner…\n\n\
         * * *\n\n\
         In the morning the veld was green.\n\n\
         # Rain\n\n\
         It rained for three days.\n"
    );

    // The outline follows, and jumps.
    rig.click("The Long Dry");
    rig.write("Part One: ");
    rig.shot("04b-outline-jump");
    let text = rig.manuscript("Karoo");
    assert!(text.starts_with("# Part One: The Long Dry\n"), "{text}");

    // Everything is there after a restart, and the library knows the length.
    let mut rig = rig.restart();
    assert!(rig.has("Karoo"));
    rig.shot("05-library");
    rig.click("Karoo");
    assert!(rig.has("Part One: The Long Dry"));
    assert!(rig.has("Rain"));
}

#[test]
fn a_script_formats_itself() {
    let mut rig = Rig::new();
    rig.start("Screenplay", "Stoep");
    rig.write("int. farmhouse kitchen - night\nThe kettle sings. Nobody moves.");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("thandi\n(softly)You came.\n");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("pieter\nI said I would.\n");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("t");
    rig.shot("10-script-completion");
    assert!(rig.has("THANDI"), "known names are offered");
    rig.key(Modifiers::NONE, Key::Enter);
    rig.write("\nYou say a great many things.\nCUT TO:\next. veld - dawn\nMist.");
    rig.shot("11-script-light");
    let text = rig.manuscript("Stoep");
    let body = text.split_once("\n\n").unwrap().1;
    assert_eq!(
        body,
        "INT. FARMHOUSE KITCHEN - NIGHT\n\nThe kettle sings. Nobody moves.\n\n\
         THANDI\n(softly)\nYou came.\n\nPIETER\nI said I would.\n\n\
         THANDI\nYou say a great many things.\n\nCUT TO:\n\nEXT. VELD - DAWN\n\nMist.\n"
    );
    rig.key(CTRL, Key::E);
    assert!(rig.has("Final Draft") && rig.has("PDF") && rig.has("Word"));
    rig.shot("12-export");
    rig.key(Modifiers::NONE, Key::Escape);
    assert!(!rig.has("Final Draft"));
}

#[test]
fn spelling_is_checked_and_words_can_be_taught() {
    let mut rig = Rig::new();
    rig.start("Book", "Words");
    rig.write("The color of the braai was grey. She could of gone to Blikfontein.");
    rig.settle();
    // Right-click on "color" until the checker has something to say about it.
    rig.shot("20-proofing");
    let at = pos2(478.0, 430.0);
    rig.wait_for("a suggestion", |rig| {
        rig.screen.event(Event::PointerMoved(at));
        for pressed in [true, false] {
            rig.screen.event(Event::PointerButton {
                pos: at,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        rig.settle();
        let found = rig.has("colour");
        if !found {
            rig.key(Modifiers::NONE, Key::Escape);
        }
        found
    });
    rig.shot("21-suggestions");
    rig.click("colour");
    assert!(rig.manuscript("Words").contains("The colour of the braai"));
}

#[test]
fn preferences_change_the_look_and_are_remembered() {
    let mut rig = Rig::new();
    rig.start("Book", "Looks");
    story(&mut rig);
    rig.key(CTRL, Key::Comma);
    rig.shot("30-preferences");
    for (n, tone) in ["Linen", "Mist"].iter().enumerate() {
        rig.click(tone);
        rig.shot(&format!("3{}-{}", n + 1, tone.to_lowercase()));
    }
    // The first "Dark" is the mode; the second heads the row of tones.
    rig.screen.get_all_by_label("Dark").next().unwrap().click();
    rig.settle();
    rig.shot("33-warm-black");
    for (n, tone) in ["Charcoal", "Midnight"].iter().enumerate() {
        rig.click(tone);
        rig.shot(&format!("3{}-{}", n + 4, tone.to_lowercase()));
    }
    rig.key(Modifiers::NONE, Key::Escape);
    rig.shot("36-midnight");
    let saved = std::fs::read_to_string(rig.home.path().join("preferences.toml")).unwrap();
    assert!(saved.contains("mode = \"dark\"") && saved.contains("dark = \"midnight\""), "{saved}");
}

#[test]
fn any_colour_can_be_chosen_from_either_mode() {
    let mut rig = Rig::new();
    rig.start("Book", "Colours");
    rig.key(CTRL, Key::Comma);
    let mut choose = |tone: &str, mode: &str, kept: &str| {
        rig.click(tone);
        let path = rig.home.path().join("preferences.toml");
        let saved = std::fs::read_to_string(path).unwrap();
        assert!(saved.contains(&format!("mode = \"{mode}\"")), "{tone}: {saved}");
        assert!(saved.contains(kept), "{tone}: {saved}");
        rig.shot(&format!("80-{}", tone.to_lowercase().replace(' ', "-")));
    };
    choose("Midnight", "dark", "dark = \"midnight\"");
    // Already the light tone from before, but not the one showing.
    choose("Old paper", "light", "light = \"old-paper\"");
    choose("Midnight", "dark", "dark = \"midnight\"");
    choose("Mist", "light", "light = \"mist\"");
    choose("Charcoal", "dark", "dark = \"charcoal\"");
    choose("Linen", "light", "light = \"linen\"");
    choose("Warm black", "dark", "dark = \"warm-black\"");
    // The first screen in each.
    rig.key(Modifiers::NONE, Key::Escape);
    rig.click("‹  Projects");
    for tone in ["Old paper", "Linen", "Mist", "Warm black", "Charcoal", "Midnight"] {
        rig.key(CTRL, Key::Comma);
        rig.click(tone);
        rig.key(Modifiers::NONE, Key::Escape);
        rig.shot(&format!("c0-first-{}", tone.to_lowercase().replace(' ', "-")));
    }
}

#[test]
fn help_explains_saving_and_the_rest() {
    let mut rig = Rig::new();
    rig.click("Help");
    assert!(rig.has("It saves by itself"));
    assert!(rig.has(concat!("Version ", env!("CARGO_PKG_VERSION"))));
    for (n, topic) in [
        "Saving",
        "Formatting",
        "Outline and notes",
        "Focus and goals",
        "Spelling",
        "Exporting",
        "Keys",
    ]
    .iter()
    .enumerate()
    {
        rig.click(topic);
        rig.shot(&format!("9{n}-help-{}", topic.to_lowercase().replace(' ', "-")));
    }
    assert!(rig.has("Undo, redo"));
    rig.key(Modifiers::NONE, Key::Escape);
    assert!(!rig.has("Undo, redo"));
    rig.key(Modifiers::NONE, Key::F1);
    assert!(rig.has("It saves by itself"));
    rig.click("Done");
    rig.start("Book", "After");
}

#[test]
fn the_cheat_sheet_stays_open_while_writing() {
    let mut rig = Rig::new();
    rig.start("Screenplay", "Sheet");
    rig.click("Cheat sheet");
    rig.write("int. shed - day\nDust.");
    assert!(rig.has("Screenplay cheat sheet") && rig.has("Good habits"));
    assert!(rig.manuscript("Sheet").ends_with("INT. SHED - DAY\n\nDust.\n"));
    rig.shot("a0-cheat-sheet");
    let at = pos2(1000.0, 500.0);
    rig.screen.event(Event::PointerMoved(at));
    for n in 1..=3 {
        for _ in 0..8 {
            rig.screen.event(Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, -70.0),
                source: egui::MouseWheelSource::Wheel,
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            });
            rig.settle();
        }
        rig.shot(&format!("a{n}-cheat-sheet"));
    }
    rig.key(Modifiers::NONE, Key::Escape);
    assert!(!rig.has("Good habits"));
    rig.write(" More dust.");
    assert!(rig.manuscript("Sheet").ends_with("Dust. More dust.\n"));
}

#[test]
fn slides_show_what_each_book_format_is_for() {
    let mut rig = Rig::new();
    rig.start("Book", "Slides");
    rig.write("Dust.");
    rig.key(Modifiers::NONE, Key::F1);
    for n in 1..=7 {
        assert!(rig.has(&format!("{n} of 7")));
        rig.shot(&format!("b{n}-slide"));
        if n < 4 {
            rig.click("Next");
        } else {
            rig.key(Modifiers::NONE, Key::ArrowRight);
        }
    }
    rig.key(Modifiers::NONE, Key::ArrowLeft);
    assert!(rig.has("6 of 7"));
    // Neither the arrows nor stray typing reach the page underneath.
    rig.write("x");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.write(" Then rain.");
    assert!(rig.manuscript("Slides").ends_with("Dust. Then rain.\n"));
}

#[test]
fn notes_keep_what_is_written_in_them() {
    let mut rig = Rig::new();
    rig.start("Book", "Farm");
    rig.write("Dust.");
    rig.click("Notes");
    rig.click("+  Add a character");
    rig.write("Thandi Mokoena");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("Keeps the farm. Never says what she means.");
    rig.shot("40-notes");
    rig.click("Close");
    let notes: Vec<String> = walk(&rig.folder("Farm"))
        .into_iter()
        .filter(|p| p.components().any(|c| c.as_os_str() == "notes"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("Thandi Mokoena") && notes[0].contains("Never says"), "{notes:?}");
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { out.extend(walk(&path)) } else { out.push(path) }
    }
    out
}

#[test]
fn finding_replacing_and_undoing() {
    let mut rig = Rig::new();
    rig.start("Book", "Weather");
    rig.write("Rain. More rain. It rained.");
    rig.key(CTRL, Key::H);
    rig.write("rain");
    assert!(rig.has("3 matches"));
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("dust");
    rig.shot("50-find");
    rig.click("Replace all");
    assert!(rig.manuscript("Weather").contains("dust. More dust. It dusted."));
    rig.key(Modifiers::NONE, Key::Escape);
    rig.key(CTRL, Key::Z);
    assert!(rig.manuscript("Weather").contains("Rain. More rain. It rained."));
}

#[test]
fn focus_mode_hides_everything_but_the_page() {
    let mut rig = Rig::new();
    rig.start("Book", "Quiet");
    story(&mut rig);
    rig.key(Modifiers::NONE, Key::F11);
    assert!(!rig.has("Export") && !rig.has("Outline"));
    rig.shot("60-focus");
    rig.write(" Then it stopped.");
    rig.key(Modifiers::NONE, Key::Escape);
    assert!(rig.has("Export"));
    assert!(rig.manuscript("Quiet").ends_with("three days. Then it stopped.\n"));
}

#[test]
fn a_small_window_still_works() {
    let mut rig = Rig::sized(vec2(720.0, 480.0));
    rig.start("Screenplay", "Small");
    rig.write("int. room - day\nA very small window.");
    rig.shot("70-small");
    assert!(rig.manuscript("Small").contains("INT. ROOM - DAY"));
    rig.key(CTRL, Key::Comma);
    rig.shot("71-small-preferences");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.click("Cheat sheet");
    rig.shot("72-small-cheat-sheet");
    rig.click("‹  Projects");
    rig.click("Help");
    rig.shot("73-small-help");
    rig.click("Done");
    rig.click("New project");
    rig.click("Book");
    rig.write("Small book");
    rig.click("Create");
    rig.click("Formatting");
    rig.shot("74-small-slides");
}
