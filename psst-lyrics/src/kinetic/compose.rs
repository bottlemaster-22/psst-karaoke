//! Turns a film and a song time into the quads of one frame. Every look is a function of the
//! song time alone, so a paused film costs nothing and a seek lands on the exact frame.

use std::{collections::HashMap, f32::consts::TAU, sync::Arc, time::Instant};

use cosmic_text::Weight;

use super::{
    director::{clean_word, STOPWORDS},
    film::{Back, Enter, Face, Film, Kind, Palette, Shot, Slot, Style, Word},
    render::{Instance, Paint},
};
use crate::text::{TextEngine, TextStyle};

/// Words are rasterized once at this size and scaled on the GPU.
pub const REF: f32 = 128.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How much things move, 0.25 to 1.5.
    pub intensity: f32,
    /// Fades instead of flying, no camera moves.
    pub reduce_motion: bool,
    /// No white flashes or flicker.
    pub no_flashes: bool,
    /// Film grain over everything.
    pub grain: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            intensity: 1.0,
            reduce_motion: false,
            no_flashes: false,
            grain: true,
        }
    }
}

/// One glyph of a laid-out word, at [`REF`] size, in the word's layout coordinates.
pub struct GlyphQuad {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub uv: [f32; 4],
    pub spread: f32,
}

pub struct Shape {
    pub glyphs: Vec<GlyphQuad>,
    /// Ink bounds: x0, y0, x1, y1.
    pub ink: [f32; 4],
}

impl Shape {
    fn width(&self) -> f32 {
        self.ink[2] - self.ink[0]
    }

    fn height(&self) -> f32 {
        self.ink[3] - self.ink[1]
    }

    fn center(&self) -> [f32; 2] {
        [
            (self.ink[0] + self.ink[2]) * 0.5,
            (self.ink[1] + self.ink[3]) * 0.5,
        ]
    }
}

/// Per typeface, at [`REF`] size.
#[derive(Clone, Copy, Debug)]
struct Metrics {
    baseline: f32,
    cap: f32,
    space: f32,
}

/// Scale, rotation and skew about an origin; maps [`REF`] units to screen pixels.
#[derive(Clone, Copy, Debug)]
struct Xf {
    origin: [f32; 2],
    s: f32,
    rot: f32,
    skew: f32,
    cos: f32,
    sin: f32,
}

impl Xf {
    fn new(origin: [f32; 2], s: f32, rot: f32, skew: f32) -> Self {
        Self {
            origin,
            s,
            rot,
            skew,
            cos: rot.cos(),
            sin: rot.sin(),
        }
    }

    fn map(&self, p: [f32; 2]) -> [f32; 2] {
        let x = (p[0] + p[1] * self.skew) * self.s;
        let y = p[1] * self.s;
        [
            self.origin[0] + x * self.cos - y * self.sin,
            self.origin[1] + x * self.sin + y * self.cos,
        ]
    }

    fn at(&self, p: [f32; 2]) -> Self {
        Self {
            origin: self.map(p),
            ..*self
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ink {
    color: [f32; 4],
    outline: f32,
    glow: f32,
    glow_color: [f32; 4],
    blur: f32,
}

impl Ink {
    fn new(color: [f32; 3], alpha: f32) -> Self {
        Self {
            color: [color[0], color[1], color[2], alpha],
            outline: 0.0,
            glow: 0.0,
            glow_color: [0.0; 4],
            blur: 0.0,
        }
    }

    fn outline(mut self, px: f32) -> Self {
        self.outline = px.max(1.0);
        self
    }

    fn glow(mut self, color: [f32; 3], alpha: f32, strength: f32) -> Self {
        self.glow = strength;
        self.glow_color = [color[0], color[1], color[2], alpha];
        self
    }

    fn blur(mut self, px: f32) -> Self {
        self.blur = px.max(0.0);
        self
    }

    fn fade(mut self, alpha: f32) -> Self {
        self.color[3] *= alpha;
        self.glow_color[3] *= alpha;
        self
    }
}

/// A paragraph laid out at [`REF`] size: each word's left end on its baseline, relative to the
/// block's centre.
struct Flow {
    words: Vec<(usize, [f32; 2])>,
    lines: Vec<std::ops::Range<usize>>,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
}

/// Everything a look needs about the moment it draws.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    film: &'a Film,
    shot: &'a Shot,
    /// Song time.
    t: f32,
    /// Time since the shot began.
    local: f32,
    len: f32,
    w: f32,
    h: f32,
    /// The shorter side.
    u: f32,
    /// How far things travel: 0 with reduced motion.
    motion: f32,
    flashes: bool,
    pal: &'a Palette,
}

impl Ctx<'_> {
    fn ink(&self) -> [f32; 3] {
        self.pal.get(self.shot.ink)
    }

    fn accent(&self) -> [f32; 3] {
        let accent = self.pal.get(self.shot.accent);
        if distance(accent, self.stage()) < 0.25 {
            self.pal.pop
        } else {
            accent
        }
    }

    /// The colour behind the type.
    fn stage(&self) -> [f32; 3] {
        match self.shot.back {
            Back::Paper => self.pal.paper,
            _ => self.pal.bg,
        }
    }

    /// Text colour that reads on the stage.
    fn text(&self) -> [f32; 3] {
        let stage = self.stage();
        let ink = self.ink();
        if distance(ink, stage) < 0.35 {
            contrast(stage, self.pal.paper, self.pal.bg)
        } else {
            ink
        }
    }

    fn age(&self, word: &Word) -> f32 {
        self.t - word.at
    }

    fn sung(&self, word: &Word) -> bool {
        self.t >= word.at - 0.03
    }

    /// The word being sung now.
    fn current(&self) -> Option<usize> {
        self.shot.words.iter().rposition(|w| self.sung(w))
    }

    fn center(&self) -> [f32; 2] {
        [self.w * 0.5, self.h * 0.5]
    }

    fn rand(&self, i: u32) -> f32 {
        rand(self.shot.seed, i)
    }

    /// -1..1
    fn jitter(&self, i: u32) -> f32 {
        self.rand(i) * 2.0 - 1.0
    }
}

/// A row of the stack template: its words' shapes, metrics, scale, and whether it is small.
type LaidRow = (Vec<Option<Arc<Shape>>>, Metrics, f32, bool);

pub struct Composer {
    words: HashMap<(Face, String), Option<Arc<Shape>>>,
    metrics: HashMap<Face, Metrics>,
    /// Set when the atlas had to start over this frame: no more layout until the next.
    locked: bool,
    pub instances: Vec<Instance>,
}

impl Composer {
    pub fn new() -> Self {
        Self {
            words: HashMap::new(),
            metrics: HashMap::new(),
            locked: false,
            instances: Vec::with_capacity(2048),
        }
    }

    /// Lays out the words of the shots just ahead, within `budget`, so a new shot never
    /// waits on the rasterizer.
    pub fn prefetch(
        &mut self,
        film: &Film,
        text: &mut TextEngine,
        t: f32,
        budget: std::time::Duration,
    ) {
        let start = Instant::now();
        let from = current_shot(&film.shots, t);
        for shot in film.shots.iter().skip(from).take(4) {
            for face in faces_of(film, shot) {
                if start.elapsed() > budget || self.locked {
                    return;
                }
                self.metrics(text, face);
                for word in &shot.words {
                    if start.elapsed() > budget || self.locked {
                        return;
                    }
                    self.shape(text, face, &word.text);
                }
            }
        }
    }

    fn metrics(&mut self, text: &mut TextEngine, face: Face) -> Metrics {
        if let Some(m) = self.metrics.get(&face) {
            return *m;
        }
        let fallback = Metrics {
            baseline: REF,
            cap: REF * 0.7,
            space: REF * 0.28,
        };
        let h = self.layout(text, face, "H").map(|(shape, _)| shape);
        let hh = self.layout(text, face, "HH").map(|(_, width)| width);
        let h_h = self.layout(text, face, "H H").map(|(_, width)| width);
        let (Some(h), Some(hh_w), Some(h_h_w)) = (h, hh, h_h) else {
            return fallback;
        };
        let metrics = Metrics {
            baseline: h.ink[3],
            cap: h.height().max(1.0),
            space: (h_h_w - hh_w).clamp(REF * 0.12, REF * 0.7),
        };
        if !self.locked {
            self.metrics.insert(face, metrics);
        }
        metrics
    }

    /// The word as drawn in `face`, laid out (and rasterized) the first time it is needed.
    fn shape(&mut self, text: &mut TextEngine, face: Face, raw: &str) -> Option<Arc<Shape>> {
        let shown = display(face, raw);
        if shown.is_empty() {
            return None;
        }
        if let Some(shape) = self.words.get(&(face, shown.clone())) {
            return shape.clone();
        }
        if self.locked {
            return None;
        }
        let shape = self.layout(text, face, &shown).map(|(s, _)| Arc::new(s));
        if self.locked {
            return None;
        }
        self.words.insert((face, shown), shape.clone());
        shape
    }

    fn layout(&mut self, text: &mut TextEngine, face: Face, shown: &str) -> Option<(Shape, f32)> {
        if self.locked {
            return None;
        }
        let style = TextStyle {
            size: REF,
            line_height: REF * 1.3,
            weight: Weight(face.weight()),
        };
        text.align_center = false;
        let block = text.layout_in(shown, face.family(), face.italic(), style, None);
        if text.atlas.overflowed {
            // Grow the atlas, or start it over when it cannot grow; everything is laid out
            // again from the next frame.
            let size = text.atlas.size();
            let next = if size < text.atlas.max_size {
                size * 2
            } else {
                size
            };
            text.atlas.reset(next);
            self.words.clear();
            self.metrics.clear();
            self.locked = true;
            return None;
        }
        let mut glyphs = Vec::with_capacity(block.glyphs.len());
        let mut ink = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for g in block.glyphs.iter().filter(|g| !g.color) {
            let [x, y, w, h] = g.rect;
            let pad = g.spread;
            ink[0] = ink[0].min(x + pad);
            ink[1] = ink[1].min(y + pad);
            ink[2] = ink[2].max(x + w - pad);
            ink[3] = ink[3].max(y + h - pad);
            glyphs.push(GlyphQuad {
                center: [x + w * 0.5, y + h * 0.5],
                size: [w, h],
                uv: g.uv,
                spread: g.spread,
            });
        }
        if glyphs.is_empty() {
            return None;
        }
        Some((Shape { glyphs, ink }, block.width))
    }

    /// Builds the frame at song time `t` into [`instances`](Self::instances) and returns the
    /// colour to clear to.
    pub fn compose(
        &mut self,
        film: &Film,
        text: &mut TextEngine,
        t: f32,
        size: [f32; 2],
        options: &Options,
    ) -> [f32; 3] {
        self.locked = false;
        self.instances.clear();
        let (w, h) = (size[0].max(1.0), size[1].max(1.0));
        if film.shots.is_empty() {
            return film.palette.bg;
        }
        let index = current_shot(&film.shots, t);
        let shot = &film.shots[index];
        let next = film.shots.get(index + 1);
        let motion = if options.reduce_motion {
            0.0
        } else {
            options.intensity.clamp(0.25, 1.5)
        };
        let c = Ctx {
            film,
            shot,
            t,
            local: (t - shot.start).max(0.0),
            len: (shot.end - shot.start).max(0.1),
            w,
            h,
            u: w.min(h),
            motion,
            flashes: !options.no_flashes,
            pal: &film.palette,
        };

        let clear = self.background(&c);
        let content = self.instances.len();
        match shot.kind {
            Kind::Title => self.title(text, &c),
            Kind::Labels => self.labels(text, &c),
            Kind::Giant => self.giant(text, &c),
            Kind::Scatter => self.scatter(text, &c),
            Kind::Echo => self.echo(text, &c),
            Kind::Arc => self.arc(text, &c),
            Kind::Neon => self.neon(text, &c),
            Kind::Tile => self.tile(text, &c),
            Kind::Typewriter => self.typewriter(text, &c),
            Kind::Burst => self.burst(text, &c),
            Kind::Blocks => self.blocks(text, &c),
            Kind::Stack => self.stack(text, &c),
            Kind::Interlude => self.interlude(text, &c),
        }
        let camera = camera(&c, options);
        transform(&mut self.instances[content..], camera, [w * 0.5, h * 0.5]);

        self.transitions(&c, next);
        self.finish(&c, options);
        clear
    }

    // Backgrounds.

    fn background(&mut self, c: &Ctx) -> [f32; 3] {
        let pal = c.pal;
        let slow = c.local * c.motion.max(0.15);
        match c.shot.back {
            Back::Solid => {
                // A faint fall of light keeps flat colour from looking dead.
                let lift = mix(pal.bg, pal.hot, 0.10);
                self.gradient(
                    [0.0, 0.0, c.w, c.h],
                    with_alpha(lift, 1.0),
                    with_alpha(pal.bg, 1.0),
                );
                pal.bg
            }
            Back::Cover => {
                let dim = 0.78 - pal.luma * 0.35;
                self.cover_fill(c, slow, CoverLook::plain(dim));
                self.vignette(c, 0.55, 0.25);
                pal.bg
            }
            Back::Duotone => {
                let (dark, light) = if c.rand(91) > 0.5 {
                    (pal.bg, pal.hot)
                } else {
                    (mix(pal.bg, pal.cool, 0.3), pal.paper)
                };
                let mut look = CoverLook::plain(1.0);
                look.duo = Some((dark, light, 1.0));
                look.dim = 0.85;
                self.cover_fill(c, slow, look);
                pal.bg
            }
            Back::Halftone => {
                let mut look = CoverLook::plain(1.0);
                look.duo = Some((pal.bg, mix(pal.hot, pal.paper, 0.2), 0.85));
                look.halftone = Some((1.0, (c.u * 0.011).max(5.0)));
                self.cover_fill(c, slow, look);
                pal.bg
            }
            Back::Split => {
                let dim = 0.82 - pal.luma * 0.3;
                self.cover_fill(c, slow, CoverLook::plain(dim));
                // A slab of colour across one side, at an angle.
                let side = if c.rand(92) > 0.5 { 1.0 } else { -1.0 };
                let slide = ease_out_expo(clamp01(c.local / 0.45));
                let cx = c.w * 0.5 + side * c.w * (0.42 + (1.0 - slide) * 0.6 * c.motion.min(1.0));
                let mut slab = Instance::new(Paint::Rect, [cx, c.h * 0.5], [c.w * 0.62, c.h * 1.6]);
                slab.xform[0] = 0.18 * side;
                slab.color = with_alpha(pal.hot, 1.0);
                self.instances.push(slab);
                pal.bg
            }
            Back::Paper => {
                self.rect([0.0, 0.0, c.w, c.h], 0.0, with_alpha(pal.paper, 1.0), 0.0);
                // Ruled lines, like a notebook page.
                let gap = c.u * 0.065;
                let rule = mix(pal.paper, pal.cool, 0.25);
                let mut y = gap * 1.5;
                while y < c.h {
                    self.rect(
                        [0.0, y, c.w, (c.u * 0.0018).max(1.0)],
                        0.0,
                        with_alpha(rule, 0.55),
                        0.0,
                    );
                    y += gap;
                }
                self.rect(
                    [c.w * 0.09, 0.0, (c.u * 0.002).max(1.0), c.h],
                    0.0,
                    with_alpha(pal.hot, 0.45),
                    0.0,
                );
                pal.paper
            }
            Back::Night => {
                let mut look = CoverLook::plain(0.32);
                look.lod = 4.6;
                self.cover_fill(c, slow * 0.5, look);
                self.vignette(c, 0.85, 0.1);
                pal.bg
            }
        }
    }

    /// The cover filling the frame, drifting slowly.
    fn cover_fill(&mut self, c: &Ctx, slow: f32, look: CoverLook) {
        let side = c.w.max(c.h);
        let zoom =
            1.08 + 0.05 * (slow * 0.21 + c.rand(93) * 6.0).sin() + c.local * 0.006 * c.motion;
        let visible = [c.w / (side * zoom), c.h / (side * zoom)];
        let pan = [
            (slow * 0.05 + c.rand(94) * TAU).sin() * (1.0 - visible[0]) * 0.45,
            (slow * 0.04 + c.rand(95) * TAU).cos() * (1.0 - visible[1]) * 0.45,
        ];
        let center = [0.5 + pan[0], 0.5 + pan[1]];
        let uv = [
            center[0] - visible[0] * 0.5,
            center[1] - visible[1] * 0.5,
            center[0] + visible[0] * 0.5,
            center[1] + visible[1] * 0.5,
        ];
        self.cover(c.center(), [c.w, c.h], 0.0, uv, look);
    }

    fn cover(&mut self, center: [f32; 2], size: [f32; 2], rot: f32, uv: [f32; 4], look: CoverLook) {
        let mut q = Instance::new(Paint::Cover, center, size);
        q.xform[0] = rot;
        q.uv = uv;
        let (dark, light, amount) = look.duo.unwrap_or(([0.0; 3], [1.0; 3], 0.0));
        let (dots, cell) = look.halftone.unwrap_or((0.0, 6.0));
        q.color = [dark[0], dark[1], dark[2], look.dim];
        q.color2 = [light[0], light[1], light[2], look.alpha];
        q.params = [amount, dots, cell, look.lod];
        self.instances.push(q);
    }

    // Shapes.

    fn rect(&mut self, r: [f32; 4], rot: f32, color: [f32; 4], radius: f32) {
        let mut q = Instance::new(
            Paint::Rect,
            [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5],
            [r[2], r[3]],
        );
        q.xform[0] = rot;
        q.color = color;
        q.params[0] = radius;
        self.instances.push(q);
    }

    fn box_at(&mut self, center: [f32; 2], size: [f32; 2], rot: f32, color: [f32; 4], radius: f32) {
        let mut q = Instance::new(Paint::Rect, center, size);
        q.xform[0] = rot;
        q.color = color;
        q.params[0] = radius;
        self.instances.push(q);
    }

    fn frame_at(
        &mut self,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        color: [f32; 4],
        stroke: f32,
    ) {
        let mut q = Instance::new(Paint::Rect, center, size);
        q.xform[0] = rot;
        q.color = color;
        q.params[1] = stroke.max(1.0);
        self.instances.push(q);
    }

    fn gradient(&mut self, r: [f32; 4], top: [f32; 4], bottom: [f32; 4]) {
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
    fn star(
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

    fn ring(&mut self, center: [f32; 2], radius: f32, stroke: f32, color: [f32; 4]) {
        let mut q = Instance::new(Paint::Ring, center, [radius * 2.0, radius * 2.0]);
        q.color = color;
        q.params[0] = stroke;
        self.instances.push(q);
    }

    fn vignette(&mut self, c: &Ctx, strength: f32, inner: f32) {
        let mut q = Instance::new(Paint::Vignette, c.center(), [c.w, c.h]);
        q.color = [0.0, 0.0, 0.0, 1.0];
        q.params = [strength, inner, 0.0, 0.0];
        self.instances.push(q);
    }

    // Type.

    /// Draws `shape` with its point `anchor` (in its own coordinates) at the transform's origin.
    fn put(&mut self, shape: &Shape, anchor: [f32; 2], xf: &Xf, ink: Ink) {
        for g in &shape.glyphs {
            self.put_glyph(
                g,
                xf.map([g.center[0] - anchor[0], g.center[1] - anchor[1]]),
                xf,
                ink,
            );
        }
    }

    fn put_glyph(&mut self, g: &GlyphQuad, center: [f32; 2], xf: &Xf, ink: Ink) {
        let mut q = Instance::new(Paint::Glyph, center, [g.size[0] * xf.s, g.size[1] * xf.s]);
        q.xform = [xf.rot, xf.skew, Paint::Glyph as u32 as f32, xf.s];
        q.uv = g.uv;
        q.color = ink.color;
        q.color2 = ink.glow_color;
        q.params = [g.spread, ink.outline, ink.glow, ink.blur];
        self.instances.push(q);
    }

    /// Draws `shape` centred on `center`.
    fn put_centered(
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

    /// A trail of fading, softening copies behind a moving word.
    #[allow(clippy::too_many_arguments)]
    fn smear(
        &mut self,
        shape: &Shape,
        center: [f32; 2],
        velocity: [f32; 2],
        s: f32,
        rot: f32,
        skew: f32,
        ink: Ink,
        copies: usize,
    ) {
        let speed = (velocity[0] * velocity[0] + velocity[1] * velocity[1]).sqrt();
        if speed < 1.0 || copies == 0 {
            return;
        }
        for k in (1..=copies).rev() {
            let back = k as f32 / copies as f32;
            let at = [
                center[0] - velocity[0] * back * 0.045,
                center[1] - velocity[1] * back * 0.045,
            ];
            let alpha = (1.0 - back) * 0.45 + 0.08;
            self.put_centered(
                shape,
                at,
                s,
                rot,
                skew,
                ink.fade(alpha).blur(speed * 0.004 * back),
            );
        }
    }

    /// Shapes for every word of the shot in `face`.
    fn shapes(
        &mut self,
        text: &mut TextEngine,
        face: Face,
        words: &[Word],
    ) -> Vec<Option<Arc<Shape>>> {
        words
            .iter()
            .map(|w| self.shape(text, face, &w.text))
            .collect()
    }

    // The looks.

    fn title(&mut self, text: &mut TextEngine, c: &Ctx) {
        let film = c.film;
        let face = c.shot.face;
        let words: Vec<Word> = c
            .shot
            .words
            .iter()
            .take_while(|w| {
                let lower = w.text.to_lowercase();
                !w.text.starts_with('(')
                    && !w.text.starts_with('[')
                    && w.text != "-"
                    && !lower.starts_with("feat")
                    && lower != "ft."
            })
            .cloned()
            .collect();
        let shapes = self.shapes(text, face, &words);
        let m = self.metrics(text, face);
        let max_cap = c.h * 0.2;
        let Some((flow, s)) = fit(&shapes, m, c.w * 0.8, c.h * 0.46, 4, max_cap, Align::Center)
        else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.44];
        let block = Xf::new(center, s, -0.035 * c.motion.min(1.0), -0.06);
        let text_color = c.text();
        for (k, &(i, offset)) in flow.words.iter().enumerate() {
            let Some(shape) = shapes[i].as_ref() else {
                continue;
            };
            let r = clamp01((c.local - 0.15 - k as f32 * 0.09) / 0.5);
            if r <= 0.0 {
                continue;
            }
            let drop = (1.0 - ease_out_back(r)) * c.h * 0.18 * c.motion;
            let xf = block.at([offset[0], offset[1]]);
            let xf = Xf {
                origin: [xf.origin[0], xf.origin[1] - drop],
                ..xf
            };
            let color = if words[i].emphasis {
                c.accent()
            } else {
                text_color
            };
            // A hard shadow, offset like a print misregistration.
            let off = m.cap * s * 0.05;
            let shadow = Xf {
                origin: [xf.origin[0] + off, xf.origin[1] + off],
                ..xf
            };
            self.put(
                shape,
                [shape.ink[0], m.baseline],
                &shadow,
                Ink::new(c.pal.bg, 0.55 * r.min(1.0)),
            );
            self.put(
                shape,
                [shape.ink[0], m.baseline],
                &xf,
                Ink::new(color, clamp01(r * 3.0)),
            );
        }

        // The artist on a sticker under the title.
        let label = c.film.faces.label;
        let artist: Vec<Word> = film
            .artist
            .split_whitespace()
            .map(|w| Word {
                text: w.to_string(),
                at: 0.0,
                emphasis: false,
            })
            .collect();
        let artist_shapes = self.shapes(text, label, &artist);
        let lm = self.metrics(text, label);
        if let Some((aflow, as_)) = fit(
            &artist_shapes,
            lm,
            c.w * 0.5,
            c.h * 0.06,
            1,
            c.h * 0.045,
            Align::Center,
        ) {
            let r = ease_out_expo(clamp01((c.local - 0.55) / 0.5));
            if r > 0.0 {
                let y = center[1] + flow.height * s * 0.5 + c.h * 0.1;
                let x = c.w * 0.5 - (1.0 - r) * c.w * 0.3 * c.motion;
                let pad = lm.cap * as_ * 0.6;
                let size = [aflow.width * as_ + pad * 2.0, lm.cap * as_ + pad * 1.6];
                let sticker = c.pal.paper;
                self.box_at(
                    [x + pad * 0.25, y + pad * 0.3],
                    size,
                    -0.03,
                    with_alpha(c.pal.bg, 0.5 * r),
                    pad * 0.2,
                );
                self.box_at([x, y], size, -0.03, with_alpha(sticker, r), pad * 0.2);
                let ink = contrast(sticker, c.pal.bg, c.pal.ink);
                let axf = Xf::new([x, y], as_, -0.03, 0.0);
                for &(i, offset) in &aflow.words {
                    if let Some(shape) = artist_shapes[i].as_ref() {
                        self.put(
                            shape,
                            [shape.ink[0], lm.baseline],
                            &axf.at(offset),
                            Ink::new(ink, r),
                        );
                    }
                }
            }
        }

        // The album, small, at the foot.
        if !film.album.is_empty() && film.album != film.title {
            let serif = c.film.faces.mono;
            let album: Vec<Word> = film
                .album
                .split_whitespace()
                .take(8)
                .map(|w| Word {
                    text: w.to_uppercase(),
                    at: 0.0,
                    emphasis: false,
                })
                .collect();
            let shapes = self.shapes(text, serif, &album);
            let mm = self.metrics(text, serif);
            if let Some((flow, fs)) = fit(
                &shapes,
                mm,
                c.w * 0.6,
                c.h * 0.03,
                1,
                c.h * 0.018,
                Align::Left,
            ) {
                let r = clamp01((c.local - 0.9) / 0.6);
                let origin = [c.w * 0.06 + flow.width * fs * 0.5, c.h * 0.92];
                let xf = Xf::new(origin, fs, 0.0, 0.0);
                for &(i, offset) in &flow.words {
                    if let Some(shape) = shapes[i].as_ref() {
                        self.put(
                            shape,
                            [shape.ink[0], mm.baseline],
                            &xf.at(offset),
                            Ink::new(c.text(), 0.75 * r),
                        );
                    }
                }
            }
        }
    }

    fn labels(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        // Long lines come in pages of six.
        let current = c.current().unwrap_or(0);
        let page = current / 6;
        let range = page * 6..((page + 1) * 6).min(words.len());
        let n = range.len().max(1) as f32;
        let cap = (c.h * 0.8 / (n * 1.6)).min(c.h * 0.15);
        let s = cap / m.cap;
        let gap = cap * 0.32;
        let sticker_h = cap * 1.55;
        let total = n * sticker_h + (n - 1.0) * gap;
        let colors = [c.pal.paper, c.accent(), c.pal.cool, c.pal.pop, c.pal.hot];
        let mut y = c.h * 0.5 - total * 0.5 + sticker_h * 0.5;
        let lean = c.jitter(1) * 0.2;
        for (row, i) in range.clone().enumerate() {
            let word = &words[i];
            let Some(shape) = shapes[i].as_ref() else {
                y += sticker_h + gap;
                continue;
            };
            let age = c.age(word);
            if age < -0.03 {
                y += sticker_h + gap;
                continue;
            }
            let r = clamp01((age + 0.03) / 0.26);
            let pop = if c.motion > 0.0 {
                ease_out_back(r)
            } else {
                1.0
            };
            let alpha = clamp01(r * 4.0);
            let rot = c.jitter(10 + i as u32) * 0.06 + (1.0 - pop) * 0.25 * c.motion.min(1.0);
            let x = c.w * 0.5
                + (c.jitter(30 + i as u32) * 0.12 + lean * (row as f32 - n * 0.5) * 0.1) * c.w;
            let color = colors[(c.shot.seed as usize + i) % colors.len()];
            let color = if distance(color, c.stage()) < 0.2 {
                c.pal.paper
            } else {
                color
            };
            let pad = cap * 0.42;
            let size = [(shape.width() * s + pad * 2.0) * pop, sticker_h * pop];
            let shadow = cap * 0.09;
            if c.rand(170 + i as u32) < 0.22 && !word.emphasis {
                // Now and then an empty frame instead of a sticker.
                let frame = if distance(color, c.stage()) < 0.3 {
                    c.text()
                } else {
                    color
                };
                self.frame_at(
                    [x, y],
                    size,
                    rot,
                    with_alpha(frame, alpha),
                    (cap * 0.09).max(1.5),
                );
                self.put_centered(shape, [x, y], s * pop, rot, 0.0, Ink::new(frame, alpha));
            } else {
                self.box_at(
                    [x + shadow, y + shadow * 1.2],
                    size,
                    rot,
                    [0.0, 0.0, 0.0, 0.45 * alpha],
                    cap * 0.12,
                );
                self.box_at([x, y], size, rot, with_alpha(color, alpha), cap * 0.12);
                let ink = contrast(color, c.pal.bg, c.pal.ink);
                let ink = if distance(ink, color) < 0.3 {
                    [0.05; 3]
                } else {
                    ink
                };
                self.put_centered(shape, [x, y], s * pop, rot, 0.0, Ink::new(ink, alpha));
            }
            y += sticker_h + gap;
        }
    }

    fn giant(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let Some(i) = c.current() else { return };
        let word = &words[i];
        let Some(shape) = self.shape(text, face, &word.text) else {
            return;
        };
        let skew: f32 = -0.2;
        let fit_w = c.w * 0.84 / (shape.width() + shape.height() * skew.abs());
        let fit_h = c.h * 0.6 / shape.height();
        let s = fit_w.min(fit_h);
        let age = c.age(word).max(0.0);
        let dir = direction(c.shot.seed, i as u32);
        let enter = clamp01(age / 0.24);
        let travel = (1.0 - ease_out_expo(enter)) * c.motion;
        let center = c.center();
        let pos = [
            center[0] - dir[0] * travel * c.w * 0.55,
            center[1] - dir[1] * travel * c.h * 0.55,
        ];
        let velocity = [dir[0] * travel * c.w * 7.0, dir[1] * travel * c.h * 7.0];
        let scale = s * (1.0 + 0.22 * (1.0 - ease_out_cubic(enter)) * c.motion.min(1.0));
        let rot = c.jitter(40 + i as u32) * 0.04;
        let color = if word.emphasis { c.accent() } else { c.text() };

        // Behind: the word's first letter, huge and hollow, sliding.
        if c.shot.chorus || word.emphasis {
            let first: String = display(face, &word.text)
                .chars()
                .next()
                .map(String::from)
                .unwrap_or_default();
            if let Some(letter) = self.shape(text, face, &first) {
                let ls = c.h * 1.25 / letter.height();
                let drift = (c.local * 0.08 * c.motion).min(0.4) * c.w;
                let lx = c.w * (0.28 + c.rand(50) * 0.44) - drift;
                let outline = (c.u * 0.004).max(1.5);
                self.put_centered(
                    &letter,
                    [lx, center[1]],
                    ls,
                    0.0,
                    skew,
                    Ink::new(c.accent(), 0.22).outline(outline),
                );
            }
        }

        // The word before leaves the way the new one came in.
        if i > 0 && age < 0.14 && c.motion > 0.0 {
            if let Some(prev) = self.shape(text, face, &words[i - 1].text) {
                let ps = c.w * 0.84 / (prev.width() + prev.height() * 0.2);
                let ps = ps.min(c.h * 0.6 / prev.height());
                let out = ease_in_cubic(age / 0.14);
                let at = [
                    center[0] + dir[0] * out * c.w * 0.9,
                    center[1] + dir[1] * out * c.h * 0.9,
                ];
                let pv = [dir[0] * c.w * 6.0, dir[1] * c.h * 6.0];
                let prev_color = if words[i - 1].emphasis {
                    c.accent()
                } else {
                    c.text()
                };
                self.smear(
                    &prev,
                    at,
                    pv,
                    ps,
                    rot,
                    skew,
                    Ink::new(prev_color, 1.0 - out),
                    3,
                );
            }
        }

        if word.emphasis {
            // A hollow echo, offset behind.
            let off = c.u * 0.018 * (1.0 + c.motion * 0.5);
            let outline = (c.u * 0.003).max(1.5);
            self.put_centered(
                &shape,
                [pos[0] + off, pos[1] + off],
                scale,
                rot,
                skew,
                Ink::new(c.text(), 0.5).outline(outline),
            );
        }
        if c.motion > 0.0 {
            self.smear(
                &shape,
                pos,
                velocity,
                scale,
                rot,
                skew,
                Ink::new(color, 1.0),
                4,
            );
        }
        let shadow = matches!(
            c.shot.back,
            Back::Cover | Back::Duotone | Back::Halftone | Back::Split
        );
        let mut ink = Ink::new(color, 1.0).blur(travel * c.u * 0.01);
        if shadow {
            ink = ink.glow([0.0; 3], 0.55, 1.2);
        }
        self.put_centered(&shape, pos, scale, rot, skew, ink);
    }

    fn scatter(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let faces = c.film.faces;
        // A grid of cells, filled in a shuffled order.
        let aspect = c.w / c.h;
        let cols = ((n as f32 * aspect * 0.7).sqrt().ceil() as usize).clamp(1, n);
        let rows = n.div_ceil(cols);
        let cell = [c.w * 0.86 / cols as f32, c.h * 0.8 / rows as f32];
        let mut order: Vec<usize> = (0..cols * rows).collect();
        shuffle(&mut order, c.shot.seed);
        for (i, word) in words.iter().enumerate() {
            let age = c.age(word);
            if age < -0.03 {
                continue;
            }
            let clean = clean_word(&word.text);
            let face = if word.emphasis {
                faces.display
            } else if STOPWORDS.contains(&clean.as_str()) {
                faces.serif
            } else if c.rand(60 + i as u32) > 0.5 {
                faces.label
            } else {
                c.shot.face
            };
            let Some(shape) = self.shape(text, face, &word.text) else {
                continue;
            };
            let slot = order[i % order.len()];
            let (col, row) = (slot % cols, slot / cols);
            let mut center = [
                c.w * 0.07
                    + cell[0] * (col as f32 + 0.5)
                    + c.jitter(70 + i as u32) * cell[0] * 0.12,
                c.h * 0.1 + cell[1] * (row as f32 + 0.5) + c.jitter(90 + i as u32) * cell[1] * 0.12,
            ];
            let grow = if word.emphasis { 1.18 } else { 1.0 };
            let s = (cell[0] * 0.78 / shape.width()).min(cell[1] * 0.56 / shape.height()) * grow;
            let s = s.min(c.h * 0.24 / shape.height());
            let rot = c.jitter(110 + i as u32) * 0.26;
            let r = clamp01((age + 0.03) / 0.32);
            let fly = (1.0 - ease_out_back(r)) * c.motion;
            let dir = direction(c.shot.seed, 130 + i as u32);
            center[0] -= dir[0] * fly * c.w * 0.3;
            center[1] -= dir[1] * fly * c.h * 0.3;
            let spin = rot + fly * 0.7;
            let colors = [c.text(), c.accent(), c.pal.cool, c.pal.pop];
            let color = colors[(c.shot.seed as usize / 7 + i) % colors.len()];
            let color = if distance(color, c.stage()) < 0.3 {
                c.text()
            } else {
                color
            };
            let alpha = clamp01(r * 3.0);
            if c.rand(150 + i as u32) < 0.3 && !face.script() {
                // Some words get a torn-paper sticker.
                let pad = shape.height() * s * 0.25;
                let size = [
                    shape.width() * s + pad * 2.0,
                    shape.height() * s + pad * 1.6,
                ];
                let paper = if distance(c.pal.paper, color) < 0.3 {
                    c.pal.bg
                } else {
                    c.pal.paper
                };
                self.box_at(center, size, spin, with_alpha(paper, alpha), pad * 0.15);
                let ink = contrast(paper, c.pal.bg, c.pal.ink);
                self.put_centered(&shape, center, s, spin, 0.0, Ink::new(ink, alpha));
                continue;
            }
            if fly > 0.05 {
                let v = [dir[0] * fly * c.w * 5.0, dir[1] * fly * c.h * 5.0];
                self.smear(&shape, center, v, s, spin, 0.0, Ink::new(color, alpha), 3);
            }
            let ink = Ink::new(color, alpha).glow([0.0; 3], 0.4, 1.0);
            self.put_centered(&shape, center, s, spin, 0.0, ink);
        }
    }

    fn echo(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let Some((flow, s)) = fit(
            &shapes,
            m,
            c.w * 0.82,
            c.h * 0.5,
            3,
            c.h * 0.17,
            Align::Center,
        ) else {
            return;
        };
        let drift = [
            c.local * c.u * 0.012 * c.motion,
            -c.local * c.u * 0.006 * c.motion,
        ];
        let center = [c.w * 0.5 + drift[0], c.h * 0.5 + drift[1]];
        let block = Xf::new(center, s, -0.03, -0.12);
        let trail = [c.accent(), c.pal.cool];
        let copies = 5;
        for &(i, offset) in &flow.words {
            let Some(shape) = shapes[i].as_ref() else {
                continue;
            };
            let word = &words[i];
            let xf = block.at(offset);
            let anchor = [shape.ink[0], m.baseline];
            if !c.sung(word) {
                self.put(
                    shape,
                    anchor,
                    &xf,
                    Ink::new(c.text(), 0.16).outline((m.cap * s * 0.03).max(1.2)),
                );
                continue;
            }
            let age = c.age(word).max(0.0);
            let settle = ease_out_cubic(clamp01(age / 0.6));
            let step = m.cap * s * (0.05 + 0.16 * (1.0 - settle) * c.motion.min(1.0));
            for k in (1..=copies).rev() {
                let kf = k as f32;
                let alpha = 0.85 - kf * 0.14;
                let color = trail[(k + i) % trail.len()];
                let ex = Xf {
                    origin: [xf.origin[0] + step * kf, xf.origin[1] + step * kf * 0.8],
                    ..xf
                };
                self.put(shape, anchor, &ex, Ink::new(color, alpha));
            }
            let pop = 1.0 + 0.08 * (1.0 - ease_out_cubic(clamp01(age / 0.2))) * c.motion.min(1.0);
            let main = Xf {
                s: xf.s * pop,
                ..xf
            };
            self.put(shape, anchor, &main, Ink::new(c.text(), 1.0));
        }
    }

    fn arc(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let radius = c.u * 0.33;
        let center = [c.w * 0.5, c.h * 0.53];
        // The line as one strip, measured along its baseline.
        let mut pen = 0.0;
        let mut placed: Vec<(usize, f32)> = Vec::new();
        for (i, shape) in shapes.iter().enumerate() {
            if let Some(shape) = shape {
                placed.push((i, pen));
                pen += shape.width() + m.space;
            }
        }
        let length = (pen - m.space).max(1.0);
        let mut s = c.u * 0.075 / m.cap;
        // Up to most of the circle.
        let max_angle = 5.2;
        if length * s / radius > max_angle {
            s = max_angle * radius / length;
        }
        let spin = c.local * 0.18 * c.motion + c.jitter(5) * 0.4;
        let start = -std::f32::consts::FRAC_PI_2 - length * s / radius * 0.5 + spin;
        let current = c.current();

        // The disc and its rings.
        let beat = current.map_or(0.0, |i| {
            (1.0 - clamp01(c.age(&words[i]) / 0.25)) * 0.06 * c.motion.min(1.0)
        });
        let grow = ease_out_back(clamp01(c.local / 0.5));
        self.ring(
            center,
            radius * 0.66 * grow * (1.0 + beat),
            0.0,
            with_alpha(c.accent(), 1.0),
        );
        self.ring(
            center,
            radius * 0.84,
            (c.u * 0.002).max(1.0),
            with_alpha(c.text(), 0.35),
        );
        self.ring(
            center,
            radius * 1.32,
            (c.u * 0.002).max(1.0),
            with_alpha(c.text(), 0.25),
        );

        for (i, x0) in placed {
            let Some(shape) = shapes[i].as_ref() else {
                continue;
            };
            let sung = c.sung(&words[i]);
            let alpha = if sung { 1.0 } else { 0.22 };
            for g in &shape.glyphs {
                let along = x0 + (g.center[0] - shape.ink[0]);
                let angle = start + along * s / radius;
                let out = radius + (m.baseline - g.center[1]) * s;
                let pos = [center[0] + angle.cos() * out, center[1] + angle.sin() * out];
                let xf = Xf::new(pos, s, angle + std::f32::consts::FRAC_PI_2, 0.0);
                self.put_glyph(g, pos, &xf, Ink::new(c.text(), alpha));
            }
        }

        // The current word, big in the middle of the disc.
        if let Some(i) = current {
            if let Some(shape) = shapes[i].as_ref() {
                let disc = radius * 0.66 * grow;
                let ws = (disc * 1.5 / shape.width()).min(disc * 0.7 / shape.height());
                let age = c.age(&words[i]).max(0.0);
                let pop = ease_out_back(clamp01(age / 0.22));
                let ink = contrast(c.accent(), c.pal.bg, c.pal.paper);
                self.put_centered(
                    shape,
                    center,
                    ws * pop.max(0.01),
                    0.0,
                    0.0,
                    Ink::new(ink, clamp01(age / 0.08)),
                );
            }
        }
    }

    fn neon(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let Some((flow, s)) = fit(
            &shapes,
            m,
            c.w * 0.78,
            c.h * 0.46,
            3,
            c.h * 0.16,
            Align::Center,
        ) else {
            return;
        };
        let tube = if c.shot.accent == Slot::Cool {
            c.pal.cool
        } else {
            c.pal.pop
        };
        let tube = saturate(tube);
        let core = mix(tube, [1.0; 3], 0.55);
        let block = Xf::new([c.w * 0.5, c.h * 0.48], s, -0.07, 0.0);
        let hum = if c.flashes {
            1.0 + 0.08 * (c.t * 43.0).sin()
        } else {
            1.0
        };
        for &(i, offset) in &flow.words {
            let Some(shape) = shapes[i].as_ref() else {
                continue;
            };
            let word = &words[i];
            let xf = block.at(offset);
            let anchor = [shape.ink[0], m.baseline];
            if !c.sung(word) {
                self.put(
                    shape,
                    anchor,
                    &xf,
                    Ink::new(mix(tube, c.pal.bg, 0.65), 0.45),
                );
                continue;
            }
            let age = c.age(word).max(0.0);
            let on = if c.flashes {
                flicker(age)
            } else {
                clamp01(age / 0.2)
            };
            let ink = Ink::new(core, on).glow(tube, 0.95 * on, 2.2 * hum);
            self.put(shape, anchor, &xf, ink);
        }
        // A neon rule under the text, drawn as the line goes.
        let progress = c
            .current()
            .map_or(0.0, |i| (i + 1) as f32 / words.len().max(1) as f32);
        let width = flow.width * s * ease_out_cubic(progress);
        if width > 1.0 {
            let y = flow.height * s * 0.5 + m.cap * s * 0.55;
            let base = block.map([-flow.width * 0.5, 0.0]);
            let dir = [block.cos, block.sin];
            let down = [-block.sin * y, block.cos * y];
            let mid = [
                base[0] + dir[0] * width * 0.5 + down[0],
                base[1] + dir[1] * width * 0.5 + down[1],
            ];
            let thick = (c.u * 0.006).max(2.0);
            let tint = mix(c.pal.cool, [1.0; 3], 0.2);
            self.box_at(
                mid,
                [width + thick * 6.0, thick * 7.0],
                block.rot,
                with_alpha(tint, 0.12),
                thick * 3.5,
            );
            self.box_at(
                mid,
                [width, thick],
                block.rot,
                with_alpha(mix(tint, [1.0; 3], 0.5), 0.9),
                thick * 0.5,
            );
        }
    }

    fn tile(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        // A short phrase: the chunk of up to four words around the one being sung.
        let current = c.current().unwrap_or(0);
        let chunk = current / 4;
        let range = chunk * 4..((chunk + 1) * 4).min(words.len());
        let shapes: Vec<(usize, Arc<Shape>)> = range
            .clone()
            .filter_map(|i| self.shape(text, face, &words[i].text).map(|s| (i, s)))
            .collect();
        if shapes.is_empty() {
            return;
        }
        let phrase: f32 =
            shapes.iter().map(|(_, s)| s.width()).sum::<f32>() + m.space * (shapes.len() as f32);
        let rows = 7;
        let row_h = c.h * 1.25 / rows as f32;
        let s = row_h * 0.6 / m.cap;
        let span = phrase * s + row_h * 0.6;
        let tilt = -0.14;
        let center = c.center();
        let rot = Xf::new(center, 1.0, tilt, 0.0);
        let outline = (c.u * 0.0025).max(1.2);
        for row in 0..rows {
            let k = row as f32 - (rows as f32 - 1.0) * 0.5;
            let y = k * row_h;
            let dir = if row % 2 == 0 { 1.0 } else { -1.0 };
            let speed = c.w * 0.07 * c.motion * (1.0 + 0.3 * (row % 3) as f32);
            let shift = (c.local * speed * dir + c.rand(200 + row as u32) * span).rem_euclid(span);
            let middle = row == rows / 2;
            if middle {
                // The bar slides in under the middle row.
                let r = ease_out_expo(clamp01(c.local / 0.5));
                let bar_w = c.w * 1.6 * r;
                let bar = rot.map([-c.w * 0.8 + bar_w * 0.5, y]);
                self.box_at(
                    bar,
                    [bar_w, row_h * 0.92],
                    tilt,
                    with_alpha(c.accent(), 1.0),
                    0.0,
                );
            }
            let mut x = -c.w * 0.85 - shift;
            while x < c.w * 0.85 {
                let mut pen = x;
                for (i, shape) in &shapes {
                    let sung = c.sung(&words[*i]);
                    let now = *i == current;
                    let p = rot.map([pen, y + m.cap * s * 0.5]);
                    let xf = Xf::new(p, s, tilt, 0.0);
                    let anchor = [shape.ink[0], m.baseline];
                    let ink = if middle {
                        let on = contrast(c.accent(), c.pal.bg, c.pal.paper);
                        Ink::new(on, if sung { 1.0 } else { 0.35 })
                    } else if now {
                        Ink::new(c.text(), 0.95)
                    } else {
                        Ink::new(c.text(), if sung { 0.4 } else { 0.18 }).outline(outline)
                    };
                    self.put(shape, anchor, &xf, ink);
                    pen += (shape.width() + m.space) * s;
                }
                x += span;
            }
        }
    }

    fn typewriter(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let Some((flow, s)) = fit(
            &shapes,
            m,
            c.w * 0.76,
            c.h * 0.56,
            4,
            c.h * 0.1,
            Align::Left,
        ) else {
            return;
        };
        let origin = [c.w * 0.12 + flow.width * s * 0.5, c.h * 0.5];
        let block = Xf::new(origin, s, 0.0, 0.0);
        let ink = c.text();
        let mut cursor: Option<[f32; 2]> = None;
        let mut typing = false;
        for &(i, offset) in &flow.words {
            let Some(shape) = shapes[i].as_ref() else {
                continue;
            };
            let word = &words[i];
            let next = words.get(i + 1).map_or(word.at + 0.5, |n| n.at);
            let span = (next - word.at)
                .clamp(0.05, 0.6)
                .min(0.06 * shape.glyphs.len() as f32);
            let per = span / shape.glyphs.len().max(1) as f32;
            let xf = block.at(offset);
            let anchor = [shape.ink[0], m.baseline];
            if word.emphasis && c.sung(word) {
                // Highlighter behind the word.
                let r = ease_out_cubic(clamp01(c.age(word) / 0.25));
                let wpx = shape.width() * s * r;
                let left = xf.map([0.0, -m.cap * 0.5]);
                let mark = [left[0] + wpx * 0.5, left[1]];
                let hi = if distance(c.pal.pop, c.stage()) < 0.3 {
                    c.pal.hot
                } else {
                    c.pal.pop
                };
                self.box_at(
                    mark,
                    [wpx + m.cap * s * 0.3, m.cap * s * 1.25],
                    -0.02,
                    with_alpha(hi, 0.8),
                    0.0,
                );
            }
            for (k, g) in shape.glyphs.iter().enumerate() {
                let at = word.at + per * k as f32;
                if c.t < at {
                    break;
                }
                let strike = clamp01((c.t - at) / 0.05);
                let pos = xf.map([
                    g.center[0] - anchor[0],
                    g.center[1] - anchor[1] - (1.0 - strike) * m.cap * 0.08 * c.motion,
                ]);
                self.put_glyph(g, pos, &xf, Ink::new(ink, 0.5 + strike * 0.5));
                cursor = Some(xf.map([
                    g.center[0] - anchor[0] + g.size[0] * 0.5 - g.spread + m.cap * 0.1,
                    -m.cap * 0.5,
                ]));
                typing = c.t - at < 0.15;
            }
        }
        let blink = typing || (c.t * 2.2).fract() < 0.55;
        if let (Some(at), true) = (cursor, blink) {
            let size = [m.cap * s * 0.55, m.cap * s * 1.2];
            self.box_at(
                [at[0] + size[0] * 0.5, at[1]],
                size,
                0.0,
                with_alpha(c.accent(), 0.95),
                0.0,
            );
        }
    }

    fn burst(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let key = words.iter().position(|w| w.emphasis).unwrap_or_else(|| {
            (0..words.len())
                .max_by_key(|&i| words[i].text.chars().count())
                .unwrap_or(0)
        });
        let radius = c.u * 0.34;
        let center = [c.w * (0.5 + c.jitter(3) * 0.08), c.h * 0.46];
        let key_age = c.age(&words[key]);
        let punch = if key_age >= 0.0 {
            1.0 + 0.12 * (1.0 - ease_out_cubic(clamp01(key_age / 0.3)))
        } else {
            1.0
        };
        let grow = ease_out_back(clamp01(c.local / 0.35)) * punch;
        let spin = c.local * 0.22 * c.motion + c.rand(4) * 3.0;
        let fill = if distance(c.pal.pop, c.stage()) < 0.3 {
            c.pal.hot
        } else {
            c.pal.pop
        };
        let edge = contrast(fill, c.pal.bg, c.pal.ink);
        // A second, darker burst behind for depth.
        self.star(
            [center[0] + radius * 0.06, center[1] + radius * 0.08],
            radius * grow * 1.04,
            16.0,
            0.74,
            spin,
            [0.0, 0.0, 0.0, 0.4],
            None,
        );
        self.star(
            center,
            radius * grow,
            16.0,
            0.74,
            spin,
            with_alpha(fill, 1.0),
            Some((with_alpha(edge, 1.0), (c.u * 0.004).max(1.5))),
        );

        if let Some(shape) = self.shape(text, face, &words[key].text) {
            let s = (radius * 1.25 / shape.width()).min(radius * 0.62 / shape.height());
            let shown = key_age >= -0.05 || c.local > 0.4;
            if shown {
                let r = clamp01((key_age + 0.05) / 0.2).max(if c.local > 0.4 { 1.0 } else { 0.0 });
                let ink = contrast(fill, c.pal.bg, c.pal.paper);
                self.put_centered(
                    &shape,
                    center,
                    s * grow * (0.6 + 0.4 * ease_out_back(r)),
                    -0.1,
                    -0.08,
                    Ink::new(ink, clamp01(r * 2.0)),
                );
            }
        }

        // The rest of the line on a strip below.
        let label = c.film.faces.label;
        let m = self.metrics(text, label);
        let rest: Vec<Word> = words
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != key)
            .map(|(_, w)| w.clone())
            .collect();
        let shapes = self.shapes(text, label, &rest);
        if let Some((flow, s)) = fit(
            &shapes,
            m,
            c.w * 0.7,
            c.h * 0.12,
            2,
            c.h * 0.05,
            Align::Center,
        ) {
            let y = center[1] + radius * 1.12 + flow.height * s * 0.5;
            let y = y.min(c.h - flow.height * s * 0.5 - c.h * 0.05);
            let strip = c.pal.bg;
            let pad = m.cap * s * 0.5;
            let any = rest.iter().any(|w| c.sung(w));
            if any {
                self.box_at(
                    [c.w * 0.5, y],
                    [flow.width * s + pad * 2.0, flow.height * s + pad * 1.4],
                    0.02,
                    with_alpha(strip, 0.85),
                    0.0,
                );
            }
            let xf = Xf::new([c.w * 0.5, y], s, 0.02, 0.0);
            for &(i, offset) in &flow.words {
                let (Some(shape), true) = (shapes[i].as_ref(), c.sung(&rest[i])) else {
                    continue;
                };
                let r = clamp01((c.age(&rest[i]) + 0.03) / 0.15);
                let ink = contrast(strip, c.pal.paper, c.pal.ink);
                self.put(
                    shape,
                    [shape.ink[0], m.baseline],
                    &xf.at(offset),
                    Ink::new(ink, r),
                );
            }
        }
    }

    fn blocks(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let bands = n.clamp(1, 5);
        let band_h = c.h / bands as f32;
        let colors = [c.accent(), c.pal.cool, c.pal.pop, c.pal.paper, c.pal.hot];
        for b in 0..bands {
            // Words of this band, in order.
            let from = b * n / bands;
            let to = (b + 1) * n / bands;
            if from >= to {
                continue;
            }
            let first = &words[from];
            let age = c.age(first);
            if age < -0.06 {
                continue;
            }
            let side = if (b + c.shot.seed as usize).is_multiple_of(2) {
                -1.0
            } else {
                1.0
            };
            let r = ease_out_expo(clamp01((age + 0.06) / 0.3));
            let slide = (1.0 - r) * c.w * side * c.motion.max(0.0);
            let fade = if c.motion > 0.0 { 1.0 } else { r };
            let color = colors[(b + c.shot.seed as usize) % colors.len()];
            let color = if distance(color, c.stage()) < 0.2 {
                c.pal.paper
            } else {
                color
            };
            let y = band_h * (b as f32 + 0.5);
            self.box_at(
                [c.w * 0.5 + slide, y],
                [c.w, band_h + 1.0],
                0.0,
                with_alpha(color, fade),
                0.0,
            );
            let shapes: Vec<Option<Arc<Shape>>> = (from..to)
                .map(|i| self.shape(text, face, &words[i].text))
                .collect();
            let width: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
                + m.space * (shapes.len().saturating_sub(1)) as f32;
            if width <= 0.0 {
                continue;
            }
            let s = (band_h * 0.56 / m.cap).min(c.w * 0.88 / width);
            let ink = contrast(color, c.pal.bg, c.pal.paper);
            let ink = if distance(ink, color) < 0.3 {
                [0.04; 3]
            } else {
                ink
            };
            let mut pen = if side < 0.0 {
                c.w * 0.06
            } else {
                c.w * 0.94 - width * s
            };
            pen += slide;
            for (k, shape) in shapes.iter().enumerate() {
                let Some(shape) = shape else { continue };
                let word = &words[from + k];
                if c.sung(word) {
                    let wr = clamp01((c.age(word) + 0.03) / 0.12);
                    let xf = Xf::new([pen, y + m.cap * s * 0.5], s, 0.0, -0.1);
                    self.put(
                        shape,
                        [shape.ink[0], m.baseline],
                        &xf,
                        Ink::new(ink, wr * fade),
                    );
                }
                pen += (shape.width() + m.space) * s;
            }
        }
    }

    fn stack(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let faces = c.film.faces;
        // Rows of a few words; small joining words sit alone in a smaller serif.
        let n = words.len();
        let chars_total: usize = words.iter().map(|w| w.text.chars().count() + 1).sum();
        let per_row = (chars_total / 4).max(11);
        let mut rows: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
        let mut start = 0;
        let mut chars = 0;
        for (i, w) in words.iter().enumerate() {
            let clean = clean_word(&w.text);
            let small = n > 3
                && !w.emphasis
                && clean.chars().count() <= 3
                && STOPWORDS.contains(&clean.as_str());
            if small {
                if i > start {
                    rows.push((start..i, false));
                }
                rows.push((i..i + 1, true));
                start = i + 1;
                chars = 0;
                continue;
            }
            chars += w.text.chars().count() + 1;
            if chars >= per_row {
                rows.push((start..i + 1, false));
                start = i + 1;
                chars = 0;
            }
        }
        if start < n {
            rows.push((start..n, false));
        }
        let target = c.w * 0.58;
        let mut laid: Vec<LaidRow> = Vec::new();
        let mut total_h = 0.0;
        for (range, small) in &rows {
            let emphatic = words[range.clone()].iter().any(|w| w.emphasis);
            let face = if *small {
                faces.serif
            } else if emphatic {
                faces.display
            } else {
                c.shot.face
            };
            let m = self.metrics(text, face);
            let shapes: Vec<Option<Arc<Shape>>> = range
                .clone()
                .map(|i| self.shape(text, face, &words[i].text))
                .collect();
            let width: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
                + m.space * shapes.len().saturating_sub(1) as f32;
            if width <= 0.0 {
                laid.push((shapes, m, 0.0, *small));
                continue;
            }
            let s = if *small {
                c.h * 0.05 / m.cap
            } else {
                (target / width).min(c.h * 0.2 / m.cap)
            };
            total_h += m.cap * s * 1.28;
            laid.push((shapes, m, s, *small));
        }
        let shrink = (c.h * 0.84 / total_h.max(1.0)).min(1.0);
        let mut y = c.h * 0.5 - total_h * shrink * 0.5;
        let lean = c.jitter(7) * 0.03;
        for ((range, _), (shapes, m, s, small)) in rows.iter().zip(laid.iter()) {
            let s = s * shrink;
            if s <= 0.0 {
                continue;
            }
            let row_h = m.cap * s * 1.28;
            let base = y + m.cap * s * 1.0;
            let width: f32 = shapes.iter().flatten().map(|sh| sh.width()).sum::<f32>() * s
                + m.space * s * shapes.len().saturating_sub(1) as f32;
            let mut pen = c.w * 0.5 - width * 0.5;
            let emphatic = words[range.clone()].iter().any(|w| w.emphasis);
            let color = if emphatic { c.accent() } else { c.text() };
            for (k, shape) in shapes.iter().enumerate() {
                let Some(shape) = shape else { continue };
                let word = &words[range.start + k];
                if c.sung(word) {
                    let r = clamp01((c.age(word) + 0.03) / 0.2);
                    let rise = (1.0 - ease_out_cubic(r)) * m.cap * s * 0.5 * c.motion.min(1.0);
                    let xf = Xf::new(
                        [pen, base + rise],
                        s,
                        lean,
                        if *small { 0.0 } else { -0.05 },
                    );
                    let ink = Ink::new(color, if c.motion > 0.0 { clamp01(r * 2.5) } else { r });
                    self.put(shape, [shape.ink[0], m.baseline], &xf, ink);
                }
                pen += (shape.width() + m.space) * s;
            }
            y += row_h;
        }
    }

    fn interlude(&mut self, text: &mut TextEngine, c: &Ctx) {
        let film = c.film;
        let look = c.shot.seed % 3;
        match (film.style, look) {
            (Style::TypeOnly, _) | (_, 0) => {
                // The title rolls by in huge hollow letters.
                let face = film.faces.display;
                let words: Vec<Word> = film
                    .title
                    .split_whitespace()
                    .take(6)
                    .map(|w| Word {
                        text: w.to_string(),
                        at: 0.0,
                        emphasis: false,
                    })
                    .collect();
                let shapes = self.shapes(text, face, &words);
                let m = self.metrics(text, face);
                let s = c.h * 0.46 / m.cap;
                let total: f32 = shapes
                    .iter()
                    .flatten()
                    .map(|sh| (sh.width() + m.space) * s)
                    .sum();
                if total > 0.0 {
                    let gap = c.w * 0.2;
                    let span = total + gap;
                    let shift = (c.local * c.w * 0.09 * c.motion.max(0.2)).rem_euclid(span);
                    let mut x = -shift;
                    let outline = (c.u * 0.0035).max(1.5);
                    while x < c.w {
                        let mut pen = x;
                        for shape in shapes.iter().flatten() {
                            let xf = Xf::new([pen, c.h * 0.5 + m.cap * s * 0.5], s, 0.0, -0.1);
                            self.put(
                                shape,
                                [shape.ink[0], m.baseline],
                                &xf,
                                Ink::new(c.text(), 0.3).outline(outline),
                            );
                            pen += (shape.width() + m.space) * s;
                        }
                        x += span;
                    }
                }
                let star = c.pal.pop;
                self.star(
                    [c.w * 0.86, c.h * 0.2],
                    c.u * 0.09,
                    12.0,
                    0.6,
                    c.local * 0.5 * c.motion.max(0.2),
                    with_alpha(star, 0.9),
                    None,
                );
            }
            (_, 1) => {
                // The cover itself, held up like a print.
                let side = c.u * 0.5;
                let breathe = 1.0 + 0.03 * (c.local * 0.6).sin() * c.motion.min(1.0);
                let rot = (c.local * 0.2).sin() * 0.03 * c.motion.min(1.0) - 0.02;
                let center = [c.w * 0.5, c.h * 0.47];
                self.box_at(
                    [center[0] + side * 0.04, center[1] + side * 0.05],
                    [side * breathe; 2],
                    rot,
                    [0.0, 0.0, 0.0, 0.5],
                    0.0,
                );
                self.box_at(
                    center,
                    [side * breathe * 1.06; 2],
                    rot,
                    with_alpha(c.pal.paper, 1.0),
                    0.0,
                );
                self.cover(
                    center,
                    [side * breathe; 2],
                    rot,
                    [0.0, 0.0, 1.0, 1.0],
                    CoverLook::plain(1.0),
                );
                self.marquee(text, c, c.h * 0.9);
            }
            _ => {
                // The artist's name written large in script.
                let face = film.faces.script;
                let words: Vec<Word> = film
                    .artist
                    .split_whitespace()
                    .take(4)
                    .map(|w| Word {
                        text: w.to_string(),
                        at: 0.0,
                        emphasis: false,
                    })
                    .collect();
                let shapes = self.shapes(text, face, &words);
                let m = self.metrics(text, face);
                if let Some((flow, s)) = fit(
                    &shapes,
                    m,
                    c.w * 0.7,
                    c.h * 0.4,
                    2,
                    c.h * 0.16,
                    Align::Center,
                ) {
                    let r = clamp01(c.local / 1.2);
                    let block = Xf::new([c.w * 0.5, c.h * 0.46], s, -0.08, 0.0);
                    let glow = matches!(film.style, Style::NeonNight);
                    let n = flow.words.len().max(1) as f32;
                    for (k, &(i, offset)) in flow.words.iter().enumerate() {
                        let Some(shape) = shapes[i].as_ref() else {
                            continue;
                        };
                        let wr = clamp01(r * n - k as f32);
                        let mut ink = Ink::new(c.accent(), wr);
                        if glow {
                            ink = ink.glow(c.accent(), 0.8 * wr, 1.8);
                        }
                        self.put(shape, [shape.ink[0], m.baseline], &block.at(offset), ink);
                    }
                }
                self.marquee(text, c, c.h * 0.9);
            }
        }

        // Three dots as the next line nears.
        let left = c.len - c.local;
        if left < 2.4 && c.len > 3.0 {
            let r = clamp01((2.4 - left) / 0.4);
            for k in 0..3 {
                let on = clamp01((2.0 - left) * 1.6 - k as f32 * 0.5);
                let pulse = 1.0
                    + 0.25
                        * (1.0 - clamp01((c.t * 3.0 - k as f32 * 0.3).fract() * 3.0))
                        * c.motion.min(1.0);
                let x = c.w * 0.5 + (k as f32 - 1.0) * c.u * 0.04;
                self.ring(
                    [x, c.h * 0.78],
                    c.u * 0.009 * pulse,
                    0.0,
                    with_alpha(c.text(), r * (0.3 + 0.7 * on)),
                );
            }
        }
    }

    /// The title and artist rolling along a strip.
    fn marquee(&mut self, text: &mut TextEngine, c: &Ctx, y: f32) {
        let face = c.film.faces.mono;
        let m = self.metrics(text, face);
        let line = format!("{} — {} — ", c.film.title, c.film.artist).to_uppercase();
        let words: Vec<Word> = line
            .split_whitespace()
            .take(14)
            .map(|w| Word {
                text: w.to_string(),
                at: 0.0,
                emphasis: false,
            })
            .collect();
        let shapes = self.shapes(text, face, &words);
        let s = c.h * 0.018 / m.cap;
        let total: f32 = shapes
            .iter()
            .flatten()
            .map(|sh| (sh.width() + m.space) * s)
            .sum();
        if total <= 0.0 {
            return;
        }
        let strip_h = m.cap * s * 3.0;
        self.box_at(
            [c.w * 0.5, y],
            [c.w, strip_h],
            0.0,
            with_alpha(c.pal.bg, 0.75),
            0.0,
        );
        let span = total + m.space * s * 2.0;
        let shift = (c.local * c.w * 0.04 * c.motion.max(0.2)).rem_euclid(span);
        let mut x = -shift;
        while x < c.w {
            let mut pen = x;
            for shape in shapes.iter().flatten() {
                let xf = Xf::new([pen, y + m.cap * s * 0.5], s, 0.0, 0.0);
                self.put(
                    shape,
                    [shape.ink[0], m.baseline],
                    &xf,
                    Ink::new(contrast(c.pal.bg, c.pal.paper, c.pal.ink), 0.85),
                );
                pen += (shape.width() + m.space) * s;
            }
            x += span;
        }
    }

    // Between shots.

    fn transitions(&mut self, c: &Ctx, next: Option<&Shot>) {
        let pal = c.pal;
        // Leaving: a wipe starts just before the next shot.
        if let Some(next) = next {
            if next.enter == Enter::Wipe {
                let lead = next.start - c.t;
                if lead < 0.16 {
                    let p = clamp01((0.16 - lead) / 0.32);
                    self.wipe(c, p, next.seed);
                }
            }
        }
        let since = c.local;
        match c.shot.enter {
            Enter::Wipe if since < 0.16 => {
                let p = 0.5 + clamp01(since / 0.32);
                self.wipe(c, p.min(1.0), c.shot.seed);
            }
            Enter::Flash if since < 0.22 && c.flashes => {
                let a = (1.0 - since / 0.22).powi(2) * 0.85;
                let color = if c.rand(300) > 0.5 {
                    pal.paper
                } else {
                    pal.pop
                };
                self.rect([0.0, 0.0, c.w, c.h], 0.0, with_alpha(color, a), 0.0);
            }
            _ => {}
        }
    }

    fn wipe(&mut self, c: &Ctx, p: f32, seed: u32) {
        let x = -0.7 * c.w + ease_in_out_cubic(p) * 2.4 * c.w;
        let colors = [c.pal.hot, c.pal.cool, c.pal.pop];
        let main = colors[seed as usize % 3];
        let second = colors[(seed as usize + 1) % 3];
        // A thinner bar of a second colour trails the main one.
        self.box_at(
            [x - c.w * 0.79, c.h * 0.5],
            [c.w * 0.2, c.h * 1.5],
            0.12,
            with_alpha(second, 1.0),
            0.0,
        );
        self.box_at(
            [x, c.h * 0.5],
            [c.w * 1.3, c.h * 1.5],
            0.12,
            with_alpha(main, 1.0),
            0.0,
        );
    }

    fn finish(&mut self, c: &Ctx, options: &Options) {
        if options.grain {
            let mut q = Instance::new(Paint::Grain, c.center(), [c.w, c.h]);
            let amount = match c.shot.back {
                Back::Paper | Back::Halftone => 0.16,
                Back::Night => 0.1,
                _ => 0.075,
            };
            q.params = [amount, (c.u / 700.0).max(1.0), 0.0, 0.0];
            self.instances.push(q);
        }
        if !matches!(c.shot.back, Back::Cover | Back::Night | Back::Paper) {
            self.vignette(c, 0.35, 0.3);
        }
    }
}

impl Default for Composer {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct CoverLook {
    dim: f32,
    alpha: f32,
    duo: Option<([f32; 3], [f32; 3], f32)>,
    halftone: Option<(f32, f32)>,
    lod: f32,
}

impl CoverLook {
    fn plain(dim: f32) -> Self {
        Self {
            dim,
            alpha: 1.0,
            duo: None,
            halftone: None,
            lod: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    zoom: f32,
    offset: [f32; 2],
    rot: f32,
}

/// Punches, shakes and settles: the moves a hand-cut video makes on the beat.
fn camera(c: &Ctx, options: &Options) -> Camera {
    let mut cam = Camera {
        zoom: 1.0,
        offset: [0.0, 0.0],
        rot: 0.0,
    };
    if options.reduce_motion {
        return cam;
    }
    let k = c.motion;
    let since = c.local;
    match c.shot.enter {
        Enter::Zoom => {
            let r = ease_out_cubic(clamp01(since / 0.45));
            cam.zoom *= 1.0 + 0.16 * (1.0 - r) * k;
            cam.rot += (1.0 - r) * 0.03 * k * c.jitter(400);
        }
        Enter::Shake if since < 0.4 => {
            let decay = (1.0 - since / 0.4).powi(2);
            let a = c.u * 0.018 * decay * k;
            cam.offset[0] += (since * 71.0).sin() * a;
            cam.offset[1] += (since * 53.0 + 1.3).sin() * a;
            cam.rot += (since * 61.0).sin() * 0.012 * decay * k;
        }
        Enter::Cut | Enter::Flash | Enter::Wipe => {
            cam.zoom *= 1.0 + 0.035 * (1.0 - ease_out_cubic(clamp01(since / 0.18))) * k;
        }
        _ => {}
    }
    // Emphasized words kick the camera.
    for word in c.shot.words.iter().filter(|w| w.emphasis) {
        let age = c.t - word.at;
        if (0.0..0.22).contains(&age) {
            let r = 1.0 - age / 0.22;
            cam.zoom *= 1.0 + 0.045 * r * r * k * (0.6 + c.shot.energy);
        }
    }
    // A slow drift so held shots breathe.
    cam.offset[0] += (c.t * 0.31).sin() * c.u * 0.004 * k;
    cam.offset[1] += (c.t * 0.23).cos() * c.u * 0.004 * k;
    cam
}

fn transform(list: &mut [Instance], cam: Camera, center: [f32; 2]) {
    if cam
        == (Camera {
            zoom: 1.0,
            offset: [0.0, 0.0],
            rot: 0.0,
        })
    {
        return;
    }
    let (sin, cos) = cam.rot.sin_cos();
    for q in list {
        let d = [
            (q.center[0] - center[0]) * cam.zoom,
            (q.center[1] - center[1]) * cam.zoom,
        ];
        q.center = [
            center[0] + d[0] * cos - d[1] * sin + cam.offset[0],
            center[1] + d[0] * sin + d[1] * cos + cam.offset[1],
        ];
        q.size = [q.size[0] * cam.zoom, q.size[1] * cam.zoom];
        q.xform[0] += cam.rot;
        if q.paint() == Paint::Glyph as u32 as f32 {
            q.xform[3] *= cam.zoom;
        }
    }
}

/// The shot playing at `t`: the last one that has started.
pub fn current_shot(shots: &[Shot], t: f32) -> usize {
    shots.partition_point(|s| s.start <= t).saturating_sub(1)
}

/// Every typeface a shot may draw with.
fn faces_of(film: &Film, shot: &Shot) -> Vec<Face> {
    let f = film.faces;
    let mut faces = vec![shot.face];
    match shot.kind {
        Kind::Scatter => faces.extend([f.display, f.label, f.serif]),
        Kind::Stack => faces.extend([f.display, f.serif]),
        Kind::Burst | Kind::Title => faces.push(f.label),
        _ => {}
    }
    let mut unique = Vec::with_capacity(faces.len());
    for face in faces {
        if !unique.contains(&face) {
            unique.push(face);
        }
    }
    unique
}

/// The word as shown: sentence punctuation trimmed from its ends, capitals for faces set in
/// capitals. Symbols that belong to the word stay: $uicideboy$, #1, 100%, A$AP.
fn display(face: Face, raw: &str) -> String {
    let loose = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | '.'
                    | ';'
                    | ':'
                    | '"'
                    | '“'
                    | '”'
                    | '„'
                    | '«'
                    | '»'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '…'
                    | '–'
                    | '—'
                    | '-'
                    | '_'
                    | '/'
                    | '\\'
                    | '¿'
                    | '¡'
                    | '‘'
            )
    };
    let trimmed = raw.trim_matches(loose);
    let trimmed = trimmed.trim_start_matches(['!', '?']);
    let text = if trimmed.is_empty() {
        raw.trim()
    } else {
        trimmed
    };
    if face.caps() {
        text.to_uppercase()
    } else {
        text.to_string()
    }
}

/// Breaks the words into at most `max_lines` balanced lines and finds the largest size that
/// fits `width` by `height` pixels, with capitals no taller than `max_cap`.
fn fit(
    shapes: &[Option<Arc<Shape>>],
    m: Metrics,
    width: f32,
    height: f32,
    max_lines: usize,
    max_cap: f32,
    align: Align,
) -> Option<(Flow, f32)> {
    let total: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
        + m.space * shapes.iter().flatten().count().saturating_sub(1) as f32;
    if total <= 0.0 {
        return None;
    }
    let widest = shapes
        .iter()
        .flatten()
        .map(|s| s.width())
        .fold(0.0, f32::max);
    let mut best: Option<(Flow, f32)> = None;
    for lines in 1..=max_lines.max(1) {
        let limit = (total / lines as f32 * 1.08).max(widest);
        let flow = flow(shapes, m, limit, align);
        if flow.lines.len() > max_lines {
            continue;
        }
        let s = (width / flow.width)
            .min(height / flow.height)
            .min(max_cap / m.cap);
        let better = best.as_ref().is_none_or(|(_, bs)| s > *bs * 1.1);
        if better {
            best = Some((flow, s));
        }
    }
    best
}

fn flow(shapes: &[Option<Arc<Shape>>], m: Metrics, limit: f32, align: Align) -> Flow {
    let line_h = m.cap * 1.42;
    let mut lines: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut widths = vec![0.0f32];
    for (i, shape) in shapes.iter().enumerate() {
        let Some(shape) = shape else { continue };
        let w = shape.width();
        let line = lines.len() - 1;
        let at = if lines[line].is_empty() {
            0.0
        } else {
            widths[line] + m.space
        };
        if at + w > limit && !lines[line].is_empty() {
            lines.push(vec![(i, 0.0)]);
            widths.push(w);
        } else {
            lines[line].push((i, at));
            widths[line] = at + w;
        }
    }
    let width = widths.iter().cloned().fold(0.0, f32::max);
    let height = line_h * (lines.len() as f32 - 1.0) + m.cap;
    let mut words = Vec::new();
    let mut ranges = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        let start = words.len();
        let left = match align {
            Align::Center => -widths[k] * 0.5,
            Align::Left => -width * 0.5,
        };
        // Baselines: the block's capitals are centred on its origin.
        let baseline = -height * 0.5 + m.cap + line_h * k as f32;
        for &(i, x) in line {
            words.push((i, [left + x, baseline]));
        }
        ranges.push(start..words.len());
    }
    Flow {
        words,
        lines: ranges,
        width,
        height,
    }
}

fn rand(seed: u32, i: u32) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A unit direction, one of eight, for words flying in.
fn direction(seed: u32, i: u32) -> [f32; 2] {
    let k = (rand(seed, i) * 8.0) as u32 % 8;
    let a = k as f32 * std::f32::consts::FRAC_PI_4;
    [a.cos(), a.sin()]
}

fn shuffle(items: &mut [usize], seed: u32) {
    for i in (1..items.len()).rev() {
        let j = (rand(seed, 1000 + i as u32) * (i + 1) as f32) as usize % (i + 1);
        items.swap(i, j);
    }
}

/// A neon tube catching: on, off, on, dim, on.
fn flicker(age: f32) -> f32 {
    match age {
        a if a < 0.04 => a / 0.04,
        a if a < 0.08 => 0.25,
        a if a < 0.13 => 1.0,
        a if a < 0.17 => 0.55,
        _ => 1.0,
    }
}

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}

fn ease_in_cubic(x: f32) -> f32 {
    clamp01(x).powi(3)
}

fn ease_in_out_cubic(x: f32) -> f32 {
    let x = clamp01(x);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

fn ease_out_expo(x: f32) -> f32 {
    let x = clamp01(x);
    if x >= 1.0 {
        1.0
    } else {
        1.0 - 2f32.powf(-10.0 * x)
    }
}

fn ease_out_back(x: f32) -> f32 {
    let x = clamp01(x);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn with_alpha(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (luma(a) - luma(b)).abs()
        + ((a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()) * 0.15
}

/// Whichever of `a` and `b` stands out more against `on`.
fn contrast(on: [f32; 3], a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    if (luma(a) - luma(on)).abs() >= (luma(b) - luma(on)).abs() {
        a
    } else {
        b
    }
}

fn saturate(c: [f32; 3]) -> [f32; 3] {
    let (h, s, v) = super::director::hsv(c);
    super::director::from_hsv(h, s.max(0.65), v.max(0.85))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_keeps_symbols_that_belong_to_the_word() {
        assert_eq!(display(Face::Pacifico, "$uicideboy$"), "$uicideboy$");
        assert_eq!(display(Face::Anton, "$uicideboy$,"), "$UICIDEBOY$");
        assert_eq!(display(Face::Inter, "A$AP"), "A$AP");
        assert_eq!(display(Face::Inter, "#1"), "#1");
        assert_eq!(display(Face::Inter, "100%"), "100%");
        assert_eq!(display(Face::Inter, "(night),"), "night");
        assert_eq!(display(Face::Inter, "rollin'"), "rollin'");
        assert_eq!(display(Face::Inter, "\"yeah!\""), "yeah!");
    }

    fn shape(width: f32) -> Option<Arc<Shape>> {
        Some(Arc::new(Shape {
            glyphs: Vec::new(),
            ink: [0.0, 10.0, width, 100.0],
        }))
    }

    #[test]
    fn fit_balances_lines_and_respects_the_box() {
        let m = Metrics {
            baseline: 100.0,
            cap: 90.0,
            space: 30.0,
        };
        let shapes: Vec<_> = [200.0, 300.0, 150.0, 400.0, 250.0]
            .into_iter()
            .map(shape)
            .collect();
        let (flow, s) = fit(&shapes, m, 1000.0, 600.0, 3, 1000.0, Align::Center).unwrap();
        assert!(flow.width * s <= 1000.0 + 0.5);
        assert!(flow.height * s <= 600.0 + 0.5);
        assert!(
            flow.lines.len() >= 2,
            "a long line wraps to grow: {}",
            flow.lines.len()
        );
        // Every word placed once, in order.
        let order: Vec<usize> = flow.words.iter().map(|(i, _)| *i).collect();
        assert_eq!(order, vec![0, 1, 2, 3, 4]);
        // Capitals never taller than asked.
        let (_, capped) = fit(&shapes, m, 1000.0, 600.0, 3, 20.0, Align::Center).unwrap();
        assert!(capped * m.cap <= 20.0 + 1e-3);
    }

    #[test]
    fn current_shot_is_the_last_started() {
        let shot = |start: f32, end: f32| Shot {
            start,
            end,
            kind: Kind::Giant,
            words: Vec::new(),
            seed: 1,
            energy: 0.5,
            chorus: false,
            back: Back::Solid,
            enter: Enter::Cut,
            face: Face::Anton,
            ink: super::super::film::Slot::Ink,
            accent: super::super::film::Slot::Hot,
        };
        let shots = vec![shot(0.0, 2.0), shot(2.0, 5.0), shot(5.0, 9.0)];
        assert_eq!(current_shot(&shots, -1.0), 0);
        assert_eq!(current_shot(&shots, 0.5), 0);
        assert_eq!(current_shot(&shots, 2.0), 1);
        assert_eq!(current_shot(&shots, 8.0), 2);
        assert_eq!(current_shot(&shots, 99.0), 2);
    }

    #[test]
    fn display_trims_and_capitalizes() {
        assert_eq!(display(Face::Anton, "(don't,"), "DON'T");
        assert_eq!(display(Face::Pacifico, "\"Hello!\""), "Hello!");
        assert_eq!(display(Face::Inter, "..."), "...");
    }

    #[test]
    fn eases_land_on_their_ends() {
        for f in [
            ease_out_cubic,
            ease_in_cubic,
            ease_in_out_cubic,
            ease_out_expo,
            ease_out_back,
        ] {
            assert!(f(0.0).abs() < 1e-4);
            assert!((f(1.0) - 1.0).abs() < 1e-4);
        }
        assert!(ease_out_back(0.7) > 1.0, "overshoots");
    }
}
