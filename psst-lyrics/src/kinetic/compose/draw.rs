//! The pieces every layout is made of: boxes, shapes, pictures and letters, and what a word's
//! own effect does to its letters.

use super::*;

/// How a picture is treated.
#[derive(Clone, Copy, Debug)]
pub(super) struct Treat {
    /// Brightness, 1 as it is.
    pub bright: f32,
    pub alpha: f32,
    /// Dark and light tones, and how far the picture goes toward them.
    pub duo: Option<([f32; 3], [f32; 3], f32)>,
    /// Dot size in pixels and how much of it.
    pub halftone: Option<(f32, f32)>,
    /// Hard black and white, like a photocopy.
    pub xerox: f32,
    /// Steps of tone, 0 for smooth.
    pub posterize: f32,
    /// Pixel cell in screen pixels, 0 for none.
    pub pixel: f32,
    /// Mip levels of blur.
    pub blur: f32,
}

impl Treat {
    pub fn plain(bright: f32) -> Self {
        Self {
            bright,
            alpha: 1.0,
            duo: None,
            halftone: None,
            xerox: 0.0,
            posterize: 0.0,
            pixel: 0.0,
            blur: 0.0,
        }
    }

    pub fn duo(mut self, dark: [f32; 3], light: [f32; 3], amount: f32) -> Self {
        self.duo = Some((dark, light, amount));
        self
    }
}

/// The part of a picture of `aspect` that covers a box of `box_aspect`, zoomed in by `zoom`
/// and panned by `pan` (-1..1 each way) within what the zoom leaves over.
pub(super) fn cover_uv(aspect: f32, box_aspect: f32, zoom: f32, pan: [f32; 2]) -> [f32; 4] {
    let (mut uw, mut vh) = if aspect > box_aspect {
        (box_aspect / aspect, 1.0)
    } else {
        (1.0, aspect / box_aspect)
    };
    let zoom = zoom.max(1.0);
    uw /= zoom;
    vh /= zoom;
    let cx = 0.5 + pan[0].clamp(-1.0, 1.0) * (1.0 - uw) * 0.5;
    let cy = 0.5 + pan[1].clamp(-1.0, 1.0) * (1.0 - vh) * 0.5;
    [cx - uw * 0.5, cy - vh * 0.5, cx + uw * 0.5, cy + vh * 0.5]
}

impl Composer {
    pub(super) fn rect(&mut self, r: [f32; 4], color: [f32; 4]) {
        let mut q = Instance::new(
            Paint::Rect,
            [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5],
            [r[2], r[3]],
        );
        q.color = color;
        self.instances.push(q);
    }

    pub(super) fn box_at(
        &mut self,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        color: [f32; 4],
        radius: f32,
    ) {
        let mut q = Instance::new(Paint::Rect, center, size);
        q.xform[0] = rot;
        q.color = color;
        q.params[0] = radius;
        self.instances.push(q);
    }

    pub(super) fn frame_at(
        &mut self,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        color: [f32; 4],
        stroke: f32,
        radius: f32,
    ) {
        let mut q = Instance::new(Paint::Rect, center, size);
        q.xform[0] = rot;
        q.color = color;
        q.params = [radius, stroke.max(1.0), 0.0, 0.0];
        self.instances.push(q);
    }

    /// A scrap of paper with ragged edges.
    pub(super) fn torn(
        &mut self,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        color: [f32; 4],
        rough: f32,
        seed: u32,
    ) {
        let mut q = Instance::new(Paint::Rect, center, size);
        q.xform[0] = rot;
        q.color = color;
        q.fx = [rough.max(0.5), (seed % 997) as f32, 0.0, 0.0];
        self.instances.push(q);
    }

    /// From `top` to `bottom` over `r` (x, y, width, height).
    pub(super) fn gradient(&mut self, r: [f32; 4], top: [f32; 4], bottom: [f32; 4]) {
        let mut q = Instance::new(
            Paint::Gradient,
            [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5],
            [r[2], r[3]],
        );
        q.color = top;
        q.color2 = bottom;
        self.instances.push(q);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn star(
        &mut self,
        center: [f32; 2],
        radius: f32,
        points: f32,
        inner: f32,
        rot: f32,
        color: [f32; 4],
        stroke: Option<([f32; 4], f32)>,
    ) {
        let mut q = Instance::new(Paint::Star, center, [radius * 2.0, radius * 2.0]);
        q.xform[0] = rot;
        q.color = color;
        let (stroke_color, width) = stroke.unwrap_or(([0.0; 4], 0.0));
        q.color2 = stroke_color;
        q.params = [points, inner, width, 0.0];
        self.instances.push(q);
    }

    /// A ring `stroke` wide, or a disc when `stroke` is 0.
    pub(super) fn ring(&mut self, center: [f32; 2], radius: f32, stroke: f32, color: [f32; 4]) {
        let mut q = Instance::new(Paint::Ring, center, [radius * 2.0, radius * 2.0]);
        q.color = color;
        q.params[0] = stroke;
        self.instances.push(q);
    }

    /// Light falling off from a centre; `power` above 1 keeps it tight.
    pub(super) fn blob(&mut self, center: [f32; 2], radius: f32, color: [f32; 4], power: f32) {
        let mut q = Instance::new(Paint::Blob, center, [radius * 2.0, radius * 2.0]);
        q.color = color;
        q.params[0] = power;
        self.instances.push(q);
    }

    /// Picture `layer` filling a box, cropped to cover it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn picture(
        &mut self,
        c: &Ctx,
        layer: u8,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        zoom: f32,
        pan: [f32; 2],
        treat: Treat,
    ) {
        let layer = c.layer(layer);
        let uv = cover_uv(
            c.aspect(layer),
            size[0] / size[1].max(1.0),
            zoom,
            pan,
        );
        // Texels across the box against pixels: minified pictures read from a smaller mip.
        let texels = (uv[2] - uv[0]) * crate::cover::PHOTO_SIDE as f32;
        let lod = (texels / size[0].max(1.0)).log2().max(0.0) + treat.blur;
        let mut q = Instance::new(Paint::Image, center, size);
        q.xform[0] = rot;
        q.uv = uv;
        let (dark, light, amount) = treat.duo.unwrap_or(([0.0; 3], [1.0; 3], 0.0));
        q.color = with_alpha(dark, treat.bright);
        q.color2 = with_alpha(light, treat.alpha);
        let (cell, ht) = treat.halftone.unwrap_or((0.0, 0.0));
        q.params = [amount, ht, cell, lod];
        q.fx = [layer as f32, treat.xerox, treat.posterize, treat.pixel];
        self.instances.push(q);
    }

    /// How picture `layer` would fall on the whole screen, for letters cut out of it.
    pub(super) fn screen_fill(&self, c: &Ctx, layer: u8, zoom: f32, pan: [f32; 2], tint: f32) -> Fill {
        let layer = c.layer(layer);
        let rect = cover_uv(c.aspect(layer), c.w / c.h, zoom, pan);
        let texels = (rect[2] - rect[0]) * crate::cover::PHOTO_SIDE as f32;
        Fill::Picture {
            layer: layer as f32,
            rect,
            lod: (texels / c.w).log2().max(0.0),
            tint,
        }
    }

    /// Draws `shape` with its point `anchor` (in its own coordinates) at the transform's origin.
    pub(super) fn put(&mut self, shape: &Shape, anchor: [f32; 2], xf: &Xf, ink: Ink) {
        for g in &shape.glyphs {
            self.put_glyph(
                g,
                xf.map([g.center[0] - anchor[0], g.center[1] - anchor[1]]),
                [xf.s, xf.s],
                xf.rot,
                xf.skew,
                ink,
            );
        }
    }

    pub(super) fn put_glyph(
        &mut self,
        g: &GlyphQuad,
        center: [f32; 2],
        scale: [f32; 2],
        rot: f32,
        skew: f32,
        ink: Ink,
    ) {
        // The tile has room around the letter for a glow and blur. Without them only the edge
        // and its outline need drawing: trim the quad to that, so the GPU shades a third of
        // the pixels it otherwise would.
        let px = scale[0].min(scale[1]).max(1e-3);
        let (size, uv) = if ink.glow <= 0.0 {
            let keep = ((ink.outline + ink.blur + 2.0) / px).min(g.spread);
            let trim = (g.spread - keep).max(0.0);
            let du = (g.uv[2] - g.uv[0]) / g.size[0].max(1e-3) * trim;
            let dv = (g.uv[3] - g.uv[1]) / g.size[1].max(1e-3) * trim;
            (
                [
                    (g.size[0] - 2.0 * trim).max(1.0) * scale[0],
                    (g.size[1] - 2.0 * trim).max(1.0) * scale[1],
                ],
                [g.uv[0] + du, g.uv[1] + dv, g.uv[2] - du, g.uv[3] - dv],
            )
        } else {
            ([g.size[0] * scale[0], g.size[1] * scale[1]], g.uv)
        };
        let mut q = Instance::new(Paint::Glyph, center, size);
        q.xform = [rot, skew, Paint::Glyph as u32 as f32, px];
        q.uv = uv;
        q.color = ink.color;
        q.color2 = ink.glow_color;
        q.params = [g.spread, ink.outline, ink.glow, ink.blur];
        match ink.fill {
            Fill::Flat => {}
            Fill::Chrome { sky, y0, y1 } => {
                q.fx = [2.0, y0, y1, 0.0];
                q.color2 = with_alpha(sky, 1.0);
            }
            Fill::Picture {
                layer,
                rect,
                lod,
                tint,
            } => {
                q.fx = [3.0, layer, lod, tint];
                q.color2 = rect;
            }
        }
        self.instances.push(q);
    }

    /// Draws `shape` centred on `center`.
    pub(super) fn put_centered(
        &mut self,
        shape: &Shape,
        center: [f32; 2],
        s: f32,
        rot: f32,
        skew: f32,
        ink: Ink,
    ) {
        self.put(shape, shape.center(), &Xf::new(center, s, rot, skew), ink);
    }

    /// Draws a sung word: `xf` puts the word's point `anchor` on screen, and the word's own
    /// effect moves, turns and colours its letters by how long ago it was sung.
    pub(super) fn word(
        &mut self,
        c: &Ctx,
        word: &Word,
        shape: &Shape,
        anchor: [f32; 2],
        xf: &Xf,
        ink: Ink,
    ) {
        let age = c.t - word.at;
        let m = c.motion;
        let n = shape.glyphs.len().max(1) as f32;
        let mid = shape.center();
        let seed = (word.at * 1000.0) as u32 ^ c.shot.seed;
        let mut ink = ink;
        let alpha = ink.color[3];
        let ground = self.ground.unwrap_or(c.stage);
        let light_stage = luma(ground) > 0.55;
        // Straight on a picture, a word carries a soft halo of the stage colour so it reads
        // over whatever is under it.
        if self.ground.is_none() && haloed(c.back) && ink.glow <= 0.0 && ink.outline <= 0.0 {
            ink = ink.glow(c.stage, 0.5 * ink.color[3], 0.7);
        }
        let bounds = {
            let center = xf.map([mid[0] - anchor[0], mid[1] - anchor[1]]);
            (center, shape.width() * xf.s, shape.height() * xf.s)
        };
        // A word waiting to be sung rests where it will land; its effect plays when it is sung.
        let live = age >= -0.03;
        match word.fx {
            _ if !live => {}
            Fx::Burn => {
                let heat = clamp01(age / 0.9);
                let to = clamp01((age + 0.05) / 0.15);
                ink = if light_stage {
                    // On paper fire chars: hot orange going to embers, with a dark scorch.
                    let fire = mix([0.95, 0.38, 0.02], [0.62, 0.1, 0.02], heat);
                    ink.with_rgb(mix(ink.rgb(), fire, 0.95 * to))
                        .glow([0.3, 0.03, 0.0], 0.5 * alpha, 0.6)
                } else {
                    let fire = mix([1.0, 0.96, 0.78], [1.0, 0.42, 0.06], heat);
                    ink.with_rgb(mix(ink.rgb(), fire, 0.9 * to))
                        .glow([1.0, 0.32, 0.04], 0.85 * alpha, 1.3)
                };
            }
            Fx::Freeze => {
                let r = clamp01(age / 0.45);
                // Pale ice on the dark, deep ice with a white rime on paper.
                let (ice, rime) = if light_stage {
                    ([0.08, 0.38, 0.72], [1.0, 1.0, 1.0])
                } else {
                    ([0.8, 0.94, 1.0], [0.82, 0.95, 1.0])
                };
                ink = ink.with_rgb(mix(ink.rgb(), ice, r)).glow(rime, 0.6 * alpha * r, 1.0);
            }
            Fx::Flicker if c.flashes => {
                ink = ink.fade(flicker(age * 0.8));
                if age > 0.3 && rand(seed, (c.t * 9.0) as u32) < 0.05 {
                    ink = ink.fade(0.3);
                }
            }
            Fx::Glitch => {
                let slot = (c.t * 18.0).floor() as u32;
                if age < 0.55 || rand(seed, slot) < 0.1 {
                    let d = REF * 0.045 * (0.5 + m.min(1.0)) * (1.0 + rand(seed, slot + 5));
                    self.blend(if light_stage { Blend::Multiply } else { Blend::Screen });
                    for (k, tint) in [[1.0, 0.1, 0.3], [0.1, 0.85, 1.0]].into_iter().enumerate() {
                        let sign = if k == 0 { -1.0 } else { 1.0 };
                        let tint = if light_stage {
                            mix(tint, [1.0; 3], 0.3)
                        } else {
                            tint
                        };
                        let copy = Xf::new(
                            xf.map([-anchor[0] + sign * d, -anchor[1]]),
                            xf.s,
                            xf.rot,
                            xf.skew,
                        );
                        self.put(shape, [0.0, 0.0], &copy, Ink::new(tint, alpha * 0.9));
                    }
                    self.blend(Blend::Normal);
                }
            }
            Fx::Echo => {
                for k in (1..=3).rev() {
                    let f = k as f32;
                    let grow = clamp01(age / 0.4);
                    let copy = Xf::new(
                        xf.map([-anchor[0], -anchor[1] + REF * 0.2 * f * grow]),
                        xf.s * (1.0 - 0.04 * f * grow),
                        xf.rot,
                        xf.skew,
                    );
                    let echo = Ink::new(c.accent(), alpha * (0.55 - 0.14 * f) * grow)
                        .outline((xf.s * 3.0).max(1.0));
                    self.put(shape, [0.0, 0.0], &copy, echo);
                }
            }
            Fx::Explode if (0.0..0.5).contains(&age) => {
                let r = age / 0.5;
                self.star(
                    bounds.0,
                    bounds.1.max(bounds.2) * (0.6 + 0.5 * r),
                    14.0,
                    0.55,
                    seed as f32,
                    with_alpha(c.accent(), (1.0 - r) * 0.5 * alpha),
                    None,
                );
            }
            _ => {}
        }
        if live && matches!(word.fx, Fx::Burn | Fx::Freeze) {
            ink = ink.with_rgb(legible(ink.rgb(), ground, 3.0));
        }
        // On a band, words move within it rather than in from off it.
        let travel = if self.ground.is_some() { 0.3 } else { 1.0 };
        for (k, g) in shape.glyphs.iter().enumerate() {
            let kf = k as f32 / n;
            let ku = k as u32;
            let mut off = [0.0f32, 0.0];
            let mut rot = 0.0f32;
            let mut sc = [1.0f32, 1.0];
            let mut a = 1.0f32;
            match word.fx {
                _ if !live => {}
                Fx::Fall => {
                    let d = age - kf * 0.1;
                    off[1] -= (1.0 - ease_out_bounce(d / 0.5)) * REF * 2.6 * m * travel;
                    a = clamp01(d / 0.06 + 1.0);
                }
                Fx::Rise => {
                    let d = age - kf * 0.07;
                    let r = ease_out_cubic(d / 0.45);
                    off[1] += ((1.0 - r) * REF * 1.4 - (age.max(0.0) * REF * 0.05).min(REF * 0.25)) * m * travel;
                    a = r.max(if m == 0.0 { 1.0 } else { 0.0 });
                }
                Fx::Shake => {
                    let strength = if age < 0.5 { 1.0 - age.max(0.0) / 0.5 * 0.75 } else { 0.25 };
                    let f = c.t * 47.0 + k as f32 * 2.3;
                    off[0] += f.sin() * REF * 0.05 * strength * m;
                    off[1] += (f * 1.3 + 1.0).cos() * REF * 0.05 * strength * m;
                    rot += (f * 0.7).sin() * 0.07 * strength * m;
                }
                Fx::Spin => {
                    let d = age - kf * 0.05;
                    let r = ease_out_cubic(d / 0.6);
                    rot += (1.0 - r) * TAU * m.min(1.0);
                    let s = 0.4 + 0.6 * r.max(if m == 0.0 { 1.0 } else { 0.0 });
                    sc = [s, s];
                }
                Fx::Stretch => {
                    let grow = ease_out_cubic(age / word.hold.clamp(0.3, 2.5));
                    let f = 1.0 + 0.5 * grow * m.clamp(0.4, 1.0);
                    off[0] += (g.center[0] - mid[0]) * (f - 1.0);
                    sc[0] = 1.0 + 0.3 * grow;
                }
                Fx::Glitch => {
                    let slot = (c.t * 18.0).floor() as u32;
                    if age < 0.55 || rand(seed, slot) < 0.1 {
                        off[0] += (rand(seed ^ ku, slot) - 0.5) * REF * 0.22 * m.max(0.3);
                        if rand(seed.wrapping_add(7), slot * 31 + ku) < 0.12 {
                            a = 0.15;
                        }
                    }
                }
                Fx::Flicker if c.flashes && rand(seed + ku, (c.t * 14.0) as u32) < 0.06 => {
                    a = 0.35;
                }
                Fx::Melt => {
                    let melt = clamp01((age - 0.25) / 1.6) * m.min(1.0);
                    let drip = 0.35 + 0.65 * rand(seed, ku);
                    sc[1] = 1.0 + melt * 0.6 * drip;
                    sc[0] = 1.0 - melt * 0.06;
                    off[1] += melt * g.size[1] * 0.3 * drip;
                }
                Fx::Explode => {
                    let r = ease_out_expo(age / 0.45);
                    let dir = direction(seed, ku + 3);
                    let dist = REF * (2.0 + 2.0 * rand(seed, ku + 50)) * (1.0 - r) * m;
                    off[0] += dir[0] * dist;
                    off[1] += dir[1] * dist;
                    rot += (1.0 - r) * (rand(seed, ku + 9) - 0.5) * 3.0 * m;
                    a = clamp01(age / 0.05 + 1.0);
                }
                Fx::Wave => {
                    off[1] += (c.t * 5.0 - k as f32 * 0.6).sin() * REF * 0.07 * m;
                }
                Fx::Big => {
                    let p = 1.0 + (1.0 - ease_out_back(age / 0.3)) * 0.3 * m;
                    sc = [p, p];
                    off[0] += (g.center[0] - mid[0]) * (p - 1.0);
                }
                _ => {}
            }
            if a <= 0.001 {
                continue;
            }
            let local = [g.center[0] - anchor[0] + off[0], g.center[1] - anchor[1] + off[1]];
            self.put_glyph(
                g,
                xf.map(local),
                [xf.s * sc[0], xf.s * sc[1]],
                xf.rot + rot,
                xf.skew,
                ink.fade(a),
            );
        }
        // What the effect leaves around the word.
        let (center, width, height) = bounds;
        match word.fx {
            Fx::Burn if age > 0.0 => {
                self.blend(Blend::Screen);
                for j in 0..7u32 {
                    let phase = (c.t * (0.6 + rand(seed, j) * 0.5) + rand(seed, j + 20)).fract();
                    let x = center[0] + (rand(seed, j + 40) - 0.5) * width;
                    let y = center[1] - height * 0.3 - phase * height * 1.4;
                    let color = mix([1.0, 0.85, 0.3], [1.0, 0.3, 0.05], phase);
                    self.blob(
                        [x + (c.t * 3.0 + j as f32).sin() * height * 0.08, y],
                        height * (0.05 + 0.04 * rand(seed, j + 60)),
                        with_alpha(color, (1.0 - phase) * alpha),
                        1.2,
                    );
                }
                self.blend(Blend::Normal);
            }
            Fx::Freeze if age > 0.1 => {
                self.blend(if light_stage { Blend::Normal } else { Blend::Screen });
                for j in 0..4u32 {
                    let phase = (c.t * 0.7 + rand(seed, j)).fract();
                    let x = center[0] + (rand(seed, j + 10) - 0.5) * width * 1.1;
                    let y = center[1] + (rand(seed, j + 30) - 0.5) * height * 1.3;
                    let r = height * 0.12 * (phase * std::f32::consts::PI).sin();
                    self.star(
                        [x, y],
                        r,
                        4.0,
                        0.18,
                        0.0,
                        with_alpha([0.9, 0.97, 1.0], alpha),
                        None,
                    );
                }
                self.blend(Blend::Normal);
            }
            Fx::Explode if (0.0..0.6).contains(&age) => {
                let r = age / 0.6;
                self.ring(
                    center,
                    width * 0.3 + r * width * 0.9,
                    (height * 0.08 * (1.0 - r)).max(1.0),
                    with_alpha(c.accent(), (1.0 - r) * alpha),
                );
            }
            _ => {}
        }
    }

    /// Ad-libs over the shot: smaller and tilted, in the part of the screen the shot's words
    /// leave free, each landing as it is sung and gone a moment after its phrase.
    pub(super) fn adlibs(&mut self, text: &mut TextEngine, c: &Ctx, from: usize) {
        let words = &c.shot.adlibs;
        if words.is_empty() {
            return;
        }
        // What the layout drew in type: the ad-libs keep off it.
        let glyph = Paint::Glyph as u32 as f32;
        let mut taken: Vec<[f32; 4]> = self.instances[from..]
            .iter()
            .filter(|q| q.paint() == glyph && q.color[3] > 0.2)
            .map(|q| {
                let (hw, hh) = (q.size[0] * 0.5, q.size[1] * 0.5);
                [q.center[0] - hw, q.center[1] - hh, q.center[0] + hw, q.center[1] + hh]
            })
            .collect();
        if let Some((at, size)) = self.spot {
            taken.push([at[0] - size, at[1] - size, at[0] + size, at[1] + size]);
        }
        // Words sung close together make a phrase, and go together.
        let mut phrases: Vec<std::ops::Range<usize>> = Vec::new();
        let mut start = 0;
        for k in 1..=words.len() {
            if k == words.len() || words[k].at - (words[k - 1].at + words[k - 1].hold) > 0.6 {
                phrases.push(start..k);
                start = k;
            }
        }
        let face = match c.look {
            Look::Neon | Look::Dream => c.film.faces.script,
            _ => c.film.faces.label,
        };
        let m = self.metrics(text, face);
        let cap = c.u * 0.06;
        let s = cap / m.cap;
        let plate = matches!(
            c.look,
            Look::Street | Look::Poster | Look::Zine | Look::Swiss | Look::Cover | Look::Retro
        );
        let margin = c.u * 0.04;
        const ZONES: [[f32; 2]; 8] = [
            [0.76, 0.15],
            [0.24, 0.86],
            [0.76, 0.86],
            [0.24, 0.15],
            [0.5, 0.1],
            [0.5, 0.9],
            [0.86, 0.5],
            [0.14, 0.5],
        ];
        for (p, range) in phrases.iter().enumerate() {
            let last = &words[range.end - 1];
            let end = last.at + last.hold.max(0.3) + 0.9;
            if c.t < words[range.start].at - 0.03 || c.t > end + 0.3 {
                continue;
            }
            let fade = 1.0 - clamp01((c.t - end) / 0.3);
            let shapes: Vec<Option<Arc<Shape>>> =
                range.clone().map(|k| self.word_shape(text, face, &words[k])).collect();
            let space = m.space * s;
            let width = shapes.iter().flatten().map(|sh| sh.width() * s).sum::<f32>()
                + space * (range.len() - 1) as f32;
            let half = [(width * 0.5 + cap * 0.4).min(c.w * 0.5 - margin), cap * 0.95];
            // The zone covering the least type; phrases take turns so they don't stack.
            let place = |z: [f32; 2]| {
                [
                    (z[0] * c.w).clamp(margin + half[0], c.w - margin - half[0]),
                    (z[1] * c.h).clamp(margin + half[1], c.h - margin - half[1]),
                ]
            };
            let turn = p + c.shot.seed as usize;
            let mut best = (f32::MAX, place(ZONES[turn % ZONES.len()]));
            for j in 0..ZONES.len() {
                let at = place(ZONES[(turn + j) % ZONES.len()]);
                let r = [at[0] - half[0], at[1] - half[1], at[0] + half[0], at[1] + half[1]];
                let cover: f32 = taken
                    .iter()
                    .map(|t| {
                        let w = (r[2].min(t[2]) - r[0].max(t[0])).max(0.0);
                        let h = (r[3].min(t[3]) - r[1].max(t[1])).max(0.0);
                        w * h
                    })
                    .sum::<f32>()
                    + j as f32;
                if cover < best.0 {
                    best = (cover, at);
                }
            }
            let at = best.1;
            taken.push([at[0] - half[0], at[1] - half[1], at[0] + half[0], at[1] + half[1]]);
            let tilt = (c.rand(90 + p as u32) - 0.5) * 0.22 * c.motion.min(1.0);
            let (sin, cos) = tilt.sin_cos();
            let color = if plate {
                readable(c.pal.ink, c.pal.pop, &c.pal)
            } else {
                legible(c.pal.pop, c.stage, 3.0)
            };
            if plate && c.t >= words[range.start].at - 0.03 {
                let r = ease_out_back(clamp01((c.t - words[range.start].at + 0.03) / 0.22));
                let size = [(width + cap * 0.8) * r, cap * 1.7 * r];
                self.box_at(at, size, tilt, with_alpha(c.pal.pop, 0.95 * fade), cap * 0.25);
            }
            let mut x = -width * 0.5;
            for (j, k) in range.clone().enumerate() {
                let Some(shape) = shapes[j].clone() else { continue };
                let w = shape.width() * s;
                let word = &words[k];
                let dx = x + w * 0.5;
                x += w + space;
                let Some((alpha, lift, grow)) = c.reveal(word, Reveal::Pop) else { continue };
                let center = [at[0] + dx * cos, at[1] + dx * sin - lift];
                let mut ink = Ink::new(color, alpha * fade);
                if !plate {
                    ink = ink.glow(mix(c.stage, [0.0; 3], 0.5), 0.7 * alpha * fade, 1.0);
                }
                self.put_centered(&shape, center, s * grow, tilt, 0.0, ink);
            }
        }
    }

    /// The shot's pictogram, popping up when the word it belongs to is sung.
    pub(super) fn shot_icon(&mut self, text: &mut TextEngine, c: &Ctx) {
        let Some(icon) = c.shot.icon else { return };
        let at = c
            .shot
            .words
            .iter()
            .find(|w| w.icon)
            .or_else(|| c.shot.words.iter().find(|w| w.emphasis))
            .map_or(c.shot.start + 0.15, |w| w.at);
        let age = c.t - at;
        if age < -0.03 {
            return;
        }
        let Some(shape) = self.icon(text, icon) else { return };
        let (center, size) = self
            .spot
            .unwrap_or(([c.w * 0.82, c.h * 0.2], c.u * 0.17));
        let r = ease_out_back(clamp01((age + 0.03) / 0.35));
        let m = c.motion;
        let bob = (c.t * 2.1).sin() * size * 0.04 * m;
        let wob = (c.t * 1.7).sin() * 0.08 * m + (c.rand(77) - 0.5) * 0.4;
        let s = size / shape.height().max(shape.width()).max(1.0)
            * (r * (1.0 + c.pulse * 0.05 * m)).max(0.0);
        if s <= 0.0 {
            return;
        }
        let at = [center[0], center[1] + bob];
        let alpha = clamp01((age + 0.03) / 0.1);
        let (ink, accent) = (c.text(), c.accent());
        match c.look {
            Look::Neon | Look::Chrome => {
                let ink = Ink::new(accent, alpha)
                    .outline((s * 5.0).max(2.0))
                    .glow(accent, 0.9 * alpha, 1.6);
                self.blend(Blend::Screen);
                self.put_centered(&shape, at, s, wob, 0.0, ink);
                self.blend(Blend::Normal);
            }
            Look::Retro => {
                self.ring(at, size * 0.66 * r.max(0.0), 0.0, with_alpha(c.pal.pop, alpha));
                self.ring(
                    at,
                    size * 0.66 * r.max(0.0),
                    (size * 0.04).max(2.0),
                    with_alpha(ink, alpha),
                );
                let back = readable(ink, c.pal.pop, &c.pal);
                self.put_centered(&shape, at, s * 0.8, wob, 0.0, Ink::new(back, alpha));
            }
            Look::Zine | Look::Swiss | Look::Editorial => {
                self.put_centered(&shape, at, s, wob, 0.0, Ink::new(accent, alpha));
            }
            Look::Dream | Look::Film => {
                let ink = Ink::new(ink, alpha * 0.9).glow(accent, 0.5 * alpha, 1.2);
                self.put_centered(&shape, at, s, wob * 0.5, 0.0, ink);
            }
            Look::Gothic => {
                let ink = Ink::new(c.pal.hot, alpha).glow([0.0; 3], 0.8 * alpha, 1.5);
                self.put_centered(&shape, at, s, wob * 0.5, 0.0, ink);
            }
            _ => {
                // A sticker: the pictogram in the accent, on a fat edge of paper.
                let ink = Ink::new(accent, alpha).glow(c.pal.paper, alpha, 3.5);
                self.put_centered(&shape, at, s, wob, 0.0, ink);
            }
        }
    }
}
