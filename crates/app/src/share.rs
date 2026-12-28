//! Turns a poem, a few lines of a book, or the words it uses most into a
//! picture to post online.

use std::sync::Arc;

use eframe::egui::epaint::text::{FontDefinitions, Fonts, LayoutJob, TextFormat};
use eframe::egui::epaint::{
    PathShape, RectShape, Shadow, TessellationOptions, Tessellator, TextShape,
};
use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, Galley, Mesh, Rect, Role, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, Visuals, WidgetInfo, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use stoep_core::files::{safe_name, write_atomic};
use stoep_core::model::{Block, BlockKind, Ch, Medium, Style, count_words, plain};

use crate::app::Common;
use crate::pattern;
use crate::picture::Picture;
use crate::stats::Cloud;
use crate::stats::cloud;
use crate::stats::words::{word_box, word_ink};
use crate::theme::{DarkTone, LightTone, Palette, Tone};
use crate::typefaces::page_font;
use crate::widgets::{choices, dialog, field, primary, quiet};

/// Every picture is this wide, as the sites for sharing them ask.
const WIDTH: usize = 1080;
/// The largest and smallest letters. Smaller ones cannot be read on a phone.
const LARGEST: f32 = 64.0;
const SMALLEST: f32 = 28.0;
/// From the edge of the paper to the words.
const PADDING: f32 = 84.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Size {
    Square,
    #[default]
    Portrait,
    Story,
}

impl Size {
    const ALL: [(Self, &str); 3] =
        [(Self::Square, "Square"), (Self::Portrait, "Portrait"), (Self::Story, "Story")];

    fn height(self) -> usize {
        match self {
            Self::Square => WIDTH,
            Self::Portrait => 1350,
            Self::Story => 1920,
        }
    }

    /// What stays free beside and above the paper. Phones put buttons over
    /// the top and bottom of a story.
    fn margin(self) -> Vec2 {
        if self == Self::Story { vec2(64.0, 250.0) } else { vec2(64.0, 64.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colour {
    Light(LightTone),
    Dark(DarkTone),
}

impl Colour {
    fn all() -> impl Iterator<Item = Self> {
        let light = LightTone::NEUTRALS.into_iter().chain(LightTone::COLOURS).map(Self::Light);
        light.chain(DarkTone::NEUTRALS.into_iter().chain(DarkTone::COLOURS).map(Self::Dark))
    }

    fn label(self) -> &'static str {
        match self {
            Self::Light(tone) => tone.label(),
            Self::Dark(tone) => tone.label(),
        }
    }

    fn palette(self) -> Palette {
        match self {
            Self::Light(tone) => tone.palette(),
            Self::Dark(tone) => tone.palette(),
        }
    }
}

/// How the last picture looked, for the next one to start from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub size: Size,
    /// A sheet of paper on the pattern that goes with the colour. Otherwise
    /// plain colour with a thin line around it.
    pub pattern: bool,
    /// Until one is chosen, that of the application.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<Colour>,
}

impl Default for Look {
    fn default() -> Self {
        Self { size: Size::default(), pattern: true, colour: None }
    }
}

/// Everything that decides what a picture looks like.
#[derive(Clone, Debug, PartialEq)]
struct Card {
    size: Size,
    pattern: bool,
    colour: Colour,
    centred: bool,
    title: String,
    name: String,
}

impl Card {
    fn new(title: &str, name: &str, centred: bool, common: &Common) -> Self {
        let settings = &common.settings;
        let of_the_application = if common.palette.dark {
            Colour::Dark(settings.dark)
        } else {
            Colour::Light(settings.light)
        };
        let look = settings.share;
        Self {
            size: look.size,
            pattern: look.pattern,
            colour: look.colour.unwrap_or(of_the_application),
            centred,
            title: title.trim().to_owned(),
            name: name.trim().to_owned(),
        }
    }
}

/// A paragraph as it appears in a picture.
struct Part {
    chars: Vec<Ch>,
    align: Align,
    /// Compared with the rest of the text.
    scale: f32,
    /// The space above it, in lines.
    gap: f32,
}

pub struct Share {
    blocks: Vec<Block>,
    /// A word cloud instead of the blocks.
    cloud: Option<Cloud>,
    medium: Medium,
    card: Card,
    /// The writer has chosen a colour.
    picked: bool,
    definitions: FontDefinitions,
    fonts: Fonts,
    /// The picture last made, and from what. `None` if the words do not fit.
    made: Option<(Card, Option<Picture>)>,
    preview: Option<([usize; 2], TextureHandle)>,
}

impl Share {
    /// Returns `None` if there are no words to share.
    pub fn new(
        mut blocks: Vec<Block>,
        medium: Medium,
        title: &str,
        name: &str,
        definitions: FontDefinitions,
        common: &Common,
    ) -> Option<Self> {
        let blank = |b: &Block| b.is_blank() && b.kind != BlockKind::SceneBreak;
        blocks.truncate(blocks.iter().rposition(|b| !blank(b))? + 1);
        blocks.drain(..blocks.iter().position(|b| !blank(b))?);
        let words: usize = blocks.iter().map(|b| count_words(b.chars())).sum();
        if words == 0 {
            return None;
        }
        // A short quote looks best in the middle. A poem is left as its
        // writer set it.
        let centred = medium == Medium::Novel && blocks.len() == 1 && words <= 45;
        let card = Card::new(title, name, centred, common);
        Some(Self::with(blocks, None, medium, card, definitions))
    }

    /// A picture of the words a book uses most.
    pub fn of_book(
        cloud: Cloud,
        title: &str,
        name: &str,
        definitions: FontDefinitions,
        common: &Common,
    ) -> Self {
        let card = Card::new(title, name, true, common);
        Self::with(Vec::new(), Some(cloud), Medium::Novel, card, definitions)
    }

    fn with(
        blocks: Vec<Block>,
        cloud: Option<Cloud>,
        medium: Medium,
        card: Card,
        definitions: FontDefinitions,
    ) -> Self {
        Self {
            blocks,
            cloud,
            medium,
            card,
            picked: false,
            fonts: fonts(&definitions),
            definitions,
            made: None,
            preview: None,
        }
    }

    fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        let usual = if self.card.centred { Align::Center } else { Align::LEFT };
        let mut before: Option<BlockKind> = None;
        for block in &self.blocks {
            let mut chars = block.display_chars();
            while chars.last().is_some_and(|ch| ch.c.is_whitespace()) {
                chars.pop();
            }
            // In prose, spaces at the start are part of the poem.
            if self.medium != Medium::Prose || self.card.centred {
                let start = chars.iter().take_while(|ch| ch.c.is_whitespace()).count();
                chars.drain(..start);
            }
            let kind = block.kind;
            let align = match kind {
                BlockKind::Character
                | BlockKind::Parenthetical
                | BlockKind::Dialogue
                | BlockKind::Centred
                | BlockKind::SceneBreak => Align::Center,
                BlockKind::Transition | BlockKind::RightAligned => Align::RIGHT,
                BlockKind::Chapter if self.medium == Medium::Novel => Align::Center,
                _ => usual,
            };
            let mut scale = 1.0;
            match kind {
                BlockKind::Chapter => scale = 1.3,
                BlockKind::Section => {
                    chars.iter_mut().for_each(|ch| ch.style = ch.style.with(Style::ITALIC));
                }
                BlockKind::SceneBreak => chars = plain("* * *"),
                BlockKind::Parenthetical => {
                    chars.splice(0..0, plain("("));
                    chars.extend(plain(")"));
                }
                _ => {}
            }
            let after_heading = matches!(before, Some(BlockKind::Chapter | BlockKind::Section));
            let gap = match (before, self.medium) {
                (None, _) => 0.0,
                (_, Medium::Prose) if after_heading => 0.4,
                // Its empty lines are there already.
                (_, Medium::Prose) => 0.0,
                (_, Medium::Screenplay) if kind.is_speech() => 0.0,
                _ => 0.6,
            };
            before = Some(kind);
            parts.push(Part { chars, align, scale, gap });
        }
        parts
    }

    /// Sets the words in letters of this size: each part with its place from
    /// the top, the height of it all, and whether a line had to be broken.
    fn set(&mut self, parts: &[Part], size: f32, width: f32, ink: Color32) -> Words {
        let mut words = Words::default();
        for part in parts {
            let size = size * part.scale;
            let height = (size * 1.42).round();
            let mut job = LayoutJob { halign: part.align, ..LayoutJob::default() };
            job.wrap.max_width = width;
            for run in part.chars.chunk_by(|a, b| a.style == b.style) {
                let text: String = run.iter().map(|ch| ch.c).collect();
                job.append(&text, 0.0, format(run[0].style, size, height, ink));
            }
            words.height += (part.gap * height).round();
            let lines = part.chars.iter().filter(|ch| ch.c == '\n').count() + 1;
            if part.chars.is_empty() {
                // A gap between verses, a little less than a line.
                words.height += (height * 0.8).round();
                continue;
            }
            let galley = self.fonts.with_pixels_per_point(1.0).layout_job(job);
            words.broken |= galley.rows.len() > lines;
            let top = words.height;
            words.height += galley.size().y;
            words.parts.push((top, part.align, galley));
        }
        words
    }

    /// Scatters the words of a cloud as large as they fit, with the figures
    /// below them.
    fn scatter(&mut self, cloud: &Cloud, room: Vec2, p: &Palette) -> Words {
        const FIGURES: f32 = 26.0;
        let mut words = Words::default();
        let line = |text: &str, size: f32, ink: Color32| {
            LayoutJob::single_section(text.to_owned(), format(Style::PLAIN, size, size * 1.4, ink))
        };
        let mut figures = line(&cloud.figures, FIGURES, p.faint);
        figures.halign = Align::Center;
        figures.wrap.max_width = room.x;
        let figures = self.fonts.with_pixels_per_point(1.0).layout_job(figures);
        let high = room.y - figures.size().y - 48.0;
        let counts: Vec<usize> = cloud.words.iter().map(|(_, n)| *n).collect();
        for scale in (4..=22).rev().map(|n| n as f32 / 10.0) {
            let mut galleys = Vec::new();
            for (rank, ((word, _), size)) in
                cloud.words.iter().zip(cloud::sizes(&counts, scale)).enumerate()
            {
                let job = line(word, size.round(), word_ink(rank, p));
                galleys.push(self.fonts.with_pixels_per_point(1.0).layout_job(job));
            }
            let boxes: Vec<Vec2> = galleys.iter().map(|g| word_box(g.size())).collect();
            let places = cloud::place(&boxes, room.x, (high / room.x).clamp(cloud::FLAT, 1.2));
            let all = cloud::bounds(&places);
            let is_whole = places.iter().all(Option::is_some);
            // The smallest has to do, even if a very long word is left out.
            if (all.height() > high || !is_whole) && scale > 0.4 {
                continue;
            }
            let down = vec2(0.0, -all.top());
            words.scattered = places
                .into_iter()
                .zip(galleys)
                .filter_map(|(place, galley)| {
                    let corner = place?.center().to_vec2() - galley.size() / 2.0 + down;
                    Some((corner.round(), galley))
                })
                .collect();
            words.height = all.height().round() + 48.0;
            break;
        }
        words.parts.push((words.height, Align::Center, figures.clone()));
        words.height += figures.size().y;
        words
    }

    /// Draws the picture. `None` if the words do not fit.
    fn draw(&mut self) -> Option<Picture> {
        // Letters of many sizes have been tried. Start with a clean sheet.
        if self.fonts.font_atlas_fill_ratio() > 0.3 {
            self.fonts = fonts(&self.definitions);
        }
        let card = self.card.clone();
        let p = card.colour.palette();
        let whole = vec2(WIDTH as f32, card.size.height() as f32);
        let margin = card.size.margin();
        let room = whole - 2.0 * (margin + Vec2::splat(PADDING));

        // Who wrote it, below a short line.
        let mut credit = Vec::new();
        let mut credit_height = 0.0;
        for (text, style, size, ink) in
            [(&card.title, Style::ITALIC, 36.0, p.ink), (&card.name, Style::PLAIN, 28.0, p.faint)]
        {
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            if credit.is_empty() {
                credit_height += 92.0;
            }
            let mut job = LayoutJob::single_section(
                text.to_owned(),
                format(style, size, (size * 1.4_f32).round(), ink),
            );
            job.halign = if card.centred { Align::Center } else { Align::LEFT };
            job.wrap.max_width = room.x;
            let galley = self.fonts.with_pixels_per_point(1.0).layout_job(job);
            credit.push((credit_height, galley.clone()));
            credit_height += galley.size().y;
        }

        // The largest letters that fit. Breaking the lines of a poem is only
        // better than having to squint at it.
        let parts = self.parts();
        let is_verse = self.medium == Medium::Prose;
        // Scripts are full of short lines, which large letters would break.
        let largest = if self.medium == Medium::Screenplay { 44.0 } else { LARGEST };
        let sizes = ((SMALLEST as u32)..=(largest as u32)).rev().step_by(4).map(|s| s as f32);
        let mut words = None;
        for size in sizes.take_while(|_| self.cloud.is_none()).collect::<Vec<_>>() {
            let tried = self.set(&parts, size, room.x, p.ink);
            if tried.height + credit_height > room.y {
                continue;
            }
            let good = !(is_verse && tried.broken);
            if good || words.is_none() {
                words = Some(tried);
            }
            if good {
                break;
            }
        }
        if let Some(cloud) = self.cloud.clone() {
            let room = vec2(room.x, room.y - credit_height);
            words = Some(self.scatter(&cloud, room, &p));
        }
        let words = words?;

        // Text on the left still sits in the middle of the paper as a whole.
        let widths = words.parts.iter().map(|(_, _, g)| g.size().x);
        let mut column =
            widths.chain(credit.iter().map(|(_, g)| g.size().x)).fold(0.0_f32, f32::max);
        if words.parts.iter().any(|(_, align, _)| *align == Align::RIGHT) {
            column = column.max(room.x * 0.8);
        }
        let column = column.min(room.x).round();
        let left = ((whole.x - column) / 2.0).round();
        let place = |align: Align| match align {
            Align::Min => left,
            Align::Center => (whole.x / 2.0).round(),
            Align::Max => left + column,
        };

        // Paper as tall as the words need, but never just a strip.
        let content = words.height + credit_height;
        let most = whole.y - 2.0 * margin.y;
        let tall = (content + 2.0 * PADDING).clamp((most * 0.6).min(whole.x), most).round();
        let paper = Rect::from_center_size(
            (whole / 2.0).to_pos2(),
            vec2(whole.x - 2.0 * margin.x, if card.pattern { tall } else { most }),
        );
        let top = ((whole.y - content) / 2.0).round();

        let mut picture =
            Picture::new([WIDTH, card.size.height()], if card.pattern { p.desk } else { p.page });
        let mut shapes = Vec::new();
        let corner = CornerRadius::same(10);
        if card.pattern {
            if let Some(tile) = pattern::tile(&p, 2.0) {
                picture.repeat(&tile);
            }
            let shade = Color32::from_rgba_unmultiplied(20, 12, 4, if p.dark { 120 } else { 45 });
            let shadow = Shadow { offset: [0, 10], blur: 44, spread: 0, color: shade };
            shapes.push(shadow.as_shape(paper, corner).into());
            shapes.push(RectShape::filled(paper, corner, p.page).into());
        } else {
            // Inside the picture on every shape of screen.
            let line = Rect::from_min_size(pos2(0.0, 0.0), whole).shrink(44.0);
            let stroke = Stroke::new(2.0, p.line);
            shapes.push(RectShape::stroke(line, corner, stroke, StrokeKind::Inside).into());
        }
        let mut text = |galley: Arc<Galley>, x: f32, y: f32| {
            shapes.push(Shape::Text(TextShape::new(pos2(x, y), galley, p.ink)));
        };
        for (corner, galley) in words.scattered {
            text(galley, (whole.x / 2.0).round() + corner.x, top + corner.y);
        }
        for (down, align, galley) in words.parts {
            text(galley, place(align), top + down);
        }
        let credit_align = if card.centred { Align::Center } else { Align::Min };
        let has_credit = !credit.is_empty();
        for (down, galley) in credit {
            text(galley, place(credit_align), top + words.height + down);
        }
        if has_credit {
            let y = top + words.height + 56.0;
            let start = place(credit_align) - if card.centred { 32.0 } else { 0.0 };
            let line = vec![pos2(start, y), pos2(start + 64.0, y)];
            shapes.push(PathShape::line(line, Stroke::new(3.0, p.accent)).into());
        }

        let letters = self.fonts.texture_atlas();
        let options = TessellationOptions::default();
        let mut tessellator = Tessellator::new(1.0, options, letters.resolution(), Vec::new());
        let mut mesh = Mesh::default();
        for shape in shapes {
            tessellator.tessellate_shape(shape, &mut mesh);
        }
        picture.paint(&mesh, Vec2::splat(1.0), Some(letters.image()));
        Some(picture)
    }

    /// The picture as it is now, made only when something has changed.
    fn picture(&mut self) -> Option<&Picture> {
        if self.made.as_ref().is_none_or(|(card, _)| *card != self.card) {
            let picture = self.draw();
            self.made = Some((self.card.clone(), picture));
            self.preview = None;
        }
        self.made.as_ref().and_then(|(_, picture)| picture.as_ref())
    }

    /// Returns false once it is closed.
    pub fn show(&mut self, ctx: &Context, common: &mut Common) -> bool {
        let window = ctx.content_rect().size();
        let width = (window.x - 80.0).min(780.0);
        let height = (window.y - 170.0).clamp(240.0, 560.0);
        let (mut save, mut copy, mut close) = (false, false, false);
        close |= dialog(ctx, "share", "Share as a picture", width, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                self.show_preview(ui, vec2(width - 344.0, height));
                ui.vertical(|ui| {
                    ui.set_width(306.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // The buttons stay in view in a small window.
                    let room = height - 44.0;
                    egui::ScrollArea::vertical().max_height(room).show(ui, |ui| self.options(ui));
                    ui.add_space(12.0);
                    let fits = self.picture().is_some();
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(fits, |ui| {
                            save = primary(ui, &common.palette, "Save picture…").clicked();
                            copy = ui.button("Copy").clicked();
                        });
                        close |= quiet(ui, "Cancel").clicked();
                    });
                });
            });
        });
        common.settings.share = Look {
            size: self.card.size,
            pattern: self.card.pattern,
            // Goes on following the application until another is chosen.
            colour: if self.picked { Some(self.card.colour) } else { common.settings.share.colour },
        };
        if copy && let Some(picture) = self.picture() {
            ctx.copy_image(picture.image());
            common.say("Copied. Paste it wherever you like.");
            close = true;
        }
        if save {
            close |= self.save(common);
        }
        !close
    }

    fn save(&mut self, common: &mut Common) -> bool {
        let name = [&self.card.title, "Stoep Writer"].into_iter().find(|n| !n.trim().is_empty());
        let path = rfd::FileDialog::new()
            .set_file_name(format!("{}.png", safe_name(name.unwrap_or_default())))
            .add_filter("Picture", &["png"])
            .save_file();
        let (Some(path), Some(picture)) = (path, self.picture()) else { return false };
        match picture.png().and_then(|png| write_atomic(&path, &png)) {
            Ok(()) => {
                let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                common.say_file(format!("Saved {file}"), path);
                true
            }
            Err(e) => {
                common.fail(format!("Could not save it: {e:#}"));
                false
            }
        }
    }

    fn show_preview(&mut self, ui: &mut Ui, room: Vec2) {
        let whole = vec2(WIDTH as f32, self.card.size.height() as f32);
        let size = whole * (room / whole).min_elem();
        let (rect, response) = ui.allocate_exact_size(room, Sense::hover());
        let pixels = ui.ctx().pixels_per_point();
        if self.picture().is_none() {
            let note = "That is too much for one picture. Choose fewer words, or a taller shape.";
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(24.0)));
            inside.centered_and_justified(|ui| ui.label(note));
            return;
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The picture"));
        let wanted = [size.x, size.y].map(|side| (side * pixels).round() as usize);
        if self.preview.as_ref().is_none_or(|(size, _)| *size != wanted)
            && let Some(picture) = self.picture()
        {
            let image = picture.shrunk(wanted).image();
            let texture = ui.ctx().load_texture("share", image, TextureOptions::LINEAR);
            self.preview = Some((wanted, texture));
        }
        if let Some((_, texture)) = &self.preview {
            let rect = Rect::from_center_size(rect.center(), size);
            let min = (rect.min.to_vec2() * pixels).round() / pixels;
            let rect = Rect::from_min_size(min.to_pos2(), size);
            let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(texture.id(), rect, all, Color32::WHITE);
            let line = Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
            ui.painter().rect_stroke(rect, 0.0, line, StrokeKind::Outside);
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        ui.weak("Shape");
        ui.horizontal(|ui| choices(ui, &mut self.card.size, &Size::ALL));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.weak("Colour");
            ui.label(self.card.colour.label());
        });
        egui::Grid::new("colours").spacing(vec2(8.0, 8.0)).show(ui, |ui| {
            for (i, colour) in Colour::all().enumerate() {
                if i == 7 {
                    ui.end_row();
                }
                if swatch(ui, colour, self.card.colour == colour) {
                    self.card.colour = colour;
                    self.picked = true;
                }
            }
        });
        ui.add_space(6.0);
        ui.weak("Background");
        ui.horizontal(|ui| {
            choices(ui, &mut self.card.pattern, &[(true, "Pattern"), (false, "Solid colour")]);
        });
        ui.add_space(6.0);
        if self.cloud.is_none() {
            ui.weak("Text");
            ui.horizontal(|ui| {
                let as_written =
                    if self.medium == Medium::Novel { "On the left" } else { "As written" };
                choices(ui, &mut self.card.centred, &[(false, as_written), (true, "Centred")]);
            });
            ui.add_space(6.0);
        }
        field(ui, "Title", &mut self.card.title, "Not shown");
        field(ui, "Written by", &mut self.card.name, "Not shown");
    }
}

/// The words of a picture, ready to be drawn.
#[derive(Default)]
struct Words {
    parts: Vec<(f32, Align, Arc<Galley>)>,
    /// Those of a cloud, each at its place from the middle of the top.
    scattered: Vec<(Vec2, Arc<Galley>)>,
    height: f32,
    broken: bool,
}

fn fonts(definitions: &FontDefinitions) -> Fonts {
    let options = Visuals::light().text_options;
    Fonts::new(egui::epaint::TextOptions { max_texture_side: 4096, ..options }, definitions.clone())
}

fn format(style: Style, size: f32, height: f32, ink: Color32) -> TextFormat {
    let underline = if style.has(Style::UNDERLINE) {
        Stroke::new((size / 18.0).max(1.0).round(), ink)
    } else {
        Stroke::NONE
    };
    let font_id = page_font(style, size);
    TextFormat {
        font_id,
        color: ink,
        underline,
        line_height: Some(height),
        ..TextFormat::default()
    }
}

/// A small round sample of a colour. Returns true when it is chosen.
fn swatch(ui: &mut Ui, colour: Colour, on: bool) -> bool {
    let p = colour.palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, colour.label()));
    let accent = ui.visuals().hyperlink_color;
    let (middle, painter) = (rect.center(), ui.painter());
    if on || response.has_focus() {
        painter.circle_stroke(middle, 15.0, Stroke::new(2.0, accent));
    }
    painter.circle(middle, 11.5, p.page, Stroke::new(1.0, p.faint));
    painter.circle_filled(middle, 4.0, p.accent);
    response.on_hover_text(colour.label()).clicked()
}

#[cfg(test)]
mod tests {
    use stoep_core::fonts::FontSet;
    use stoep_core::markdown;

    use super::*;
    use crate::app::{App, Places};

    fn share(text: &str, medium: Medium, title: &str, name: &str) -> Option<Share> {
        let home = tempfile::tempdir().unwrap();
        let app = App::new(Places::inside(home.path().to_owned()));
        let blocks = match medium {
            Medium::Prose => markdown::read_prose(text).blocks,
            Medium::Novel => markdown::read(text).blocks,
            Medium::Screenplay => stoep_core::fountain::read(text).blocks,
        };
        let font = FontSet::default_for(medium);
        let definitions = crate::typefaces::definitions(&font, &font, None);
        Share::new(blocks, medium, title, name, definitions, app.common())
    }

    const POEM: &str = "# Midlands, January\nAll afternoon the mist  \npractises being mountains.\n\n\u{2003}\u{2003}Then rain,  \nand the road is gone.\n\nSomebody’s radio, far off.  \nThe frogs begin their long meeting,  \nand nobody moves to adjourn it.\n";
    const SCENE: &str = "INT. KITCHEN - NIGHT\n\nA match flares. THANDI lights a candle stuck in a jam jar.\n\nTHANDI\nThat’s the third time today.\n\nSIPHO (O.S.)\n(from under the table)\nI found the torch.\n\nTHANDI\nDoes it work?\n";
    const QUOTE: &str = "The clock above the stove was still eleven minutes slow. Nobody had ever fixed it. Nobody had ever needed to.\n";
    const PAGE: &str = "The wind came over the koppies before the rain did, and Thandi knew *better than anyone* what it carried. She set the kettle on the stove, moved the chairs in from the stoep, and waited.\n\n“You came,” she said, when the bakkie’s door finally closed.\n\nHe stood at the gate with his hat in his hands, as though the four years between them were a dog that might still bite. Behind him the road ran straight and white to the edge of the world.\n";

    #[test]
    fn pictures_of_every_kind() {
        let light = Colour::Light;
        let dark = Colour::Dark;
        let all = [
            (
                "poem",
                POEM,
                Medium::Prose,
                "",
                "Naledi Botha",
                Size::Portrait,
                true,
                dark(DarkTone::Phthalo),
            ),
            (
                "quote",
                QUOTE,
                Medium::Novel,
                "The Long Dry",
                "Naledi Botha",
                Size::Square,
                true,
                light(LightTone::OldPaper),
            ),
            (
                "page",
                PAGE,
                Medium::Novel,
                "The Long Dry",
                "Naledi Botha",
                Size::Portrait,
                false,
                light(LightTone::Coral),
            ),
            (
                "scene",
                SCENE,
                Medium::Screenplay,
                "Load Shedding",
                "Naledi Botha",
                Size::Story,
                true,
                dark(DarkTone::WarmBlack),
            ),
            (
                "story",
                QUOTE,
                Medium::Novel,
                "The Long Dry",
                "",
                Size::Story,
                true,
                light(LightTone::Sky),
            ),
            (
                "bare",
                "Then rain,  \nand the road is gone.\n",
                Medium::Prose,
                "",
                "",
                Size::Square,
                false,
                dark(DarkTone::Mulberry),
            ),
        ];
        for (file, text, medium, title, name, size, pattern, colour) in all {
            let mut share = share(text, medium, title, name).expect("there are words");
            (share.card.size, share.card.pattern, share.card.colour) = (size, pattern, colour);
            let picture = share.picture().expect("it fits").clone();
            assert_eq!(picture.size, [WIDTH, size.height()]);
            // The paper is there, and enough ink for the words.
            let p = colour.palette();
            let share_of = |colour: Color32| {
                let found = picture.pixels.iter().filter(|pixel| **pixel == colour).count();
                found as f32 / picture.pixels.len() as f32
            };
            assert!(share_of(p.page) > 0.25, "{file}: {}", share_of(p.page));
            assert!(share_of(p.ink) > 0.002, "{file}: {}", share_of(p.ink));
            let png = picture.png().unwrap();
            let again = image::load_from_memory(&png).unwrap().to_rgb8();
            assert_eq!(again.dimensions(), (WIDTH as u32, size.height() as u32));
            if let Some(folder) = std::env::var_os("STOEP_SHOTS") {
                std::fs::write(
                    std::path::Path::new(&folder).join(format!("share-{file}.png")),
                    png,
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn a_word_cloud_fills_every_shape() {
        let words = "river Thandi bridge rain road turned Pieter windmill radio stoep looked time \
                     farmhouse summer water stones coffee winter chairs veld koppies orchard bees \
                     lantern thunder paraffin oranges letter cupboard gate dogs sky heron";
        let words: Vec<(String, usize)> =
            words.split(' ').enumerate().map(|(i, w)| (w.to_owned(), 200 / (i + 1) + 3)).collect();
        let figures = "26 903 words  ·  16 chapters  ·  1 h 53 min to read".to_owned();
        let home = tempfile::tempdir().unwrap();
        let app = App::new(Places::inside(home.path().to_owned()));
        for (size, few) in [
            (Size::Square, false),
            (Size::Portrait, false),
            (Size::Story, false),
            (Size::Portrait, true),
        ] {
            let mut words = words.clone();
            words.truncate(if few { 5 } else { words.len() });
            let count = words.len();
            let font = FontSet::default_for(Medium::Novel);
            let definitions = crate::typefaces::definitions(&font, &font, None);
            let cloud = Cloud { words, figures: figures.clone() };
            let (title, name) = ("The Long Dry", "Naledi Botha");
            let mut share = Share::of_book(cloud.clone(), title, name, definitions, app.common());
            share.card.size = size;
            let p = share.card.colour.palette();
            let set = share.scatter(&cloud, vec2(700.0, 600.0), &p);
            assert_eq!(set.scattered.len(), count, "every word is there");
            assert!(set.height <= 600.0, "{}", set.height);
            let png = share.picture().expect("it fits").png().unwrap();
            if let Some(folder) = std::env::var_os("STOEP_SHOTS") {
                let file = format!("share-cloud-{size:?}-{count}.png");
                std::fs::write(std::path::Path::new(&folder).join(file), png).unwrap();
            }
        }
    }

    #[test]
    fn too_many_words_are_refused_rather_than_cut_off() {
        let mut much = share(&PAGE.repeat(6), Medium::Novel, "", "").unwrap();
        assert!(much.picture().is_none());
        much.card.size = Size::Story;
        assert!(much.picture().is_none());
        for nothing in ["", "\n\n", "* * *\n"] {
            assert!(share(nothing, Medium::Novel, "Title", "Name").is_none(), "{nothing:?}");
        }
    }

    #[test]
    fn directions_in_a_script_keep_their_brackets() {
        let scene = share(SCENE, Medium::Screenplay, "", "").unwrap();
        let text = |p: &Part| p.chars.iter().map(|ch| ch.c).collect::<String>();
        assert!(scene.parts().iter().any(|p| text(p) == "(from under the table)"));
    }

    #[test]
    fn poems_keep_their_lines() {
        let mut poem = share(POEM, Medium::Prose, "", "").unwrap();
        let parts = poem.parts();
        assert_eq!(parts[0].scale, 1.3);
        assert!(parts.iter().any(|p| p.chars.starts_with(&plain("\u{2003}\u{2003}Then"))));
        assert!(poem.set(&parts, LARGEST, 748.0, Color32::BLACK).broken);
        assert!(poem.picture().is_some());
    }
}
