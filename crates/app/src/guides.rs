//! Help: how the application works, a screenplay cheat sheet, and slides
//! that show what each kind of paragraph in a book or in prose is for.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Align2, Context, FontId, Frame, Id, Key, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use stoep_core::model::{BlockKind, Medium, Style};

use crate::app::Common;
use crate::theme::{Palette, serif};
use crate::typefaces::page_font;
use crate::widgets::{dialog, entry, primary, quiet, title};

// ---- Samples --------------------------------------------------------------

type Line = (BlockKind, &'static str);

/// Where a kind of paragraph sits, as parts of the width of the text.
fn place(kind: BlockKind, medium: Medium) -> (f32, f32, Align) {
    match kind {
        BlockKind::Chapter if medium == Medium::Prose => (0.0, 1.0, Align::Min),
        BlockKind::Character => (2.2 / 6.0, 3.3 / 6.0, Align::Min),
        BlockKind::Parenthetical => (1.6 / 6.0, 2.4 / 6.0, Align::Min),
        BlockKind::Dialogue => (1.0 / 6.0, 3.5 / 6.0, Align::Min),
        BlockKind::Transition | BlockKind::RightAligned => (0.0, 1.0, Align::Max),
        BlockKind::Chapter | BlockKind::SceneBreak | BlockKind::Centred => {
            (0.0, 1.0, Align::Center)
        }
        BlockKind::Quote => (0.08, 0.84, Align::Min),
        _ => (0.0, 1.0, Align::Min),
    }
}

/// A piece of a page. With a `subject`, everything else on it is faint.
fn sample(
    ui: &mut Ui,
    p: &Palette,
    size: f32,
    medium: Medium,
    lines: &[Line],
    subject: Option<BlockKind>,
) {
    let prose = medium == Medium::Prose;
    let mut above = None;
    for (kind, text) in lines {
        let kind = *kind;
        if text.is_empty() {
            ui.add_space(size * 1.3);
            above = Some(kind);
            continue;
        }
        let (left, width, align) = place(kind, medium);
        let full = ui.available_width();
        let (scale, style, gap) = match kind {
            BlockKind::Chapter => (1.4, Style::PLAIN, 0.0),
            BlockKind::Section => (1.1, Style::ITALIC, 0.5),
            _ if prose => match above {
                Some(BlockKind::Chapter) => (1.0, Style::PLAIN, 0.4),
                _ => (1.0, Style::PLAIN, 0.0),
            },
            BlockKind::Quote => (1.0, Style::PLAIN, 0.4),
            _ if matches!(above, Some(BlockKind::Chapter | BlockKind::Quote)) => {
                (1.0, Style::PLAIN, 0.6)
            }
            _ => (1.0, Style::PLAIN, 0.0),
        };
        if above.is_some() {
            ui.add_space(gap * size);
        }
        // Only a paragraph that follows another is indented.
        let follows = kind == BlockKind::Paragraph && above == Some(BlockKind::Paragraph);
        let indent = if follows && !prose { size * 1.4 } else { 0.0 };
        let ink = if subject.is_none_or(|s| s == kind) { p.ink } else { p.faint };
        let mut job = LayoutJob { halign: align, ..LayoutJob::default() };
        job.wrap.max_width = full * width;
        // *Stars* mark italics and double ones bold, as in the saved files.
        let mut on = style;
        let mut first = indent;
        if kind == BlockKind::SceneBreak {
            job.append(text, 0.0, TextFormat::simple(page_font(on, size), ink));
        }
        let text = if kind == BlockKind::SceneBreak { "" } else { text };
        for (i, strong) in text.split("**").enumerate() {
            if i > 0 {
                on = on.toggled(Style::BOLD);
            }
            for (j, part) in strong.split('*').enumerate() {
                if j > 0 {
                    on = on.toggled(Style::ITALIC);
                }
                if !part.is_empty() {
                    let font = page_font(on, size * scale);
                    job.append(part, first, TextFormat::simple(font, ink));
                    first = 0.0;
                }
            }
        }
        let galley = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(vec2(full, galley.size().y), Sense::hover());
        let x = match align {
            Align::Min => rect.left() + full * left,
            Align::Center => rect.center().x,
            Align::Max => rect.right(),
        };
        ui.painter().galley(pos2(x, rect.top()), galley, ink);
        above = Some(kind);
    }
}

/// A manuscript beside a paperback, small enough that only their shape shows.
fn two_pages(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 126.0), Sense::hover());
    let painter = ui.painter();
    let line = |x: f32, y: f32, width: f32| {
        painter.hline(x..=x + width, y, Stroke::new(1.5, p.faint));
    };
    // Name, middle, page size, margin, line spacing, and whether lines end
    // level on the right.
    let pages = [
        ("Manuscript", -90.0, vec2(74.0, 104.0), 10.0, 8.0, false),
        ("Paperback", 90.0, vec2(54.0, 83.0), 7.0, 4.0, true),
    ];
    const RAGGED: [f32; 5] = [0.98, 0.9, 0.95, 0.86, 0.93];
    for (name, x, size, margin, spacing, level) in pages {
        let middle = pos2(rect.center().x + x, rect.top() + 52.0);
        let page = Rect::from_center_size(middle, size);
        let edge = Stroke::new(1.0, p.line);
        painter.rect(page, 2.0, p.page, edge, StrokeKind::Inside);
        let width = size.x - 2.0 * margin;
        let mut y = page.top() + margin + 2.0;
        let mut n = 0;
        while y < page.bottom() - margin {
            // Every fourth line starts a paragraph and follows a short one.
            let indent = if n % 4 == 0 { 7.0 } else { 0.0 };
            let part = match n % 4 {
                3 => 0.55,
                _ if level => 1.0,
                _ => RAGGED[n % RAGGED.len()],
            };
            line(page.left() + margin + indent, y, width * part - indent);
            y += spacing;
            n += 1;
        }
        let at = pos2(middle.x, rect.bottom());
        let font = FontId::proportional(12.0);
        painter.text(at, Align2::CENTER_BOTTOM, name, font, p.ink);
    }
}

fn paper(p: &Palette) -> Frame {
    Frame::new().fill(p.desk).corner_radius(6).inner_margin(Margin::symmetric(16, 12))
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.label(title(text, 18.0));
}

fn point(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(text).wrap());
    ui.add_space(3.0);
}

/// A short name on the left and what it means on the right.
fn term(ui: &mut Ui, p: &Palette, width: f32, name: &str, meaning: &str) {
    ui.horizontal_top(|ui| {
        let left =
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.add(egui::Label::new(RichText::new(name).color(p.accent)).wrap());
            });
        left.response.on_hover_text(name);
        ui.add(egui::Label::new(meaning).wrap());
    });
    ui.add_space(2.0);
}

// ---- The screenplay cheat sheet -------------------------------------------

struct Element {
    kind: BlockKind,
    lines: &'static [Line],
    about: &'static [&'static str],
}

const ELEMENTS: [Element; 6] = {
    use BlockKind::*;
    [
        Element {
            kind: Scene,
            lines: &[(Scene, "INT. FARMHOUSE KITCHEN - NIGHT")],
            about: &[
                "Inside or outside, then the place, then the time of day. Start a new one \
                 whenever the place or the time changes.",
                "Type INT. or EXT. and the line formats itself.",
            ],
        },
        Element {
            kind: Action,
            lines: &[(
                Action,
                "THANDI (60s, unhurried) sets the kettle down. Headlights cross the wall.",
            )],
            about: &[
                "Only what we can see and hear, in the present tense. Keep each paragraph to \
                 about four lines or fewer.",
                "Put a character’s name in capitals the first time they appear, with an age and \
                 a telling detail.",
            ],
        },
        Element {
            kind: Character,
            lines: &[(Character, "THANDI")],
            about: &["Who is speaking. Use the same name every time. From an action line, press \
                      Tab to get here."],
        },
        Element {
            kind: Parenthetical,
            lines: &[(Character, "THANDI"), (Parenthetical, "(not turning)")],
            about: &["How a line is said, or a small action during it. Use it only when the \
                      words alone would be misread."],
        },
        Element {
            kind: Dialogue,
            lines: &[(Character, "THANDI"), (Dialogue, "You’re late. The rain isn’t.")],
            about: &[
                "What is said. Press Enter after the name to get here. If the speech crosses \
                      a page, Stoep Writer adds (MORE) and (CONT’D).",
            ],
        },
        Element {
            kind: Transition,
            lines: &[(Transition, "CUT TO:")],
            about: &[
                "A new scene already implies a cut, so use these sparingly. SMASH CUT TO: or DISSOLVE TO: should earn its place.",
            ],
        },
    ]
};

const TERMS: [(&str, &str); 10] = [
    ("INT. / EXT.", "Interior, exterior. INT./EXT. is for both at once, such as a moving car."),
    ("DAY, NIGHT", "The usual times. Use DAWN or DUSK only if it matters."),
    ("CONTINUOUS", "Follows the last scene with no gap in time."),
    ("(V.O.)", "Voice-over: a narrator, a thought, or the far end of a phone call."),
    ("(O.S.)", "Off screen: in the scene, but not in view."),
    ("(CONT’D)", "The same person speaks again after some action. Stoep Writer adds it for you."),
    ("SUPER:", "Words shown on the screen, such as a date or a place."),
    ("INTERCUT", "Moves back and forth between two places, such as a phone call."),
    ("MONTAGE", "A run of short moments that show time passing."),
    ("BEAT", "A short pause."),
];

const HABITS: [&str; 5] = [
    "One page is about one minute on screen. Most features run 90 to 120 pages.",
    "Leave out camera directions. Write what we notice, and the shot suggests itself.",
    "Don’t write what can’t be filmed, such as thoughts or backstory. Show it.",
    "Enter a scene late and leave it early.",
    "Leave scene numbers out until the script goes into production.",
];

/// Stays open beside the page, so that it can be read while writing.
/// Returns false once it is closed.
pub fn cheat_sheet(ctx: &Context, common: &Common) -> bool {
    let p = common.palette;
    let mut open = true;
    let area = ctx.content_rect();
    egui::Window::new(RichText::new("Screenplay cheat sheet").font(serif(20.0)))
        .id(Id::unique("cheat-sheet"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(pos2(area.right() - 24.0, area.top() + 56.0))
        .default_size([424.0, area.height() - 170.0])
        .show(ctx, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                // Leaves room for the scroll bar.
                Frame::new().inner_margin(Margin { right: 14, ..Margin::ZERO }).show(ui, |ui| {
                    ui.set_width(410.0);
                    for (i, element) in ELEMENTS.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(12.0);
                        }
                        ui.horizontal(|ui| {
                            ui.label(title(element.kind.label(), 18.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.weak(format!("Ctrl+{}", i + 1));
                            });
                        });
                        paper(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let subject = Some(element.kind);
                            sample(ui, &p, 12.0, Medium::Screenplay, element.lines, subject);
                        });
                        for text in element.about {
                            point(ui, text);
                        }
                    }
                    heading(ui, "Common terms");
                    for (name, meaning) in TERMS {
                        term(ui, &p, 96.0, name, meaning);
                    }
                    heading(ui, "Good habits");
                    for text in HABITS {
                        point(ui, text);
                    }
                    heading(ui, "Moving along");
                    term(ui, &p, 96.0, "Enter", "On to what usually comes next");
                    term(ui, &p, 96.0, "Tab", "On an empty line, tries the next kind of line");
                    term(ui, &p, 96.0, "F1", "Shows or hides this sheet");
                });
            });
        });
    open
}

// ---- Slides about books and prose -----------------------------------------

struct Slide {
    name: &'static str,
    lines: &'static [Line],
    subject: Option<BlockKind>,
    about: &'static str,
    how: &'static str,
}

const SLIDES: [Slide; 7] = {
    use BlockKind::*;
    [
        Slide {
            name: "Chapter",
            lines: &[
                (Chapter, "Chapter One"),
                (Paragraph, "The wind came over the koppies before the rain did."),
            ],
            subject: Some(Chapter),
            about: "Opens a chapter. It starts on a new page and appears in the outline, where \
                    you can jump to it or drag it into a new order.",
            how: "Press Ctrl+1, or type # and a space. You can also use + Chapter in the outline.",
        },
        Slide {
            name: "Subheading",
            lines: &[
                (Paragraph, "By Sunday the dam was full."),
                (Section, "Three years earlier"),
                (Paragraph, "The first thing Pieter sold was the tractor."),
            ],
            subject: Some(Section),
            about: "Names a part inside a chapter, such as a date, a place or a change of \
                    narrator. Most novels need few of these; non-fiction uses them often.",
            how: "Press Ctrl+2, or type ## and a space.",
        },
        Slide {
            name: "Paragraph",
            lines: &[
                (Paragraph, "She set the kettle on the stove and waited."),
                (Paragraph, "“You came,” she said, when the bakkie’s door finally closed."),
                (Paragraph, "“I said I would.”"),
            ],
            subject: Some(Paragraph),
            about: "Ordinary text, and nearly all of your book. The first line is indented for \
                    you, except after a heading or a break. Start a new one for each speaker.",
            how: "Press Enter for a new one. Ctrl+3 turns any line back into a paragraph.",
        },
        Slide {
            name: "Letter or quote",
            lines: &[
                (Paragraph, "The note was still under the sugar bowl."),
                (Quote, "Gone to town for parts. Back before the rain. Don’t wait up."),
                (Paragraph, "She read it twice."),
            ],
            subject: Some(Quote),
            about: "Sets text apart from the story: a letter, a message, a poem or a passage \
                    from another book. It is set in from both sides, so it needs no quotation \
                    marks.",
            how: "Press Ctrl+4, or type > and a space. Press Enter on an empty line to go back \
                  to normal text.",
        },
        Slide {
            name: "Scene break",
            lines: &[
                (Paragraph, "Nobody spoke on the drive home."),
                (SceneBreak, "* * *"),
                (Paragraph, "In the morning the veld was green."),
            ],
            subject: Some(SceneBreak),
            about: "A pause inside a chapter. It tells the reader that time has passed, or that \
                    the place or point of view has changed.",
            how: "Press Enter twice after a paragraph, or press Ctrl+5.",
        },
        Slide {
            name: "Italic and bold",
            lines: &[
                (Paragraph, "*He knows*, she thought. *He has always known.*"),
                (Paragraph, "She had read *The Story of an African Farm* until it fell apart."),
                (Paragraph, "The sign on the gate said **NO ENTRY**."),
            ],
            subject: None,
            about: "Italics are for thoughts, stress and the titles of books, films and ships. \
                    Bold is rare in fiction. Underlining is mostly a leftover from typewriters.",
            how: "Press Ctrl+I, Ctrl+B or Ctrl+U, before typing or with text selected.",
        },
        Slide {
            name: "Manuscript or paperback",
            // Drawn by `two_pages` instead.
            lines: &[],
            subject: None,
            about: "Manuscript is the double-spaced page that agents and publishers ask for. \
                    Paperback shows your book as a reader might hold it. Only the page changes, \
                    never your words.",
            how: "Click the book’s title at the top of the window, then choose a page style.",
        },
    ]
};

const PROSE_SLIDES: [Slide; 8] = {
    use BlockKind::*;
    [
        Slide {
            name: "Title",
            lines: &[
                (Chapter, "Highveld, January"),
                (Paragraph, "All afternoon the clouds"),
                (Paragraph, "practise being mountains."),
            ],
            subject: Some(Chapter),
            about: "Names a poem or a piece. It appears in the outline, where you can jump to it \
                    or drag it into a new order. Click the project’s name at the top of the \
                    window to choose whether each title starts a new page.",
            how: "Press Ctrl+1, or type # and a space. You can also use + Title in the outline.",
        },
        Slide {
            name: "Subheading",
            lines: &[
                (Paragraph, "until the road was gone."),
                (Paragraph, ""),
                (Section, "ii. After"),
                (Paragraph, "The frogs are first to speak."),
            ],
            subject: Some(Section),
            about: "Names a part of a longer piece, such as a numbered section of a poem.",
            how: "Press Ctrl+2, or type ## and a space.",
        },
        Slide {
            name: "Text",
            lines: &[
                (Paragraph, "The kettle knows"),
                (Paragraph, "\u{2003}\u{2003}before I do"),
                (Paragraph, ""),
                (Paragraph, "that you are at the gate."),
            ],
            subject: Some(Paragraph),
            about: "Everything else. Your lines stay just as you type them: nothing is indented \
                    or spaced for you, and an empty line is only an empty line.",
            how: "Press Enter for a new line, twice for a gap. Tab indents a line, and \
                  Shift+Tab takes that away. Ctrl+3 turns any line back into text.",
        },
        Slide {
            name: "Centred",
            lines: &[(Centred, "small"), (Centred, "then wider"), (Centred, "than the whole sky")],
            subject: Some(Centred),
            about: "Sits in the middle of the page: a dedication, or a poem with a shape of its \
                    own.",
            how: "Press Ctrl+4. The lines after it are centred too, until you press Ctrl+3.",
        },
        Slide {
            name: "Right-aligned",
            lines: &[
                (Paragraph, "Keep the lamp lit. I am nearly home."),
                (RightAligned, "Calvinia, 1987"),
            ],
            subject: Some(RightAligned),
            about: "Ends at the right edge: a signature, a date, or the name below a quote.",
            how: "Press Ctrl+5. Press Ctrl+3 to go back to the left.",
        },
        Slide {
            name: "Quote",
            lines: &[
                (Paragraph, "Ouma’s recipe began:"),
                (Quote, "First, be patient."),
                (Paragraph, "I never got past that."),
            ],
            subject: Some(Quote),
            about: "Sets lines apart by moving them in from both sides: someone else’s words, or \
                    an epigraph below a title.",
            how: "Press Ctrl+6, or type > and a space. Press Enter on an empty line to go back.",
        },
        Slide {
            name: "Break",
            lines: &[
                (Paragraph, "and that was the last of the summer."),
                (SceneBreak, "* * *"),
                (Paragraph, "Frost on the tap this morning."),
            ],
            subject: Some(SceneBreak),
            about: "Three stars between two parts. Use it when an empty line is not enough of a \
                    pause.",
            how: "Press Ctrl+7, or type *** and press Enter.",
        },
        Slide {
            name: "Italic and bold",
            lines: &[
                (Paragraph, "She said *stay*, and the door"),
                (Paragraph, "said **nothing** at all."),
            ],
            subject: None,
            about: "Use them wherever you like. This is the one place without rules.",
            how: "Press Ctrl+I, Ctrl+B or Ctrl+U, before typing or with text selected.",
        },
    ]
};

fn slides(medium: Medium) -> &'static [Slide] {
    if medium == Medium::Prose { &PROSE_SLIDES } else { &SLIDES }
}

/// Moves through the slides with the arrow keys, before the page sees them.
pub fn turn_slides(ctx: &Context, medium: Medium, at: &mut usize) {
    let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
    if pressed(Key::ArrowRight) {
        *at = (*at + 1).min(slides(medium).len() - 1);
    }
    if pressed(Key::ArrowLeft) {
        *at = at.saturating_sub(1);
    }
}

/// Returns false once it is closed.
pub fn show_slides(ctx: &Context, common: &mut Common, medium: Medium, at: &mut usize) -> bool {
    let p = common.palette;
    let slides = slides(medium);
    let slide = &slides[*at];
    let mut close = false;
    close |= dialog(ctx, "slides", name(medium), 500.0, |ui| {
        ui.label(title(slide.name, 19.0));
        ui.add_space(4.0);
        // Every slide is the same height, so that the buttons stay put.
        paper(&p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(128.0);
            if slide.lines.is_empty() {
                two_pages(ui, &p);
            } else {
                sample(ui, &p, 17.0, medium, slide.lines, slide.subject);
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.set_min_height(108.0);
            ui.add(egui::Label::new(slide.about).wrap());
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(slide.how).color(p.faint)).wrap());
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let last = *at + 1 == slides.len();
            if ui.add_enabled(*at > 0, egui::Button::new("Back")).clicked() {
                *at -= 1;
            }
            if primary(ui, &p, if last { "Done" } else { "Next" }).clicked() {
                if last { close = true } else { *at += 1 }
            }
            ui.weak(format!("{} of {}", *at + 1, slides.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close |= quiet(ui, "Close").clicked();
                let Some(greets) = common.settings.greets(medium) else { return };
                let mut never = !*greets;
                let what = if medium == Medium::Prose { "prose project" } else { "book" };
                let about = format!(
                    "It opens with every {what} until you tick this. You can always find it under \
                     More, at the top of the window."
                );
                if ui.checkbox(&mut never, "Don’t show again").on_hover_text(about).changed() {
                    *greets = !never;
                }
            });
        });
    });
    !close
}

/// What the button that opens a guide says.
pub fn name(medium: Medium) -> &'static str {
    match medium {
        Medium::Screenplay => "Cheat sheet",
        Medium::Novel | Medium::Prose => "Formatting Guide",
    }
}

// ---- Help -----------------------------------------------------------------

struct Topic {
    name: &'static str,
    /// A bold opening, then the rest.
    points: &'static [(&'static str, &'static str)],
}

const TOPICS: [Topic; 10] = [
    Topic {
        name: "Saving",
        points: &[
            (
                "It saves by itself.",
                "Your work is saved about a second after you stop typing, and again when you \
                 switch to another window, go back to your projects or close Stoep Writer. Ctrl+S \
                 saves at once.",
            ),
            (
                "Check the bottom right corner.",
                "It says Saved, Saving… or Not saved. If something goes wrong, Stoep Writer tells \
                 you and keeps trying, and it won’t close over unsaved work without asking.",
            ),
            (
                "Your files are yours.",
                "Each project is an ordinary folder, named after its title. The text is a plain \
                 file that other programs can open: Markdown for books and prose, Fountain for \
                 screenplays.",
            ),
            (
                "Choose where.",
                "A new project shows the folder it will be saved in. All your projects share one \
                 main folder, and if you change it, Stoep Writer offers to move them there.",
            ),
            (
                "Shelves keep them apart.",
                "Right-click a project on the first screen and choose Shelf, for example for \
                 poems or finished work. Click the name of a shelf to fold it away, or \
                 right-click it for another name. Ctrl+F finds a project.",
            ),
            ("Deleting is reversible.", "Deleted projects and notes go to the recycle bin."),
            (
                "There are safety copies.",
                "Each day, before your first change to a project, Stoep Writer keeps a copy of it \
                 as it was, for the last 14 days that you wrote. To bring one back, right-click \
                 the project on the first screen and choose Safety copies.",
            ),
            (
                "Keep a backup too.",
                "Safety copies are in the same folder as the project, so they are lost along with \
                 the computer. Now and then, copy the folder below to somewhere else.",
            ),
        ],
    },
    Topic {
        name: "Formatting",
        points: &[
            (
                "Just write.",
                "In a screenplay, INT. starts a scene, and names lead into dialogue. In a book, \
                 paragraphs indent themselves and an empty line becomes a scene break.",
            ),
            (
                "Or without rules.",
                "Prose is for poetry and anything that wants its own shape. Every line and empty \
                 line stays as you type it, and Tab indents.",
            ),
            (
                "Change it any time.",
                "The bottom left corner shows what the current paragraph is. Click it to choose \
                 something else.",
            ),
            (
                "Open the guide with F1.",
                "It is also under More, at the top. Screenplays have a cheat sheet that stays open while you write. Books and prose \
                 have a Formatting Guide: a few slides showing what each option is for.",
            ),
            (
                "Let it finish names.",
                "In screenplays, known characters and places are offered as you type. Press Tab \
                 or Enter to accept.",
            ),
        ],
    },
    Topic {
        name: "Outline and notes",
        points: &[
            (
                "Move around.",
                "The sidebar lists every chapter or scene. Click one to go there, or drag it to \
                 a new place and its text goes with it.",
            ),
            (
                "Remember people and places.",
                "Under Notes, keep characters, places and anything else beside the page. Save \
                 puts a note away. Names you add there are never marked as misspelt.",
            ),
            (
                "Nicknames.",
                "Under the name of a character, write what else they are called, with commas \
                 between: Voldemort, the Dark Lord. These are not marked as misspelt either, and \
                 the stats of a book count them as that character.",
            ),
            (
                "Find and replace.",
                "Press Ctrl+F to find something, or Ctrl+H to replace it. Tick Whole words to \
                 find rain but not the rain in train.",
            ),
        ],
    },
    Topic {
        name: "Comments",
        points: &[
            (
                "Leave yourself a comment.",
                "Select some words, then press Ctrl+M or right-click and choose Add a comment. \
                 The words are shaded and get a small sign in the margin. Click the sign to open \
                 the comment again.",
            ),
            (
                "Find your way back.",
                "Every comment is under Comments in the sidebar, in the order of your text. \
                 Search them there, and click one to go to it. F4 goes to the next one and \
                 Shift+F4 to the one before.",
            ),
            (
                "Link your notes.",
                "Click Link a note in a comment to connect it to a character, place or note. The \
                 note then lists the comment too.",
            ),
            (
                "Tick them off.",
                "Mark a comment as done and it leaves the page. It stays under Done in the \
                 sidebar in case you need it.",
            ),
            (
                "They follow your words.",
                "You can edit, move or cut and paste the text, and its comments go along. Only \
                 you see them: they are never printed or exported.",
            ),
        ],
    },
    Topic {
        name: "Planning",
        points: &[
            (
                "Map your story.",
                "Open a project and click Plan at the top, or press F2. Your title is in the \
                 middle, and ideas branch out from it on cards.",
            ),
            (
                "Add and join ideas.",
                "Click the + on a card to add an idea that belongs to it, or drag the + to \
                 another card to join the two. While typing, Tab goes on to a new idea and Enter \
                 finishes. Click a line to remove it.",
            ),
            (
                "Bring in your notes.",
                "Choose + From notes to put a character, place or note on the plan. It stays \
                 the same note, so you can open and change it from either place.",
            ),
            (
                "Move around.",
                "Drag a card to move it, or the background to look around. Hold Ctrl and scroll \
                 to zoom, and click Show all to see everything.",
            ),
        ],
    },
    Topic {
        name: "Stats",
        points: &[
            (
                "See your book from a distance.",
                "Open a book, then choose Stats under More at the top, or press F3. It is all \
                 worked out on this computer, and it never changes your text. Only books have it.",
            ),
            (
                "Click to go there.",
                "Nearly everything leads to its place in the book: a chapter, a name, a word or \
                 a line. Press F3 again to come back to where you were.",
            ),
            (
                "Your people.",
                "Characters are found by the names of their notes. “Thandi Mokoena” is found as \
                 Thandi and as Mokoena, but not as “she”. Add nicknames under the name in the \
                 note, and each counts just as you wrote it. A name you use often without a note \
                 is offered to you, and a click adds it.",
            ),
            (
                "Who is talking.",
                "Everything between quotation marks counts as talking. It is a good guess, not \
                 an exact count.",
            ),
            (
                "Your habit.",
                "Days count from when the project was started here. Text that you paste counts \
                 as written on that day.",
            ),
            (
                "Share it.",
                "Click Share at the top while you look at the stats to make a picture of your \
                 word cloud. Untick Include names first to keep your characters out of it.",
            ),
        ],
    },
    Topic {
        name: "Focus and goals",
        points: &[
            (
                "Focus mode.",
                "Press F11 to hide everything but the page. Other paragraphs fade so that you \
                 see only the one you’re on. Press Esc to leave.",
            ),
            (
                "Larger or smaller.",
                "Click − or + at the bottom right to change how large the pages look, and Reset \
                 to go back to 100%. What you print or export stays the same.",
            ),
            (
                "Colours and patterns.",
                "In the preferences, choose a colour for the pages. Each brings its own faint \
                 pattern to the space behind them. For none, set Background to Solid colour.",
            ),
            (
                "A daily goal.",
                "Click the count for today, at the bottom right, to see the last two weeks and \
                 set how many words you want to write each day.",
            ),
            (
                "A target for the whole project.",
                "Click the project’s title at the top of its window to set a target length and \
                 fill in the title page.",
            ),
        ],
    },
    Topic {
        name: "Spelling",
        points: &[
            (
                "As you write.",
                "Spelling is checked in South African English, Afrikaans and isiZulu, and \
                 grammar in English. It all happens on this computer. Nothing is sent anywhere.",
            ),
            (
                "Choosing a language.",
                "Choose what a project is written in when you start it, or click its title at \
                 the top. If you mix languages, allow words in the others there too.",
            ),
            (
                "isiZulu.",
                "Its words are built from parts, so no list holds them all. The checker works \
                 out the rest, and will sometimes underline a word that is right.",
            ),
            (
                "Fix or teach.",
                "Right-click an underlined word for suggestions, or add it to this project or to \
                 your own dictionary.",
            ),
            ("Too distracting?", "Turn either check off in Preferences."),
        ],
    },
    Topic {
        name: "Exporting",
        points: &[
            ("How to export", "Open a project, then press Ctrl+E or click Export at the top."),
            (
                "The name on it.",
                "New projects use your name from Preferences. To put another name on one, open \
                 it and click its title at the top.",
            ),
            ("PDF", "Exactly the pages you see, ready to print or send."),
            ("Word", "For editors and agents. Books always use the manuscript layout here."),
            ("Final Draft", "For screenplays going to co-writers or production."),
            ("EPUB", "For reading a book on a phone or e-reader."),
            (
                "Share a picture.",
                "Select a few lines, then click Share at the top, or right-click them. Choose a \
                 shape and colour, and save the picture or copy it to post online. With nothing \
                 selected, it takes the whole poem, or the paragraph with the cursor.",
            ),
        ],
    },
    Topic {
        name: "Keys",
        points: &[
            ("F1", "Cheat sheet or formatting guide"),
            ("F2", "Plan"),
            ("F3", "Stats, for a book"),
            ("F11", "Focus mode"),
            ("Ctrl+1 to Ctrl+7", "What the paragraph is"),
            ("Tab, Shift+Tab", "In prose, indent a line or take that away"),
            ("Ctrl+B, I, U", "Bold, italic, underline"),
            ("Shift+Enter", "New line in the same paragraph"),
            ("Ctrl+Z, Ctrl+Y", "Undo, redo"),
            ("Ctrl+F, Ctrl+H", "Find, replace"),
            ("Ctrl+M", "Comment on the selected words"),
            ("F4, Shift+F4", "Next comment, the one before"),
            ("Ctrl+S", "Save now"),
            ("Ctrl+E", "Export"),
            ("Ctrl+\\", "Show or hide the sidebar"),
            ("Ctrl+,", "Preferences"),
            ("Ctrl and +, -, 0", "Page size on screen"),
        ],
    },
];

/// Returns false once it is closed.
pub fn help(ctx: &Context, common: &Common, at: &mut usize) -> bool {
    let p = common.palette;
    let mut close = false;
    // Fits the smallest window the application allows.
    let height = (ctx.content_rect().height() - 190.0).clamp(220.0, 520.0);
    close |= dialog(ctx, "help", "Help", 640.0, |ui| {
        ui.horizontal_top(|ui| {
            ui.set_height(height);
            ui.vertical(|ui| {
                ui.set_width(150.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, topic) in TOPICS.iter().enumerate() {
                    if ui.add(entry(topic.name, *at == i, 150.0)).clicked() {
                        *at = i;
                    }
                }
            });
            ui.add_space(12.0);
            let topic = &TOPICS[*at];
            ScrollArea::vertical().id_salt(topic.name).auto_shrink(false).show(ui, |ui| {
                let margin = Margin { right: 14, ..Margin::ZERO };
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    ui.vertical(|ui| {
                        if topic.name == "Keys" {
                            for (key, does) in topic.points {
                                term(ui, &p, 130.0, key, does);
                            }
                            return;
                        }
                        for (lead, rest) in topic.points {
                            ui.label(RichText::new(*lead).font(serif(17.0)));
                            point(ui, rest);
                            ui.add_space(5.0);
                        }
                        if topic.name == "Saving" {
                            saved_in(ui, &p, common);
                        }
                    })
                });
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            close |= primary(ui, &p, "Done").clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.weak(concat!("Version ", env!("CARGO_PKG_VERSION")));
                ui.hyperlink_to(
                    "Get the latest",
                    concat!(env!("CARGO_PKG_REPOSITORY"), "/releases"),
                )
                .on_hover_text("Opens the download page in your browser");
                ui.hyperlink_to(
                    "Report a problem",
                    concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"),
                )
                .on_hover_text("Opens in your browser");
            });
        });
    });
    !close
}

fn saved_in(ui: &mut Ui, p: &Palette, common: &Common) {
    let root = &common.library.root;
    Frame::new()
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.weak("Your projects are in");
            let path = RichText::new(root.display().to_string()).font(FontId::proportional(13.0));
            ui.add(egui::Label::new(path).wrap());
            // The folder is made with the first project.
            if root.is_dir() && ui.link("Open this folder").clicked() {
                let _ = open::that_detached(root);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shortcuts shown are the elements' places in the menu.
    #[test]
    fn guides_cover_every_kind_in_menu_order() {
        let sheet: Vec<_> = ELEMENTS.iter().map(|e| e.kind).collect();
        assert_eq!(sheet, Medium::Screenplay.kinds());
        for medium in [Medium::Novel, Medium::Prose] {
            let subjects: Vec<_> = slides(medium).iter().filter_map(|s| s.subject).collect();
            assert_eq!(subjects, medium.kinds());
            for (i, (slide, kind)) in slides(medium).iter().zip(medium.kinds()).enumerate() {
                assert_eq!(slide.name, medium.name_of(*kind));
                assert!(slide.how.contains(&format!("Ctrl+{}", i + 1)), "{}", slide.name);
            }
        }
    }
}
