//! PDF, drawn from the same layout as the screen.

use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use krilla::Document as Pdf;
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};

use super::docx::rounded;
use super::has_front;
use crate::editor::Pos;
use crate::fonts::FontSet;
use crate::layout::{Config, Engine, Geometry, Layout};
use crate::model::{Document, Medium, Style};
use crate::project::Meta;

struct Fonts {
    main: Arc<FontSet>,
    faces: Vec<Font>,
    /// Steps in for characters the chosen font lacks.
    spare: FontSet,
    spare_faces: Vec<Font>,
}

impl Fonts {
    fn new(main: Arc<FontSet>) -> Result<Self> {
        let load = |set: &FontSet| -> Result<Vec<Font>> {
            set.faces
                .iter()
                .map(|f| {
                    Font::new(f.bytes.to_vec().into(), f.index)
                        .with_context(|| format!("the font {} cannot be put in a PDF", set.name))
                })
                .collect()
        };
        let spare = FontSet::book();
        Ok(Self { faces: load(&main)?, spare_faces: load(&spare)?, main, spare })
    }

    fn pick(&self, text: &str, style: Style) -> Font {
        let covers = |set: &FontSet| text.chars().all(|c| set.has_char(c, style));
        let faces = if covers(&self.main) || !covers(&self.spare) {
            &self.faces
        } else {
            &self.spare_faces
        };
        faces[style.face()].clone()
    }

    fn draw(&self, out: &mut Surface, x: f32, y: f32, size: f32, text: &str, style: Style) {
        let font = self.pick(text, style);
        out.draw_text(Point::from_xy(x, y), font, size, text, false, TextDirection::LeftToRight);
    }

    fn centred(&self, out: &mut Surface, g: &Geometry, y: f32, size: f32, text: &str) {
        let left = g.left + (g.width - g.left - g.right) / 2.0;
        let x = left - self.main.width(text, Style::PLAIN, size) / 2.0;
        self.draw(out, x, y, size, text, Style::PLAIN);
    }
}

fn ink() -> Option<Fill> {
    Some(Fill { paint: rgb::Color::new(0, 0, 0).into(), ..Fill::default() })
}

pub fn write(doc: &Document, config: &Config, meta: &Meta) -> Result<Vec<u8>> {
    let layout = Engine::default().layout(doc, config);
    let fonts = Fonts::new(config.font.clone())?;
    let g = layout.geometry;
    let settings = || PageSettings::from_wh(g.width, g.height).context("the page has no size");

    let mut pdf = Pdf::new();
    let front = usize::from(has_front(doc, meta));
    if front > 0 {
        let mut page = pdf.start_page_with(settings()?);
        let mut surface = page.surface();
        surface.set_fill(ink());
        title_page(&mut surface, &fonts, doc, config, meta, &g);
        surface.finish();
        page.finish();
    }

    for number in 0..layout.pages.len() {
        let mut page = pdf.start_page_with(settings()?);
        let mut surface = page.surface();
        surface.set_fill(ink());
        draw_page(&mut surface, &fonts, &layout, number);
        surface.finish();
        page.finish();
    }

    let mut outline = Outline::new();
    for item in doc.outline().into_iter().filter(|item| !item.title.is_empty()) {
        let caret = layout.caret(Pos::new(item.block, 0));
        let target = XyzDestination::new(caret.page + front, Point::from_xy(0.0, caret.top));
        outline.push_child(OutlineNode::new(item.title.replace('\n', " "), target));
    }
    pdf.set_outline(outline);
    let mut about = Metadata::new()
        .title(meta.display_title().to_owned())
        .language("en-ZA".to_owned())
        .creator("Stoep Writer".to_owned());
    if !meta.author.is_empty() {
        about = about.authors(vec![meta.author.clone()]);
    }
    pdf.set_metadata(about);
    pdf.finish().map_err(|e| anyhow!("could not build the PDF: {e:?}"))
}

fn draw_page(out: &mut Surface, fonts: &Fonts, layout: &Layout, number: usize) {
    let page = &layout.pages[number];
    for extra in &page.extras {
        fonts.draw(out, extra.x, extra.baseline, extra.size, &extra.text, Style::PLAIN);
    }
    for i in page.lines.clone() {
        let placed = layout.lines[i];
        let block = &layout.blocks[placed.block];
        let line = &block.lines[placed.line];
        let y = placed.top + block.baseline;
        for (n, run) in line.runs.iter().enumerate() {
            // Spaces are invisible but let people search and copy the text.
            let end = run.x + fonts.main.width(&run.text, run.style, block.size);
            let gap = line.runs.get(n + 1).is_none_or(|next| next.x > end + 0.5);
            let text = if gap { format!("{} ", run.text) } else { run.text.clone() };
            fonts.draw(out, run.x, y, block.size, &text, run.style);
        }
        for (from, to) in &line.underlines {
            let mut path = PathBuilder::new();
            let top = y + block.size * 0.12;
            if let Some(rect) = Rect::from_ltrb(*from, top, *to, top + block.size * 0.05) {
                path.push_rect(rect);
            }
            if let Some(path) = path.finish() {
                out.draw_path(&path);
            }
        }
    }
}

fn title_page(
    out: &mut Surface,
    fonts: &Fonts,
    doc: &Document,
    config: &Config,
    meta: &Meta,
    g: &Geometry,
) {
    let size = config.text_size();
    let line = size * 1.2;
    let left = |out: &mut Surface, y: f32, text: &str| {
        fonts.draw(out, g.left, y, size, text, Style::PLAIN);
    };
    let is_script = config.medium == Medium::Screenplay;
    let contact: Vec<&str> = meta.contact.lines().collect();

    if config.is_paperback() {
        fonts.centred(out, g, g.height * 0.35, size * 2.0, meta.display_title());
        fonts.centred(out, g, g.height * 0.35 + size * 4.0, size * 1.2, &meta.author);
        return;
    }
    let is_prose = config.medium == Medium::Prose;
    if is_script || is_prose {
        let first = g.height - g.bottom - line * contact.len().saturating_sub(1) as f32;
        for (i, text) in contact.iter().enumerate() {
            left(out, first + i as f32 * line, text);
        }
    } else {
        // Who to contact, and how long it is: the first things an editor
        // looks for on a manuscript.
        let mut y = g.top + size;
        if !contact.is_empty() {
            left(out, y, &meta.author);
            for text in &contact {
                y += line;
                left(out, y, text);
            }
        }
        let words = format!("About {} words", rounded(doc.word_count()));
        let x = g.width - g.right - fonts.main.width(&words, Style::PLAIN, size);
        fonts.draw(out, x, g.top + size, size, &words, Style::PLAIN);
    }
    let mut y = g.height * 0.36;
    if is_prose {
        fonts.centred(out, g, y, size * 1.8, meta.display_title());
    } else {
        fonts.centred(out, g, y, size, &meta.display_title().to_uppercase());
    }
    if !meta.author.is_empty() {
        let credit = match meta.credit.as_str() {
            "" if is_script => "Written by",
            "" => "by",
            credit => credit,
        };
        y += line * 3.0;
        fonts.centred(out, g, y, size, credit);
        y += line * 2.0;
        fonts.centred(out, g, y, size, &meta.author);
    }
}
