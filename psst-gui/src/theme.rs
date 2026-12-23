//! Colors, type and spacing. The window is a dark room lit by the artwork of what plays, or of
//! the page on screen: surfaces are thin white glass over it, so they take its colour, and the
//! accent is the artwork's own.

use std::sync::Arc;

use egui::{
    epaint::text::{FontData, FontDefinitions},
    style::{Selection, WidgetVisuals, Widgets},
    Color32, CornerRadius, FontFamily, FontId, Stroke, Style, Visuals,
};
use psst_lyrics::light::{self, Light};

const fn glass(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

/// Ink on light fills, the window before anything is drawn, and its pages in dark mode.
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0A, 0x0C);
/// Menus and the player in dark mode.
const PANEL: Color32 = Color32::from_rgb(0x19, 0x18, 0x1B);
pub const SURFACE: Color32 = glass(9);
pub const SURFACE_HI: Color32 = glass(19);
pub const SURFACE_TOP: Color32 = glass(34);
pub const HAIRLINE: Color32 = glass(18);
pub const BORDER: Color32 = glass(34);
pub const TEXT: Color32 = Color32::from_rgb(0xF8, 0xF5, 0xF0);
/// Seven tenths of [`TEXT`], letting the room through.
pub const TEXT_DIM: Color32 = Color32::from_rgba_premultiplied(174, 172, 168, 179);
pub const TEXT_FAINT: Color32 = Color32::from_rgba_premultiplied(117, 115, 113, 120);
pub const DANGER: Color32 = Color32::from_rgb(0xF0, 0x52, 0x56);
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);
pub const OK: Color32 = Color32::from_rgb(0x6F, 0xC2, 0x8B);

/// The accent when the artwork gives none (and the fixed choices in Settings).
pub const EMBER: Color32 = Color32::from_rgb(0xF0, 0x64, 0x3C);
pub const LAGOON: Color32 = Color32::from_rgb(0x3F, 0xB6, 0xC4);
pub const MOSS: Color32 = Color32::from_rgb(0x8F, 0xB8, 0x5A);
pub const IRIS: Color32 = Color32::from_rgb(0x8C, 0x7C, 0xF0);
pub const BONE: Color32 = Color32::from_rgb(0xE6, 0xDD, 0xC9);

pub const TITLE_BAR: f32 = 52.0;
/// The player: its own height, and how far it floats from the window's edges.
pub const DOCK: f32 = 84.0;
pub const DOCK_GAP: f32 = 12.0;
pub const PAGE_PAD: f32 = 40.0;
pub const RADIUS: u8 = 8;

pub const FAMILY_MEDIUM: &str = "medium";
pub const FAMILY_SEMIBOLD: &str = "semibold";
pub const FAMILY_DISPLAY: &str = "display";
pub const FAMILY_POSTER: &str = "poster";

/// What a picture gives the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Its strongest colour, made to read on the dark.
    pub accent: Color32,
    /// Another colour in it, or a neighbour of the first.
    pub second: Color32,
    /// Menus and the player: opaque, the accent almost out.
    pub panel: Color32,
    /// What the room falls off to.
    pub deep: Color32,
    /// How far the lights are out, 0..1: see [`Look::dimmed`].
    pub dark: f32,
}

/// With no picture to go by: ember over a violet night.
impl Default for Look {
    fn default() -> Self {
        Self {
            accent: EMBER,
            second: oklch(0.62, 0.21, 338.0),
            panel: oklch(0.24, 0.055, 312.0),
            deep: oklch(0.15, 0.045, 300.0),
            dark: 0.0,
        }
    }
}

impl Look {
    /// A look made around one colour.
    pub fn around(accent: Color32) -> Self {
        let [_, c, h] = to_oklch(accent);
        let second = if c < 0.05 { oklch(0.78, c, h) } else { oklch(0.76, c * 0.85, light::neighbour(h)) };
        Self::with(accent, second)
    }

    fn with(accent: Color32, second: Color32) -> Self {
        let [_, c, h] = to_oklch(accent);
        Self {
            accent,
            second,
            panel: oklch(0.24, (c * 0.34).min(0.052), light::dim_hue(h, 0.2)),
            deep: oklch(0.15, (c * 0.26).min(0.04), light::dim_hue(h, 0.0)),
            dark: 0.0,
        }
    }

    /// The look of a picture.
    pub fn of(pixels: &[[u8; 3]]) -> Self {
        match light::telling(pixels) {
            Some([a, b]) => Self::with(oklch(a[0], a[1], a[2]), oklch(b[0], b[1], b[2])),
            // Black and white: bone and silver in a room with hardly any colour.
            None => Self {
                accent: BONE,
                second: oklch(0.76, 0.012, 250.0),
                panel: oklch(0.235, 0.008, 275.0),
                deep: oklch(0.145, 0.01, 275.0),
                dark: 0.0,
            },
        }
    }

    /// The look in dark mode, `dark` of the way there: what is large turns near-black, and
    /// the colours stay with what is small.
    pub fn dimmed(self, dark: f32) -> Self {
        Self {
            panel: mix(self.panel, PANEL, dark),
            deep: mix(self.deep, BG, dark),
            dark,
            ..self
        }
    }

    /// The light a cover throws on the wall behind it.
    pub fn glow(&self, strength: f32) -> Color32 {
        self.accent.gamma_multiply(strength * (1.0 - 0.5 * self.dark))
    }

    /// The light it throws, for the lyrics.
    pub fn light(&self) -> Light {
        Light {
            accent: unit(self.accent),
            second: unit(self.second),
            deep: unit(self.deep),
        }
    }
}

/// sRGB, 0..1.
fn unit(c: Color32) -> [f32; 3] {
    [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0)
}

/// Lightness, chroma and hue in degrees: distances here are what the eye sees.
pub fn to_oklch(c: Color32) -> [f32; 3] {
    light::to_lch(unit(c))
}

/// The nearest colour a screen can show, giving up chroma rather than hue or lightness.
pub fn oklch(l: f32, c: f32, h: f32) -> Color32 {
    let [r, g, b] = light::shown(l, c, h).map(|v| (v * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_MEDIUM.into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_DISPLAY.into()))
}

/// The big narrow face of titles and numerals, set in capitals.
pub fn poster(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FAMILY_POSTER.into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        "Inter-Regular",
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    );
    add(
        "Inter-Medium",
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
    );
    add(
        "Inter-SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    );
    add("InterDisplay-Bold", psst_lyrics::DISPLAY_FACE);
    add("SofiaSansExtraCondensed-Black", psst_lyrics::POSTER_FACE);
    let fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &str| {
        let mut list = vec![first.to_owned()];
        list.extend(fallbacks.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain("Inter-Regular"));
    fonts.families.insert(
        FontFamily::Name(FAMILY_MEDIUM.into()),
        chain("Inter-Medium"),
    );
    fonts.families.insert(
        FontFamily::Name(FAMILY_SEMIBOLD.into()),
        chain("Inter-SemiBold"),
    );
    fonts.families.insert(
        FontFamily::Name(FAMILY_DISPLAY.into()),
        chain("InterDisplay-Bold"),
    );
    let mut poster = vec!["SofiaSansExtraCondensed-Black".to_owned()];
    poster.extend(chain("InterDisplay-Bold"));
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_POSTER.into()), poster);
    ctx.set_fonts(fonts);
    // Titles in other scripts are drawn with the system's own faces, found when needed.
    ctx.add_font_provider(Arc::new(crate::scripts::find));
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_global_style(style(Look::default()));
}

pub fn style(look: Look) -> Style {
    let mut style = Style::default();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(28.0, 28.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 8.0,
        floating_width: 3.0,
        floating_allocated_width: 0.0,
        dormant_background_opacity: 0.0,
        dormant_handle_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        active_handle_opacity: 0.5,
        interact_handle_opacity: 0.8,
        ..egui::style::ScrollStyle::floating()
    };
    style.text_styles = [
        (egui::TextStyle::Small, body(11.5)),
        (egui::TextStyle::Body, body(13.5)),
        (egui::TextStyle::Button, medium(13.0)),
        (egui::TextStyle::Heading, display(28.0)),
        (egui::TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();
    style.animation_time = 0.14;
    style.visuals = visuals(look);
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.45;
    style.url_in_tooltip = false;
    style
}

fn visuals(look: Look) -> Visuals {
    let accent = look.accent;
    let radius = CornerRadius::same(RADIUS);
    let quiet = |bg: Color32, fg: Color32| WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::NONE,
        corner_radius: radius,
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    };
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = None;
    v.widgets = Widgets {
        noninteractive: WidgetVisuals {
            bg_stroke: Stroke::new(1.0, HAIRLINE),
            ..quiet(SURFACE, TEXT_DIM)
        },
        inactive: quiet(SURFACE_HI, TEXT),
        hovered: quiet(SURFACE_TOP, TEXT),
        active: quiet(BORDER, TEXT),
        open: quiet(SURFACE_TOP, TEXT),
    };
    v.selection = Selection {
        bg_fill: accent.gamma_multiply(0.35),
        stroke: Stroke::new(1.0, accent),
    };
    v.hyperlink_color = accent;
    v.faint_bg_color = SURFACE;
    v.extreme_bg_color = Color32::from_black_alpha(90);
    v.window_fill = look.panel;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    v.menu_corner_radius = CornerRadius::same(10);
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    v.panel_fill = look.deep;
    v.text_cursor.stroke = Stroke::new(1.5, accent);
    v.grid.striped = false;
    v.table.striped = false;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v
}

/// Mixes `a` toward `b` by `t` (0..1), in sRGB, which is what the eye reads on screen. Glass
/// mixes as glass.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        ch(a.r(), b.r()),
        ch(a.g(), b.g()),
        ch(a.b(), b.b()),
        ch(a.a(), b.a()),
    )
}

/// `color` let through at `alpha`, 0..1.
pub fn fade(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha.clamp(0.0, 1.0))
}

/// Black or white, whichever reads better on `bg`.
pub fn on(bg: Color32) -> Color32 {
    let lum = 0.2126 * bg.r() as f32 + 0.7152 * bg.g() as f32 + 0.0722 * bg.b() as f32;
    if lum > 150.0 {
        Color32::from_rgb(0x10, 0x10, 0x11)
    } else {
        TEXT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_comes_back() {
        for c in [EMBER, LAGOON, MOSS, IRIS, BONE, TEXT] {
            let [l, ch, h] = to_oklch(c);
            let back = oklch(l, ch, h);
            for (a, b) in [(c.r(), back.r()), (c.g(), back.g()), (c.b(), back.b())] {
                assert!(a.abs_diff(b) <= 2, "{c:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn a_picture_gives_its_vivid_colours() {
        // Mostly black, a field of blue, a patch of orange.
        let mut pixels = vec![[8u8, 8, 10]; 400];
        pixels.extend(vec![[30u8, 60, 220]; 120]);
        pixels.extend(vec![[240u8, 130, 20]; 50]);
        let look = Look::of(&pixels);
        let [l, _, h] = to_oklch(look.accent);
        assert!((240.0..290.0).contains(&h), "the blue leads: {h}");
        assert!(l >= 0.68, "and reads on the dark: {l}");
        let [_, _, h] = to_oklch(look.second);
        assert!((40.0..80.0).contains(&h), "the orange follows: {h}");
    }

    #[test]
    fn a_grey_picture_gives_bone() {
        let pixels: Vec<[u8; 3]> = (0..200).map(|i| [i as u8; 3]).collect();
        assert_eq!(Look::of(&pixels).accent, BONE);
    }

    #[test]
    fn glass_mixes_as_glass() {
        let half = mix(SURFACE, SURFACE_TOP, 0.5);
        assert_eq!(half.r(), half.a(), "still white, only thicker");
    }
}
