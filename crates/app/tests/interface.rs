//! Drives the real application without a window: clicks its buttons, types on
//! its pages, and checks what ends up on the screen and on disk.
//!
//! Set `STOEP_SHOTS` to a folder to get pictures of every screen.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, TouchPhase, Vec2, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use stoep_writer::app::{App, Places};
use tempfile::TempDir;

mod novel;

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
        let mut rig = Self::at(tempfile::tempdir().unwrap(), size);
        rig.click("Skip for now");
        rig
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

    /// Chooses something from the menu at the top of a project.
    fn more(&mut self, item: &str) {
        self.click("More");
        // Its shortcut is part of what it is called.
        self.screen.get_all_by_label_contains(item).last().unwrap().click();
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
        // The guide greets books and prose until it is told not to.
        if self.has("Don’t show again") {
            self.click("Don’t show again");
            self.click("Close");
        }
    }

    #[track_caller]
    fn lacks(&self, label: &str) {
        assert!(!self.has(label), "{label}");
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

    /// Right-clicks a word until the checker suggests `fix` for it.
    fn suggest_at(&mut self, at: egui::Pos2, fix: &str) {
        self.wait_for("a suggestion", |rig| {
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
            let found = rig.has(fix);
            if !found {
                rig.key(Modifiers::NONE, Key::Escape);
            }
            found
        });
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
fn the_writer_is_asked_for_a_name_once_and_greeted_by_it() {
    let size = vec2(1240.0, 860.0);
    let mut rig = Rig::at(tempfile::tempdir().unwrap(), size);
    assert!(!rig.has("Start writing"));
    // The name has the keyboard from the start.
    rig.write(" Thandi Mokoena");
    rig.shot("00-name");
    rig.key(Modifiers::NONE, Key::Enter);
    assert!(rig.has(", Thandi") && !rig.has("What is your name?"));
    rig.shot("00b-greeting");

    // It is the author of a new project, unless that project says otherwise.
    let author = |rig: &Rig, title: &str| {
        let text = std::fs::read_to_string(rig.folder(title).join("project.toml")).unwrap();
        text.lines().find(|l| l.starts_with("author")).unwrap().to_owned()
    };
    rig.start("Book", "Karoo");
    assert_eq!(author(&rig, "Karoo"), "author = \"Thandi Mokoena\"");
    rig.click("‹  Projects");
    rig.click("New project");
    rig.write("Veld");
    rig.screen.get_by_label("Written by").click();
    rig.settle();
    rig.key(CTRL, Key::A);
    rig.write("T. M. Karoo");
    rig.shot("00c-another-author");
    rig.click("Create");
    assert_eq!(author(&rig, "Veld"), "author = \"T. M. Karoo\"");

    // The greeting keeps the writer's own name, and nobody asks again.
    let mut rig = rig.restart();
    assert!(rig.has(", Thandi") && !rig.has("What is your name?"));
    rig.key(CTRL, Key::Comma);
    rig.screen.get_by_label("Your name").click();
    rig.settle();
    rig.key(CTRL, Key::A);
    rig.write("Naledi");
    rig.shot("00d-name-in-preferences");
    assert!(rig.has(", Naledi"));
    assert_eq!(author(&rig, "Karoo"), "author = \"Thandi Mokoena\"");
}

#[test]
fn pages_and_plans_zoom_with_buttons() {
    for medium in ["Book", "Screenplay"] {
        let mut rig = Rig::new();
        rig.start(medium, "Karoo");
        assert!(rig.has("100%"));
        rig.click("Zoom in");
        rig.click("Zoom in");
        assert!(rig.has("120%"));
        rig.shot(&format!("d5-zoom-{}", medium.to_lowercase()));
        // The page still has the keyboard, and its keys agree.
        rig.write("Rain");
        assert!(rig.manuscript("Karoo").to_lowercase().contains("rain"));
        rig.key(CTRL, Key::Minus);
        assert!(rig.has("110%"));
        rig.click("Zoom out");
        rig.click("Zoom out");
        assert!(rig.has("90%"));
        rig.click("Reset zoom");
        assert!(rig.has("100%"));
        for _ in 0..7 {
            rig.click("Zoom out");
        }
        assert!(rig.has("50%"), "and no smaller");

        // The plan has a level of its own.
        rig.click("Plan");
        assert!(rig.has("100%"));
        rig.click("Zoom in");
        rig.key(CTRL, Key::Plus);
        assert!(rig.has("120%"));
        rig.shot(&format!("d6-zoom-plan-{}", medium.to_lowercase()));
        rig.click("Back to writing");
        assert!(rig.has("50%"));
    }
}

/// Every tone with writing, an outline and mistakes on the page.
#[test]
fn colours_suit_a_page_with_writing_on_it() {
    let mut rig = Rig::new();
    rig.start("Book", "Colours");
    story(&mut rig);
    rig.write("\nThe color of the braai was grey. She could of gone. ");
    rig.click("Zoom out");
    rig.click("Zoom out");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    for tone in ["Fern", "Sky", "Coral", "Blossom", "Phthalo", "Navy", "Oxblood", "Mulberry"] {
        rig.key(CTRL, Key::Comma);
        rig.click(tone);
        rig.key(Modifiers::NONE, Key::Escape);
        rig.shot(&format!("e0-{}", tone.to_lowercase()));
    }
}

const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

#[test]
fn comments_are_left_found_linked_and_ticked_off() {
    for medium in ["Book", "Screenplay"] {
        let mut rig = Rig::new();
        rig.start(medium, "Karoo");
        rig.click("Notes");
        rig.click("+  Add a character");
        rig.write("Thandi");
        rig.click("Save");
        rig.click("Comments");
        assert!(rig.has("Only you see comments"));
        rig.key(CTRL, Key::A);
        rig.write("The kettle was singing on the old stove.\nNobody moved at all.\nRain.");
        rig.shot(&format!("f0-comments-none-{}", medium.to_lowercase()));

        // On the paragraph, with the keyboard only.
        rig.key(Modifiers::NONE, Key::ArrowUp);
        rig.key(CTRL, Key::M);
        rig.write("Too vague?");
        rig.key(Modifiers::NONE, Key::Enter);
        assert!(!rig.has("New comment"));
        // On chosen words, with a note.
        rig.key(CTRL, Key::Home);
        rig.key(CTRL_SHIFT, Key::ArrowRight);
        rig.key(CTRL_SHIFT, Key::ArrowRight);
        rig.click("+  Add a comment");
        rig.write("Make this less wordy");
        rig.click("+  Link a note");
        rig.shot(&format!("f1-comment-link-{}", medium.to_lowercase()));
        rig.click("Thandi");
        rig.shot(&format!("f2-comment-new-{}", medium.to_lowercase()));
        rig.click("Save");
        assert!(rig.has("2 comments to come back to"));
        rig.shot(&format!("f3-comments-{}", medium.to_lowercase()));

        // The text can be typed on at once, and the comments stay in place.
        rig.key(CTRL, Key::Home);
        rig.write("Well. ");
        let text = rig.manuscript("Karoo");
        assert!(text.contains("Well. The kettle was"), "{text}");
        assert!(!text.contains("wordy") && !text.contains("vague"), "{text}");
        let file = std::fs::read_to_string(rig.folder("Karoo").join("comments.toml")).unwrap();
        assert!(file.contains("quote = \"The kettle\""), "{file}");
        assert!(file.contains("quote = \"Nobody moved at all.\""), "{file}");
        assert!(file.contains("characters/New character.md"), "{file}");

        // Jumping goes round in the order of the text.
        rig.key(Modifiers::NONE, Key::F4);
        assert!(rig.has("Comment 1 of 2"));
        rig.shot(&format!("f4-comment-open-{}", medium.to_lowercase()));
        rig.key(Modifiers::NONE, Key::F4);
        assert!(rig.has("Comment 2 of 2"));
        rig.key(SHIFT, Key::F4);
        assert!(rig.has("Comment 1 of 2"));
        rig.click("Next comment");
        assert!(rig.has("Comment 2 of 2"));
        rig.key(Modifiers::NONE, Key::Escape);
        assert!(!rig.has("Comment 2 of 2"));

        // Everything is there after opening it again.
        let mut rig = rig.restart();
        rig.click("Karoo");
        if rig.has("Don’t show again") {
            rig.click("Close");
        }
        rig.click("Comments");
        rig.click("Find a comment");
        rig.write("thandi");
        assert!(rig.has("Go to: Make this") && !rig.has("Go to: Too vague"));
        rig.key(CTRL, Key::A);
        rig.write("moved");
        assert!(!rig.has("Go to: Make this") && rig.has("Go to: Too vague"));
        rig.shot(&format!("f5-comment-search-{}", medium.to_lowercase()));
        rig.key(CTRL, Key::A);
        rig.write("zebra");
        assert!(rig.has("No comment says that"));
        rig.key(CTRL, Key::A);
        rig.key(Modifiers::NONE, Key::Backspace);

        // From the list to the words, and what is typed there lands there.
        rig.click("Go to: Too vague?");
        assert!(rig.has("Comment 2 of 2"));
        rig.write("Still, ");
        assert!(rig.manuscript("Karoo").contains("Still, Nobody moved"));
        // From a note to its comment.
        rig.click("Notes");
        rig.click("Thandi");
        assert!(rig.has("In your comments"));
        rig.shot(&format!("f6-note-comments-{}", medium.to_lowercase()));
        rig.click("Make this less wordy");
        assert!(rig.has("Comment 1 of 2"));
        rig.screen.get_all_by_label("Mark as done").last().unwrap().click();
        rig.settle();
        assert!(rig.has("1 comment to come back to") && rig.has("Done (1)"));
        rig.click("Done (1)");
        rig.shot(&format!("f7-comment-done-{}", medium.to_lowercase()));
        rig.click("Mark as not done");
        assert!(rig.has("2 comments to come back to"));

        // Deleted for good, and called off.
        rig.click("Open comment: Too vague?");
        rig.screen.get_all_by_label("Delete").last().unwrap().click();
        rig.settle();
        assert!(!rig.has("Too vague?"));
        rig.key(CTRL, Key::M);
        rig.write("Never mind");
        rig.click("Cancel");
        assert!(!rig.has("Never mind"));
        rig.key(CTRL, Key::S);
        let file = std::fs::read_to_string(rig.folder("Karoo").join("comments.toml")).unwrap();
        assert_eq!(file.matches("[[comments]]").count(), 1, "{file}");
    }
}

/// How many different colours are on the desk, to the right of the page.
fn colours_beside_the_page(rig: &mut Rig) -> usize {
    let image = rig.screen.render().unwrap();
    let desk = (1420..1580).flat_map(|x| (500..840).map(move |y| (x, y)));
    let seen = desk.map(|(x, y)| image.get_pixel(x, y).0);
    seen.collect::<std::collections::HashSet<_>>().len()
}

fn patterns_follow(tones: &[&str]) {
    let mut rig = Rig::sized(vec2(1600.0, 900.0));
    rig.start("Book", "Karoo");
    story(&mut rig);
    for tone in tones {
        let name = tone.to_lowercase().replace(' ', "-");
        rig.key(CTRL, Key::Comma);
        rig.screen.get_by_label(tone).click_accesskit();
        rig.settle();
        rig.key(Modifiers::NONE, Key::Escape);
        assert!(colours_beside_the_page(&mut rig) > 3, "{tone} has a pattern");
        rig.shot(&format!("g0-page-{name}"));
        rig.click("‹  Projects");
        rig.shot(&format!("g1-first-{name}"));
        rig.click("Karoo");
    }
}

#[test]
fn patterns_follow_light_tones() {
    patterns_follow(&["Old paper", "Linen", "Mist", "Fern", "Sky", "Coral", "Blossom"]);
}

#[test]
fn patterns_follow_dark_tones() {
    let tones = ["Warm black", "Charcoal", "Midnight", "Phthalo", "Navy", "Oxblood", "Mulberry"];
    patterns_follow(&tones);
}

#[test]
fn the_background_can_be_a_solid_colour() {
    let mut rig = Rig::sized(vec2(1600.0, 900.0));
    rig.start("Book", "Karoo");
    rig.key(CTRL, Key::Comma);
    rig.shot("g2-background-choice");
    rig.click("Solid colour");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.shot("g3-solid");
    assert_eq!(colours_beside_the_page(&mut rig), 1);
    rig.click("‹  Projects");
    rig.shot("g4-solid-first");
    assert_eq!(colours_beside_the_page(&mut rig), 1);
    // It is remembered, and can be put back.
    let mut rig = rig.restart();
    rig.click("Preferences");
    rig.click("Pattern");
    let saved = std::fs::read_to_string(rig.home.path().join("preferences.toml")).unwrap();
    assert!(saved.contains("pattern = true"), "{saved}");
}

/// In every colour, the smallest window and focus mode.
#[test]
fn comments_suit_every_look() {
    let mut rig = Rig::sized(vec2(720.0, 480.0));
    rig.start("Screenplay", "Karoo");
    rig.write("int. farmhouse kitchen - night\nThe kettle sings. Nobody moves.");
    for text in ["Check the time of day", "Too quiet?"] {
        rig.key(CTRL, Key::M);
        rig.write(text);
        rig.key(Modifiers::NONE, Key::Enter);
    }
    rig.click("Comments");
    rig.key(Modifiers::NONE, Key::F4);
    rig.shot("fa-comments-small");
    rig.key(Modifiers::NONE, Key::F11);
    rig.key(Modifiers::NONE, Key::F4);
    assert!(rig.has("Comment 2 of 2"));
    rig.shot("fb-comments-focus");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.key(Modifiers::NONE, Key::Escape);
    for tone in ["Midnight", "Phthalo", "Oxblood", "Sky"] {
        rig.key(CTRL, Key::Comma);
        rig.screen.get_by_label(tone).click_accesskit();
        rig.settle();
        rig.key(Modifiers::NONE, Key::Escape);
        rig.key(Modifiers::NONE, Key::F4);
        rig.shot(&format!("fc-comments-{}", tone.to_lowercase()));
        rig.key(Modifiers::NONE, Key::Escape);
    }
}

#[test]
fn a_comment_goes_along_when_its_words_are_moved() {
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    rig.write("The kettle sang.\nNobody moved.");
    rig.key(Modifiers::NONE, Key::ArrowUp);
    rig.key(CTRL, Key::M);
    rig.write("Move this");
    rig.key(Modifiers::NONE, Key::Enter);
    rig.key(Modifiers::NONE, Key::Home);
    rig.key(SHIFT, Key::End);
    rig.screen.event(Event::Cut);
    rig.settle();
    rig.key(CTRL, Key::End);
    rig.screen.event(Event::Paste("The kettle sang.".into()));
    rig.settle();
    rig.key(Modifiers::NONE, Key::F4);
    rig.shot("f8-comment-moved");
    assert!(!rig.has("have been deleted"));
    rig.write("Then: ");
    assert!(rig.manuscript("Karoo").contains("Nobody moved.Then: The kettle sang."));
    // Deleting the words keeps the comment, and says so.
    rig.key(CTRL, Key::A);
    rig.key(Modifiers::NONE, Key::Backspace);
    rig.key(Modifiers::NONE, Key::F4);
    assert!(rig.has("The words have been deleted: “The kettle sang.”"));
    rig.shot("f9-comment-words-gone");
}

#[test]
fn enter_creates_the_project() {
    let mut rig = Rig::new();
    rig.click("Start writing");
    rig.write("Karoo");
    rig.key(Modifiers::NONE, Key::Enter);
    assert!(rig.has("Export"), "the project is open");
}

#[test]
fn a_long_name_leaves_room_in_a_small_window() {
    let mut rig = Rig::at(tempfile::tempdir().unwrap(), vec2(720.0, 480.0));
    rig.shot("00e-small-name");
    rig.write("Dr Nomathemba Wilhelmina van der Westhuizen-Mahlangu");
    rig.click("Continue");
    rig.start("Book", "Karoo");
    rig.click("‹  Projects");
    rig.shot("00f-small-greeting");
    rig.click("New project");
    rig.shot("00g-small-new-project");
    rig.click("Cancel");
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
    rig.suggest_at(pos2(478.0, 430.0), "colour");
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
    choose("Fern", "light", "light = \"fern\"");
    choose("Phthalo", "dark", "dark = \"phthalo\"");
    choose("Sky", "light", "light = \"sky\"");
    choose("Navy", "dark", "dark = \"navy\"");
    choose("Coral", "light", "light = \"coral\"");
    choose("Oxblood", "dark", "dark = \"oxblood\"");
    choose("Blossom", "light", "light = \"blossom\"");
    choose("Mulberry", "dark", "dark = \"mulberry\"");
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
    for (link, page) in [("Get the latest", "releases"), ("Report a problem", "issues")] {
        rig.screen.get_by_label(link).click();
        let mut opened = None;
        for _ in 0..4 {
            rig.screen.step();
            let commands = &rig.screen.output().platform_output.commands;
            opened = opened.or(commands.iter().find_map(|c| match c {
                egui::OutputCommand::OpenUrl(link) => Some(link.url.clone()),
                _ => None,
            }));
        }
        let wanted = format!("https://github.com/S3BzA/stoep-writer/{page}");
        assert_eq!(opened, Some(wanted));
    }
    for (n, topic) in [
        "Saving",
        "Formatting",
        "Outline and notes",
        "Comments",
        "Planning",
        "Stats",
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
    rig.more("Cheat sheet");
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
fn the_formatting_guide_greets_books_until_told_not_to() {
    let mut rig = Rig::new();
    let begin = |rig: &mut Rig, button: &str, medium: &str, title: &str| {
        rig.click(button);
        rig.click(medium);
        rig.write(title);
        rig.click("Create");
    };
    begin(&mut rig, "Start writing", "Screenplay", "Script");
    assert!(!rig.has("Don’t show again"), "scripts have the cheat sheet instead");
    rig.click("‹  Projects");
    begin(&mut rig, "New project", "Book", "Karoo");
    assert!(rig.has("Don’t show again") && rig.has("1 of 7"));
    rig.shot("b0-greeting");
    rig.click("Close");
    rig.write("Dust.");
    assert!(rig.manuscript("Karoo").contains("Dust."), "the page has the keyboard");

    // It was not told to stop, so it is back.
    let mut rig = rig.restart();
    rig.click("Karoo");
    assert!(rig.has("1 of 7"));
    rig.click("Don’t show again");
    rig.click("Close");
    let mut rig = rig.restart();
    rig.click("Karoo");
    assert!(!rig.has("1 of 7"));
    rig.more("Formatting Guide");
    assert!(rig.has("1 of 7"));
    rig.click("Close");

    // Prose has a guide of its own, and is told on its own.
    rig.click("‹  Projects");
    begin(&mut rig, "New project", "Prose", "Rain");
    assert!(rig.has("1 of 8"));
    rig.click("Close");
    rig.write("Falls.");
    assert!(rig.manuscript("Rain").contains("Falls."), "the page has the keyboard");
    let mut rig = rig.restart();
    rig.click("Rain");
    assert!(rig.has("1 of 8"));
    rig.click("Don’t show again");
    rig.click("Close");
    let mut rig = rig.restart();
    rig.click("Rain");
    rig.lacks("1 of 8");
}

/// Moves the pointer with the button held, as a hand would.
fn drag(rig: &mut Rig, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    rig.screen.event(Event::PointerMoved(from));
    rig.settle();
    rig.screen.event(button(from, true));
    rig.settle();
    for step in 1..=5 {
        rig.screen.event(Event::PointerMoved(from.lerp(to, step as f32 / 5.0)));
        rig.settle();
    }
    rig.screen.event(button(to, false));
    rig.settle();
}

#[test]
fn a_story_is_planned_as_a_mind_map() {
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    rig.write("Dust.");
    rig.click("Notes");
    rig.click("+  Add a character");
    rig.write("Thandi");
    rig.click("Save");

    rig.click("Plan");
    rig.shot("d0-plan-new");
    // Branches grow from the title, with the button or with Tab.
    rig.click("Add to Karoo");
    // Looking something up in another window does not end the typing.
    for in_front in [false, true] {
        rig.screen.input_mut().focused = in_front;
        rig.screen.event(Event::WindowFocused(in_front));
        rig.settle();
    }
    rig.write("The drought");
    rig.shot("d1-plan-typing");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("The borehole runs dry");
    rig.key(Modifiers::NONE, Key::Enter);
    // The window's title says Karoo as well.
    rig.screen.get_all_by_label("Karoo").last().unwrap().click();
    rig.settle();
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("Pieter comes home after eleven years away, with a secret he keeps badly");
    rig.key(Modifiers::NONE, Key::Enter);
    // A card left empty was never there.
    rig.click("+  Idea");
    rig.key(Modifiers::NONE, Key::Enter);

    // Notes can be put on it, joined to an idea, and opened.
    rig.click("+  From notes");
    rig.shot("d2-plan-from-notes");
    // The sidebar lists the note too; the menu is further right.
    let found = rig.screen.get_all_by_label("Thandi");
    found.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).unwrap().click();
    rig.settle();
    let handle = rig.screen.get_by_label("Add to Thandi").rect().center();
    let drought = rig.screen.get_by_label("The drought").rect().center();
    drag(&mut rig, handle, drought);
    rig.shot("d3-plan");
    rig.click("Open note");
    rig.shot("d4-plan-note");
    rig.click("Save");

    let plan = |rig: &mut Rig| -> toml::Table {
        rig.key(CTRL, Key::S);
        let text = std::fs::read_to_string(rig.folder("Karoo").join("plan.toml")).unwrap();
        toml::from_str(&text).unwrap()
    };
    let size = |plan: &toml::Table| {
        (plan["cards"].as_array().unwrap().len(), plan["links"].as_array().unwrap().len())
    };
    let made = plan(&mut rig);
    assert_eq!(size(&made), (5, 4), "{made}");
    assert!(made.to_string().contains("characters/New character.md"), "{made}");

    // Moving, removing and undoing.
    let at = rig.screen.get_by_label("The borehole runs dry").rect().center();
    drag(&mut rig, at, at + vec2(0.0, 150.0));
    let moved = rig.screen.get_by_label("The borehole runs dry").rect().center();
    assert!((moved.y - at.y - 150.0).abs() < 8.0, "{at} {moved}");
    rig.click("The drought");
    rig.shot("d5-plan-chosen");
    rig.key(Modifiers::NONE, Key::Delete);
    assert_eq!(size(&plan(&mut rig)), (4, 1));
    rig.key(CTRL, Key::Z);
    assert_eq!(size(&plan(&mut rig)), (5, 4));
    rig.key(CTRL, Key::Z);
    let back = rig.screen.get_by_label("The borehole runs dry").rect().center();
    assert!(back.distance(at) < 2.0, "{at} {back}");

    // None of it reached the page, and typing does again afterwards.
    rig.click("Back to writing");
    rig.write(" Then rain.");
    assert!(rig.manuscript("Karoo").ends_with("Dust. Then rain.\n"));

    let mut rig = rig.restart();
    rig.click("Karoo");
    rig.key(Modifiers::NONE, Key::F2);
    assert!(rig.has("The borehole runs dry") && rig.has("Add to Karoo"));
    rig.click("The drought");
    rig.key(CTRL, Key::Comma);
    rig.click("Midnight");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.shot("d6-plan-dark");
}

#[test]
fn a_new_project_says_where_it_goes_and_the_folder_can_change() {
    let mut rig = Rig::new();
    rig.start("Book", "First");
    rig.click("‹  Projects");
    rig.click("New project");
    rig.write("Karoo");
    let folder = rig.folder("Karoo").display().to_string();
    assert!(rig.has(&folder), "the whole path is there");
    rig.shot("02b-new-project-folder");

    // Another folder is chosen, and the first project comes along.
    let other = rig.home.path().join("Stories");
    rig.screen.state_mut().change_library(other.clone());
    rig.settle();
    assert!(rig.has("You have 1 project in"));
    rig.shot("02c-move-projects");
    rig.click("Move them too");
    assert!(other.join("First").join("project.toml").exists());
    assert!(!rig.folder("First").exists());
    // What was typed is still there, and is saved in the new place.
    assert!(rig.has(&other.join("Karoo").display().to_string()));
    rig.click("Create");
    assert!(other.join("Karoo").join("manuscript.md").exists());
    let mut rig = rig.restart();
    assert!(rig.has("First") && rig.has("Karoo"), "the choice is remembered");

    // Or they stay behind, untouched.
    let third = rig.home.path().join("Third");
    rig.screen.state_mut().change_library(third);
    rig.settle();
    rig.click("Leave them there");
    assert!(rig.has("Every story starts") && other.join("First").exists());
    // A project is no place for other projects.
    rig.screen.state_mut().change_library(other.join("First"));
    rig.settle();
    assert!(rig.has("belongs to a project"));
}

/// Projects to look through, from the oldest to the latest.
fn many(rig: Rig) -> Rig {
    use stoep_core::model::Medium::{Novel, Prose, Screenplay};
    let library = stoep_core::project::Library::new(rig.home.path().join("Projects"));
    for (n, (title, medium, shelf)) in [
        ("Môre in Kalkbaai", Prose, "Poems"),
        ("The Long Dry", Novel, ""),
        ("Night Bus to Durban", Screenplay, "Drafts"),
        ("Windpomp", Prose, "Poems"),
        ("A House in Hilton", Novel, ""),
        ("Salt", Prose, "Poems"),
        ("Load Shedding", Screenplay, ""),
        ("The Beekeeper of Howick", Novel, "Drafts"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut meta = stoep_core::project::Meta::new(title, "Thandi", medium);
        meta.shelf = shelf.into();
        (meta.words, meta.pages) = (1200 * (n + 1), 7 * (n + 1));
        let made = library.create(meta).unwrap();
        let file = std::fs::File::options().write(true).open(made.manuscript_path()).unwrap();
        let hours = std::time::Duration::from_secs(3600 * (30 - 3 * n as u64));
        file.set_modified(std::time::SystemTime::now() - hours).unwrap();
    }
    rig.restart()
}

#[test]
fn projects_are_found_sorted_and_put_on_shelves() {
    let mut rig = many(Rig::new());
    // Higher on the screen, or on the same row and further left.
    let before = |rig: &Rig, a: &str, b: &str| {
        let at = |name| rig.screen.get_by_label(name).rect().min;
        (at(a).y, at(a).x) < (at(b).y, at(b).x)
    };
    rig.shot("p0-shelves");
    let left = |name| rig.screen.get_by_label(name).rect().left();
    assert_eq!(left("The Beekeeper of Howick"), left("Load Shedding"));
    assert!(before(&rig, "Drafts", "Not on a shelf") && before(&rig, "Not on a shelf", "Poems"));
    assert!(before(&rig, "Load Shedding", "A House in Hilton"));
    rig.click("A to Z");
    assert!(before(&rig, "Poems", "Not on a shelf"));
    assert!(before(&rig, "A House in Hilton", "Load Shedding"));

    // By a word, whatever its marks, and by kind.
    rig.key(CTRL, Key::F);
    rig.write("more");
    assert!(rig.has("Môre in Kalkbaai") && rig.has("1 project"));
    rig.lacks("Salt");
    rig.shot("p1-found");
    rig.write(" nothing");
    rig.click("Show all projects");
    rig.click("Screenplays");
    assert!(rig.has("Night Bus") && rig.has("Load Shedding"));
    rig.lacks("Salt");
    rig.click("All");

    // Folded away, but not from a search.
    rig.click("Poems");
    rig.lacks("Salt");
    assert!(rig.has("3 projects"));
    rig.shot("p2-folded");
    rig.key(CTRL, Key::F);
    rig.write("salt");
    assert!(rig.has("Salt"));
    let mut rig = rig.restart();
    rig.lacks("Salt");
    assert!(before(&rig, "Poems", "Not on a shelf"), "the order is remembered");
    rig.click("Poems");

    // A new shelf, an old one, and none.
    rig.screen.set_size(vec2(1240.0, 1300.0));
    rig.settle();
    let shelf = |rig: &mut Rig, project: &str, choice: &str| {
        rig.screen.get_by_label(project).click_secondary();
        rig.settle();
        rig.click("Shelf");
        rig.shot("p3-shelf-menu");
        rig.screen.get_all_by_label(choice).last().unwrap().click();
        rig.settle();
    };
    let on = |rig: &Rig, project: &str| {
        let text = std::fs::read_to_string(rig.folder(project).join("project.toml")).unwrap();
        text.lines().find_map(|l| l.strip_prefix("shelf = ").map(ToOwned::to_owned))
    };
    shelf(&mut rig, "Windpomp", "New shelf…");
    rig.write("Finished");
    rig.shot("p4-new-shelf");
    rig.key(Modifiers::NONE, Key::Enter);
    assert_eq!(on(&rig, "Windpomp").as_deref(), Some("\"Finished\""));
    shelf(&mut rig, "Load Shedding", "Finished");
    assert_eq!(on(&rig, "Load Shedding"), on(&rig, "Windpomp"));
    shelf(&mut rig, "Windpomp", "Take it off the shelf");
    assert_eq!(on(&rig, "Windpomp"), None);

    // Renaming moves everything on it, here to one that is already there.
    rig.screen.get_by_label("Drafts").click_secondary();
    rig.settle();
    rig.click("Rename shelf…");
    rig.key(CTRL, Key::A);
    rig.write("poems");
    rig.click("Rename");
    rig.lacks("Drafts");
    assert_eq!(on(&rig, "Night Bus to Durban").as_deref(), Some("\"Poems\""));
    assert!(rig.has("4 projects"));
}

#[test]
fn many_projects_fit_a_small_window_and_the_dark() {
    let mut rig = many(Rig::new());
    rig.screen.set_size(vec2(720.0, 480.0));
    rig.settle();
    rig.shot("p5-small");
    let right = rig.screen.get_by_label("Prose").rect().right();
    assert!(right < rig.screen.get_by_label("Latest first").rect().left());
    rig.key(CTRL, Key::Comma);
    rig.screen.get_by_label("Charcoal").click_accesskit();
    rig.settle();
    rig.key(Modifiers::NONE, Key::Escape);
    rig.screen.set_size(vec2(1240.0, 860.0));
    rig.settle();
    rig.shot("p6-dark");
}

#[test]
fn a_folder_is_renamed_along_with_its_project() {
    let mut rig = Rig::new();
    rig.start("Book", "My Angel");
    rig.write("Dust.");
    rig.click("My Angel");
    rig.click("Title");
    rig.key(CTRL, Key::A);
    rig.write("Heart");
    rig.click("Done");
    rig.lacks("My Angel");
    // Not while it is open, since that would be in the middle of writing.
    assert!(rig.folder("My Angel").exists());
    rig.click("‹  Projects");
    assert!(!rig.folder("My Angel").exists() && rig.has("Heart"));
    rig.click("Heart");
    rig.write(" Then rain.");
    assert!(rig.manuscript("Heart").ends_with("Dust. Then rain.\n"));
    assert!(!rig.folder("My Angel").exists());

    // Closing the application with the project open does the same.
    rig.click("Heart");
    rig.click("Title");
    rig.key(CTRL, Key::A);
    rig.write("Veld");
    rig.click("Done");
    eframe::App::on_exit(rig.screen.state_mut(), None);
    assert!(!rig.folder("Heart").exists());
    let rig = rig.restart();
    assert!(rig.folder("Veld").join("manuscript.md").exists() && rig.has("Veld"));
}

#[test]
fn a_damaged_project_is_listed_and_repaired() {
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    rig.write("Dust.");
    rig.click("‹  Projects");
    std::fs::write(rig.folder("Karoo").join("project.toml"), "title = \"Kar").unwrap();
    let mut rig = rig.restart();
    rig.shot("d0-damaged");
    rig.click("Karoo");
    assert!(rig.has("needs a repair") && rig.has("Your writing is kept in another file"));
    rig.shot("d1-repair");
    rig.click("Repair");
    rig.click("Karoo");
    rig.write(" Then rain.");
    assert!(rig.manuscript("Karoo").ends_with("Dust. Then rain.\n"));
}

#[test]
fn safety_copies_bring_back_what_was_lost() {
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    rig.write("Dust and more dust.");
    rig.click("‹  Projects");
    let mut rig = rig.restart();
    rig.click("Karoo");
    rig.key(CTRL, Key::A);
    rig.key(Modifiers::NONE, Key::Delete);
    assert!(!rig.manuscript("Karoo").contains("Dust"));
    rig.click("‹  Projects");
    rig.screen.get_by_label("Karoo").click_secondary();
    rig.settle();
    rig.click("Safety copies…");
    assert!(rig.has("The last 14 are here"));
    rig.shot("d2-safety-copies");
    rig.click("Bring back");
    let title = format!("Karoo ({})", chrono::Local::now().format("%-d %B"));
    assert!(rig.has(&title));
    rig.settle();
    assert!(rig.manuscript(&title).contains("Dust and more dust."));
    assert!(!rig.manuscript("Karoo").contains("Dust"));
}

#[test]
fn a_project_opens_in_one_window_only() {
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    let elsewhere = App::new(Places::inside(rig.home.path().to_owned()));
    let mut other = Harness::builder()
        .with_size(vec2(1240.0, 860.0))
        .build_ui_state(|ui, app: &mut App| app.ui(ui), elsewhere);
    other.run_steps(4);
    other.get_by_label("Karoo").click();
    other.run_steps(5);
    assert!(other.query_by_label_contains("open in another window").is_some());
    rig.click("‹  Projects");
    other.get_by_label("Karoo").click();
    other.run_steps(5);
    assert!(other.query_by_label("Export").is_some());
}

#[test]
fn words_are_shared_as_a_picture() {
    let mut rig = Rig::new();
    rig.start("Prose", "Small Weather");
    rig.click("Share");
    assert!(rig.has("Select the words you want to share first"));
    rig.lacks("Save picture…");
    rig.key(CTRL, Key::Num1);
    rig.write("Midlands, January\nAll afternoon the mist\npractises being mountains.\n\n");
    rig.write("Then rain,\nand the road is gone.");
    let before = rig.manuscript("Small Weather");
    rig.click("Share");
    assert!(rig.has("Share as a picture") && rig.has("The picture"));
    rig.shot("s0-share");
    rig.click("Fern");
    rig.click("Square");
    rig.click("Solid colour");
    rig.shot("s1-share-fern");

    rig.screen.get_by_label("Copy").click();
    let mut copied = None;
    for _ in 0..4 {
        rig.screen.step();
        let commands = &rig.screen.output().platform_output.commands;
        copied = copied.or(commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyImage(image) => Some(image.resolution()),
            _ => None,
        }));
    }
    assert_eq!(copied, Some([1080, 1080]));
    rig.settle();
    rig.lacks("Save picture…");

    // The next one starts out looking the same, and the text is untouched.
    rig.click("Share");
    rig.click("Copy");
    let preferences = std::fs::read_to_string(rig.home.path().join("preferences.toml")).unwrap();
    assert!(preferences.contains("size = \"square\"") && preferences.contains("fern"));
    assert_eq!(rig.manuscript("Small Weather"), before);
}

#[test]
fn projects_can_mix_languages() {
    let mut rig = Rig::new();
    rig.click("Start writing");
    rig.click("Book");
    // One click changes the language, whatever it was before.
    rig.click("isiZulu");
    rig.click("Afrikaans");
    rig.lacks("Also allow Afrikaans");
    rig.click("Also allow English");
    rig.click("Also allow English");
    rig.click("Also allow isiZulu");
    rig.shot("l0-languages");
    rig.write("Die Droogte");
    rig.click("Create");
    rig.click("Close");
    assert!(rig.manuscript("Die Droogte").starts_with("# Hoofstuk Een"));
    rig.write("“Ngiyabonga,” sê Thandi. Sy loop na die winkle.");
    rig.shot("l1-afrikaans");
    rig.suggest_at(pos2(703.0, 435.0), "winkel");
    rig.shot("l1b-suggestions");
    rig.click("winkel");
    rig.click("+  Chapter");
    assert!(rig.manuscript("Die Droogte").contains("# Hoofstuk Twee"));

    // The next project starts with the same languages, and an old one can
    // take another.
    rig.click("‹  Projects");
    rig.click("New project");
    rig.click("Screenplay");
    rig.write("Ikhaya");
    rig.click("Create");
    let details = std::fs::read_to_string(rig.folder("Ikhaya").join("project.toml")).unwrap();
    assert!(details.contains("Geskryf deur"), "{details}");
    rig.click("Ikhaya");
    rig.click("isiZulu");
    rig.shot("l2-about");
    rig.click("Done");
    let details = std::fs::read_to_string(rig.folder("Ikhaya").join("project.toml")).unwrap();
    assert!(details.contains("Umbhali") && details.contains("isizulu"), "{details}");
}

#[test]
fn the_title_sits_between_the_buttons() {
    for (width, title) in [(1240.0, "A Rather Long Name for a Book"), (720.0, "Karoo")] {
        let mut rig = Rig::sized(vec2(width, 600.0));
        rig.start("Book", title);
        rig.shot(&format!("b0-bar-{width}"));
        let place = |rig: &Rig, label: &str| rig.screen.get_by_label(label).rect();
        let middle = place(&rig, title).center().x;
        assert!(width < 1000.0 || (middle - width / 2.0).abs() < 1.0, "{middle}");
        let mut last = place(&rig, "‹  Projects").right();
        for name in ["Hide sidebar", title, "Plan", "Focus", "Share", "Export", "More"] {
            let place = place(&rig, name);
            assert!(place.left() >= last, "{name} at {width}");
            last = place.right();
        }
        assert!(last <= width);
        rig.click("Plan");
        rig.click("Back to writing");
        rig.click("Hide sidebar");
        assert!(rig.has("Show sidebar"));
        rig.click("More");
        rig.shot(&format!("b1-more-{width}"));
        rig.key(Modifiers::NONE, Key::Escape);
        rig.more("About this project");
        rig.click("Done");
        rig.more("Find and replace");
        assert!(rig.has("Replace all"));
        rig.more("Preferences");
        assert!(rig.has("Charcoal"));
    }
}

#[test]
fn a_quote_is_shared_from_the_right_click_menu() {
    let mut rig = Rig::sized(vec2(720.0, 480.0));
    rig.start("Book", "Karoo");
    rig.write("Dust. Nobody had ever fixed the clock.");
    rig.screen.event(Event::PointerMoved(pos2(480.0, 250.0)));
    for pressed in [true, false] {
        rig.screen.event(Event::PointerButton {
            pos: pos2(480.0, 250.0),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    rig.settle();
    rig.click("Share as a picture…");
    assert!(rig.has("The picture"));
    rig.shot("s2-share-small");
    rig.key(Modifiers::NONE, Key::Escape);
    rig.lacks("The picture");
    // Esc closed only the window, and typing goes on.
    rig.write(" Or");
    assert!(rig.manuscript("Karoo").contains("Or"));

    // A whole chapter is too much, and says so.
    rig.write(&"Nobody had ever fixed the clock above the stove. ".repeat(60));
    rig.click("Export");
    rig.shot("s3-export");
    rig.click("Picture");
    assert!(rig.has("too much for one picture"));
    assert!(rig.screen.get_by_label("Save picture…").accesskit_node().is_disabled());
}

#[test]
fn notes_keep_what_is_written_in_them() {
    let mut rig = Rig::new();
    rig.start("Book", "Farm");
    rig.write("Dust.");
    rig.click("Notes");
    rig.click("+  Add a character");
    rig.write("Thandi Mokoena");
    rig.shot("40-notes-empty");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("Tannie T, the boss");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("Keeps the farm. Never says what she means.");
    rig.shot("40-notes");
    assert!(rig.screen.query_by_label("Close").is_none());
    rig.click("Save");
    assert!(!rig.has("Delete") && rig.has("Thandi Mokoena"));
    rig.shot("41-note-saved");
    let notes: Vec<String> = walk(&rig.folder("Farm"))
        .into_iter()
        .filter(|p| p.components().any(|c| c.as_os_str() == "notes"))
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("Thandi Mokoena") && notes[0].contains("Never says"), "{notes:?}");
    assert!(notes[0].contains("\nAlso known as: Tannie T, the boss\n"), "{notes:?}");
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
    rig.more("Cheat sheet");
    rig.shot("72-small-cheat-sheet");
    rig.click("‹  Projects");
    rig.click("Help");
    rig.shot("73-small-help");
    rig.click("Done");
    rig.click("New project");
    rig.click("Book");
    rig.shot("73b-small-new-project");
    rig.write("Small book");
    rig.click("Create");
    rig.shot("73c-small-greeting");
    rig.click("Close");
    rig.more("Formatting Guide");
    rig.shot("74-small-slides");
    rig.click("Close");
    rig.click("Small book");
    rig.shot("74b-small-about");
    rig.click("Done");
    rig.lacks("About this project");
    rig.click("Plan");
    rig.shot("75-small-plan");
    rig.click("Back to writing");
}

#[test]
fn prose_keeps_the_shape_of_a_poem() {
    let mut rig = Rig::new();
    rig.click("Start writing");
    rig.click("Prose");
    rig.write("Small Weather");
    assert!(rig.has("Each title starts") && rig.has("Paper"));
    rig.lacks("Page style");
    rig.shot("prose-new");
    rig.click("Create");
    assert!(rig.has("1 of 8"), "the guide greets prose too");
    rig.shot("prose-greeting");
    rig.click("Close");
    assert!(rig.has("Titles appear here."));

    rig.click("+  Title");
    rig.write("Highveld, January\nAll afternoon the clouds\npractise being mountains.\n\n");
    rig.key(Modifiers::NONE, Key::Tab);
    rig.write("Then rain,\nand the road is gone.\n\n");
    rig.key(CTRL, Key::Num4);
    rig.write("small\nthen wider\nthan the whole sky\n");
    rig.key(CTRL, Key::Num5);
    rig.write("Calvinia, \"1987\"");
    assert!(rig.has("Right-aligned"));
    rig.shot("prose");
    let poem = "# Highveld, January\nAll afternoon the clouds  \npractise being mountains.\n\n\
                \u{2003}\u{2003}Then rain,  \nand the road is gone.\n\n\
                <p align=\"center\">small</p>\n<p align=\"center\">then wider</p>\n\
                <p align=\"center\">than the whole sky</p>\n\
                <p align=\"right\">Calvinia, “1987”</p>\n";
    assert_eq!(rig.manuscript("Small Weather"), poem);

    // The second title is on a page of its own, until the writer says not to.
    rig.click("+  Title");
    rig.write("Frost");
    assert!(rig.has("Page 2 of 2"));
    rig.click("Small Weather");
    rig.click("On the same page");
    rig.shot("prose-details");
    rig.click("Done");
    assert!(rig.has("Page 1 of 1"));

    // It is all still there the next time.
    let mut rig = rig.restart();
    rig.shot("prose-library");
    rig.click("Small Weather");
    assert!(rig.has("Page 1 of 1"));
    assert_eq!(rig.manuscript("Small Weather"), format!("{poem}# Frost\n"));
}

#[test]
fn prose_has_its_own_guide_and_looks() {
    let mut rig = Rig::new();
    rig.start("Prose", "Guide");
    rig.key(Modifiers::NONE, Key::F1);
    for n in 1..=8 {
        assert!(rig.has(&format!("{n} of 8")));
        rig.shot(&format!("prose-guide-{n}"));
        rig.key(Modifiers::NONE, Key::ArrowRight);
    }
    rig.click("Done");
    rig.lacks("8 of 8");
    rig.key(CTRL, Key::Comma);
    assert!(rig.has("Prose line spacing"));
    rig.lacks("Manuscript line spacing");
    rig.shot("prose-preferences");
}

/// What the application asks of its window while `act` takes effect.
#[cfg(windows)]
fn asked(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> Vec<egui::ViewportCommand> {
    act(rig);
    let mut all = Vec::new();
    for _ in 0..5 {
        rig.screen.step();
        let views = &rig.screen.output().viewport_output;
        all.extend(views.values().flat_map(|view| view.commands.iter().cloned()));
    }
    all
}

#[cfg(windows)]
#[test]
fn the_window_is_moved_and_closed_from_its_own_bar() {
    use egui::ViewportCommand::{BeginResize, Close, Maximized, Minimized, StartDrag};
    let press = |rig: &mut Rig, at, pressed| {
        let modifiers = Modifiers::NONE;
        let button = PointerButton::Primary;
        rig.screen.event(Event::PointerMoved(at));
        rig.screen.event(Event::PointerButton { pos: at, button, pressed, modifiers });
    };
    let click = |name: &'static str| move |rig: &mut Rig| rig.screen.get_by_label(name).click();
    let mut rig = Rig::new();
    // On the first screen, in a project, and with a dialog open.
    for place in ["library", "project", "dialog"] {
        match place {
            "project" => rig.start("Book", "Moving"),
            "dialog" => rig.key(CTRL, Key::E),
            _ => {}
        }
        rig.shot(&format!("frame-{place}"));
        assert_eq!(asked(&mut rig, click("Minimise")), [Minimized(true)], "{place}");
        assert_eq!(asked(&mut rig, click("Maximise")), [Maximized(true)], "{place}");
        assert_eq!(asked(&mut rig, click("Close window")), [Close], "{place}");
        let drag = asked(&mut rig, |rig| {
            press(rig, pos2(420.0, 20.0), true);
            rig.screen.step();
            rig.screen.event(Event::PointerMoved(pos2(450.0, 60.0)));
        });
        assert_eq!(drag, [StartDrag], "{place}");
        press(&mut rig, pos2(450.0, 60.0), false);
        rig.settle();
        let resize = asked(&mut rig, |rig| {
            rig.screen.event(Event::PointerMoved(pos2(1239.0, 500.0)));
            rig.screen.step();
            press(rig, pos2(1239.0, 500.0), true);
        });
        assert!(matches!(resize[..], [BeginResize(_)]), "{place}: {resize:?}");
        press(&mut rig, pos2(1239.0, 500.0), false);
        rig.settle();
    }
    rig.key(Modifiers::NONE, Key::Escape);
    // Two clicks fill the screen. Focus mode has no bar.
    // A step of the test takes longer than two real clicks may.
    rig.screen.ctx.options_mut(|o| o.input_options.max_double_click_delay = 5.0);
    let twice = asked(&mut rig, |rig| {
        for pressed in [true, false, true, false] {
            rig.screen.step();
            press(rig, pos2(420.0, 20.0), pressed);
        }
    });
    assert_eq!(twice, [Maximized(true)]);
    rig.key(Modifiers::NONE, Key::F11);
    rig.lacks("Minimise");
}

#[cfg(windows)]
#[test]
fn every_edge_and_corner_resizes_the_window() {
    use egui::viewport::ResizeDirection::*;
    let mut rig = Rig::new();
    for (x, y, way) in [
        (600.0, 1.0, North),
        (600.0, 859.0, South),
        (1.0, 400.0, West),
        (1239.0, 400.0, East),
        (1.0, 1.0, NorthWest),
        (1239.0, 1.0, NorthEast),
        (1.0, 858.0, SouthWest),
        (1238.0, 858.0, SouthEast),
    ] {
        let button = |pressed| Event::PointerButton {
            pos: pos2(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let asked = asked(&mut rig, |rig| {
            rig.screen.event(Event::PointerMoved(pos2(x, y)));
            rig.screen.step();
            rig.screen.event(button(true));
        });
        assert_eq!(asked, [egui::ViewportCommand::BeginResize(way)]);
        rig.screen.event(button(false));
        rig.settle();
    }
}

/// Opens a long book, as if it had been written over the past year.
fn with_novel(size: Vec2, tone: &str) -> Rig {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("Projects/The Long Dry");
    std::fs::create_dir_all(folder.join("notes/characters")).unwrap();
    std::fs::write(folder.join("manuscript.md"), novel::manuscript()).unwrap();
    let meta = "title = \"The Long Dry\"\nauthor = \"Naledi Botha\"\nmedium = \"novel\"\n";
    std::fs::write(folder.join("project.toml"), meta).unwrap();
    for name in ["Thandi Mokoena", "Pieter", "Oupa Dawid", "Lindiwe", "Karel"] {
        let file = folder.join(format!("notes/characters/{name}.md"));
        std::fs::write(file, format!("# {name}\n\nSomebody.\n")).unwrap();
    }
    // Mostly in the mornings of the past year, with a rest now and then.
    let mut days = "[days]\n".to_owned();
    for back in (0..300_i64).rev().filter(|n| n % 7 != 3 && n % 31 > 5) {
        let day = chrono::Local::now().date_naive() - chrono::Duration::days(back);
        let words = if back % 23 == 0 { -40 } else { 40 + (back * 7919) % 300 };
        days += &format!("{day} = {words}\n");
    }
    std::fs::write(folder.join("progress.toml"), days).unwrap();
    let look = "welcomed = true\nauthor = \"Naledi\"\nguide_on_open = false\n";
    std::fs::write(home.path().join("preferences.toml"), format!("{look}{tone}")).unwrap();
    let mut rig = Rig::at(home, size);
    rig.click("The Long Dry");
    rig
}

#[test]
fn stats_show_the_shape_of_a_book() {
    let mut rig = with_novel(vec2(1240.0, 860.0), "");
    rig.more("Stats");
    assert!(rig.has("The shape of the book") && rig.has("The longest is"));
    rig.shot("s1-shape");
    // A chapter opens where it starts, and the stats are a key away.
    rig.screen.get_all_by_label_contains("Paraffin, ").next().unwrap().click();
    rig.settle();
    rig.lacks("The shape of the book");
    rig.write("Smoke and ");
    assert!(rig.manuscript("The Long Dry").contains("# Smoke and Paraffin\n"));
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("Smoke and Paraffin, "));
    rig.key(Modifiers::NONE, Key::Escape);
    rig.lacks("The shape of the book");
    // The plan and the stats take turns.
    rig.key(Modifiers::NONE, Key::F2);
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("The shape of the book"));
    rig.click("Back to writing");

    let mut rig = Rig::new();
    rig.start("Book", "Empty");
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("Nothing is written yet"));
    rig.shot("s0-empty");
    let mut rig = Rig::new();
    rig.start("Screenplay", "Script");
    rig.key(Modifiers::NONE, Key::F3);
    rig.lacks("Back to writing");
    rig.click("More");
    rig.lacks("Stats");
}

#[test]
fn stats_show_who_is_in_the_book() {
    // Tall enough for all of it.
    let mut rig = with_novel(vec2(1240.0, 1900.0), "");
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("Not in the book by name: Karel"));
    // Somebody without a note is noticed, and gets one.
    rig.lacks("Naledi, named");
    rig.click("+ Naledi");
    assert!(rig.has("Naledi, named") && rig.has("Added Naledi to your characters"));
    rig.lacks("+ Naledi");
    assert!(rig.folder("The Long Dry").join("notes/characters/Naledi.md").exists());
    rig.shot("s2-people");
    rig.screen.get_by_label("Who Lindiwe is with").hover();
    rig.settle();
    rig.shot("s2-people-pointed");
    // A square leads to the name, selected.
    rig.screen.get_by_label_contains("Lindiwe, A House Remembers, ").click();
    rig.settle();
    rig.write("Nomsa");
    let text = rig.manuscript("The Long Dry");
    let chapter = &text[text.find("# A House Remembers").unwrap()..];
    let first = |name: &str| chapter.find(name).unwrap();
    assert!(first("Nomsa") < first("Lindiwe"), "the first one was replaced");
    // A name leads to its note.
    rig.key(Modifiers::NONE, Key::F3);
    rig.screen.get_by_label_contains("Thandi Mokoena, named").click();
    rig.settle();
    assert!(rig.has("Delete"));
    // Somebody can be in the book by another name.
    rig.click("Notes");
    rig.click("Karel");
    let field = |n: &egui_kittest::kittest::AccessKitNode<'_>| {
        n.placeholder().is_some_and(|text| text.starts_with("Also known as"))
    };
    rig.screen.get_by(field).click();
    rig.settle();
    rig.write("Farmhand, the farmers");
    rig.settle();
    assert!(rig.has("Karel, named"));
    rig.lacks("Not in the book by name");
    rig.shot("s2-people-known-as");
}

#[test]
fn stats_show_the_words_of_a_book() {
    let mut rig = with_novel(vec2(1240.0, 3200.0), "");
    rig.key(Modifiers::NONE, Key::F3);
    rig.shot("s3-words");
    assert!(rig.has("Pieter, ") && rig.has("river, "));
    rig.click("Include names");
    rig.shot("s3-words-without-names");
    // Last lines take the place of the first ones.
    rig.click("Last lines");
    rig.shot("s3-last-lines");
    // A word opens in the text, with a way to the next one, and only whole
    // words are found.
    rig.screen.get_all_by_label_contains("river, ").next().unwrap().click();
    rig.settle();
    assert!(rig.has("Whole words") && rig.has("1 of "));
    rig.shot("s3-found");
    rig.click("›");
    assert!(rig.has("2 of "));
    rig.write("X");
    assert!(!rig.manuscript("The Long Dry").contains("rXiver"));
}

#[test]
fn stats_show_when_a_book_was_written() {
    let mut rig = with_novel(vec2(1240.0, 5400.0), "");
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("The past year, day by day") && rig.has("your longest run"));
    assert!(rig.has("Set a target length to see when"));
    rig.click("Set a target");
    rig.click("Done");
    rig.shot("s4-habit");
    // With a target there is a date.
    let rig = with_target(rig, 60_000);
    assert!(rig.has("which is your pace over the last month, you reach 60"));
    let rig = with_target(rig, 20_000);
    assert!(rig.has("You have reached your target"));

    // Today counts from the first word on.
    let mut rig = Rig::new();
    rig.start("Book", "Karoo");
    rig.write("Only five words so far.");
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("of writing in all") && rig.has("1 day"));
    rig.lacks("your longest run");
}

fn with_target(rig: Rig, target: usize) -> Rig {
    let file = rig.folder("The Long Dry").join("project.toml");
    let Rig { screen, home } = rig;
    drop(screen);
    let meta: String = std::fs::read_to_string(&file).unwrap();
    let kept: Vec<&str> = meta.lines().filter(|l| !l.starts_with("target")).collect();
    std::fs::write(&file, format!("target = {target}\n{}\n", kept.join("\n"))).unwrap();
    let mut rig = Rig::at(home, vec2(1240.0, 5400.0));
    rig.click("The Long Dry");
    rig.key(Modifiers::NONE, Key::F3);
    rig.shot(&format!("s4-target-{target}"));
    rig
}

#[test]
fn stats_end_with_some_fun() {
    let mut rig = with_novel(vec2(1240.0, 5400.0), "");
    rig.key(Modifiers::NONE, Key::F3);
    assert!(rig.has("to read aloud") && rig.has("The Old Man and the Sea"));
    rig.shot("s5-fun");
    rig.click("Show all 16");
    assert!(rig.has("Show fewer"));
    rig.click("Show fewer");
    // The picture can be opened from here and from the top.
    rig.click("Share as a picture");
    assert!(rig.has("Save picture…"));
    rig.lacks("As written");
    rig.lacks("On the left");
    rig.key(Modifiers::NONE, Key::Escape);
    assert!(rig.has("The shape of the book"), "only the window on top closes");
    rig.click("Share");
    assert!(rig.has("Save picture…"));
    rig.click("Cancel");
    // A part of the page is a click away in a window of the usual size.
    let Rig { screen, home } = rig;
    drop(screen);
    let mut rig = Rig::at(home, vec2(1240.0, 860.0));
    rig.click("The Long Dry");
    rig.key(Modifiers::NONE, Key::F3);
    rig.click("Fun");
    rig.shot("s5-jump");
    rig.click("Share");
    rig.shot("s5-share");
    rig.click("Cancel");
    // Going to a word and back again leaves the page where it was.
    rig.click("shallows");
    rig.lacks("Used only once");
    rig.key(Modifiers::NONE, Key::F3);
    let word = rig.screen.get_by_label("shallows").rect();
    assert!((100.0..800.0).contains(&word.center().y), "{word:?}");
}

#[test]
fn stats_suit_the_dark_and_a_small_window() {
    let tone = |name: &str| format!("mode = \"dark\"\ndark = \"{name}\"\n");
    let mut rig = with_novel(vec2(1240.0, 4600.0), &tone("phthalo"));
    rig.key(Modifiers::NONE, Key::F3);
    rig.shot("s6-dark");
    let mut rig = with_novel(vec2(720.0, 480.0), &tone("warm-black"));
    rig.key(Modifiers::NONE, Key::F3);
    for part in ["Shape", "People", "Words", "Habit", "Fun"] {
        rig.click(part);
        rig.shot(&format!("s6-small-{}", part.to_lowercase()));
    }
    assert!(rig.has("Back to writing"));
    // The search box and all that is beside it still fit.
    rig.key(CTRL, Key::H);
    for button in ["Replace all", "Whole words", "Close"] {
        let at = rig.screen.get_by_label(button).rect();
        assert!(at.right() < 720.0 && at.width() > 30.0, "{button}: {at:?}");
    }
    rig.lacks("Back to writing");
    rig.shot("s6-small-replace");
}
