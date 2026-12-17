//! Colors, type and spacing. One near-black canvas, warm off-white text and a single accent
//! that comes from the artwork, used only where something can be acted on.

use std::sync::Arc;

use egui::{
    epaint::text::{FontData, FontDefinitions},
    style::{Selection, WidgetVisuals, Widgets},
    Color32, CornerRadius, FontFamily, FontId, Stroke, Style, Visuals,
};

pub const BG: Color32 = Color32::from_rgb(0x0C, 0x0C, 0x0D);
pub const SURFACE: Color32 = Color32::from_rgb(0x14, 0x14, 0x16);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1F);
pub const SURFACE_TOP: Color32 = Color32::from_rgb(0x24, 0x24, 0x28);
pub const HAIRLINE: Color32 = Color32::from_rgb(0x22, 0x22, 0x25);
pub const BORDER: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x30);
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF0, 0xEB);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xA6, 0xA3, 0x9D);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x6F, 0x6C, 0x67);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);
pub const OK: Color32 = Color32::from_rgb(0x6F, 0xC2, 0x8B);

/// The accent when the artwork gives none (and the fixed choices in Settings).
pub const EMBER: Color32 = Color32::from_rgb(0xE8, 0x5D, 0x3A);
pub const LAGOON: Color32 = Color32::from_rgb(0x3F, 0xB6, 0xC4);
pub const MOSS: Color32 = Color32::from_rgb(0x8F, 0xB8, 0x5A);
pub const IRIS: Color32 = Color32::from_rgb(0x8C, 0x7C, 0xF0);
pub const BONE: Color32 = Color32::from_rgb(0xE6, 0xDD, 0xC9);

pub const TITLE_BAR: f32 = 46.0;
pub const PLAYER_BAR: f32 = 80.0;
pub const PAGE_PAD: f32 = 36.0;
pub const RADIUS: u8 = 6;

pub const FAMILY_MEDIUM: &str = "medium";
pub const FAMILY_SEMIBOLD: &str = "semibold";
pub const FAMILY_DISPLAY: &str = "display";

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
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_global_style(style(EMBER));
}

pub fn style(accent: Color32) -> Style {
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
    style.animation_time = 0.12;
    style.visuals = visuals(accent);
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.45;
    style.url_in_tooltip = false;
    style
}

fn visuals(accent: Color32) -> Visuals {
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
    v.extreme_bg_color = Color32::from_rgb(0x09, 0x09, 0x0A);
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(150),
    };
    v.menu_corner_radius = CornerRadius::same(8);
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    v.panel_fill = BG;
    v.text_cursor.stroke = Stroke::new(1.5, accent);
    v.grid.striped = false;
    v.table.striped = false;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v
}

/// Mixes `a` toward `b` by `t` (0..1), in sRGB, which is what the eye reads on screen.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        ch(a.r(), b.r()),
        ch(a.g(), b.g()),
        ch(a.b(), b.b()),
        ch(a.a(), b.a()),
    )
}

/// Makes an artwork color usable as the accent: vivid enough and readable on the canvas.
pub fn accent_from(rgb: [f32; 3]) -> Color32 {
    let [r, g, b] = rgb.map(|c| c.clamp(0.0, 1.0));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 0.06 {
        // Black-and-white artwork: a warm bone instead of grey.
        return BONE;
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4);
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    let s = s.clamp(0.45, 0.85);
    let l = l.clamp(0.56, 0.68);
    hsl(h, s, l)
}

pub fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    let to = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(to(r), to(g), to(b))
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
