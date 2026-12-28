//! Hands fonts to egui: the document's own, the bundled serif for titles,
//! and the system's interface font for everything else.

use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontId, FontTweak};
use stoep_core::fonts::{FaceData, FontSet};
use stoep_core::model::Style;

const PAGE_FACES: [&str; 4] = ["page-0", "page-1", "page-2", "page-3"];

/// The font for text on the page in a given style.
pub fn page_font(style: Style, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(PAGE_FACES[style.face()].into()))
}

fn data(face: FaceData) -> Arc<FontData> {
    let mut data = FontData::from_static(face.bytes);
    data.index = face.index;
    // Hinting nudges letters onto the pixel grid, which would make lines on
    // screen a different width from lines on paper.
    data.tweak = FontTweak { hinting: Some(false), ..FontTweak::default() };
    Arc::new(data)
}

pub fn install(ctx: &Context, serif: &FontSet, page: &FontSet, interface: Option<&FontSet>) {
    ctx.set_fonts(definitions(serif, page, interface));
}

/// Which font each family stands for.
pub fn definitions(
    serif: &FontSet,
    page: &FontSet,
    interface: Option<&FontSet>,
) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mut family = |name: FontFamily, key: &str, face: FaceData| {
        fonts.font_data.insert(key.to_owned(), data(face));
        let mut order = vec![key.to_owned()];
        order.extend(fallback.iter().cloned());
        fonts.families.insert(name, order);
    };
    for (key, face) in PAGE_FACES.iter().zip(page.faces) {
        family(FontFamily::Name((*key).into()), key, face);
    }
    family(FontFamily::Name("serif".into()), "serif", serif.faces[0]);
    if let Some(interface) = interface {
        family(FontFamily::Proportional, "interface", interface.faces[0]);
    }
    fonts
}
