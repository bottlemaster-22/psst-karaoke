//! The light in the window. The artwork of what plays, or of the page on screen, is blurred
//! until only its light is left, and the whole window takes it: bright at the top, falling to
//! a deep tone of the same colours. It is painted once per artwork into a tiny picture, and
//! moves only while one gives way to the next.

use std::time::Instant;

use egui::{
    pos2, Color32, ColorImage, Context, Mesh, Painter, Rect, Shape, TextureHandle, TextureOptions,
};

use super::images::THUMB;
use crate::theme::{self, Look};

/// The picture the light is painted into.
const SIZE: [usize; 2] = [96, 64];
/// Seconds one light takes to give way to the next.
const FADE: f32 = 0.75;

#[derive(Default)]
pub struct Room {
    key: String,
    look: Option<Look>,
    now: Option<TextureHandle>,
    before: Option<TextureHandle>,
    since: Option<Instant>,
}

impl Room {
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

    /// How far the newer light has come in, 0..1.
    fn arrived(&self) -> f32 {
        let Some(since) = self.since else { return 1.0 };
        let t = (since.elapsed().as_secs_f32() / FADE).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Paints the whole window.
    pub fn paint(&mut self, painter: &Painter) {
        let screen = painter.ctx().content_rect();
        self.veil(painter, screen, [1.0, 1.0]);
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
        let arrived = self.arrived();
        if let Some(before) = self.before.as_ref().filter(|_| arrived < 1.0) {
            painter.add(sheet(before, painter.ctx().content_rect(), rect, alpha));
        }
        if let Some(now) = &self.now {
            painter.add(sheet(
                now,
                painter.ctx().content_rect(),
                rect,
                alpha.map(|a| a * arrived),
            ));
        }
    }
}

/// The part of the light behind `rect`, with a fade down it.
fn sheet(texture: &TextureHandle, screen: Rect, rect: Rect, alpha: [f32; 2]) -> Shape {
    let mut mesh = Mesh::with_texture(texture.id());
    let uv = |x: f32, y: f32| {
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
        let a = alpha[0] + (alpha[1] - alpha[0]) * eased;
        let color = Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0).round() as u8);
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
pub fn shade(color: Color32, l: f32, strength: f32) -> Color32 {
    let [_, chroma, hue] = theme::to_oklch(color);
    theme::oklch(l, chroma * strength, theme::dim_hue(hue, smooth(0.16, 0.5, l)))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The light: a night in the look's shadow colour, with lamps outside the window in the look's
/// two colours. Two hang above it and two are low, so that the foot of the page is not a hole.
/// The picture's own light and dark bend their shapes.
fn compose(look: Look, thumb: Option<&[[u8; 3]]>) -> ColorImage {
    let n = THUMB;
    let field: Vec<f32> = match thumb.filter(|t| t.len() == n * n) {
        Some(pixels) => {
            let mut field: Vec<f32> = pixels
                .iter()
                .map(|p| theme::to_oklab(p.map(|v| v as f32 / 255.0))[0])
                .collect();
            for radius in [3, 3, 2] {
                field = blur(&field, n, radius);
            }
            let mean = field.iter().sum::<f32>() / field.len() as f32;
            field.iter().map(|l| ((l - mean) * 2.4).clamp(-1.0, 1.0)).collect()
        }
        None => vec![0.0; n * n],
    };

    let [_, _, night_hue] = theme::to_oklch(look.deep);
    let night_chroma = theme::to_oklch(look.deep)[1];
    // A grey picture gets a darker room with a paler light: grey at half light is only dull.
    let lamp = |color: Color32, light: f32| {
        let [_, c, h] = theme::to_oklch(color);
        let full = smooth(0.02, 0.1, c);
        (lerp(light * 0.72, light, full), c * lerp(0.25, 1.0, full), h)
    };
    let (first, second) = (look.accent, look.second);
    let lamps = [
        (lamp(first, 0.49), [0.08, -0.16], [0.60, 0.74], 1.0),
        (lamp(second, 0.46), [1.02, -0.14], [0.44, 0.66], 0.95),
        (lamp(second, 0.38), [1.06, 1.12], [0.50, 0.42], 0.80),
        (lamp(first, 0.33), [-0.06, 1.16], [0.36, 0.32], 0.70),
    ];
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
            let night = lerp(0.175, 0.125, smooth(0.0, 0.8, v));
            let mut light = night;
            let (mut a, mut b, mut sum) = (0.0, 0.0, 0.0);
            let mut add = |weight: f32, chroma: f32, hue: f32| {
                let (sin, cos) = hue.to_radians().sin_cos();
                a += weight * chroma * cos;
                b += weight * chroma * sin;
                sum += weight;
            };
            add(0.012, night_chroma, night_hue);
            for ((peak, chroma, hue), at, wide, strength) in lamps {
                let (dx, dy) = ((pu - at[0]) / wide[0], (pv - at[1]) / wide[1]);
                let lit = strength * (1.0 + 0.22 * bend) * (-(dx * dx + dy * dy)).exp();
                light += (peak - night) * lit;
                // The stronger lamp keeps its colour: an even mix of two is mud.
                add(
                    lit * lit,
                    lerp(night_chroma, chroma * 0.92, lit.powf(0.6)),
                    theme::dim_hue(hue, lit.powf(0.8)),
                );
            }
            let (a, b) = (a / sum, b / sum);
            let light = light.min(0.49);
            let rgb = theme::shown(light, a.hypot(b), b.atan2(a).to_degrees());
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
