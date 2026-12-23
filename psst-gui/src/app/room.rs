//! The light in the window. The artwork of what plays, or of the page on screen, is blurred
//! until only its light is left, and the whole window takes it: bright at the top, falling to
//! a deep tone of the same colours. It is painted once per artwork into a tiny picture, and
//! moves only while one gives way to the next. In dark mode only a glimmer of it is left.

use std::time::Instant;

use egui::{
    pos2, Color32, ColorImage, Context, Mesh, Painter, Rect, Shape, TextureHandle, TextureOptions,
};

use psst_lyrics::light::{self, lerp, smooth, NIGHT};

use super::images::THUMB;
use crate::theme::{self, Look};

/// The picture the light is painted into.
const SIZE: [usize; 2] = [96, 64];
/// Seconds one light takes to give way to the next.
const FADE: f32 = 0.75;
/// How much of the light is left in dark mode, over the window's near-black.
const GLIMMER: f32 = 0.08;
/// Seconds in which most of the light goes out or comes back.
const DUSK: f32 = 0.08;

#[derive(Default)]
pub struct Room {
    key: String,
    look: Option<Look>,
    now: Option<TextureHandle>,
    before: Option<TextureHandle>,
    since: Option<Instant>,
    /// How far the lights are out, 0..1.
    dark: f32,
}

impl Room {
    pub fn new(dark: bool) -> Self {
        Self {
            dark: if dark { 1.0 } else { 0.0 },
            ..Self::default()
        }
    }

    /// Lights the window with a picture's colours, and its own light when `thumb` has it.
    /// `key` says whose light it is; nothing happens while that stays the same.
    pub fn light(
        &mut self,
        ctx: &Context,
        key: &str,
        look: Look,
        thumb: Option<&[[u8; 3]]>,
        animate: bool,
    ) {
        if self.key == key && self.look == Some(look) {
            return;
        }
        self.key = key.to_string();
        self.look = Some(look);
        let texture = ctx.load_texture("room", compose(look, thumb), TextureOptions::LINEAR);
        self.before = self.now.replace(texture);
        self.since = (animate && self.before.is_some()).then(Instant::now);
        ctx.request_repaint();
    }

    /// Lights the window with a look of no particular picture.
    pub fn light_plain(&mut self, ctx: &Context, look: Look, animate: bool) {
        self.light(ctx, "", look, None, animate);
    }

    /// Turns the lights out or back on, over a moment or at once. True while they change.
    pub fn dim(&mut self, ctx: &Context, out: bool, animate: bool) -> bool {
        let goal = if out { 1.0 } else { 0.0 };
        if self.dark != goal {
            self.dark = match animate {
                true => dusk(self.dark, goal, ctx.input(|i| i.stable_dt)),
                false => goal,
            };
        }
        self.dark != goal
    }

    pub fn dark(&self) -> f32 {
        self.dark
    }

    /// How far the newer light has come in, 0..1.
    fn arrived(&self) -> f32 {
        let Some(since) = self.since else { return 1.0 };
        let t = (since.elapsed().as_secs_f32() / FADE).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Paints the whole window, which is [`theme::BG`] all over before.
    pub fn paint(&mut self, painter: &Painter) {
        let screen = painter.ctx().content_rect();
        self.lay(painter, screen, [1.0, 1.0], false);
        if self.since.is_some() {
            if self.arrived() >= 1.0 {
                self.since = None;
                self.before = None;
            }
            painter.ctx().request_repaint();
        }
    }

    /// Paints the light over part of the window, letting what is under it through: `alpha` at
    /// the top and at the bottom. Where a page scrolls under the title bar or the player, it
    /// dissolves into the room instead of being cut off.
    pub fn veil(&self, painter: &Painter, rect: Rect, alpha: [f32; 2]) {
        self.lay(painter, rect, alpha, true);
    }

    fn lay(&self, painter: &Painter, rect: Rect, alpha: [f32; 2], ground: bool) {
        let arrived = self.arrived();
        let lit = 1.0 - (1.0 - GLIMMER) * self.dark;
        let screen = painter.ctx().content_rect();
        let part = |i: usize| move |alpha: f32| layers(alpha, lit, arrived)[i];
        if ground && lit < 1.0 {
            painter.add(sheet(None, screen, rect, alpha, part(0)));
        }
        if let Some(before) = self.before.as_ref().filter(|_| arrived < 1.0) {
            painter.add(sheet(Some(before), screen, rect, alpha, part(1)));
        }
        if let Some(now) = &self.now {
            painter.add(sheet(Some(now), screen, rect, alpha, part(2)));
        }
    }
}

/// How thick the dark ground, the light that goes and the one that comes lie over each other,
/// so that together they hide `alpha` of what is under them, `lit` of that being light and
/// `arrived` of the light the newer one.
fn layers(alpha: f32, lit: f32, arrived: f32) -> [f32; 3] {
    let light = alpha * lit;
    let now = light * arrived;
    let over = |part: f32, above: f32| part / (1.0 - above).max(1e-4);
    [over(alpha - light, light), over(light - now, now), now]
}

/// The part of the light behind `rect`, with a fade down it, or the ground without one.
/// `thick` says how much of it to put where it should hide that much.
fn sheet(
    texture: Option<&TextureHandle>,
    screen: Rect,
    rect: Rect,
    alpha: [f32; 2],
    thick: impl Fn(f32) -> f32,
) -> Shape {
    let mut mesh = texture.map_or_else(Mesh::default, |t| Mesh::with_texture(t.id()));
    let full = if texture.is_some() { Color32::WHITE } else { theme::BG };
    let uv = |x: f32, y: f32| {
        if texture.is_none() {
            return egui::epaint::WHITE_UV;
        }
        pos2(
            (x - screen.left()) / screen.width().max(1.0),
            (y - screen.top()) / screen.height().max(1.0),
        )
    };
    // Straight ramps show their ends; an eased one in a few steps does not.
    let steps = if alpha[0] == alpha[1] { 1 } else { 6 };
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let eased = t * t * (3.0 - 2.0 * t);
        let a = thick(alpha[0] + (alpha[1] - alpha[0]) * eased);
        let color = full.gamma_multiply(a.clamp(0.0, 1.0));
        let y = rect.top() + rect.height() * t;
        for x in [rect.left(), rect.right()] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: pos2(x, y),
                uv: uv(x, y),
                color,
            });
        }
        if i > 0 {
            let k = i as u32 * 2;
            mesh.indices.extend([k - 2, k - 1, k, k - 1, k + 1, k]);
        }
    }
    Shape::mesh(mesh)
}

/// A colour at lightness `l`, with `strength` of its colour left and its hue as it is in that
/// little light.
fn shade(color: Color32, l: f32, strength: f32) -> Color32 {
    let [_, chroma, hue] = theme::to_oklch(color);
    theme::oklch(l, chroma * strength, light::dim_hue(hue, smooth(0.16, 0.5, l)))
}

/// The two ends of a small tile in a picture's colour, a little lighter when pointed at.
pub fn tile(look: Look, hover: f32) -> [Color32; 2] {
    let up = 0.05 * hover;
    ends(
        look,
        || [shade(look.accent, 0.46 + up, 0.8), shade(look.accent, 0.31 + up, 0.62)],
        || [shade(look.accent, 0.27 + up, 0.24), shade(look.accent, 0.215 + up, 0.12)],
    )
}

/// The two ends of the one large tile on a page, in both of a picture's colours.
pub fn poster(look: Look, hover: f32) -> [Color32; 2] {
    let up = 0.03 * hover;
    ends(
        look,
        || [shade(look.accent, 0.5 + up, 0.85), shade(look.second, 0.27 + up, 0.7)],
        || [shade(look.accent, 0.31 + up, 0.4), shade(look.second, 0.2 + up, 0.2)],
    )
}

/// `lit`, `dark`, or on the way from one to the other.
fn ends(
    look: Look,
    lit: impl Fn() -> [Color32; 2],
    dark: impl Fn() -> [Color32; 2],
) -> [Color32; 2] {
    if look.dark <= 0.0 {
        lit()
    } else if look.dark >= 1.0 {
        dark()
    } else {
        let ([a, b], [c, d]) = (lit(), dark());
        [theme::mix(a, c, look.dark), theme::mix(b, d, look.dark)]
    }
}

/// The light: a night in the look's shadow colour, with lamps outside the window in the look's
/// two colours. The picture's own light and dark bend their shapes.
fn compose(look: Look, thumb: Option<&[[u8; 3]]>) -> ColorImage {
    let n = THUMB;
    let field: Vec<f32> = match thumb.filter(|t| t.len() == n * n) {
        Some(pixels) => {
            let mut field: Vec<f32> = pixels
                .iter()
                .map(|p| light::to_oklab(p.map(|v| v as f32 / 255.0))[0])
                .collect();
            for radius in [3, 3, 2] {
                field = blur(&field, n, radius);
            }
            let mean = field.iter().sum::<f32>() / field.len() as f32;
            field.iter().map(|l| ((l - mean) * 2.4).clamp(-1.0, 1.0)).collect()
        }
        None => vec![0.0; n * n],
    };

    let throws = look.light();
    let [night_chroma, night_hue] = throws.night();
    let lamps = throws.lamps();
    let turn = night_hue.to_radians();
    let [w, h] = SIZE;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let bend = sample(&field, n, 0.05 + u * 0.9, 0.05 + v * 0.9);
            // Slow swells, so the light is not made of circles.
            let (pu, pv) = (
                u + 0.045 * (v * 5.3 + turn).sin() + 0.02 * (v * 11.0 + u * 5.0).sin(),
                v + 0.05 * (u * 4.4 + turn * 1.7).sin() + 0.02 * (u * 9.0 - v * 4.0).cos(),
            );
            let night = lerp(NIGHT[0], NIGHT[1], smooth(0.0, 0.8, v));
            let mut bright = night;
            let (mut a, mut b, mut sum) = (0.0, 0.0, 0.0);
            let mut add = |weight: f32, chroma: f32, hue: f32| {
                let (sin, cos) = hue.to_radians().sin_cos();
                a += weight * chroma * cos;
                b += weight * chroma * sin;
                sum += weight;
            };
            add(0.012, night_chroma, night_hue);
            for lamp in &lamps {
                let (dx, dy) = ((pu - lamp.at[0]) / lamp.wide[0], (pv - lamp.at[1]) / lamp.wide[1]);
                let lit = lamp.strength * (1.0 + 0.22 * bend) * (-(dx * dx + dy * dy)).exp();
                bright += (lamp.light - night) * lit;
                // The stronger lamp keeps its colour: an even mix of two is mud.
                let [chroma, hue] = lamp.color(lit, night_chroma);
                add(lit * lit, chroma, hue);
            }
            let (a, b) = (a / sum, b / sum);
            let rgb = light::shown(bright.min(0.49), a.hypot(b), b.atan2(a).to_degrees());
            // Rounded with a little noise, or the long dark slopes would show their steps.
            let noise = grain(x, y);
            let to = |v: f32| (v * 255.0 + noise).clamp(0.0, 255.0) as u8;
            pixels.push(Color32::from_rgb(to(rgb[0]), to(rgb[1]), to(rgb[2])));
        }
    }
    ColorImage::new(SIZE, pixels)
}

fn grain(x: usize, y: usize) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    n ^= n >> 12;
    (n & 0xFFFF) as f32 / 65536.0
}

/// A box blur both ways, the edges carried outward.
fn blur(field: &[f32], n: usize, radius: usize) -> Vec<f32> {
    let pass = |from: &[f32], across: bool| -> Vec<f32> {
        let at = |i: usize, j: usize| if across { from[j * n + i] } else { from[i * n + j] };
        let mut out = vec![0.0; n * n];
        for j in 0..n {
            for i in 0..n {
                let sum: f32 = (0..=2 * radius)
                    .map(|d| at((i + d).saturating_sub(radius).min(n - 1), j))
                    .sum();
                out[if across { j * n + i } else { i * n + j }] = sum / (2 * radius + 1) as f32;
            }
        }
        out
    };
    pass(&pass(field, true), false)
}

fn sample(field: &[f32], n: usize, u: f32, v: f32) -> f32 {
    let (x, y) = (u * (n - 1) as f32, v * (n - 1) as f32);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(n - 1), (y0 + 1).min(n - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let top = lerp(field[y0 * n + x0], field[y0 * n + x1], fx);
    let bottom = lerp(field[y1 * n + x0], field[y1 * n + x1], fx);
    lerp(top, bottom, fy)
}

/// How far out the lights are `dt` seconds after `now`: quick at first, then gently. A frame
/// that took long, as the very first one of the lyrics does, counts as a short one, so that
/// the change is seen however slow it is to begin.
fn dusk(now: f32, goal: f32, dt: f32) -> f32 {
    let left = (goal - now) * (-dt.clamp(1.0 / 120.0, 1.0 / 30.0) / DUSK).exp();
    if left.abs() < 0.004 {
        goal
    } else {
        goal - left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(c: Color32) -> f32 {
        theme::to_oklch(c)[0]
    }

    /// White text has to read anywhere, whatever the cover.
    #[test]
    fn never_too_bright_for_white_text() {
        for pixel in [[255u8; 3], [255, 240, 60], [0, 0, 0], [30, 255, 90], [255, 60, 200]] {
            let thumb = vec![pixel; THUMB * THUMB];
            let image = compose(Look::of(&thumb), Some(&thumb));
            for p in image.pixels() {
                assert!(luma(*p) < 0.52, "{pixel:?} gave {p:?}");
            }
            let last = image.pixels()[SIZE[0] * SIZE[1] - 1];
            assert!(luma(last) < luma(image.pixels()[0]) + 0.01, "darker at the foot");
        }
    }

    /// However much of the dark, of the light that goes and of the one that comes there is,
    /// what lies under them shows by exactly as much as was asked for.
    #[test]
    fn layers_add_up() {
        for alpha in [0.0, 0.3, 0.99, 1.0] {
            for lit in [GLIMMER, 0.5, 1.0] {
                for arrived in [0.0, 0.4, 1.0] {
                    let [ground, before, now] = layers(alpha, lit, arrived);
                    // Laid over each other: each hides that much of all that came before.
                    let mut shows = [1.0, 0.0, 0.0, 0.0];
                    for (i, thick) in [(1, ground), (2, before), (3, now)] {
                        assert!((0.0..=1.001).contains(&thick), "{thick}");
                        shows = shows.map(|s| s * (1.0 - thick));
                        shows[i] = thick;
                    }
                    let light = alpha * lit;
                    let want = [
                        1.0 - alpha,
                        alpha - light,
                        light * (1.0 - arrived),
                        light * arrived,
                    ];
                    for (got, want) in shows.iter().zip(want) {
                        assert!((got - want).abs() < 2e-3, "{alpha} {lit} {arrived}: {shows:?}");
                    }
                }
            }
        }
    }

    /// The lights go out and come back within half a second and stay so, and a stalled frame
    /// does not skip the change.
    #[test]
    fn lights_fade() {
        for (from, goal) in [(0.0, 1.0), (1.0, 0.0), (0.6, 1.0)] {
            let mut dark = from;
            let mut frames = 0;
            while dark != goal {
                let next = dusk(dark, goal, 1.0 / 60.0);
                assert!((goal - next).abs() < (goal - dark).abs(), "{dark} to {next}");
                dark = next;
                frames += 1;
            }
            assert!((15..=30).contains(&frames), "{frames} frames");
            assert_eq!(dusk(goal, goal, 1.0 / 60.0), goal);
        }
        assert!(dusk(1.0, 0.0, 0.4) > 0.6, "one slow frame is not the whole change");
    }

    /// Dark mode is dark, whatever the cover: no large thing is bright or strongly coloured.
    #[test]
    fn dark_mode_is_dark() {
        for pixel in [[255u8, 240, 60], [30, 255, 90], [255, 60, 200], [250, 250, 250]] {
            let thumb = vec![pixel; THUMB * THUMB];
            let lit = Look::of(&thumb);
            let dark = lit.dimmed(1.0);
            for (large, most) in [
                (dark.panel, 0.23),
                (dark.deep, 0.16),
                (tile(dark, 0.0)[0], 0.28),
                (tile(dark, 1.0)[0], 0.33),
                (poster(dark, 1.0)[0], 0.35),
            ] {
                let [l, c, _] = theme::to_oklch(large);
                assert!(l < most && c < 0.12, "{pixel:?}: {large:?} is {l} {c}");
            }
            // The room, as it comes out over the window's own near-black.
            for p in compose(lit, Some(&thumb)).pixels() {
                let shown = theme::mix(theme::BG, *p, GLIMMER);
                assert!(luma(shown) < 0.22, "{pixel:?}: {shown:?}");
            }
            // What is small keeps its colour.
            assert_eq!(dark.accent, lit.accent);
            // And with the lights on nothing is any different.
            assert_eq!(lit.dimmed(0.0), lit);
        }
    }

    #[test]
    fn a_black_cover_still_lights_the_room() {
        let mut thumb = vec![[4u8, 4, 5]; THUMB * THUMB];
        for p in thumb.iter_mut().take(40) {
            *p = [40, 90, 240];
        }
        let image = compose(Look::of(&thumb), Some(&thumb));
        let [_, chroma, _] = theme::to_oklch(image.pixels()[6 * SIZE[0] + 12]);
        assert!(chroma > 0.05, "{chroma}");
    }
}
