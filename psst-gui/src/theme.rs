//! Colors, type and spacing. The window is a dark room lit by the artwork of what plays, or of
//! the page on screen: surfaces are thin white glass over it, so they take its colour, and the
//! accent is the artwork's own.

use std::sync::Arc;

use egui::{
    epaint::text::{FontData, FontDefinitions},
    style::{Selection, WidgetVisuals, Widgets},
    Color32, CornerRadius, FontFamily, FontId, Stroke, Style, Visuals,
};

const fn glass(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

/// Ink on light fills, and the window before anything is drawn.
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0A, 0x0C);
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
}

/// With no picture to go by: ember over a violet night.
impl Default for Look {
    fn default() -> Self {
        Self {
            accent: EMBER,
            second: oklch(0.62, 0.21, 338.0),
            panel: oklch(0.24, 0.055, 312.0),
            deep: oklch(0.15, 0.045, 300.0),
        }
    }
}

impl Look {
    /// A look made around one colour.
    pub fn around(accent: Color32) -> Self {
        let [_, c, h] = to_oklch(accent);
        let second = if c < 0.05 { oklch(0.78, c, h) } else { oklch(0.76, c * 0.85, h + 40.0) };
        Self::with(accent, second)
    }

    fn with(accent: Color32, second: Color32) -> Self {
        let [_, c, h] = to_oklch(accent);
        Self {
            accent,
            second,
            panel: oklch(0.24, (c * 0.34).min(0.052), dim_hue(h, 0.2)),
            deep: oklch(0.15, (c * 0.26).min(0.04), dim_hue(h, 0.0)),
        }
    }

    /// The telling colours of a picture: the hue most of its vivid parts share, and the next
    /// one that is really different.
    pub fn of(pixels: &[[u8; 3]]) -> Self {
        const BINS: usize = 36;
        let mut bins = [0.0f32; BINS];
        let points: Vec<[f32; 4]> = pixels
            .iter()
            .map(|&[r, g, b]| {
                let [l, c, h] = to_oklch(Color32::from_rgb(r, g, b));
                // A dark or a washed-out patch says little about the colour of the whole.
                let weight = (c - 0.016).max(0.0) * (l / 0.4).min(1.0);
                [l, c, h, weight]
            })
            .collect();
        for [_, _, h, w] in &points {
            bins[(h / 360.0 * BINS as f32) as usize % BINS] += w;
        }
        let around = |i: usize| -> f32 {
            [1.0, 2.0, 3.0, 2.0, 1.0]
                .iter()
                .enumerate()
                .map(|(k, w)| bins[(i + BINS + k - 2) % BINS] * w)
                .sum()
        };
        let total: f32 = points.iter().map(|p| p[3]).sum();
        if points.is_empty() || total / (points.len() as f32) < 0.0032 {
            // Black and white: bone and silver in a room with hardly any colour.
            return Self {
                accent: BONE,
                second: oklch(0.76, 0.012, 250.0),
                panel: oklch(0.235, 0.008, 275.0),
                deep: oklch(0.145, 0.01, 275.0),
            };
        }
        let first = (0..BINS).max_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(0);
        let apart = |i: usize| {
            let d = (i as i32 - first as i32).unsigned_abs() as usize;
            d.min(BINS - d)
        };
        let second = (0..BINS)
            .filter(|&i| apart(i) >= 5)
            .max_by(|a, b| around(*a).total_cmp(&around(*b)))
            .filter(|&i| around(i) > around(first) * 0.14);
        // The mean of a hue's own pixels, vivid ones first, brought to a readable lightness.
        let pick = |bin: usize| {
            let middle = (bin as f32 + 0.5) / BINS as f32 * 360.0;
            let (mut l, mut c, mut dh, mut sum) = (0.0, 0.0, 0.0, 0.0);
            for [pl, pc, ph, w] in &points {
                let d = (ph - middle + 540.0).rem_euclid(360.0) - 180.0;
                if d.abs() <= 25.0 {
                    let w = w * pc;
                    l += pl * w;
                    c += pc * w;
                    dh += d * w;
                    sum += w;
                }
            }
            let sum = sum.max(1e-6);
            (l / sum, c / sum, middle + dh / sum)
        };
        let vivid = |(l, c, h): (f32, f32, f32)| {
            oklch(l.clamp(0.7, 0.82), (c * 1.25).clamp(0.115, 0.205), h)
        };
        let a = pick(first);
        let accent = vivid(a);
        let second = match second {
            Some(bin) => vivid(pick(bin)),
            None => oklch(0.77, (a.1 * 0.9).clamp(0.07, 0.16), a.2 + 34.0),
        };
        Self::with(accent, second)
    }
}

/// Lightness, chroma and hue in degrees: distances here are what the eye sees.
pub fn to_oklch(c: Color32) -> [f32; 3] {
    let [l, a, b] = to_oklab([c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0));
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    [l, a.hypot(b), h]
}

/// The nearest colour a screen can show, giving up chroma rather than hue or lightness.
pub fn oklch(l: f32, c: f32, h: f32) -> Color32 {
    let [r, g, b] = shown(l, c, h).map(|v| (v * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// The same in sRGB, 0..1.
pub fn shown(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let at = |c: f32| from_oklab([l, c * cos, c * sin]);
    let fits = |rgb: [f32; 3]| rgb.iter().all(|v| (-0.002..=1.002).contains(v));
    let mut c = c;
    if !fits(at(c)) {
        // Closes in on the edge: whole steps down would show as rings in a slow slope.
        let mut low = 0.0;
        for _ in 0..12 {
            let middle = (low + c) * 0.5;
            if fits(at(middle)) {
                low = middle;
            } else {
                c = middle;
            }
        }
        c = low;
    }
    at(c).map(|v| v.clamp(0.0, 1.0))
}

/// The hue a colour has when little light falls on it, `lit` 0..1. Dim orange is only brown and
/// dim lime only olive, so its light goes the way daylight does: yellows through amber and red
/// to plum, greens through sea to night, blues to violet.
pub fn dim_hue(h: f32, lit: f32) -> f32 {
    // A hue, what it is in good light, and what it is as the light goes.
    const WARM: [[f32; 3]; 8] = [
        [-70.0, -70.0, -78.0],
        [-40.0, -40.0, -74.0],
        [-10.0, -10.0, -62.0],
        [25.0, 25.0, -40.0],
        [50.0, 44.0, -32.0],
        [70.0, 52.0, -28.0],
        [92.0, 64.0, -24.0],
        [110.0, 74.0, -20.0],
    ];
    const COLD: [[f32; 3]; 7] = [
        [110.0, 134.0, 184.0],
        [130.0, 142.0, 200.0],
        [150.0, 154.0, 214.0],
        [190.0, 192.0, 246.0],
        [230.0, 232.0, 264.0],
        [262.0, 262.0, 283.0],
        [290.0, 290.0, 282.0],
    ];
    let h = (h + 70.0).rem_euclid(360.0) - 70.0;
    let table: &[[f32; 3]] = if h < 110.0 { &WARM } else { &COLD };
    let i = table.partition_point(|row| row[0] <= h).clamp(1, table.len() - 1);
    let (a, b) = (table[i - 1], table[i]);
    let t = ((h - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
    let at = |k: usize| a[k] + (b[k] - a[k]) * t;
    at(2) + (at(1) - at(2)) * lit.clamp(0.0, 1.0)
}

/// sRGB, 0..1, to OKLab.
pub fn to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab to sRGB, which may fall outside 0..1.
pub fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(|v| {
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    })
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
    add(
        "InterDisplay-Bold",
        include_bytes!("../../psst-lyrics/assets/fonts/InterDisplay-Bold.ttf"),
    );
    add(
        "SofiaSansExtraCondensed-Black",
        include_bytes!("../assets/fonts/SofiaSansExtraCondensed-Black.ttf"),
    );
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
