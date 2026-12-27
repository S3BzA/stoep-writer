//! Colours. Every theme is a sheet of paper on a desk, with ink.

use eframe::egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Theme,
    Visuals, vec2,
};
use serde::{Deserialize, Serialize};

use crate::pattern::Pattern;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    System,
    #[default]
    Light,
    Dark,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Match Windows",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LightTone {
    #[default]
    OldPaper,
    Linen,
    Mist,
    Fern,
    Sky,
    Coral,
    Blossom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DarkTone {
    #[default]
    WarmBlack,
    Charcoal,
    Midnight,
    Phthalo,
    Navy,
    Oxblood,
    Mulberry,
}

/// A choice of tone.
pub trait Tone: Copy + PartialEq + 'static {
    /// Quiet ones, warmest first.
    const NEUTRALS: [Self; 3];
    /// Green, blue, red and pink.
    const COLOURS: [Self; 4];
    fn label(self) -> &'static str;
    fn hint(self) -> &'static str;
    fn palette(self) -> Palette;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// On the desk, unless the writer wants it plain.
    pub pattern: Option<Pattern>,
    /// Behind the pages, and the background of panels.
    pub desk: Color32,
    pub page: Color32,
    pub ink: Color32,
    /// Secondary text.
    pub faint: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub hover: Color32,
    pub spelling: Color32,
    pub grammar: Color32,
}

impl Palette {
    /// The pattern on the desk: there if you look, gone when you read.
    pub fn watermark(&self) -> Color32 {
        let strength = match self.pattern {
            // So little of a night sky is drawn on.
            Some(Pattern::Stars) => 1.0,
            _ if self.dark => 0.6,
            _ => 0.75,
        };
        self.desk.lerp_to_gamma(self.line, strength)
    }
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Tone for LightTone {
    const NEUTRALS: [Self; 3] = [Self::OldPaper, Self::Linen, Self::Mist];
    const COLOURS: [Self; 4] = [Self::Fern, Self::Sky, Self::Coral, Self::Blossom];

    fn label(self) -> &'static str {
        match self {
            Self::OldPaper => "Old paper",
            Self::Linen => "Linen",
            Self::Mist => "Mist",
            Self::Fern => "Fern",
            Self::Sky => "Sky",
            Self::Coral => "Coral",
            Self::Blossom => "Blossom",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::OldPaper => "Warm",
            Self::Linen => "Neutral",
            Self::Mist => "Cool",
            Self::Fern => "Green",
            Self::Sky => "Blue",
            Self::Coral => "Red",
            Self::Blossom => "Pink",
        }
    }
    fn palette(self) -> Palette {
        match self {
            Self::OldPaper => Palette {
                dark: false,
                pattern: Some(Pattern::Stoep),
                desk: rgb(0xEFE6D0),
                page: rgb(0xFBF4E2),
                ink: rgb(0x3A3126),
                faint: rgb(0x6F6250),
                line: rgb(0xDDD0B3),
                accent: rgb(0x96542E),
                selection: rgb(0xEAD3A2),
                hover: rgb(0xE6DABD),
                spelling: rgb(0xB8442F),
                grammar: rgb(0x4F7358),
            },
            Self::Linen => Palette {
                dark: false,
                pattern: Some(Pattern::Stoep),
                desk: rgb(0xECE9E2),
                page: rgb(0xFAF8F3),
                ink: rgb(0x33302C),
                faint: rgb(0x68645C),
                line: rgb(0xD8D3C9),
                accent: rgb(0x7D5A41),
                selection: rgb(0xDFD6C4),
                hover: rgb(0xE2DDD3),
                spelling: rgb(0xB44434),
                grammar: rgb(0x4D7260),
            },
            Self::Mist => Palette {
                dark: false,
                pattern: Some(Pattern::Stoep),
                desk: rgb(0xE4EAEE),
                page: rgb(0xF6F9FB),
                ink: rgb(0x26313A),
                faint: rgb(0x566570),
                line: rgb(0xCBD6DD),
                accent: rgb(0x33658A),
                selection: rgb(0xC6DCEA),
                hover: rgb(0xD8E1E7),
                spelling: rgb(0xB23F45),
                grammar: rgb(0x3C7566),
            },
            Self::Fern => Palette {
                dark: false,
                pattern: Some(Pattern::Ferns),
                desk: rgb(0xD3E6CF),
                page: rgb(0xEDF6EA),
                ink: rgb(0x1F3324),
                faint: rgb(0x48624D),
                line: rgb(0xB7D0B4),
                accent: rgb(0x2F6B3F),
                selection: rgb(0xB5D9B3),
                hover: rgb(0xC6DDC2),
                spelling: rgb(0xB23B30),
                grammar: rgb(0x2F6690),
            },
            Self::Sky => Palette {
                dark: false,
                pattern: Some(Pattern::Clouds),
                desk: rgb(0xCFE1F4),
                page: rgb(0xEAF3FC),
                ink: rgb(0x1B2C40),
                faint: rgb(0x465E78),
                line: rgb(0xB2CBE4),
                accent: rgb(0x1F5FA3),
                selection: rgb(0xAFD1F2),
                hover: rgb(0xC1D8EE),
                spelling: rgb(0xB23A40),
                grammar: rgb(0x2F7058),
            },
            Self::Coral => Palette {
                dark: false,
                pattern: Some(Pattern::Coral),
                desk: rgb(0xF3CFC8),
                page: rgb(0xFCEAE6),
                ink: rgb(0x3F2320),
                faint: rgb(0x6F4842),
                line: rgb(0xE4B5AC),
                accent: rgb(0xA8322A),
                selection: rgb(0xF5BDB3),
                hover: rgb(0xEBC1B8),
                spelling: rgb(0xB8141C),
                grammar: rgb(0x2F6E50),
            },
            Self::Blossom => Palette {
                dark: false,
                pattern: Some(Pattern::Blossom),
                desk: rgb(0xF6D3E3),
                page: rgb(0xFDECF4),
                ink: rgb(0x3D2231),
                faint: rgb(0x704A5F),
                line: rgb(0xE8B6CD),
                accent: rgb(0xA82C6A),
                selection: rgb(0xF5BAD5),
                hover: rgb(0xEFC4D8),
                spelling: rgb(0xB3261E),
                grammar: rgb(0x2F6E5C),
            },
        }
    }
}

impl Tone for DarkTone {
    const NEUTRALS: [Self; 3] = [Self::WarmBlack, Self::Charcoal, Self::Midnight];
    const COLOURS: [Self; 4] = [Self::Phthalo, Self::Navy, Self::Oxblood, Self::Mulberry];

    fn label(self) -> &'static str {
        match self {
            Self::WarmBlack => "Warm black",
            Self::Charcoal => "Charcoal",
            Self::Midnight => "Midnight",
            Self::Phthalo => "Phthalo",
            Self::Navy => "Navy",
            Self::Oxblood => "Oxblood",
            Self::Mulberry => "Mulberry",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::WarmBlack => "Warm",
            Self::Charcoal => "Neutral",
            Self::Midnight => "Cool",
            Self::Phthalo => "Green",
            Self::Navy => "Blue",
            Self::Oxblood => "Red",
            Self::Mulberry => "Pink",
        }
    }
    fn palette(self) -> Palette {
        match self {
            Self::WarmBlack => Palette {
                dark: true,
                pattern: Some(Pattern::Stars),
                desk: rgb(0x191512),
                page: rgb(0x231E1A),
                ink: rgb(0xE4D8C7),
                faint: rgb(0xA39483),
                line: rgb(0x3A322B),
                accent: rgb(0xDB9D6A),
                selection: rgb(0x54412F),
                hover: rgb(0x302822),
                spelling: rgb(0xE2806B),
                grammar: rgb(0x8FB995),
            },
            Self::Charcoal => Palette {
                dark: true,
                pattern: Some(Pattern::Stars),
                desk: rgb(0x181818),
                page: rgb(0x222221),
                ink: rgb(0xDEDCD7),
                faint: rgb(0x9C9A95),
                line: rgb(0x383735),
                accent: rgb(0xCDAA7D),
                selection: rgb(0x4A453C),
                hover: rgb(0x2D2D2B),
                spelling: rgb(0xE07F72),
                grammar: rgb(0x8DB79B),
            },
            Self::Midnight => Palette {
                dark: true,
                pattern: Some(Pattern::Stars),
                desk: rgb(0x131920),
                page: rgb(0x1B232C),
                ink: rgb(0xD6DEE6),
                faint: rgb(0x90A0AE),
                line: rgb(0x2D3945),
                accent: rgb(0x82B4DA),
                selection: rgb(0x31485C),
                hover: rgb(0x243039),
                spelling: rgb(0xE5827F),
                grammar: rgb(0x86BBA6),
            },
            // The page is phthalo green itself.
            Self::Phthalo => Palette {
                dark: true,
                pattern: Some(Pattern::Contours),
                desk: rgb(0x0C2619),
                page: rgb(0x123524),
                ink: rgb(0xDCE9DE),
                faint: rgb(0x9AB8A3),
                line: rgb(0x24533A),
                accent: rgb(0x8FD0A0),
                selection: rgb(0x2A6244),
                hover: rgb(0x194630),
                spelling: rgb(0xF5968A),
                grammar: rgb(0x8DBFE8),
            },
            Self::Navy => Palette {
                dark: true,
                pattern: Some(Pattern::Waves),
                desk: rgb(0x0E1C39),
                page: rgb(0x14274D),
                ink: rgb(0xD8E2F3),
                faint: rgb(0x99ABCB),
                line: rgb(0x2B4372),
                accent: rgb(0x8DB8F2),
                selection: rgb(0x2D4F8A),
                hover: rgb(0x1D3463),
                spelling: rgb(0xF08A84),
                grammar: rgb(0x86C5A4),
            },
            // Mistakes are amber, since red would be lost here.
            Self::Oxblood => Palette {
                dark: true,
                pattern: Some(Pattern::Leather),
                desk: rgb(0x2C0D10),
                page: rgb(0x3D1418),
                ink: rgb(0xF2DCD8),
                faint: rgb(0xC39C97),
                line: rgb(0x64292E),
                accent: rgb(0xF0958A),
                selection: rgb(0x7A2F34),
                hover: rgb(0x512025),
                spelling: rgb(0xFFB066),
                grammar: rgb(0x9CC9A4),
            },
            Self::Mulberry => Palette {
                dark: true,
                pattern: Some(Pattern::Proteas),
                desk: rgb(0x3C1029),
                page: rgb(0x55193A),
                ink: rgb(0xF5DDE8),
                faint: rgb(0xCB9FB5),
                line: rgb(0x7D3560),
                accent: rgb(0xF49AC4),
                selection: rgb(0x94406C),
                hover: rgb(0x6B2449),
                spelling: rgb(0xFF9A80),
                grammar: rgb(0x93CDB0),
            },
        }
    }
}

/// Family for titles: the bundled book font.
pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}

/// Dresses all of egui's own widgets in the palette.
pub fn apply(ctx: &Context, p: &Palette) {
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    let radius = CornerRadius::same(6);
    v.panel_fill = p.desk;
    v.window_fill = p.page;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(10);
    let shade = if p.dark { 110 } else { 38 };
    let shadow = Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(20, 12, 4, shade),
    };
    v.window_shadow = shadow;
    v.popup_shadow = Shadow { offset: [0, 3], blur: 12, ..shadow };
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = if p.dark { p.desk } else { p.page };
    v.text_edit_bg_color =
        Some(if p.dark { p.desk } else { Color32::WHITE.lerp_to_gamma(p.page, 0.6) });
    v.faint_bg_color = p.hover;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.ink);
    v.warn_fg_color = p.accent;
    v.error_fg_color = p.spelling;
    v.weak_text_color = Some(p.faint);
    v.text_cursor.stroke = Stroke::new(1.5, p.accent);

    let w = &mut v.widgets;
    for state in
        [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open]
    {
        state.corner_radius = radius;
        state.fg_stroke = Stroke::new(1.0, p.ink);
        state.bg_stroke = Stroke::NONE;
        state.expansion = 0.0;
        state.bg_fill = p.hover;
        state.weak_bg_fill = p.hover;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    w.inactive.bg_stroke = Stroke::new(1.0, p.line);
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_fill = p.line;
    w.hovered.bg_stroke = Stroke::new(1.0, p.faint);
    w.active.weak_bg_fill = p.selection;
    w.active.bg_fill = p.selection;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.bg_stroke = Stroke::new(1.0, p.line);

    let theme = if p.dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, v);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (TextStyle::Heading, serif(24.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.window_margin = Margin::same(20);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.scroll.floating = true;
        style.interaction.selectable_labels = false;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |c: Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn every<T: Tone>() -> Vec<Palette> {
        T::NEUTRALS.into_iter().chain(T::COLOURS).map(Tone::palette).collect()
    }

    #[test]
    fn every_theme_is_comfortable_to_read() {
        for p in every::<LightTone>().into_iter().chain(every::<DarkTone>()) {
            let at_least = |least: f32, what: &str, a: Color32, b: Color32| {
                let found = contrast(a, b);
                assert!(found >= least, "{what} is {found}, not {least}: {p:?}");
            };
            at_least(9.0, "ink on the page", p.ink, p.page);
            at_least(9.0, "ink on the desk", p.ink, p.desk);
            at_least(4.5, "faint on the desk", p.faint, p.desk);
            at_least(4.5, "faint on the page", p.faint, p.page);
            at_least(4.5, "accent on the page", p.accent, p.page);
            at_least(4.0, "faint on the pattern", p.faint, p.watermark());
            at_least(4.5, "ink on a selection", p.ink, p.selection);
            at_least(4.5, "spelling on the page", p.spelling, p.page);
            at_least(4.5, "grammar on the page", p.grammar, p.page);
            let button = if p.dark { p.desk } else { Color32::WHITE };
            at_least(4.5, "a button", button, p.accent);
        }
    }

    #[test]
    fn the_dark_green_is_phthalo_green() {
        assert_eq!(DarkTone::Phthalo.palette().page, Color32::from_rgb(18, 53, 36));
    }
}
