//! The places a film plays in: what stands there, how it is lit, and what its letters are
//! made of. A set stays put on the GPU for as long as the act plays; what moves in it with
//! the music moves in the shader.

use glam::{Mat4, Quat, Vec3};

use super::{
    arena,
    cast::World,
    folk,
    kit::Kit,
    letters::{Letters, Make},
    motion::{lerp, rand},
    night, onair, pads, places,
    staging::Style,
    station::{boxed, overlaid, Come, Finish, Station},
    street,
};
use crate::{
    kinetic::{
        director::Rng,
        film::{Face, Film, Look, Mood},
        genre::{Genre, Stock},
    },
    space::{Act as Moves, Air, Body, Engine, Globals, How, List, MeshId, Post, Stuff},
    text::TextEngine,
    tongue,
};

/// A page's colours, linear.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tones {
    pub ground: [f32; 3],
    pub ink: [f32; 3],
    pub pop: [f32; 3],
    pub pop2: [f32; 3],
    pub deco: [f32; 3],
    /// What the shadows and the haze of a night lean to.
    pub air: [f32; 3],
}

pub fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

/// `c` in the shade, with `k` of its light: a yellow goes toward orange on the way, as paint
/// does, where only darker it would be olive. The shader has the same.
pub fn shaded(c: [f32; 3], k: f32) -> [f32; 3] {
    let yellow = ((c[1] - c[2]) / c[0].max(1e-4)).clamp(0.0, 1.0) * ((c[0] / c[1].max(1e-4) - 0.85) * 4.0).clamp(0.0, 1.0);
    [c[0] * k, c[1] * k * (1.0 - 0.7 * yellow * (1.0 - k)), c[2] * k]
}

pub fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| lerp(a[i], b[i], k))
}

pub fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub(super) fn four(c: [f32; 3], w: f32) -> [f32; 4] {
    [c[0], c[1], c[2], w]
}

/// The light, the sky, the air and the film a place is shot on.
#[derive(Clone, Copy, Debug)]
pub struct Rig {
    pub globals: Globals,
    pub post: Post,
    pub floor: bool,
    pub dust: u32,
    /// How far the shadows reach round what the camera is on.
    pub reach: f32,
    /// The ground changes with the line, its pattern this far toward the second colour.
    pub flat: Option<f32>,
}

impl Rig {
    pub(super) fn new() -> Self {
        let mut globals = Globals::default();
        let mut post = Post::default();
        globals.eye[3] = 0.9;
        globals.light = four(Vec3::new(-0.45, 1.0, 0.62).normalize().to_array(), 1.0);
        globals.key = [0.6, 0.6, 0.6, 0.006];
        globals.high = [0.5, 0.5, 0.5, 0.0];
        globals.low = [0.35, 0.35, 0.35, 0.0];
        globals.rim = [1.0, 1.0, 1.0, 0.3];
        globals.sky_low[3] = 3.0;
        globals.sun_col[3] = 30.0;
        globals.fog = [0.0, 20.0, 1.0, 0.0];
        globals.ground = [0.0, 0.0, 0.0, 1.0];
        globals.gobo = [0.0, 1.0, 0.0, 0.0];
        globals.dust = [0.0, 0.03, 1.0, 14.0];
        post.bloom = [1.0, 0.5, 0.0, 0.0];
        post.lens = [10.0, 0.0, 14.0, 0.5];
        post.grade = [1.0, 1.0, 1.0, 0.3];
        post.shade = [0.35, 0.35, 0.38, 0.05];
        post.broken[3] = 1.0;
        Self {
            globals,
            post,
            floor: true,
            dust: 0,
            reach: 1.0,
            flat: None,
        }
    }

    /// Lit so that ground of any colour in the light looks exactly that colour, and runs
    /// into a sky the same.
    pub fn flat(ground: [f32; 3], shade: f32) -> Self {
        let mut rig = Self::new();
        let g = &mut rig.globals;
        let up = g.light[1];
        let key = [1.0, 0.97, 0.9].map(|c| c * (1.0 - shade));
        g.key = [key[0] / up, key[1] / up, key[2] / up, 0.007];
        g.high = [1.0 - key[0], 1.0 - key[1], 1.0 - key[2], 0.0];
        g.low = four(mix(mul(ground, 0.75), [0.45; 3], 0.45), 0.0);
        g.sky_high = four(ground, 0.0);
        g.sky_low = four(ground, 1.0);
        g.ground_a = four(ground, 0.0);
        g.ground_b = four(ground, 0.0);
        rig
    }
}

/// Gives the ground and what is behind it another colour, `k` of the way to `second` where
/// there is a pattern.
pub fn repaint(g: &mut Globals, ground: [f32; 3], second: [f32; 3], k: f32) {
    let put = |to: &mut [f32; 4], c: [f32; 3]| to[..3].copy_from_slice(&c);
    put(&mut g.low, mix(mul(ground, 0.75), [0.45; 3], 0.45));
    put(&mut g.sky_low, ground);
    let high = if g.sky_high[3] > 1.5 && g.sky_high[3] < 2.5 { mix(ground, second, k * 0.5) } else { ground };
    put(&mut g.sky_high, high);
    put(&mut g.ground_a, ground);
    put(&mut g.ground_b, mix(ground, second, k));
}

pub struct Builder<'a> {
    pub kit: &'a Kit,
    pub list: List,
    pub rng: Rng,
    pub tones: Tones,
    pub film: &'a Film,
    pub stations: &'a [Station],
    pub letters: &'a mut Letters,
    pub text: &'a mut TextEngine,
    pub engine: &'a mut Engine,
    /// Where nothing may stand: from a point and its room to another and its room.
    pub clear: Vec<(Vec3, f32, Vec3, f32)>,
    pub energy: f32,
    pub aspect: f32,
}

impl Builder<'_> {
    /// Whether a ball at `p` is out of the way of the words and the camera.
    pub(super) fn free(&self, p: Vec3, r: f32) -> bool {
        self.clear.iter().all(|(a, ra, b, rb)| {
            let d = *b - *a;
            let k = ((p - *a).dot(d) / d.length_squared().max(1e-4)).clamp(0.0, 1.0);
            p.distance(*a + d * k) > lerp(*ra, *rb, k) + r
        })
    }

    /// Whether something flat at `at`, reaching `half` to either side and `high` up and down,
    /// would be seen behind the words of a line.
    pub(super) fn behind(&self, at: Vec3, half: Vec3, high: f32) -> bool {
        self.stations.iter().any(|s| self.under(s, at, half, high))
    }

    /// The share of the lines that it would be seen behind.
    pub(super) fn crossed(&self, at: Vec3, half: Vec3, high: f32) -> f32 {
        self.stations.iter().filter(|s| self.under(s, at, half, high)).count() as f32 / self.stations.len().max(1) as f32
    }

    /// Whether something round of the size `r` at `at` would be seen right behind somebody who
    /// dances: what they do is seen best before a plain ground.
    pub(super) fn shades(&self, at: Vec3, r: f32) -> bool {
        self.stations.iter().filter(|s| !s.places.is_empty()).any(|s| {
            s.moments().iter().any(|&k| {
                let camera = s.pose(lerp(s.first().max(s.start), s.end, k), self.aspect).camera();
                let [right, up, _] = camera.axes();
                let (right, up) = (right * r, up * r);
                let Some(b) = boxed([at - right - up, at + right - up, at + right + up, at - right + up], &camera, self.aspect) else { return false };
                s.places.iter().filter_map(|p| p.seen(&camera, self.aspect)).any(|o| overlaid(&o, &b) > 0.1)
            })
        })
    }

    fn under(&self, s: &Station, at: Vec3, half: Vec3, high: f32) -> bool {
        let corners = [at - half - Vec3::Y * high, at + half - Vec3::Y * high, at + half + Vec3::Y * high, at - half + Vec3::Y * high];
        [0.15, 0.5, 0.9].into_iter().any(|k| {
            let camera = s.pose(lerp(s.start, s.end, k), self.aspect).camera();
            let Some(b) = boxed(corners, &camera, self.aspect) else { return false };
            s.pieces.iter().filter_map(|p| p.seen(&camera, self.aspect)).any(|o| b[0] < o[2] && b[2] > o[0] && b[1] < o[3] && b[3] > o[1])
        })
    }

    pub(super) fn put(&mut self, mesh: MeshId, how: How, at: Vec3, turn: Quat, size: Vec3) -> &mut Body {
        self.list.add(mesh, how, Body::new(Mat4::from_scale_rotation_translation(size, turn, at)))
    }

    /// Something solid of one material: colour, side colour, gloss.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn solid(&mut self, mesh: MeshId, how: How, at: Vec3, turn: Quat, size: Vec3, color: [f32; 3], side: [f32; 3], stuff: Stuff, gloss: f32) -> &mut Body {
        let b = self.put(mesh, how, at, turn, size);
        b.color = four(color, 1.0);
        b.side = four(side, 0.0);
        b.mat = [stuff as u32 as f32, gloss, 0.0, 0.0];
        b
    }

    /// Something that shines by itself, following the beat by `pulse`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lamp(&mut self, mesh: MeshId, at: Vec3, turn: Quat, size: Vec3, color: [f32; 3], glow: f32, pulse: f32) -> &mut Body {
        let b = self.put(mesh, How::SET, at, turn, size);
        b.color = four(color, 1.0);
        b.side = four(color, 0.0);
        b.mat = [Stuff::Glow as u32 as f32, 0.0, 0.0, glow];
        b.fx[1] = pulse;
        b
    }

    /// Light or air.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn air(&mut self, kind: Air, mesh: MeshId, how: How, at: Vec3, turn: Quat, size: Vec3, color: [f32; 3], alpha: f32, adds: f32) -> &mut Body {
        let b = self.put(mesh, how, at, turn, size);
        b.color = four(color, alpha);
        b.side = four(color, 0.0);
        b.mat = [kind as u32 as f32, adds, 0.0, 0.0];
        b
    }

    /// The box round every line and the camera's way past them. What stands round it is some way
    /// off, so of a wide word only what reaches farther than that counts.
    pub(super) fn extent(&self) -> (Vec3, Vec3) {
        const OFF: f32 = 1.5;
        let ways = self.clear.iter().flat_map(|c| [c.0, c.2]);
        let words = self.stations.iter().filter(|s| s.apart.is_none()).flat_map(|s| &s.pieces).flat_map(|p| {
            let m = p.middle();
            p.corners().map(move |c| c - (c - m).clamp_length_max(OFF))
        });
        ways.chain(words).fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(p), b.max(p)))
    }

    /// The farthest and the nearest of what stands in the act, words and whoever sings them.
    pub(super) fn depths(&self) -> (f32, f32) {
        let there = |s: &Station| s.points.iter().map(|p| p.z).chain(s.places.iter().map(|p| p.spot.foot.z - 0.6 * p.spot.size)).collect::<Vec<f32>>();
        let near = |s: &Station| s.points.iter().map(|p| p.z).chain(s.places.iter().map(|p| p.spot.foot.z - 0.4)).collect::<Vec<f32>>();
        (self.stations.iter().flat_map(there).fold(f32::MAX, f32::min), self.stations.iter().flat_map(near).fold(f32::MIN, f32::max))
    }

    /// Rows of the same words over and over on the plane through `m`, painted flat: a wall
    /// of type `w` by `h`. Every other row is moved along.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn papered(&mut self, words: &str, face: Face, m: Mat4, w: f32, h: f32, cap: f32, color: [f32; 3], glow: f32, most: usize) {
        let sizes = self.letters.sizes(self.text, face);
        let size = cap / sizes.cap;
        let set: Vec<_> = in_order(words).into_iter().filter_map(|t| self.letters.word(self.text, face, t)).collect();
        if set.is_empty() {
            return;
        }
        let mut made = 0;
        let step = cap * 1.24;
        let rows = (h / step) as i32;
        for r in 0..rows {
            let y = h * 0.5 - (r as f32 + 1.0) * step + (h - rows as f32 * step) * 0.5;
            let mut x = -w * 0.5 - (r as f32 * 0.37).fract() * w * 0.3;
            let mut k = r as usize;
            while x < w * 0.5 {
                let word = set[k % set.len()].clone();
                k += 1;
                for l in &word.letters {
                    let (lx, ly) = (x + (l.at.x - word.ink[0]) * size, y + l.at.y * size);
                    let (a, b) = (x + (l.mid.x - l.half.x - word.ink[0]) * size, x + (l.mid.x + l.half.x - word.ink[0]) * size);
                    if a < -w * 0.5 || b > w * 0.5 || made >= most {
                        continue;
                    }
                    let Some(mesh) = self.letters.mesh(self.engine, l.glyph, Make::Flat) else { continue };
                    let mut b = Body::new(m * Mat4::from_translation(Vec3::new(lx, ly, 0.0)) * Mat4::from_scale(Vec3::new(size, size, 1.0)));
                    b.color = four(color, 1.0);
                    b.side = four(color, 0.0);
                    b.mat = if glow > 0.0 { [Stuff::Glow as u32 as f32, 0.0, 0.0, glow] } else { [0.0, 0.0, 0.9, 0.0] };
                    self.list.push(mesh, How::SET, b);
                    made += 1;
                }
                x += (word.width() + sizes.space) * size;
            }
        }
    }

    /// One row of words as a sign: `width` across at most and `high` at most, its middle at
    /// `m`. Returns how wide and how high it came out.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sign(&mut self, words: &str, face: Face, make: Make, m: Mat4, width: f32, high: f32, color: [f32; 3], glow: f32, pulse: f32) -> (f32, f32) {
        let sizes = self.letters.sizes(self.text, face);
        let set: Vec<_> = in_order(words).into_iter().filter_map(|t| self.letters.word(self.text, face, t)).collect();
        let em: f32 = set.iter().map(|w| w.width()).sum::<f32>() + sizes.space * set.len().saturating_sub(1) as f32;
        if set.is_empty() || em <= 0.0 {
            return (0.0, 0.0);
        }
        let size = (width / em).min(high / sizes.cap);
        let deep = if make == Make::Tube { size } else { size * 0.12 };
        let mut x = -em * size * 0.5;
        for word in &set {
            for l in &word.letters {
                let Some(mesh) = self.letters.mesh(self.engine, l.glyph, make) else { continue };
                let at = Vec3::new(x + (l.at.x - word.ink[0]) * size, (l.at.y - sizes.cap * 0.5) * size, 0.0);
                let mut b = Body::new(m * Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(size, size, deep)));
                b.color = four(color, 1.0);
                b.side = four(mul(color, 0.4), 0.0);
                b.mat = [Stuff::Glow as u32 as f32, 0.0, if make == Make::Tube { 0.55 } else { 0.1 }, glow];
                b.fx[1] = pulse;
                self.list.push(mesh, How::SET, b);
            }
            x += (word.width() + sizes.space) * size;
        }
        (em * size, sizes.cap * size)
    }

    /// Letters one under the other, for a sign that stands out over a street. Returns its
    /// height.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blade(&mut self, words: &str, face: Face, m: Mat4, wide: f32, most: f32, color: [f32; 3], glow: f32) -> f32 {
        let sizes = self.letters.sizes(self.text, face);
        // Letters that hold on to each other don't stand one under the other.
        let words = if tongue::joined(words) { "" } else { words };
        let set: Vec<_> = words.chars().filter(|c| c.is_alphanumeric()).take(9).filter_map(|c| self.letters.word(self.text, face, &c.to_uppercase().to_string())).collect();
        if set.is_empty() {
            return 0.0;
        }
        let widest = set.iter().map(|w| w.width()).fold(0.1, f32::max);
        let size = (wide / widest).min(most / (set.len() as f32 * sizes.cap * 1.22));
        let step = sizes.cap * size * 1.22;
        let high = step * set.len() as f32;
        for (k, word) in set.iter().enumerate() {
            let y = high * 0.5 - (k as f32 + 0.5) * step;
            for l in &word.letters {
                let Some(mesh) = self.letters.mesh(self.engine, l.glyph, Make::Solid) else { continue };
                let at = Vec3::new((l.at.x - word.mid().x) * size, y + (l.at.y - sizes.cap * 0.5) * size, 0.0);
                let mut b = Body::new(m * Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(size, size, size * 0.1)));
                b.color = four(color, 1.0);
                b.side = four(mul(color, 0.4), 0.0);
                b.mat = [Stuff::Glow as u32 as f32, 0.0, 0.1, glow];
                self.list.push(mesh, How::SET, b);
            }
        }
        high
    }

    /// A photograph of the song's, lit, on a board of its own: `m` is the middle of its face.
    pub(super) fn board(&mut self, layer: usize, m: Mat4, wide: f32, high: f32, glow: f32) {
        let t = self.tones;
        let frame = Body::new(m * Mat4::from_translation(Vec3::new(0.0, 0.0, -0.14)) * Mat4::from_scale(Vec3::new(wide + 0.35, high + 0.35, 0.24)));
        let body = self.list.add(self.kit.cube, How::SOLID, frame);
        body.color = [0.02, 0.02, 0.024, 1.0];
        body.side = body.color;
        body.mat = [Stuff::Gloss as u32 as f32, 0.4, 0.0, 0.0];
        let shown = self.shown(layer, wide / high);
        let body = self.list.add(self.kit.quad, How::SET, Body::new(m * Mat4::from_scale(Vec3::new(wide, high, 1.0))));
        // Its own colours, or two tones of the scheme over a photograph that clashes.
        let duo = if self.film.mood.dark() { 0.7 } else { 0.25 };
        body.color = four(mix(t.ink, t.pop, 0.25), duo);
        body.side = four(mul(t.air, 0.06), 0.0);
        body.mat = [Stuff::Print as u32 as f32, 0.0, 1.0, glow];
        body.fx[2] = layer as f32;
        body.act = shown;
    }

    /// An old television with something on: a picture of the song's, or snow, or nothing.
    pub(super) fn television(&mut self, at: Vec3, turn: Quat, w: f32, h: f32) {
        let t = self.tones;
        let kit = *self.kit;
        let shell = if self.rng.chance(0.2) { mul(t.deco, 0.25) } else { [0.03, 0.03, 0.034] };
        self.solid(kit.block, How::SOLID, at, turn, Vec3::new(w, h, 1.7), shell, shell, Stuff::Gloss, 0.35);
        let off = self.rng.chance(0.12);
        let snow = if self.rng.chance(0.25) { 0.9 } else { 0.08 };
        let pictures = self.pictures();
        let layer = self.rng.below(pictures);
        let duo = if self.rng.chance(0.65) { 0.95 } else { 0.1 };
        let seed = self.rng.f() * 50.0;
        let tone = [t.pop, t.pop2, t.ink][self.rng.below(3)];
        let follows = if self.rng.chance(0.4) { 0.9 } else { 0.2 };
        let shown = self.shown(layer, w * 0.74 / (h * 0.8));
        let glass = self.put(kit.quad, How::SET, at + turn * Vec3::new(-w * 0.07, h * 0.02, 0.86), turn, Vec3::new(w * 0.74, h * 0.8, 1.0));
        glass.color = four(mul(tone, 1.3), duo);
        glass.side = four(mul(t.ground, 0.3), snow);
        glass.mat = [Stuff::Screen as u32 as f32, 0.0, 1.0, if off { 0.0 } else { 0.55 }];
        glass.fx = [0.0, follows, layer as f32, seed];
        glass.act = shown;
        if off {
            glass.color = [0.02, 0.02, 0.025, 1.0];
            glass.side = [0.01, 0.01, 0.012, 0.0];
        }
        // Its knobs.
        for k in 0..2 {
            let p = at + turn * Vec3::new(w * 0.41, h * (0.24 - 0.26 * k as f32), 0.88);
            self.solid(kit.drum, How::SET, p, turn * rx(90.0), Vec3::new(0.19, 0.1, 0.19), [0.12; 3], [0.12; 3], Stuff::Gloss, 0.6);
        }
    }

    /// The part of picture `layer` that fills a frame of this shape, as a body's `act`.
    pub(super) fn shown(&self, layer: usize, frame: f32) -> [f32; 4] {
        super::staging::crop(self.film, layer, frame)
    }

    pub(super) fn title(&self) -> String {
        super::staging::title_words(&self.film.title)
    }

    /// What a sign may say, in capitals: 0 who plays the song, 1 its name, and from 2 on what
    /// is known of them, or those two again; never anything made up.
    pub(super) fn called(&self, k: usize) -> String {
        let names = places::names(self.film);
        let known = names.len().saturating_sub(2);
        match names.get(if k < 2 || known == 0 { k % 2 } else { 2 + (k - 2) % known }) {
            Some(name) => name.clone(),
            None => names.first().cloned().unwrap_or_default(),
        }
    }

    /// The same for a sign with room for only a few letters.
    pub(super) fn short(&self, k: usize) -> String {
        const MOST: usize = 9;
        let long = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count();
        let names = places::names(self.film);
        let mut fit: Vec<&str> = names.iter().map(String::as_str).filter(|n| (2..=MOST).contains(&long(n))).collect();
        if fit.is_empty() {
            fit = names.iter().flat_map(|n| n.split_whitespace()).filter(|w| (3..=MOST).contains(&long(w))).collect();
        }
        fit.get(k % fit.len().max(1)).map_or_else(|| self.called(0), |s| (*s).to_string())
    }

    /// Picture layers there are, counting the cover as 0.
    pub(super) fn pictures(&self) -> usize {
        self.film.pictures.len() + 1
    }
}

const DEG: f32 = std::f32::consts::PI / 180.0;

pub(super) fn ry(a: f32) -> Quat {
    Quat::from_rotation_y(a * DEG)
}

pub(super) fn rx(a: f32) -> Quat {
    Quat::from_rotation_x(a * DEG)
}

pub(super) fn rz(a: f32) -> Quat {
    Quat::from_rotation_z(a * DEG)
}

/// How far a colour is from white, 0 to 1.
pub fn vivid(c: [f32; 3]) -> f32 {
    let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let k = ((1.0 - lo / hi.max(1e-4)) * 1.5 - 0.45).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// What the letters of a place are made of and how they come on, for one line.
pub fn style(world: World, film: &Film, t: &Tones, seed: u32, energy: f32) -> Style {
    let typo = film.typo;
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film);
    let print = |face: [f32; 3], side: [f32; 3]| Finish {
        face,
        side,
        stuff: Stuff::Matte,
        gloss: 0.0,
        keep: 0.92,
        glow: 0.0,
        make: Make::Solid,
    };
    let night = |face: [f32; 3], side: [f32; 3]| Finish { gloss: 0.5, ..print(face, side) };
    let lit = |face: [f32; 3], glow: f32| Finish {
        face,
        side: shaded(face, 0.32),
        stuff: Stuff::Glow,
        gloss: 0.0,
        keep: 0.012,
        // A pale colour burnt brighter is only white: it shines no more than it is.
        glow: 0.96 + (glow - 0.96) * vivid(face),
        make: Make::Solid,
    };
    let metal = |face: [f32; 3]| Finish {
        face,
        side: mul(face, 0.55),
        stuff: Stuff::Metal,
        // Above 1.5 for letters: see `polish` in the shader.
        gloss: 2.0,
        keep: 0.25,
        glow: 0.0,
        make: Make::Solid,
    };
    let black = mul(t.ground, 0.12);
    let shade = |c: [f32; 3]| shaded(c, 0.3);
    // One choice of sides for the whole film.
    let kind = (rand(crate::kinetic::director::hash(&film.track_id) as u32, 5) * 3.0) as u32;
    let pick = |options: &[Come]| options[(rand(seed, 77) * options.len() as f32) as usize % options.len()];
    let hard = |options: &[Come], soft_one: Come| if soft { soft_one } else { pick(options) };
    let chrome = matches!(film.look, Look::Chrome);
    let mut s = Style {
        big: typo.big,
        key_face: typo.key,
        small: typo.small,
        word: print(t.ink, black),
        key: print(t.pop, shade(t.pop)),
        minor: print(t.ink, black),
        block: Finish {
            gloss: 0.35,
            keep: 0.0,
            ..print(t.deco, shade(t.deco))
        },
        on_block: print(contrast_on(t.deco, t), shade(t.deco)),
        step: Finish {
            gloss: 0.35,
            keep: 0.0,
            ..print(t.deco, shade(t.deco))
        },
        edge: print(t.ink, t.ink),
        deep: 0.42,
        shade: match world {
            World::Tunnel | World::Screens | World::Office => 0.72,
            World::Arena | World::Roll | World::Pads => 0.5,
            World::Stage | World::Rave | World::Den | World::Parlour | World::Showtime | World::Passage => 0.6,
            World::City | World::Blocks | World::Nave => 0.42,
            _ => 0.0,
        },
        come: Come::Pop,
        key_come: Come::Slam,
    };
    match world {
        World::Studio | World::OnAir => {
            let (word_side, key_side) = match kind {
                0 => (black, black),
                1 => (t.pop, t.ink),
                _ => (shade(t.ink), shade(t.pop)),
            };
            // A side the colour of the ground would vanish into it.
            let apart = |c: [f32; 3]| if near(c, t.ground) { black } else { c };
            s.word.side = apart(word_side);
            s.key.side = apart(key_side);
            s.word.gloss = 0.25;
            s.key.gloss = 0.25;
            s.deep = 0.55;
            s.come = pick(&[Come::Pop, Come::Drop, Come::Flip, Come::Rise]);
            s.key_come = hard(&[Come::Slam, Come::Slam, Come::Drop], Come::Rise);
        }
        World::Wall => {
            s.word = print(t.ink, mul(t.ink, 0.3));
            s.key = print(t.pop, shaded(t.pop, 0.35));
            s.deep = 0.26;
            s.come = pick(&[Come::Pop, Come::Flip, Come::Swing, Come::Type]);
            s.key_come = hard(&[Come::Slam, Come::Flip], Come::Flip);
        }
        World::Sky => {
            s.word = Finish { gloss: 0.4, keep: 0.75, ..print(t.ink, mix(shade(t.ink), t.pop2, 0.3)) };
            s.key = Finish { gloss: 0.4, keep: 0.75, ..print(t.pop, shade(t.pop)) };
            s.come = pick(&[Come::Gather, Come::Fade, Come::Rise]);
            s.key_come = hard(&[Come::Gather, Come::Drop], Come::Gather);
        }
        World::City => {
            s.word = night(t.ink, mul(t.pop, 0.16));
            s.key = lit(t.pop, 1.5);
            s.minor = night(t.ink, mul(t.ink, 0.1));
            s.come = pick(&[Come::Flicker, Come::Rise, Come::Drop]);
            s.key_come = hard(&[Come::Slam, Come::Flicker, Come::Slam], Come::Flicker);
        }
        World::Tunnel => {
            s.word = night(t.ink, mul(t.pop2, 0.3));
            s.key = lit(t.pop, 1.35);
            s.come = pick(&[Come::Fly, Come::Turn, Come::Pop]);
            s.key_come = hard(&[Come::Slam], Come::Turn);
        }
        World::Room => {
            s.word = Finish { keep: 0.86, ..print(t.ink, mul(t.ink, 0.14)) };
            s.key = lit(t.pop, 1.15);
            s.deep = 0.5;
            s.come = pick(&[Come::Grow, Come::Rise, Come::Fade]);
            s.key_come = hard(&[Come::Slam, Come::Drop], Come::Grow);
        }
        World::Water => {
            s.word = night(t.ink, mul(t.ink, 0.14));
            s.key = lit(t.pop, 1.1);
            s.come = pick(&[Come::Rise, Come::Fade, Come::Rise]);
            s.key_come = hard(&[Come::Drop, Come::Rise, Come::Slam], Come::Rise);
        }
        World::Stage | World::Arena | World::Roll | World::Pads => {
            s.word = night(t.ink, mul(t.pop2, 0.25));
            s.key = lit(t.pop, 1.6);
            s.come = pick(&[Come::Drop, Come::Swing, Come::Pop]);
            s.key_come = hard(&[Come::Slam], Come::Drop);
            s.deep = 0.5;
        }
        World::Blocks => {
            s.word = Finish { keep: 0.8, ..night(t.ink, black) };
            s.key = lit(t.pop, 1.2);
            s.come = pick(&[Come::Drop, Come::Pop, Come::Rise]);
            s.key_come = hard(&[Come::Slam, Come::Drop], Come::Drop);
            s.deep = 0.6;
        }
        World::Nave => {
            s.word = Finish { keep: 0.6, ..night(t.ink, mul(t.ink, 0.16)) };
            s.key = lit(t.pop, 1.2);
            s.come = pick(&[Come::Rise, Come::Fade, Come::Turn]);
            s.key_come = hard(&[Come::Slam, Come::Drop], Come::Rise);
        }
        World::Rave => {
            s.word = night(t.ink, mul(t.pop2, 0.3));
            s.key = lit(t.pop, 1.5);
            s.deep = 0.5;
            s.come = pick(&[Come::Fly, Come::Drop, Come::Flicker, Come::Pop]);
            s.key_come = hard(&[Come::Slam], Come::Drop);
        }
        World::Den => {
            s.word = Finish { keep: 0.86, ..print(t.ink, mul(t.ink, 0.2)) };
            s.key = lit(t.pop, 1.12);
            s.come = pick(&[Come::Pop, Come::Rise, Come::Flip, Come::Type]);
            s.key_come = hard(&[Come::Drop, Come::Slam], Come::Rise);
        }
        World::Road => {
            s.word = Finish { gloss: 0.2, ..print(t.ink, mix(shade(t.ink), t.ground, 0.2)) };
            s.key = Finish { gloss: 0.2, ..print(t.pop, shade(t.pop)) };
            s.deep = 0.5;
            s.come = pick(&[Come::Rise, Come::Drop, Come::Flip]);
            s.key_come = hard(&[Come::Slam, Come::Drop], Come::Rise);
        }
        World::Parlour | World::Showtime | World::Passage | World::Office => {
            s.word = Finish { keep: 0.9, ..night(t.ink, mul(t.pop, 0.1)) };
            s.key = lit(t.pop, 1.5);
            s.minor = night(t.ink, mul(t.ink, 0.1));
            s.deep = 0.5;
            s.come = pick(&[Come::Flicker, Come::Drop, Come::Type, Come::Swing]);
            s.key_come = hard(&[Come::Slam, Come::Flicker, Come::Slam], Come::Flicker);
        }
        World::Screens => {
            s.word = night(t.ink, mul(t.ink, 0.12));
            s.key = lit(t.pop, 1.4);
            s.come = pick(&[Come::Flicker, Come::Type, Come::Pop]);
            s.key_come = hard(&[Come::Slam, Come::Flicker], Come::Flicker);
        }
    }
    if chrome && !world.flat() {
        s.word = metal(mix(t.ink, [0.9; 3], 0.5));
    } else if film.mood == Mood::Hype && !world.flat() && kind == 0 {
        s.key = metal([1.0, 0.72, 0.24]);
    }
    if energy < 0.3 && !matches!(s.key_come, Come::Rise | Come::Flicker | Come::Gather | Come::Grow) {
        s.key_come = s.come;
    }
    if !world.flat() {
        // Blocks in the loud colour, in bone, or dark: type that reads on each.
        let on_pop = if luma(t.pop) > 0.3 { [0.01; 3] } else { [0.96, 0.95, 0.92] };
        let (block, face, strong) = match (rand(seed, 78) * 10.0) as u32 {
            0..6 => (t.pop, on_pop, on_pop),
            6..9 => (mul(t.ink, 0.86), [0.012; 3], if near(t.pop, t.ink) || luma(t.pop) > 0.4 { [0.012; 3] } else { t.pop }),
            _ => (mix(mul(t.air, 0.42), mul(t.pop, 0.1), 0.35), t.ink, t.pop),
        };
        // Its colour holds even with the light behind it: words stand on it.
        s.block = Finish {
            gloss: 0.5,
            keep: 0.8,
            ..print(block, shaded(block, 0.5))
        };
        s.on_block = print(face, mul(face, 0.4));
        s.on_block.side = strong;
        s.step = Finish {
            gloss: 0.6,
            keep: 0.35,
            ..print(mix(mul(t.air, 0.4), mul(t.pop, 0.08), 0.3), mul(t.air, 0.12))
        };
        s.edge = lit(t.pop, 1.7);
    } else {
        // The loud word on a block: `side` carries its colour.
        s.on_block.side = if near(t.pop, t.deco) { s.on_block.face } else { t.pop };
    }
    s
}

pub(super) fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    let e = |c: [f32; 3]| c.map(|v| v.max(0.0).sqrt());
    let (a, b) = (e(a), e(b));
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt() < 0.3
}

/// The colour of the page that reads best on `c`.
pub(super) fn contrast_on(c: [f32; 3], t: &Tones) -> [f32; 3] {
    let l = luma(c);
    let gap = |o: &[f32; 3]| {
        let k = luma(*o);
        (l.max(k) + 0.05) / (l.min(k) + 0.05)
    };
    [t.ink, t.ground, [0.95; 3], [0.012; 3]]
        .into_iter()
        .find(|o| gap(o) >= 4.0)
        .unwrap_or(if l > 0.2 { [0.012; 3] } else { [0.95; 3] })
}

/// Builds a place round its lines, and says how it is lit.
pub fn dress(world: World, b: &mut Builder) -> Rig {
    let mut rig = place(world, b);
    if world.haunted() {
        // Shot on what the house has.
        return rig;
    }
    stocked(&mut rig.post, b.film.genre.map(Genre::stock).unwrap_or_default());
    rig
}

/// The film, tape or paper a kind of music comes on.
fn stocked(post: &mut Post, stock: Stock) {
    match stock {
        Stock::Clean => {}
        Stock::Tape => {
            post.stock = [0.03, 0.0, 0.5, -0.3];
            post.broken[0] += 0.0024;
            post.grade[2] *= 0.96;
        }
        Stock::Print => {
            post.stock = [0.03, 0.4, 0.0, 0.3];
            post.bloom[1] *= 0.7;
        }
        Stock::Film => {
            post.stock = [0.045, 0.0, 0.0, 0.75];
            post.shade[3] *= 1.35;
            post.grade[3] += 0.1;
        }
        Stock::Mono => {
            post.stock = [0.012, 0.0, 0.0, 0.0];
            post.grade[1] *= 1.05;
            post.grade[2] *= 0.6;
            post.shade[3] *= 1.35;
        }
        Stock::Haze => {
            post.stock = [0.045, 0.0, 0.0, -0.5];
            post.bloom[1] *= 1.25;
        }
        Stock::Flash => {
            post.grade[0] *= 1.04;
            post.grade[1] *= 1.05;
            post.grade[2] *= 1.12;
        }
    }
}

fn place(world: World, b: &mut Builder) -> Rig {
    if std::env::var("STREET_PROBE").is_ok() {
        let (lo, hi) = b.extent();
        eprintln!("ACT {world:?} extent {:.1} {:.1} {:.1} .. {:.1} {:.1} {:.1} clear {}", lo.x, lo.y, lo.z, hi.x, hi.y, hi.z, b.clear.len());
        for s in b.stations {
            let (a, z) = s.points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, z), p| (a.min(*p), z.max(*p)));
            eprintln!("  {:.1}-{:.1} {:?} words {:.1} {:.1} {:.1} .. {:.1} {:.1} {:.1}", s.start, s.end, s.staging, a.x, a.y, a.z, z.x, z.y, z.z);
            for p in &s.places {
                eprintln!("     place {:?} foot {:.1} {:.1} {:.1} size {:.2} floats {}", p.who, p.spot.foot.x, p.spot.foot.y, p.spot.foot.z, p.spot.size, p.floats);
            }
            for k in [0.1f32, 0.5, 0.9] {
                let c = s.pose(lerp(s.start, s.end, k), b.aspect).camera();
                eprintln!("     eye {:.1} {:.1} {:.1} yaw {:.0} pitch {:.0} spread {:.2}", c.eye.x, c.eye.y, c.eye.z, c.yaw.to_degrees(), c.pitch.to_degrees(), c.spread);
            }
        }
    }
    match world {
        World::Studio => studio(b),
        World::City => city(b),
        World::Tunnel => tunnel(b),
        World::Room => room(b),
        World::Water => water(b),
        World::Stage => stage(b),
        World::Wall => wall(b),
        World::Blocks => blocks(b),
        World::Nave => nave(b),
        World::Sky => sky(b),
        World::Screens => screens(b),
        World::Rave => places::rave(b),
        World::Den => places::den(b),
        World::Road => places::road(b),
        World::Parlour => night::parlour(b),
        World::Showtime => night::showtime(b),
        World::Passage => night::corridor(b),
        World::Office => night::office(b),
        World::Arena => arena::arena(b),
        World::Roll => arena::roll(b),
        World::OnAir => onair::onair(b),
        World::Pads => pads::pads(b),
    }
}

fn studio(b: &mut Builder) -> Rig {
    let t = b.tones;
    let dark = luma(t.ground) < 0.12;
    let mut rig = Rig::flat(t.ground, if dark { 0.35 } else { 0.5 });
    let g = &mut rig.globals;
    g.rim = four(mix(t.pop, [1.0; 3], 0.5), if dark { 0.5 } else { 0.18 });
    if dark {
        // A dark cove is lit by a pool of light as well.
        g.pool = [0.0, 0.0, 12.0, 0.8];
        g.ground[1] = 0.35;
    }
    rig.flat = Some(match b.rng.below(5) {
        0 => {
            g.ground[2] = 2.0;
            g.ground[3] = 3.0;
            0.45
        }
        1 => {
            g.sky_high[3] = 2.0;
            g.sun = four(Vec3::new(0.0, 0.12, -1.0).normalize().to_array(), 0.0001);
            g.sun_col = four([0.0; 3], 400.0);
            0.5
        }
        2 => {
            g.ground[2] = 6.0;
            g.ground[3] = 5.0;
            0.3
        }
        _ => 0.0,
    });
    rig.post.bloom = [0.95, 0.25, 0.2, 0.0];
    rig.post.grade = [1.0, 1.02, 1.05, 0.35];
    // Big plain shapes in the loud colours, standing, hanging and hopping about the lines.
    let colours = [t.pop, t.deco, t.pop2, t.ink, mix(t.deco, t.ground, 0.4)];
    let colours: Vec<[f32; 3]> = colours.into_iter().filter(|c| !near(*c, t.ground)).collect();
    if colours.is_empty() {
        return rig;
    }
    let family = b.film.genre;
    if matches!(family, Some(Genre::Indie | Genre::Emo | Genre::Punk | Genre::Boombap | Genre::Rock | Genre::ArtPop)) {
        places::cutouts(b, &colours);
        return rig;
    }
    // What a kind of music plays with; where things of its own stand about, fewer of them.
    let shapes: &[usize] = match family {
        Some(Genre::Kpop | Genre::Pop) => &[0, 0, 2, 7, 8, 8, 8],
        Some(Genre::Hyperpop | Genre::Vocaloid) => &[5, 5, 7, 7, 8, 0, 2],
        Some(Genre::Disco) => &[0, 2, 2, 2, 6, 6, 7],
        Some(Genre::Latin | Genre::Sun) => &[0, 0, 3, 3, 6, 7],
        Some(Genre::Club) => &[5, 5, 5, 3, 3, 0],
        _ => &[0, 1, 2, 3, 4, 5, 6, 7],
    };
    let most = if family.is_some() { 24 } else { 46 };
    let (lo, hi) = b.extent();
    let kit = *b.kit;
    let mut made = 0;
    for _ in 0..420 {
        if made >= most {
            break;
        }
        let shape = shapes[b.rng.below(shapes.len())];
        // A plain box is nice as long as it is small, and nothing is a wall beside somebody who dances.
        let most_r = if shape == 5 { 1.5 } else if b.film.voices.is_empty() { f32::MAX } else { 2.3 };
        let r = (b.rng.range(0.7, 3.6) * if b.rng.chance(0.25) { 1.6 } else { 1.0 }).min(most_r);
        let p = Vec3::new(b.rng.range(lo.x - 16.0, hi.x + 16.0), 0.0, b.rng.range(lo.z - 22.0, hi.z + 6.0));
        let up = if b.rng.chance(0.4) { b.rng.range(1.0, 9.0) } else { 0.0 };
        let mid = p + Vec3::Y * (up + r);
        if !b.free(mid, r * 1.1) || !b.free(mid + Vec3::Y * 1.2, r) || b.shades(mid, r) {
            continue;
        }
        made += 1;
        let c = colours[b.rng.below(colours.len())];
        let c = if shape == 5 && near(c, t.ink) { colours[0] } else { c };
        let side = mul(c, 0.72);
        let turn = ry(b.rng.range(0.0, 360.0));
        let hang = up > 0.0;
        let phase = b.rng.f();
        let gloss = if b.rng.chance(0.6) { 0.6 } else { 0.15 };
        let (mesh, at, turn, size) = match shape {
            0 | 1 => (kit.ball, mid, turn, Vec3::splat(r * 2.0)),
            2 => (kit.donut, mid, turn * rx(b.rng.range(-40.0, 40.0)), Vec3::splat(r * 1.6)),
            3 => (kit.drum, mid, if hang { turn * rx(60.0) } else { turn }, Vec3::new(r * 1.4, r * 2.0, r * 1.4)),
            4 => (kit.cone, mid, if hang { turn * rx(130.0) } else { turn }, Vec3::new(r * 1.7, r * 2.0, r * 1.7)),
            5 => (kit.block, mid, turn * if hang { rx(35.0) * rz(20.0) } else { Quat::IDENTITY }, Vec3::splat(r * 1.6)),
            6 if !hang => (kit.arch, p + turn * Vec3::Z * r * 0.3, turn, Vec3::new(r * 2.0, r * 1.5, r * 0.6)),
            8 => (kit.heart, mid + turn * Vec3::Z * r * 0.25, turn, Vec3::new(r * 1.9, r * 1.8, r * 0.5)),
            _ => (kit.star, mid + turn * Vec3::Z * r * 0.2, turn, Vec3::new(r * 2.0, r * 2.0, r * 0.45)),
        };
        let at = if mesh == kit.block && !hang { p + Vec3::Y * r * 0.8 } else { at };
        let body = b.solid(mesh, How::SOLID, at, turn, size, c, side, Stuff::Gloss, gloss);
        body.act = if hang {
            [Moves::Float as u32 as f32, phase * 6.3, 0.35, 1.1]
        } else if phase < 0.45 && mesh != kit.arch {
            [Moves::Hop as u32 as f32, 0.0, 0.22 * r.min(2.0), 0.0]
        } else {
            [Moves::Swell as u32 as f32, 0.0, 0.05, 0.0]
        };
    }
    rig
}

fn city(b: &mut Builder) -> Rig {
    if !b.film.voices.is_empty() {
        return street::crossing(b);
    }
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let bleak = matches!(b.film.mood, Mood::Bleak | Mood::Grim);
    let haze = mix(t.air, mix(t.pop, t.pop2, 0.35), 0.45);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.35, 0.8, 0.55).normalize().to_array(), 0.85);
        g.key = four(mix([0.42, 0.46, 0.55], t.air, 0.45), 0.008);
        g.high = four(mix([0.03, 0.036, 0.05], mul(t.air, 0.2), 0.6), 0.0);
        g.low = four(mix([0.02; 3], mul(t.pop, 0.05), 0.5), 0.0);
        g.rim = four(mix(t.pop, [0.8, 0.9, 1.0], 0.35), 0.9);
        g.sky_high = four(mul(t.air, 0.022), 0.0);
        g.sky_low = four(mul(haze, if bleak { 0.32 } else { 0.42 }), 2.6);
        g.fog = [0.026, 12.0, 0.92, 0.0];
        g.ground = [0.0, 0.85, 3.0, 6.6];
        g.ground_a = [0.02, 0.022, 0.028, 0.35];
        g.ground_b = [0.32, 0.3, 0.26, 0.0];
        if bleak {
            g.dust = [4.0, 0.012, 1.0, 11.0];
            g.dust_col = [0.5, 0.6, 0.75, 0.32];
            rig.dust = 900;
        } else {
            g.dust = [6.0, 0.22, 1.0, 26.0];
            g.dust_col = four(mix(t.pop, t.pop2, 0.5), 0.07);
            rig.dust = 70;
        }
    }
    rig.post.bloom = [0.9, 0.85, 0.35, 0.0];
    rig.post.grade = [1.1, 1.05, 1.08, 0.55];
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    let room = ((hi.x - lo.x) * 0.5 + 2.5).max(8.5);
    let (from, to) = (hi.z + 26.0, lo.z - 70.0);
    let warm = [1.0, 0.66, 0.34];
    let cool = [0.6, 0.82, 1.0];
    let big = b.film.typo.big;
    let (mut boards, mut blades) = (0usize, 0usize);
    for side in [-1.0f32, 1.0] {
        let mut z = from;
        while z > to {
            let along = b.rng.range(6.0, 11.0);
            let deep = b.rng.range(7.0, 12.0);
            let high = b.rng.range(9.0, 24.0) * if b.rng.chance(0.2) { 1.6 } else { 1.0 };
            let x = mid + side * (room + deep * 0.5 + b.rng.range(0.0, 1.0));
            let c = if b.rng.chance(if bleak { 0.12 } else { 0.3 }) {
                if b.rng.chance(0.5) { t.pop } else { t.pop2 }
            } else if b.rng.chance(0.35) {
                cool
            } else {
                warm
            };
            let wall = mix([0.022, 0.024, 0.032], mul(t.air, 0.1), 0.6);
            let at = Vec3::new(x, high * 0.5 - 0.1, z - along * 0.5);
            let dense = b.rng.range(0.55, 0.85);
            let lit = b.rng.range(0.16, 0.42);
            let seed = b.rng.f();
            let body = b.solid(kit.cube, How::SET, at, Quat::IDENTITY, Vec3::new(deep, high, along), c, wall, Stuff::Building, 0.0);
            body.color[3] = lit;
            body.mat[3] = 1.5;
            body.fx = [0.0, 0.0, dense, seed * 40.0];
            // What stands on its roof.
            let roof = Vec3::new(x, high - 0.1, z - along * 0.5);
            let inward = ry(-side * 24.0);
            let shows = high < 17.0 && z < hi.z + 2.0;
            if shows && boards < 5 && b.rng.chance(0.75) {
                // A board with a photograph, lamps at its foot; or the song's name in lights.
                let wide = b.rng.range(6.0, 8.0);
                let tall = wide * 0.56;
                let at = Vec3::new(x - side * deep * 0.32, high + tall * 0.5 + 0.9, z - along * 0.25);
                for k in [-0.36, 0.36] {
                    b.solid(kit.cube, How::SET, at + inward * Vec3::new(k * wide, -tall * 0.5 - 0.5, -0.5), inward, Vec3::new(0.12, 1.4, 0.12), [0.02; 3], [0.02; 3], Stuff::Matte, 0.0);
                }
                let m = Mat4::from_rotation_translation(inward, at);
                if boards % 2 == 1 {
                    let c = if boards == 1 { t.pop } else { t.pop2 };
                    b.solid(kit.cube, How::SET, at - inward * Vec3::Z * 0.3, inward, Vec3::new(wide + 0.6, tall * 0.62, 0.12), [0.014; 3], [0.014; 3], Stuff::Gloss, 0.5);
                    let name = b.called(1 + boards / 2);
                    b.sign(&name, big, Make::Tube, m, wide, tall * 0.42, c, 3.4, 0.5);
                } else {
                    b.board(1 + boards / 2 % b.pictures().max(2).saturating_sub(1), m, wide, tall, 0.5);
                    for k in [-0.3f32, 0.0, 0.3] {
                        let foot = at + inward * Vec3::new(k * wide, -tall * 0.5 - 0.15, 0.6);
                        b.lamp(kit.block, foot, inward, Vec3::new(0.4, 0.1, 0.2), warm, 4.0, 0.0);
                    }
                }
                b.air(Air::Glow, kit.quad, How::LIGHT, at + inward * Vec3::Z * 0.4, Quat::IDENTITY, Vec3::new(wide * 1.9, tall * 2.4, 1.0), t.pop, 0.1, 1.0);
                boards += 1;
            } else if b.rng.chance(0.4) {
                // A water tank on legs.
                let r = b.rng.range(1.1, 1.7);
                let at = roof + Vec3::new(-side * deep * 0.18, 0.0, b.rng.range(-0.25, 0.25) * along);
                let c = mul(wall, 0.9);
                b.solid(kit.drum, How::SET, at + Vec3::Y * (1.5 + r), Quat::IDENTITY, Vec3::new(r * 2.0, r * 2.0, r * 2.0), c, c, Stuff::Stone, 0.0);
                b.solid(kit.cone, How::SET, at + Vec3::Y * (1.5 + r * 2.0 + r * 0.35), Quat::IDENTITY, Vec3::new(r * 2.2, r * 0.7, r * 2.2), c, c, Stuff::Matte, 0.0);
                for (dx, dz) in [(-0.6, -0.6), (0.6, -0.6), (-0.6, 0.6), (0.6, 0.6)] {
                    b.solid(kit.cube, How::SET, at + Vec3::new(dx * r, 0.75, dz * r), Quat::IDENTITY, Vec3::new(0.1, 1.6, 0.1), c, c, Stuff::Matte, 0.0);
                }
            } else {
                // Sheds, and a mast with a lamp that blinks.
                let c = mul(wall, 0.85);
                let s = Vec3::new(deep * b.rng.range(0.25, 0.5), b.rng.range(1.0, 2.6), along * b.rng.range(0.25, 0.5));
                b.solid(kit.cube, How::SET, roof + Vec3::Y * s.y * 0.5, Quat::IDENTITY, s, c, c, Stuff::Matte, 0.0);
                if b.rng.chance(0.6) {
                    let m = b.rng.range(3.0, 7.0);
                    b.solid(kit.cube, How::SET, roof + Vec3::Y * m * 0.5, Quat::IDENTITY, Vec3::new(0.09, m, 0.09), c, c, Stuff::Matte, 0.0);
                    let tip = roof + Vec3::Y * m;
                    b.lamp(kit.ball, tip, Quat::IDENTITY, Vec3::splat(0.22), [1.0, 0.06, 0.03], 3.0, 0.9);
                    b.air(Air::Glow, kit.quad, How::LIGHT, tip, Quat::IDENTITY, Vec3::splat(1.8), [1.0, 0.05, 0.02], 0.4, 1.0);
                }
            }
            // The parapet along its street side.
            b.solid(kit.cube, How::SET, Vec3::new(x - side * (deep * 0.5 - 0.1), high + 0.05, z - along * 0.5), Quat::IDENTITY, Vec3::new(0.5, 0.5, along + 0.2), mul(wall, 1.5), mul(wall, 1.5), Stuff::Matte, 0.0);
            // Shop fronts and signs on the street side.
            let face = x - side * (deep * 0.5 + 0.06);
            let sign = if b.rng.chance(0.5) { t.pop } else { t.pop2 };
            if b.rng.chance(0.7) {
                let w = along * b.rng.range(0.5, 0.85);
                let at = Vec3::new(face, 2.95, z - along * 0.5);
                let lit = b.rng.chance(0.6);
                b.solid(kit.cube, How::SET, at, Quat::IDENTITY, Vec3::new(0.5, 0.5, w), mul(sign, 0.25), mul(sign, 0.2), Stuff::Gloss, 0.4);
                if lit {
                    b.lamp(kit.cube, at - Vec3::Y * 0.28, Quat::IDENTITY, Vec3::new(0.56, 0.06, w), sign, 3.2, 0.5);
                }
                // The window, its frame, and what is on show.
                let n = (w / 1.5).ceil().max(2.0) as i32;
                let c = if lit { mix(warm, sign, 0.2) } else { mix(cool, sign, 0.4) };
                for k in 0..n {
                    let dz = (k as f32 + 0.5 - n as f32 * 0.5) * w / n as f32;
                    let k2 = 0.5 + 0.5 * b.rng.f();
                    b.lamp(kit.cube, at + Vec3::new(0.0, -1.55, dz), Quat::IDENTITY, Vec3::new(0.08, 1.95, w / n as f32 * 0.9), c, if lit { 0.5 * k2 } else { 0.12 * k2 }, 0.0);
                    if b.rng.chance(0.6) {
                        let r = b.rng.range(0.3, 0.8);
                        b.solid(kit.cube, How::SET, at + Vec3::new(-side * 0.06, -2.5 + r * 0.6, dz), Quat::IDENTITY, Vec3::new(0.06, r * 1.3, r), [0.004; 3], [0.004; 3], Stuff::Matte, 0.0);
                    }
                }
            }
            // A line of light up its corner or along its edge.
            if b.rng.chance(if bleak { 0.22 } else { 0.38 }) {
                let c = if b.rng.chance(0.6) { t.pop } else { t.pop2 };
                let edge = x - side * (deep * 0.5 + 0.05);
                let pulse = if b.rng.chance(0.4) { 0.7 } else { 0.0 };
                if b.rng.chance(0.5) {
                    let h = high - 5.2;
                    b.lamp(kit.cube, Vec3::new(edge, 4.6 + h * 0.5, z - 0.12), Quat::IDENTITY, Vec3::new(0.1, h, 0.1), c, 2.6, pulse);
                } else {
                    b.lamp(kit.cube, Vec3::new(edge, high - 0.35, z - along * 0.5), Quat::IDENTITY, Vec3::new(0.1, 0.1, along - 0.1), c, 2.6, pulse);
                }
            }
            if b.rng.chance(0.58) {
                // A sign standing out over the street.
                let y = b.rng.range(4.6, 8.5).min(high - 1.5);
                let z = z - along * b.rng.range(0.2, 0.8);
                let at = Vec3::new(face - side * 1.0, y, z);
                let pulse = if b.rng.chance(0.5) { 0.8 } else { 0.0 };
                match b.rng.below(5) {
                    0 | 1 if blades < 3 => {
                        // A name, letter under letter.
                        let m = Mat4::from_translation(at + Vec3::Z * 0.2);
                        let name = b.short(blades);
                        let high = b.blade(&name, big, m, 0.95, 5.0, sign, 1.9);
                        if high > 0.0 {
                            b.solid(kit.block, How::SET, at, Quat::IDENTITY, Vec3::new(1.35, high + 0.35, 0.3), [0.014; 3], [0.014; 3], Stuff::Gloss, 0.5);
                        }
                        for s in [-1.0, 1.0].into_iter().filter(|_| high > 0.0) {
                            b.lamp(kit.cube, at + Vec3::new(s * 0.68, 0.0, 0.12), Quat::IDENTITY, Vec3::new(0.04, high + 0.3, 0.04), sign, 3.0, pulse);
                        }
                        blades += 1;
                    }
                    2 => {
                        let h = b.rng.range(2.0, 4.0);
                        b.solid(kit.block, How::SET, at, Quat::IDENTITY, Vec3::new(1.1, h, 0.3), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5);
                        let n = (h / 0.75) as i32;
                        for k in 0..n {
                            let y = (k as f32 - (n - 1) as f32 * 0.5) * 0.75;
                            b.lamp(kit.cube, at + Vec3::new(0.0, y, 0.18), Quat::IDENTITY, Vec3::new(0.7, 0.5, 0.05), sign, 2.0, pulse);
                        }
                    }
                    3 => {
                        // An arrow of tubes, pointing in.
                        for k in 0..3 {
                            let dx = side * (k as f32 * 0.45 - 0.4);
                            for s in [-1.0, 1.0] {
                                b.lamp(kit.cube, at + Vec3::new(dx, s * 0.32, 0.0), rz(s * side * 45.0), Vec3::new(0.95, 0.09, 0.09), sign, 3.0, pulse);
                            }
                        }
                    }
                    _ => {
                        b.lamp(kit.frame, at, Quat::IDENTITY, Vec3::new(2.0, 1.5, 0.14), sign, 2.6, pulse);
                        b.lamp(kit.hoop, at, Quat::IDENTITY, Vec3::new(0.9, 0.9, 3.0), t.pop2, 2.4, 0.0);
                    }
                }
                b.solid(kit.cube, How::SET, Vec3::new(face - side * 0.5, y, z), Quat::IDENTITY, Vec3::new(1.0, 0.07, 0.07), [0.03; 3], [0.03; 3], Stuff::Matte, 0.0);
            }
            z -= along + if b.rng.chance(0.18) { 3.5 } else { 0.15 };
        }
        // Towers behind.
        let mut z = from - 10.0;
        while z > to - 40.0 {
            let w = b.rng.range(9.0, 16.0);
            let high = b.rng.range(26.0, 58.0);
            let at = Vec3::new(mid + side * (room + 20.0 + b.rng.range(0.0, 16.0)), high * 0.5, z);
            let c = if b.rng.chance(0.5) { cool } else { warm };
            let seed = b.rng.f();
            let body = b.solid(kit.cube, How::SET, at, Quat::IDENTITY, Vec3::new(w, high, w), c, mul(t.air, 0.05), Stuff::Building, 0.0);
            body.color[3] = 0.3;
            body.mat[3] = 1.2;
            body.fx = [0.0, 0.0, 0.5, seed * 40.0];
            z -= w + b.rng.range(4.0, 12.0);
        }
        // Lamps along the kerb.
        let mut z = from - if side > 0.0 { 4.0 } else { 13.0 };
        while z > to {
            let x = mid + side * (room - 0.9);
            if b.free(Vec3::new(x, 3.0, z), 0.6) {
                b.solid(kit.cube, How::SET, Vec3::new(x, 3.1, z), Quat::IDENTITY, Vec3::new(0.13, 6.2, 0.13), [0.03; 3], [0.03; 3], Stuff::Gloss, 0.5);
                b.solid(kit.cube, How::SET, Vec3::new(x - side * 0.8, 6.2, z), Quat::IDENTITY, Vec3::new(1.7, 0.09, 0.09), [0.03; 3], [0.03; 3], Stuff::Gloss, 0.5);
                let head = Vec3::new(x - side * 1.5, 6.1, z);
                b.lamp(kit.block, head, Quat::IDENTITY, Vec3::new(0.7, 0.1, 0.3), warm, 5.0, 0.0);
                b.air(Air::Glow, kit.quad, How::LIGHT, head, Quat::IDENTITY, Vec3::splat(3.6), warm, 0.5, 1.0);
                b.air(Air::Beam, kit.ray, How::CLEAR, head, Quat::IDENTITY, Vec3::new(5.0, 6.2, 1.0), warm, 0.13, 1.0);
            }
            z -= 18.0;
        }
    }
    // At the end of the street, the light it all runs into.
    b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(mid, 6.0, to - 20.0), Quat::IDENTITY, Vec3::new(90.0, 60.0, 1.0), haze, 0.8, 1.0);
    rig
}

fn tunnel(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let deep = mix([0.004; 3], mul(t.air, 0.028), 0.8);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(0.15, 0.75, 0.65).normalize().to_array(), 0.6);
        g.key = [0.5, 0.5, 0.55, 0.01];
        g.high = four(mix(mul(t.air, 0.3), [0.04; 3], 0.4), 0.0);
        g.low = four(mix(mul(t.pop, 0.12), [0.04; 3], 0.4), 0.0);
        g.rim = four(mix(t.pop2, t.air, 0.3), 1.1);
        g.sky_high = four(deep, 0.0);
        g.sky_low = four(deep, 3.0);
        g.fog = [0.03, 12.0, 0.95, 0.0];
        g.ground = [0.0, 0.8, 1.0, 1.6];
        g.ground_a = four(mul(deep, 0.6), 0.0);
        g.ground_b = four(t.pop2, 0.1);
        g.dust = [1.0, 0.025, 1.0, 9.0];
        g.dust_col = four(mix(t.ink, t.pop, 0.4), 0.5);
        rig.dust = 260;
    }
    rig.post.bloom = [0.85, 0.95, 0.2, 0.0];
    rig.post.grade = [1.08, 1.05, 1.1, 0.6];
    rig.post.lens[3] = 0.65;
    let (lo, hi) = b.extent();
    let mid = Vec3::new((lo.x + hi.x) * 0.5, 0.0, 0.0);
    let (w, h) = (((hi.x - lo.x) + 7.0).max(15.0), (hi.y + 3.5).max(9.5));
    let (from, to) = (hi.z + 12.0, lo.z - 80.0);
    let round = b.rng.chance(0.45);
    let twist = if b.rng.chance(0.5) { b.rng.range(3.0, 7.0) } else { 0.0 };
    let colours = [t.pop, t.pop2, t.ink];
    let mut i = 0;
    let mut z = from;
    while z > to {
        // Mostly the second colour, so that a loud word stands out from it.
        let c = colours[[1, 1, 0, 1, 1, 2, 1, 0][i % 8]];
        let glow = if i % 4 == 0 { 2.6 } else { 1.1 };
        let pulse = if i % 4 == 0 { 1.0 } else { 0.35 };
        if round {
            let at = mid + Vec3::new(0.0, h * 0.42, z);
            b.lamp(kit.hoop, at, Quat::IDENTITY, Vec3::new(w, w * 0.92, 9.0), c, glow, pulse);
        } else {
            let at = mid + Vec3::new(0.0, h * 0.5 - 0.35, z);
            b.lamp(kit.frame, at, rz(twist * (i as f32 - 3.0)), Vec3::new(w, h, 0.22), c, glow, pulse);
        }
        z -= if round { 3.0 } else { 3.6 };
        i += 1;
    }
    // Walls that carry the lights' shine, with the song's name running down them.
    let length = from - to;
    let zm = (from + to) * 0.5;
    if !round && twist == 0.0 {
        for s in [-1.0, 1.0] {
            let x = mid.x + s * (w * 0.5 + 0.9);
            b.solid(kit.cube, How::SET, Vec3::new(x, h * 0.5, zm), Quat::IDENTITY, Vec3::new(0.3, h + 2.0, length), mul(deep, 1.4), mul(deep, 1.4), Stuff::Gloss, 0.8);
            // The song's name down one side; who plays it and what they are known for down the
            // other.
            let words = if s < 0.0 || b.film.refs.is_empty() { b.title() } else { (0..4).filter(|k| *k != 1).map(|k| b.called(k)).collect::<Vec<_>>().join(" ") };
            let face = b.film.typo.big;
            let m = Mat4::from_translation(Vec3::new(x - s * 0.2, h * 0.5, zm)) * Mat4::from_quat(ry(-90.0 * s));
            let c = mix(deep, t.pop, 0.32);
            b.papered(&words, face, m, length, h * 0.94, h * 0.24, c, 0.35, 420);
        }
        b.solid(kit.cube, How::SET, Vec3::new(mid.x, h + 0.9, zm), Quat::IDENTITY, Vec3::new(w + 2.0, 0.3, length), mul(deep, 1.2), mul(deep, 1.2), Stuff::Gloss, 0.8);
    } else {
        b.solid(kit.pipe, How::SET, mid + Vec3::new(0.0, h * 0.42, zm), Quat::IDENTITY, Vec3::new(w * 1.25, w * 1.2, length), mul(deep, 1.3), mul(deep, 1.3), Stuff::Gloss, 0.7);
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, mid + Vec3::new(0.0, h * 0.45, to + 6.0), Quat::IDENTITY, Vec3::splat(38.0), t.pop, 0.9, 1.0);
    rig
}

fn room(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let (lo, hi) = b.extent();
    let pad = 2.2;
    let a = Vec3::new(lo.x - pad, 0.0, lo.z - pad);
    let c = Vec3::new(hi.x + pad, (hi.y + 2.6).max(8.5), hi.z + pad);
    let mid = (a + c) * 0.5;
    let size = c - a;
    let plaster = mix(mix(t.ground, [0.3, 0.29, 0.28], 0.8), t.air, 0.12);
    // What falls in through the window is the song's colour, as if a sign hung outside it.
    let sun = {
        let c = mix([1.0, 0.86, 0.68], t.pop, if b.film.mood == Mood::Bleak { 0.4 } else { 0.66 });
        mul(c, 1.0 / c[0].max(c[1]).max(c[2]).max(0.05))
    };
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(0.62, 0.52, 0.58).normalize().to_array(), 0.95);
        g.key = [sun[0] * 2.7, sun[1] * 2.7, sun[2] * 2.7, 0.0035];
        g.high = four(mix([0.07; 3], mul(t.pop2, 0.3), 0.6), 0.0);
        g.low = four(mix([0.05; 3], mul(t.air, 0.36), 0.6), 0.0);
        g.rim = four(mix(t.pop2, [0.8, 0.9, 1.0], 0.5), 0.35);
        g.sky_high = four(mul(plaster, 0.1), 0.0);
        g.sky_low = four(mul(plaster, 0.1), 2.0);
        g.fog = [0.008, 8.0, 0.4, 0.0];
        g.ground = [0.0, 0.28, 5.0, 3.4];
        g.ground_a = four(mul(plaster, 0.7), 0.05);
        g.ground_b = four(mul(plaster, 0.4), 0.0);
        g.gobo = if b.rng.chance(0.55) { [1.0, 0.95, 0.94, 0.0] } else { [2.0, 2.4, 0.94, 0.0] };
        g.dust = [1.0, 0.018, 0.6, 8.0];
        g.dust_col = four(sun, 0.5);
        rig.dust = 240;
    }
    rig.post.bloom = [0.95, 0.6, 0.4, 0.0];
    rig.post.grade = [1.16, 1.1, 1.14, 0.6];
    let wall = |b: &mut Builder, at: Vec3, size: Vec3| {
        b.solid(kit.cube, How::SET, at, Quat::IDENTITY, size, plaster, plaster, Stuff::Stone, 0.0);
    };
    wall(b, Vec3::new(mid.x, size.y * 0.5, a.z - 0.2), Vec3::new(size.x, size.y, 0.4));
    wall(b, Vec3::new(mid.x, size.y * 0.5, c.z + 0.2), Vec3::new(size.x, size.y, 0.4));
    wall(b, Vec3::new(a.x - 0.2, size.y * 0.5, mid.z), Vec3::new(0.4, size.y, size.z));
    wall(b, Vec3::new(c.x + 0.2, size.y * 0.5, mid.z), Vec3::new(0.4, size.y, size.z));
    wall(b, Vec3::new(mid.x, size.y + 0.2, mid.z), Vec3::new(size.x, 0.4, size.z));
    // Beams under the ceiling, a skirting, and columns where nothing is in the way.
    let mut x = a.x + 3.0;
    while x < c.x {
        wall(b, Vec3::new(x, size.y - 0.25, mid.z), Vec3::new(0.5, 0.5, size.z));
        x += 5.5;
    }
    for (x, z) in [(a.x + 1.0, a.z + 1.0), (c.x - 1.0, a.z + 1.0), (a.x + 1.0, c.z - 1.0), (c.x - 1.0, c.z - 1.0)] {
        if b.free(Vec3::new(x, 3.0, z), 1.0) {
            b.solid(kit.cube, How::SOLID, Vec3::new(x, size.y * 0.5, z), Quat::IDENTITY, Vec3::new(0.9, size.y, 0.9), plaster, plaster, Stuff::Stone, 0.0);
        }
    }
    // Bare bulbs, swinging a little.
    for k in 0..5 {
        let p = Vec3::new(b.rng.range(a.x + 2.0, c.x - 2.0), size.y - 1.7, b.rng.range(a.z + 2.0, c.z - 2.0));
        if !b.free(p, 0.7) {
            continue;
        }
        let act = [Moves::Swing as u32 as f32, k as f32, 0.05, 1.3];
        b.solid(kit.ray, How::SET, Vec3::new(p.x, size.y, p.z), Quat::IDENTITY, Vec3::new(0.03, 1.7, 1.0), [0.02; 3], [0.02; 3], Stuff::Matte, 0.0).act = act;
        b.lamp(kit.ball, p, Quat::IDENTITY, Vec3::splat(0.24), [1.0, 0.8, 0.5], 4.5, 0.4);
        b.air(Air::Glow, kit.quad, How::CLEAR, p, Quat::IDENTITY, Vec3::splat(2.6), [1.0, 0.75, 0.45], 0.4, 1.0);
    }
    // The song's name in tubes on two of the walls, and what it throws on the plaster.
    let face = b.film.typo.big;
    for (k, (at, turn, room)) in [
        (Vec3::new(mid.x, size.y * 0.62, a.z + 0.16), 0.0, size.x),
        (Vec3::new(if b.rng.chance(0.5) { a.x + 0.16 } else { c.x - 0.16 }, size.y * 0.58, mid.z), if b.rng.chance(0.5) { 90.0 } else { -90.0 }, size.z),
    ]
    .into_iter()
    .enumerate()
    {
        // The side wall it hangs on is the one it faces away from.
        let at = if k == 1 { Vec3::new(if turn > 0.0 { a.x + 0.16 } else { c.x - 0.16 }, at.y, at.z) } else { at };
        let color = if k == 0 { t.pop } else { t.pop2 };
        let width = (room * 0.42).min(9.0);
        // Wherever along the wall it is never behind a word.
        let along = ry(turn) * Vec3::X;
        let Some(at) = [0.0f32, -1.0, 1.0, -0.6, 0.6]
            .into_iter()
            .map(|s| at + along * s * (room - width) * 0.42)
            .find(|p| !b.behind(*p, along * width * 0.5, 1.1))
        else {
            continue;
        };
        let m = Mat4::from_rotation_translation(ry(turn), at);
        let name = if k == 0 || b.film.refs.is_empty() { b.title() } else { b.called(2) };
        let (w, h) = b.sign(&name, face, Make::Tube, m, width, 1.7, color, 1.9, 0.35);
        if w > 0.0 {
            b.air(Air::Glow, kit.quad, How::LIGHT, at + ry(turn) * Vec3::Z * 0.1, ry(turn), Vec3::new(w * 1.9, h * 6.5, 1.0), color, 0.6, 1.0);
        }
    }
    // Televisions left on along the walls.
    for k in 0..7 {
        let (w, h) = (2.3 * b.rng.range(0.8, 1.05), 1.85 * b.rng.range(0.85, 1.05));
        let (p, turn) = match k % 3 {
            0 => (Vec3::new(b.rng.range(a.x + 2.0, c.x - 2.0), h * 0.5, a.z + 1.3), 0.0),
            1 => (Vec3::new(a.x + 1.3, h * 0.5, b.rng.range(a.z + 2.0, c.z - 2.0)), 90.0),
            _ => (Vec3::new(c.x - 1.3, h * 0.5, b.rng.range(a.z + 2.0, c.z - 2.0)), -90.0),
        };
        if b.free(p, 1.2) {
            let turn = ry(turn + b.rng.range(-22.0, 22.0));
            b.television(p, turn, w, h);
            b.air(Air::Glow, kit.quad, How::LIGHT, p + turn * Vec3::Z * 1.0, turn, Vec3::splat(5.0), mix(t.air, [0.8, 0.9, 1.0], 0.4), 0.16, 1.0);
        }
    }
    // Light coming in through the haze.
    let toward = Vec3::new(0.62, 0.52, 0.58).normalize();
    for k in 0..4 {
        let from = Vec3::new(c.x - 0.5, size.y, lerp(a.z, c.z, (k as f32 + 0.8) / 4.6));
        let turn = Quat::from_rotation_arc(Vec3::Y, Vec3::new(toward.x, toward.y, 0.0).normalize());
        b.air(Air::Beam, kit.ray, How::CLEAR, from, turn, Vec3::new(3.6, size.y * 2.2, 1.0), sun, 0.10, 1.0);
    }
    // Pictures leaning and hanging on the walls.
    let n = b.pictures();
    for k in 0..n.min(4) {
        let side = k % 4;
        let (at, turn) = match side {
            0 => (Vec3::new(b.rng.range(a.x + 2.5, c.x - 2.5), b.rng.range(3.0, 4.6), a.z + 0.08), 0.0),
            1 => (Vec3::new(a.x + 0.08, b.rng.range(3.0, 4.6), b.rng.range(a.z + 2.5, c.z - 2.5)), 90.0),
            2 => (Vec3::new(c.x - 0.08, b.rng.range(3.0, 4.6), b.rng.range(a.z + 2.5, c.z - 2.5)), -90.0),
            _ => (Vec3::new(b.rng.range(a.x + 2.5, c.x - 2.5), b.rng.range(3.0, 4.6), c.z - 0.08), 180.0),
        };
        let shown = b.shown(k, 1.0);
        let body = b.put(kit.cube, How::SET, at, ry(turn) * rz(if k % 2 == 0 { 2.0 } else { -3.0 }), Vec3::new(3.0, 3.0, 0.08));
        body.color = four(t.ink, 0.6);
        body.side = [0.02, 0.02, 0.02, 0.0];
        body.mat = [Stuff::Print as u32 as f32, 0.2, 0.3, 0.0];
        body.fx[2] = k as f32;
        body.act = shown;
    }
    rig
}

fn water(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let moon = mix(t.pop, [1.0, 0.95, 0.85], if b.film.mood == Mood::Bleak { 0.8 } else { 0.25 });
    let night = mix([0.003, 0.004, 0.008], mul(t.air, 0.034), 0.8);
    let yaw = b.stations.first().map_or(0.0, |s| s.yaw);
    let to_moon = Vec3::new(-yaw.sin() + 0.12, 0.17, -yaw.cos()).normalize();
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.3, 0.75, 0.6).normalize().to_array(), 0.7);
        g.key = four(mix([0.5, 0.52, 0.56], t.air, 0.4), 0.01);
        g.high = four(mix([0.045; 3], mul(t.air, 0.26), 0.6), 0.0);
        g.low = four(mul(moon, 0.05), 0.0);
        g.rim = four(moon, 1.5);
        g.sky_high = four(night, 1.0);
        g.sky_low = four(mix(mul(t.air, 0.2), mul(moon, 0.2), 0.45), 2.6);
        g.sun = four(to_moon.to_array(), b.rng.range(0.13, 0.2));
        g.sun_col = four(mul(moon, 1.15), 26.0);
        g.fog = [0.012, 16.0, 0.8, 0.0];
        g.ground = [0.0, 0.95, 4.0, 1.0];
        g.ground_a = four(mul(night, 0.7), 1.0);
        g.ground_b = four(moon, 0.4);
        g.dust = [if b.energy > 0.55 { 2.0 } else { 1.0 }, 0.03, 0.8, 10.0];
        g.dust_col = four(moon, 0.55);
        rig.dust = 200;
    }
    rig.post.bloom = [0.85, 0.8, 0.2, 0.0];
    rig.post.grade = [1.06, 1.04, 1.05, 0.55];
    let (lo, hi) = b.extent();
    let fwd = Vec3::new(to_moon.x, 0.0, to_moon.z).normalize();
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let mid = (lo + hi) * 0.5;
    // Gates standing in the water, one behind the other, toward the moon.
    let gates = b.rng.chance(0.6);
    let stone = mix([0.02, 0.022, 0.03], t.ground, 0.4);
    let far = (hi - lo).length() * 0.5 + 6.0;
    if gates {
        for k in 0..7 {
            let at = mid + fwd * (far + k as f32 * 11.0);
            let at = Vec3::new(at.x, -0.2, at.z);
            let turn = Quat::from_rotation_y((-fwd.x).atan2(-fwd.z));
            b.solid(kit.arch, How::SOLID, at, turn, Vec3::new(13.0, 6.5, 1.4), stone, stone, Stuff::Stone, 0.2);
        }
    }
    // Posts and rocks.
    for _ in 0..90 {
        let along = b.rng.range(-far * 0.6, far + 50.0);
        let across = b.rng.range(5.0, 34.0) * if b.rng.chance(0.5) { 1.0 } else { -1.0 };
        let p = mid + fwd * along + right * across;
        let p = Vec3::new(p.x, 0.0, p.z);
        if b.rng.chance(0.55) {
            let high = b.rng.range(1.0, 5.5);
            if b.free(p + Vec3::Y * high * 0.5, high * 0.6) {
                let lean = rz(b.rng.range(-5.0, 5.0)) * rx(b.rng.range(-5.0, 5.0));
                b.solid(kit.drum, How::SOLID, p + Vec3::Y * (high * 0.5 - 0.4), lean, Vec3::new(0.24, high, 0.24), stone, stone, Stuff::Matte, 0.0);
            }
        } else {
            let r = b.rng.range(0.5, 2.6);
            if b.free(p, r + 0.5) {
                let turn = ry(b.rng.range(0.0, 360.0));
                b.solid(kit.ball, How::SOLID, p, turn, Vec3::new(r * 2.0, r * 0.9, r * 1.4), stone, stone, Stuff::Stone, 0.0);
            }
        }
    }
    // Lanterns adrift.
    for _ in 0..34 {
        let p = mid + fwd * b.rng.range(-far * 0.5, far + 26.0) + right * b.rng.range(-22.0, 22.0);
        let p = Vec3::new(p.x, 0.22, p.z);
        if !b.free(p, 0.9) {
            continue;
        }
        let phase = b.rng.range(0.0, 6.3);
        let act = [Moves::Float as u32 as f32, phase, 0.05, 1.2];
        let c = if b.rng.chance(0.3) { t.pop2 } else { mix([1.0, 0.62, 0.25], t.pop, 0.4) };
        b.lamp(kit.block, p, ry(phase * 57.0), Vec3::new(0.42, 0.5, 0.42), c, 1.9, 0.5).act = act;
        b.air(Air::Glow, kit.quad, How::LIGHT, p, Quat::IDENTITY, Vec3::splat(2.6), c, 0.32, 1.0).act = act;
    }
    rig
}

fn stage(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let dark = mix([0.004; 3], mul(t.air, 0.03), 0.75);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.3, 0.9, 0.55).normalize().to_array(), 0.8);
        g.key = [0.62, 0.6, 0.6, 0.007];
        g.high = four(mix(mul(t.air, 0.22), [0.045; 3], 0.4), 0.0);
        g.low = four(mix(mul(t.pop, 0.06), [0.03; 3], 0.5), 0.0);
        g.rim = four(mix(t.pop2, [1.0; 3], 0.2), 1.3);
        g.sky_high = four(mul(dark, 0.6), 4.0);
        g.sky_low = four(mul(dark, 0.8), 2.0);
        g.sun_col = four(mul(mix(t.air, t.pop, 0.35), 0.09), 30.0);
        g.fog = [0.012, 18.0, 0.7, 0.0];
        g.ground = [0.0, 0.7, 7.0, 0.9];
        g.ground_a = four(mix([0.018; 3], dark, 0.5), 0.02);
        g.dust = [1.0, 0.03, 0.8, 11.0];
        g.dust_col = four(mix(t.pop, [1.0; 3], 0.5), 0.35);
        rig.dust = 220;
    }
    rig.post.bloom = [0.85, 1.0, 0.25, 0.0];
    rig.post.grade = [1.08, 1.06, 1.08, 0.55];
    let (lo, hi) = b.extent();
    let mid = (b.stations.iter().map(|s| s.base).sum::<Vec3>()) / b.stations.len().max(1) as f32;
    let back = b.depths().0 - 4.5;
    let half = ((hi.x - lo.x) * 0.5 + 4.0).max(15.0);
    let top = (hi.y + 2.0).max(11.0);
    let x0 = mid.x;
    // The wall of light: a picture, or bars that follow the music.
    let layer = if b.pictures() > 1 { 1 + b.rng.below(b.pictures() - 1) } else { 0 };
    let show_picture = b.rng.chance(0.55);
    let (ww, wh) = (half * 1.5, half * 0.72);
    let wall = Vec3::new(x0, wh * 0.5 + 0.6, back);
    b.solid(kit.block, How::SET, wall - Vec3::Z * 0.4, Quat::IDENTITY, Vec3::new(ww + 0.8, wh + 0.8, 0.6), [0.012; 3], [0.012; 3], Stuff::Gloss, 0.4);
    if show_picture {
        let shown = b.shown(layer, ww / wh);
        let body = b.put(kit.quad, How::SET, wall, Quat::IDENTITY, Vec3::new(ww, wh, 1.0));
        body.act = shown;
        body.color = four(mix(t.pop, t.ink, 0.25), 0.8);
        body.side = four(mul(t.air, 0.05), 0.0);
        body.mat = [Stuff::Screen as u32 as f32, 0.0, 1.0, 0.3];
        body.fx = [0.0, 0.5, layer as f32, 0.0];
    } else {
        let n = 30;
        for k in 0..n {
            let x = x0 + (k as f32 + 0.5 - n as f32 * 0.5) * ww / n as f32;
            let c = mix(t.pop2, t.air, (k as f32 / n as f32 - 0.5).abs() * 1.6);
            let high = wh * 0.8;
            let body = b.lamp(kit.cube, Vec3::new(x, 0.9 + high * 0.5, back), Quat::IDENTITY, Vec3::new(ww / n as f32 * 0.72, high, 0.1), c, 0.8, 0.5);
            body.act = [Moves::Bar as u32 as f32, k as f32, 0.62, 0.0];
        }
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, wall + Vec3::Z * 0.5, Quat::IDENTITY, Vec3::new(ww * 1.7, wh * 2.2, 1.0), mix(t.pop, t.pop2, 0.3), 0.16, 1.0);
    // Tubes of light in a wide arc behind it all, so there is no black end to the place, and a
    // screen to either side.
    let arc = half * 1.55 + 9.0;
    let n = 46;
    for k in 0..n {
        let at = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let angle = at * 1.72;
        let high = lerp(wh * 0.75, wh * 1.5, at.abs()) * (0.7 + 0.3 * ((k * 7) % 5) as f32 / 4.0);
        let p = Vec3::new(x0 + arc * angle.sin(), high * 0.5, back + arc * 0.72 - arc * angle.cos());
        let c = [t.air, t.pop2, t.air, t.pop][k % 4];
        let body = b.lamp(kit.cube, p, Quat::from_rotation_y(-angle), Vec3::new(0.2, high, 0.2), c, if k % 4 == 3 { 0.9 } else { 0.5 }, 0.7);
        body.act = [Moves::Bar as u32 as f32, (k * 3) as f32, 0.5, 0.0];
    }
    for s in [-1.0f32, 1.0] {
        let turn = ry(-s * 38.0);
        let (sw, sh) = (half * 0.62, wh * 0.92);
        let at = Vec3::new(x0 + s * (half + sw * 0.62), sh * 0.5 + 0.9, back + sw * 0.34);
        b.solid(kit.block, How::SET, at - turn * Vec3::Z * 0.35, turn, Vec3::new(sw + 0.6, sh + 0.6, 0.5), [0.012; 3], [0.012; 3], Stuff::Gloss, 0.4);
        let layer = if b.pictures() > 1 { 1 + b.rng.below(b.pictures() - 1) } else { 0 };
        let shown = b.shown(layer, sw / sh);
        let body = b.put(kit.quad, How::SET, at, turn, Vec3::new(sw, sh, 1.0));
        body.act = shown;
        body.color = four(mix(t.pop2, t.ink, 0.2), 0.85);
        body.side = four(mul(t.air, 0.05), 0.0);
        body.mat = [Stuff::Screen as u32 as f32, 0.0, 1.0, 0.3];
        body.fx = [0.0, 0.5, layer as f32, 3.0 + s];
    }
    // The rig overhead and its lamps, sweeping.
    for z in [back + 1.5, back + 7.0] {
        for y in [top, top + 0.7] {
            b.solid(kit.cube, How::SET, Vec3::new(x0, y, z), Quat::IDENTITY, Vec3::new(half * 2.0, 0.1, 0.1), [0.08; 3], [0.08; 3], Stuff::Gloss, 0.5);
        }
        let n = 24;
        for k in 0..n {
            let x = x0 + (k as f32 + 0.5 - n as f32 * 0.5) * half * 2.0 / n as f32;
            b.solid(kit.cube, How::SET, Vec3::new(x, top + 0.35, z), rz(if k % 2 == 0 { 40.0 } else { -40.0 }), Vec3::new(0.06, 0.95, 0.06), [0.08; 3], [0.08; 3], Stuff::Gloss, 0.5);
        }
        let n = 7;
        for k in 0..n {
            let x = x0 + (k as f32 - (n - 1) as f32 * 0.5) * half * 1.8 / n as f32;
            let c = match k % 3 {
                0 => t.pop,
                1 => mix(t.ink, [1.0; 3], 0.5),
                _ => t.pop2,
            };
            let phase = k as f32 * 0.9 + z;
            let act = [Moves::Sweep as u32 as f32, phase, 0.5, 0.7 + 0.5 * b.energy];
            let head = Vec3::new(x, top - 0.45, z);
            b.solid(kit.drum, How::SET, head, Quat::IDENTITY, Vec3::new(0.6, 0.7, 0.6), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5).act = act;
            b.air(Air::Glow, kit.quad, How::LIGHT, head - Vec3::Y * 0.4, Quat::IDENTITY, Vec3::splat(2.0), c, 0.9, 1.0);
            let ray = b.air(Air::Beam, kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(3.4, top + 5.0, 3.0), c, 0.34, 1.0);
            ray.act = act;
        }
    }
    // Speakers, their cones going with the beat.
    for s in [-1.0f32, 1.0] {
        for level in 0..4 {
            let at = Vec3::new(x0 + s * (half - 1.2), 1.25 + level as f32 * 2.45, back + 3.0);
            if !b.free(at, 1.3) {
                continue;
            }
            let turn = ry(-s * 22.0);
            b.solid(kit.block, How::SOLID, at, turn, Vec3::new(2.9, 2.35, 1.9), [0.022; 3], [0.018; 3], Stuff::Matte, 0.0);
            for (dx, dy, r) in [(-0.62, -0.3, 0.98), (0.62, -0.3, 0.98), (0.0, 0.72, 0.6)] {
                let p = at + turn * Vec3::new(dx, dy, 0.96);
                let act = [Moves::Pump as u32 as f32, 0.0, 0.2, 0.0];
                b.solid(kit.donut, How::SET, p, turn, Vec3::new(r, r, r * 0.6), [0.05; 3], [0.05; 3], Stuff::Gloss, 0.6);
                b.solid(kit.ball, How::SET, p - turn * Vec3::Z * 0.05, turn, Vec3::new(r * 0.85, r * 0.85, 0.24), [0.09; 3], [0.09; 3], Stuff::Gloss, 0.4).act = act;
                b.solid(kit.ball, How::SET, p + turn * Vec3::Z * 0.06, turn, Vec3::new(r * 0.3, r * 0.3, 0.16), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.8).act = act;
            }
        }
    }
    // The stage ends in a lip with a line of light along it, and there they stand.
    let edge = b.depths().1 + 1.6;
    rig.globals.low[3] = edge;
    let wide = half * 2.0 + 60.0;
    b.solid(kit.cube, How::SET, Vec3::new(x0, -1.5, edge - 0.2), Quat::IDENTITY, Vec3::new(wide, 3.0, 0.4), [0.01; 3], [0.01; 3], Stuff::Gloss, 0.3);
    b.lamp(kit.cube, Vec3::new(x0, -0.1, edge + 0.01), Quat::IDENTITY, Vec3::new(wide, 0.05, 0.05), t.pop, 2.0, 0.6);
    folk::crowd(b, Some((x0, half, edge)));
    rig
}

/// A brick wall in a back street, pasted over with posters for the song year after year, and
/// each line on a patch somebody painted out.
fn wall(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let dark = luma(t.ground) < 0.2;
    let mut rig = Rig::flat(t.ground, 0.5);
    rig.floor = false;
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.62, 0.6, 0.56).normalize().to_array(), 1.0);
        // It faces the camera: full light is what falls along z.
        let facing = g.light[2];
        let (key, around) = if dark {
            // A street lamp somewhere up on the left.
            (mix([1.0, 0.9, 0.76], [1.0; 3], 0.3).map(|c| c * 0.95), mix([0.12; 3], t.air, 0.22).map(|c| c * 0.85))
        } else {
            ([0.62, 0.6, 0.55], [0.38, 0.4, 0.45])
        };
        g.key = [key[0] / facing, key[1] / facing, key[2] / facing, 0.006];
        g.high = four(around, 0.0);
        g.low = four(mul(around, 0.8), 0.0);
        g.rim = four(mix(t.pop, [1.0; 3], 0.4), if dark { 0.35 } else { 0.0 });
        g.ground = [-100.0, 0.0, 0.0, 1.0];
        // Through the leaves of a tree across the street.
        g.gobo = [3.0, 2.6, if dark { 0.75 } else { 0.5 }, 0.4];
        if dark {
            g.dust = [1.0, 0.02, 0.35, 12.0];
            g.dust_col = [0.9, 0.8, 0.65, 0.3];
            rig.dust = 160;
        }
    }
    rig.post.bloom = if dark { [0.95, 0.65, 0.0, 0.0] } else { [1.1, 0.2, 0.0, 0.0] };
    rig.post.grade = [1.0, 1.05, 1.05, 0.5];
    let (lo, hi) = b.extent();
    let stations = b.stations;
    let behind = |s: &Station| {
        let words = s.pieces.iter().map(|p| p.middle().z - p.deep - (p.trail.0 as f32 * p.trail.1.z).abs());
        // Where nobody sings the camera still looks at the wall.
        words.fold(s.base.z, f32::min)
    };
    let back = stations.iter().map(behind).fold(0.0, f32::min) - 0.45;
    let (x0, x1, y0, y1) = (lo.x - 30.0, hi.x + 30.0, lo.y - 20.0, hi.y + 20.0);
    let mid = Vec3::new((x0 + x1) * 0.5, (y0 + y1) * 0.5, back);
    let paint = if dark { mix(mul(t.air, 0.2), mul(t.pop2, 0.09), 0.4) } else { mix(t.ground, t.deco, 0.25) };
    let bricks = b.solid(kit.cube, How::SET, mid - Vec3::Z * 0.5, Quat::IDENTITY, Vec3::new(x1 - x0, y1 - y0, 1.0), paint, mul(paint, 0.35), Stuff::Brick, 0.0);
    bricks.fx[2] = 1.05;

    // Where the words of each line are, on the wall.
    let boxes: Vec<(Vec3, Vec3)> = stations
        .iter()
        .map(|s| {
            let own = s.pieces.iter().filter(|p| p.of != usize::MAX);
            own.flat_map(|p| p.corners()).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
        })
        .filter(|(a, b)| a.x < b.x)
        .collect();
    let reach = |p: Vec3| {
        boxes
            .iter()
            .map(|(a, c)| (a.x - p.x).max(p.x - c.x).max(0.0).hypot((a.y - p.y).max(p.y - c.y).max(0.0)))
            .fold(f32::MAX, f32::min)
    };
    // Paper and what is printed on it, in the scheme's colours; at night none of it shouts.
    let quiet = if dark { 0.62 } else { 1.0 };
    let bone = [0.8, 0.76, 0.66];
    let night = if dark { mul(t.air, 0.06) } else { t.ground };
    let pairs: Vec<([f32; 3], [f32; 3])> = [
        (t.pop, night),
        (night, t.pop),
        (bone, mul(t.ground, 0.3)),
        (t.pop2, night),
        (t.deco, contrast_on(t.deco, &t)),
        (bone, t.pop),
        (night, t.ink),
        (mix(bone, t.pop2, 0.45), [0.02; 3]),
    ]
    .into_iter()
    .filter(|(a, c)| !near(*a, *c))
    .map(|(a, c)| (mul(a, quiet), mul(c, quiet)))
    .collect();
    let title = b.title();
    let artist = b.film.player().to_string();
    let big = b.film.typo.big;
    let pictures = b.pictures();
    let cell = Vec3::new(5.0, 6.4, 0.0);
    let (nx, ny) = (((x1 - x0) / cell.x) as i32, ((y1 - y0) / cell.y) as i32);
    let mut z = back + 0.012;
    let mut last = usize::MAX;
    let mut made = 0;
    for pass in 0..2 {
        for iy in 0..ny {
            for ix in 0..nx {
                let at = Vec3::new(
                    x0 + (ix as f32 + 0.5 + pass as f32 * 0.5 + b.rng.range(-0.28, 0.28)) * cell.x,
                    y0 + (iy as f32 + 0.5 + pass as f32 * 0.5 + b.rng.range(-0.25, 0.25)) * cell.y,
                    z,
                );
                let gap = reach(at);
                if gap > 15.0 || made > 240 || !b.rng.chance(if pass == 0 { 0.94 } else { 0.42 }) {
                    continue;
                }
                made += 1;
                z += 0.0022;
                let turn = rz(b.rng.range(-3.5, 3.5) + if b.rng.chance(0.12) { b.rng.range(-9.0, 9.0) } else { 0.0 });
                let k = b.rng.range(0.82, 1.24);
                let (w, h) = if b.rng.chance(0.16) { (6.9 * k, 4.9 * k) } else { (4.9 * k, 6.8 * k) };
                let mut pick = b.rng.below(pairs.len());
                if pick == last {
                    pick = (pick + 1) % pairs.len();
                }
                last = pick;
                let (paper, ink) = pairs[pick];
                // Bills for the song, and for what else they are known for.
                let known = !b.film.refs.is_empty() && b.rng.chance(0.42);
                let name = if known { b.called(2 + made) } else { title.clone() };
                poster(b, Vec3 { z, ..at }, turn, w, h, paper, ink, (made + pass * 3) % 7, &name, &artist, big, pictures);
            }
        }
    }
    // A patch painted out under every line, rolled on in a hurry.
    z += 0.02;
    for (i, (a, c)) in boxes.iter().enumerate() {
        let (w, h) = (c.x - a.x + 2.6, c.y - a.y + 1.9);
        if w > 34.0 {
            continue;
        }
        z += 0.006;
        let at = Vec3::new((a.x + c.x) * 0.5, (a.y + c.y) * 0.5, z);
        let coat = if dark { mix(t.ground, mul(t.air, 0.05), 0.4) } else { t.ground };
        let turn = rz(b.rng.range(-1.2, 1.2));
        for (k, s) in [(0usize, 1.0f32), (1, 0.97)] {
            let off = Vec3::new(b.rng.range(-0.3, 0.3), b.rng.range(-0.22, 0.22), k as f32 * 0.003);
            let body = b.solid(kit.sheets[1], How::SET, at + off, turn, Vec3::new(w * s, h * s, 1.0), mix(coat, t.ink, 0.012 * (i % 3) as f32), coat, Stuff::Paper, 0.0);
            body.fx[3] = i as f32 * 0.37 + k as f32;
        }
        // A lamp over some of them.
        if b.rng.chance(if dark { 0.75 } else { 0.35 }) {
            let top = Vec3::new(at.x + b.rng.range(-0.25, 0.25) * w, c.y + 1.9, back);
            let head = top + Vec3::new(0.0, 0.35, 2.5);
            if b.free(head, 0.7) {
                let metal = [0.03, 0.03, 0.034];
                b.solid(kit.drum, How::SOLID, top + Vec3::new(0.0, 0.5, 1.2), rx(90.0), Vec3::new(0.12, 2.6, 0.12), metal, metal, Stuff::Gloss, 0.6);
                b.solid(kit.cone, How::SOLID, head + Vec3::Y * 0.1, Quat::IDENTITY, Vec3::new(1.7, 0.8, 1.7), mul(t.pop, 0.4), metal, Stuff::Gloss, 0.7);
                let warm = mix([1.0, 0.86, 0.62], t.pop2, 0.25);
                b.lamp(kit.ball, head - Vec3::Y * 0.24, Quat::IDENTITY, Vec3::splat(0.55), warm, 6.0, 0.4);
                b.air(Air::Glow, kit.quad, How::CLEAR, head + Vec3::Z * 0.2, Quat::IDENTITY, Vec3::splat(4.6), warm, 0.5, 1.0);
                // The light it throws down the wall.
                b.air(Air::Beam, kit.ray, How::CLEAR, Vec3::new(head.x, head.y - 0.3, z + 0.5), rx(-3.0), Vec3::new(w.min(11.0), h + 4.0, 1.0), warm, 0.22, 1.0);
            }
        }
    }
    // The song's name in tubes where nothing is sung.
    let mut signs = 0;
    for _ in 0..24 {
        let at = Vec3::new(b.rng.range(lo.x - 4.0, hi.x + 4.0), b.rng.range(lo.y - 2.0, hi.y + 3.0), z + 0.5);
        if signs == 3 || reach(at) < 3.5 || b.behind(at, Vec3::X * 4.5, 1.2) {
            continue;
        }
        let color = if signs % 2 == 0 { t.pop } else { t.pop2 };
        let m = Mat4::from_rotation_translation(rz(b.rng.range(-7.0, 7.0)), at);
        let face = if b.rng.chance(0.5) { big } else { b.film.typo.small };
        let name = if signs == 1 && !b.film.refs.is_empty() { b.called(2) } else { title.clone() };
        let (w, h) = b.sign(&name, face, Make::Tube, m, 8.5, 1.7, color, if dark { 2.1 } else { 1.3 }, 0.35);
        b.air(Air::Glow, kit.quad, How::CLEAR, at - Vec3::Z * 0.4, Quat::IDENTITY, Vec3::new(w * 1.5, h * 4.0, 1.0), color, if dark { 0.42 } else { 0.12 }, 1.0);
        signs += 1;
    }
    // Pipes and cables down it.
    for _ in 0..((x1 - x0) / 16.0) as usize {
        let x = b.rng.range(x0 + 4.0, x1 - 4.0);
        let p = Vec3::new(x, mid.y, back + 0.35);
        if stations.iter().any(|s| s.pieces.iter().any(|q| (q.middle().x - x).abs() < q.radius() + 2.4)) {
            continue;
        }
        let c = mul(paint, 0.7);
        b.solid(kit.drum, How::SOLID, p, Quat::IDENTITY, Vec3::new(0.5, y1 - y0, 0.5), c, c, Stuff::Gloss, 0.35);
        for k in 0..((y1 - y0) / 6.0) as i32 {
            b.solid(kit.drum, How::SOLID, Vec3::new(x, y0 + 3.0 + k as f32 * 6.0, back + 0.35), Quat::IDENTITY, Vec3::new(0.72, 0.3, 0.72), c, c, Stuff::Gloss, 0.35);
        }
    }
    rig
}

/// One poster on a wall, of seven kinds.
#[allow(clippy::too_many_arguments)]
pub(super) fn poster(b: &mut Builder, at: Vec3, turn: Quat, w: f32, h: f32, paper: [f32; 3], ink: [f32; 3], kind: usize, title: &str, artist: &str, big: Face, pictures: usize) {
    let kit = *b.kit;
    let t = b.tones;
    let seed = b.rng.f() * 40.0;
    let sheet = kit.sheets[[0, 1, 1, 2, 3, 0, 1, 2][b.rng.below(8)]];
    let m = Mat4::from_rotation_translation(turn, at);
    let on = |x: f32, y: f32, z: f32| m * Mat4::from_translation(Vec3::new(x, y, z));
    // Bare paper showing where it is torn.
    let bare = mul([0.72, 0.69, 0.62], if luma(t.ground) < 0.2 { 0.5 } else { 1.0 });
    b.solid(kit.sheets[1], How::SET, at - Vec3::Z * 0.0008, turn, Vec3::new(w * 1.025, h * 1.02, 1.0), bare, bare, Stuff::Paper, 0.0).fx[3] = seed + 3.0;
    let photo = pictures > 0 && matches!(kind, 0 | 3 | 5);
    if photo {
        let layer = if pictures > 1 { 1 + b.rng.below(pictures - 1) } else { 0 };
        let shown = b.shown(layer, w / h);
        let body = b.put(sheet, How::SET, at, turn, Vec3::new(w, h, 1.0));
        body.color = four(paper, 0.0);
        body.side = four(ink, 0.0);
        body.mat = [Stuff::Dots as u32 as f32, 0.0, 0.35, 0.0];
        body.fx = [0.0, h * 6.5, layer as f32, seed];
        body.act = shown;
        // A band across its foot with a name on it.
        if kind != 5 {
            let band = b.solid(kit.quad, How::SET, on(0.0, -h * 0.36, 0.001).w_axis.truncate(), turn, Vec3::new(w * 0.94, h * 0.17, 1.0), ink, ink, Stuff::Paper, 0.0);
            band.fx[3] = seed;
            let words = if kind == 0 { title } else { artist };
            lettering(b, words, big, on(0.0, -h * 0.36, 0.002), w * 0.84, h * 0.105, paper);
        }
        return;
    }
    let body = match kind {
        1 => b.solid(sheet, How::SET, at, turn, Vec3::new(w, h, 1.0), paper, ink, Stuff::Stripes, 0.0),
        _ => b.solid(sheet, How::SET, at, turn, Vec3::new(w, h, 1.0), paper, paper, Stuff::Paper, 0.0),
    };
    body.fx[3] = seed;
    match kind {
        1 => body.fx[2] = 7.0,
        // The song's name, one word to a line, as big as it goes.
        2 | 4 => {
            let words: Vec<&str> = title.split_whitespace().take(5).collect();
            let n = words.len().max(1) as f32;
            let row = (h * 0.74 / n).min(h * 0.4);
            for (k, word) in words.iter().enumerate() {
                let y = h * 0.42 - (k as f32 + 0.5) * row;
                lettering(b, word, big, on(0.0, y, 0.001), w * 0.88, row * 0.84, ink);
            }
            lettering(b, artist, big, on(0.0, -h * 0.42, 0.001), w * 0.7, h * 0.05, ink);
        }
        // A disc, or a star, with the name under it.
        _ => {
            let r = w * 0.36;
            let mesh = if b.rng.chance(0.65) { kit.drum } else { kit.star };
            let q = if mesh == kit.drum { turn * rx(90.0) } else { turn * rz(12.0) };
            let size = if mesh == kit.drum { Vec3::new(r * 2.0, 0.002, r * 2.0) } else { Vec3::new(r * 2.3, r * 2.3, 0.002) };
            b.solid(mesh, How::SET, on(0.0, h * 0.13, 0.001).w_axis.truncate(), q, size, ink, ink, Stuff::Paper, 0.0).fx[3] = seed;
            lettering(b, artist, big, on(0.0, -h * 0.34, 0.001), w * 0.84, h * 0.13, ink);
        }
    }
}

/// The words of a sign from left to right, which is last to first where they are read from the
/// right.
fn in_order(words: &str) -> Vec<&str> {
    let mut set: Vec<&str> = words.split_whitespace().collect();
    if tongue::leftward(words) {
        set.reverse();
    }
    set
}

/// A line of words painted flat, `wide` across and `high` at most, its middle at `m`.
pub(super) fn lettering(b: &mut Builder, words: &str, face: Face, m: Mat4, wide: f32, high: f32, color: [f32; 3]) {
    let sizes = b.letters.sizes(b.text, face);
    let short = words.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
    let set: Vec<_> = in_order(&short).into_iter().filter_map(|t| b.letters.word(b.text, face, &t.to_uppercase())).collect();
    let em: f32 = set.iter().map(|w| w.width()).sum::<f32>() + sizes.space * set.len().saturating_sub(1) as f32;
    if set.is_empty() || em <= 0.0 {
        return;
    }
    let size = (wide / em).min(high / sizes.cap);
    let mut x = -em * size * 0.5;
    for word in &set {
        for l in &word.letters {
            let Some(mesh) = b.letters.mesh(b.engine, l.glyph, Make::Flat) else { continue };
            let at = Vec3::new(x + (l.at.x - word.ink[0]) * size, (l.at.y - sizes.cap * 0.5) * size, 0.0);
            let mut body = Body::new(m * Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(size, size, 1.0)));
            body.color = four(color, 1.0);
            body.side = four(color, 0.0);
            body.mat = [Stuff::Paper as u32 as f32, 0.0, 0.0, 0.0];
            b.list.push(mesh, How::SET, body);
        }
        x += (word.width() + sizes.space) * size;
    }
}

fn blocks(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let dark = luma(t.ground) < 0.2;
    let mut rig = if dark { Rig::new() } else { Rig::flat(t.ground, 0.55) };
    {
        let g = &mut rig.globals;
        if dark {
            g.light = four(Vec3::new(-0.5, 0.8, 0.45).normalize().to_array(), 0.95);
            g.key = [0.95, 0.92, 0.88, 0.006];
            g.high = four(mix(mul(t.air, 0.4), [0.08; 3], 0.4), 0.0);
            g.low = four(mul(t.pop, 0.12), 0.0);
            g.rim = four(mix(t.pop2, t.air, 0.5), 0.8);
            g.sky_high = four(mul(t.air, 0.04), 0.0);
            g.sky_low = four(mix(mul(t.air, 0.24), mul(t.pop, 0.1), 0.3), 2.0);
        }
        g.fog = [0.02, 20.0, 0.95, 0.0];
        g.ground = [-7.0, 0.0, 0.0, 1.0];
        if dark {
            g.ground_a = four(mul(t.air, 0.04), 0.0);
        }
        g.dust = [1.0, 0.035, 1.0, 12.0];
        g.dust_col = four(t.pop, 0.35);
        rig.dust = if dark { 160 } else { 0 };
    }
    rig.post.bloom = [0.95, 0.6, 0.2, 0.0];
    rig.post.grade = [1.02, 1.04, 1.06, 0.5];
    let (lo, hi) = b.extent();
    let step = 2.5;
    let margin = 26.0;
    let (nx, nz) = (((hi.x - lo.x + margin * 2.0) / step) as i32, ((hi.z - lo.z + margin * 2.0) / step) as i32);
    // Too many to be worth drawing: spread them wider.
    let step = step * ((nx * nz) as f32 / 1500.0).sqrt().max(1.0);
    let (nx, nz) = (((hi.x - lo.x + margin * 2.0) / step) as i32, ((hi.z - lo.z + margin * 2.0) / step) as i32);
    let base = if dark { mul(t.air, 0.16) } else { t.ground };
    let colours = [t.deco, t.pop, t.pop2, mix(base, t.ink, 0.2), mix(base, t.deco, 0.4), base];
    for iz in 0..nz {
        for ix in 0..nx {
            let x = lo.x - margin + (ix as f32 + 0.5) * step;
            let z = lo.z - margin + (iz as f32 + 0.5) * step;
            // How near the lines are decides how high it may reach.
            let mut room = f32::MAX;
            for (a, ra, c, rc) in &b.clear {
                let (a2, c2) = (Vec3::new(a.x, 0.0, a.z), Vec3::new(c.x, 0.0, c.z));
                let d = c2 - a2;
                let k = ((Vec3::new(x, 0.0, z) - a2).dot(d) / d.length_squared().max(1e-4)).clamp(0.0, 1.0);
                room = room.min(Vec3::new(x, 0.0, z).distance(a2 + d * k) - lerp(*ra, *rc, k));
            }
            let far = (room / 9.0).clamp(0.0, 1.0);
            let r = b.rng.f();
            let high = 6.4 + far * (1.5 + r * 6.5);
            // Round the words it is quiet; the loud ones stand farther out.
            let c = colours[if room < 2.5 { 3 + b.rng.below(3) } else { b.rng.below(colours.len()) }];
            let c = if near(c, t.ground) && dark { mix(c, t.ink, 0.12) } else { c };
            let at = Vec3::new(x, -7.0 + high * 0.5, z);
            let how = if room < 12.0 { How { clear: false, casts: true, mirrored: false } } else { How { clear: false, casts: false, mirrored: false } };
            let body = b.solid(kit.block, how, at, Quat::IDENTITY, Vec3::new(step * 0.92, high, step * 0.92), c, mul(c, 0.8), Stuff::Gloss, 0.45);
            if room > 0.5 {
                body.act = [Moves::Bar as u32 as f32, (ix * 7 + iz * 13) as f32, 0.12 + 0.2 * far, 0.0];
            }
        }
    }
    rig
}

fn nave(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let mut rig = Rig::new();
    let stone = mix([0.06, 0.056, 0.056], mul(t.air, 0.2), 0.5);
    let light = mix(t.pop, [1.0, 0.8, 0.6], 0.45);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(0.72, 0.78, 0.34).normalize().to_array(), 0.9);
        g.key = [light[0] * 1.3, light[1] * 1.3, light[2] * 1.3, 0.006];
        g.high = four(mix([0.05; 3], mul(t.air, 0.32), 0.6), 0.0);
        g.low = four(mix([0.03; 3], mul(t.air, 0.14), 0.5), 0.0);
        g.rim = four(light, 0.8);
        g.sky_high = [0.002, 0.002, 0.004, 0.0];
        g.sky_low = four(mul(light, 0.03), 2.0);
        g.fog = [0.02, 10.0, 0.85, 0.0];
        g.ground = [0.0, 0.6, 2.0, 2.2];
        g.ground_a = four(mul(stone, 0.8), 0.02);
        g.ground_b = four(mul(stone, 0.25), 0.0);
        g.gobo = [2.0, 2.6, 0.9, 0.0];
        g.dust = [2.0, 0.026, 0.5, 9.0];
        g.dust_col = four(mix(light, [1.0, 0.6, 0.25], 0.5), 0.7);
        rig.dust = 200;
    }
    rig.post.bloom = [0.85, 0.9, 0.45, 0.0];
    rig.post.grade = [1.1, 1.06, 0.98, 0.65];
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    // The feet of the arches take an eighth of the way across each.
    let w = ((hi.x - lo.x + 4.0) / 0.76).max(15.0);
    let (from, to) = (hi.z + 10.0, lo.z - 62.0);
    let mut z = from;
    let mut k = 0;
    while z > to {
        b.solid(kit.gothic, How::SET, Vec3::new(mid, -0.1, z), Quat::IDENTITY, Vec3::new(w, w * 0.62, 1.3), stone, stone, Stuff::Stone, 0.0);
        for s in [-1.0f32, 1.0] {
            let x = mid + s * (w * 0.5 + 0.1);
            b.solid(kit.drum, How::SET, Vec3::new(x - s * 0.55, w * 0.37, z), Quat::IDENTITY, Vec3::new(0.75, w * 0.76, 0.75), stone, stone, Stuff::Stone, 0.0);
            b.solid(kit.block, How::SET, Vec3::new(x - s * 0.55, 0.3, z), Quat::IDENTITY, Vec3::new(1.4, 0.8, 1.4), stone, stone, Stuff::Stone, 0.0);
            // Between the columns: wall, and a tall window of coloured glass.
            let zz = z - 3.2;
            b.solid(kit.cube, How::SET, Vec3::new(x + s * 0.7, w * 0.6, zz), Quat::IDENTITY, Vec3::new(0.5, w * 1.2, 6.4), mul(stone, 0.8), mul(stone, 0.8), Stuff::Stone, 0.0);
            for (row, col) in (0..6).flat_map(|r| (0..3).map(move |c| (r, c))) {
                let c = [t.pop, t.pop2, light, t.deco][(row * 5 + col * 3 + k) % 4];
                let at = Vec3::new(x + s * 0.4, 2.7 + row as f32 * 0.95, zz + (col as f32 - 1.0) * 0.82);
                b.lamp(kit.cube, at, Quat::IDENTITY, Vec3::new(0.06, 0.86, 0.74), c, 0.55 + 0.35 * ((row + col) % 2) as f32, 0.35);
            }
            // Candles at the foot.
            for c in 0..5 {
                let p = Vec3::new(x - s * (0.7 + b.rng.range(0.0, 0.7)), 0.0, zz + (c as f32 - 2.0) * 0.55 + b.rng.range(-0.1, 0.1));
                let high = b.rng.range(0.25, 0.85);
                if !b.free(p, 0.3) {
                    continue;
                }
                b.solid(kit.drum, How::SET, p + Vec3::Y * high * 0.5, Quat::IDENTITY, Vec3::new(0.15, high, 0.15), [0.5, 0.45, 0.38], [0.5, 0.45, 0.38], Stuff::Matte, 0.0);
                let flame = p + Vec3::Y * (high + 0.11);
                b.lamp(kit.ball, flame, Quat::IDENTITY, Vec3::new(0.08, 0.2, 0.08), [1.0, 0.6, 0.22], 4.5, 0.6);
                b.air(Air::Glow, kit.quad, How::LIGHT, flame, Quat::IDENTITY, Vec3::splat(0.9), [1.0, 0.5, 0.18], 0.5, 1.0);
            }
        }
        // Light falling in from the right.
        b.air(Air::Beam, kit.ray, How::CLEAR, Vec3::new(mid + w * 0.5, w * 0.72, z - 3.2), rz(-46.0), Vec3::new(3.0, w * 1.1, 1.0), light, 0.09, 1.0);
        z -= 6.4;
        k += 1;
    }
    // A rose window at the far end.
    let end = Vec3::new(mid, w * 0.5, to + 4.0);
    for (r, n) in [(1.0, 1), (3.0, 8), (5.2, 14)] {
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let at = end + Vec3::new(a.sin(), a.cos(), 0.0) * if n == 1 { 0.0 } else { r };
            let c = [t.pop, light, t.pop2][(i + n) % 3];
            b.lamp(kit.drum, at, rx(90.0), Vec3::new(1.7, 0.1, 1.7), c, 1.5, 0.6);
        }
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, end + Vec3::Z, Quat::IDENTITY, Vec3::splat(26.0), light, 0.5, 1.0);
    rig
}

fn sky(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let dark = luma(t.ground) < 0.15;
    let mut rig = Rig::flat(t.ground, 0.5);
    rig.floor = false;
    let sun = mix(t.pop2, [1.0, 0.95, 0.85], 0.55);
    // Clouds at night have the last of the light on them, those by day are nearly white; their
    // feet go into the colour of the sky.
    let white = if dark { mix(mix(t.ground, t.ink, 0.4), sun, 0.3) } else { mix(t.ground, [1.0; 3], 0.78) };
    let shade = mix(t.ground, white, if dark { 0.3 } else { 0.5 });
    {
        let g = &mut rig.globals;
        g.sky_high = four(if dark { mul(t.ground, 0.7) } else { mix(t.ground, mul(t.ground, 0.6), 0.6) }, 3.0);
        g.sky_low = four(mix(t.ground, sun, if dark { 0.18 } else { 0.4 }), 2.4);
        g.sun = four(Vec3::new(0.35, 0.3, -1.0).normalize().to_array(), 0.09);
        g.sun_col = four(mul(sun, if dark { 1.0 } else { 1.3 }), 18.0);
        g.fog = [0.02, 18.0, 0.85, 0.0];
        g.ground = [-100.0, 0.0, 0.0, 1.0];
        g.rim = four(sun, 0.8);
        g.dust = [1.0, 0.03, 0.8, 11.0];
        g.dust_col = four(sun, 0.4);
        rig.dust = 120;
    }
    rig.post.bloom = [0.9, 0.55, 0.25, 0.0];
    rig.post.grade = [1.0, 1.0, 1.04, 0.3];
    let (lo, hi) = b.extent();
    let mut made = 0;
    for _ in 0..260 {
        if made >= 30 {
            break;
        }
        let p = Vec3::new(b.rng.range(lo.x - 22.0, hi.x + 22.0), b.rng.range(lo.y - 7.0, hi.y + 6.0), b.rng.range(lo.z - 30.0, hi.z + 3.0));
        let r = b.rng.range(1.2, 3.2);
        if !b.free(p, r * 2.2) {
            continue;
        }
        made += 1;
        let phase = b.rng.range(0.0, 6.3);
        // Heaps on one flat foot, thickest in the middle, and a few more on top of them where
        // the light is.
        let (low, top) = (b.rng.below(3) + 6, b.rng.below(3) + 2);
        let long = r * b.rng.range(1.7, 2.5);
        for k in 0..low + top {
            let (i, n, wide) = if k < low { (k, low, 1.0) } else { (k - low, top, 0.42) };
            let u = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0 + b.rng.range(-0.1, 0.1);
            let s = r * (1.35 - 0.8 * u * u * wide) * b.rng.range(0.85, 1.12);
            let y = s * 0.36 + if k < low { 0.0 } else { r * b.rng.range(0.42, 0.62) };
            let q = p + Vec3::new(u * wide * long, y - r * 0.6, b.rng.range(-0.45, 0.45) * r);
            let c = mix(shade, white, ((y / r - 0.2) * 1.1).clamp(0.0, 1.0));
            let how = How { clear: false, casts: false, mirrored: false };
            let body = b.solid(kit.puff, how, q, Quat::IDENTITY, Vec3::new(s * 1.3, s * 0.72, s), c, c, Stuff::Matte, 0.0);
            body.mat[2] = 0.4;
            body.act = [Moves::Float as u32 as f32, phase, 0.25, 0.4];
        }
    }
    // Hoops to fly through, and balloons.
    for _ in 0..22 {
        let p = Vec3::new(b.rng.range(lo.x - 14.0, hi.x + 14.0), b.rng.range(lo.y - 4.0, hi.y + 6.0), b.rng.range(lo.z - 18.0, hi.z + 2.0));
        let r = b.rng.range(0.7, 1.5);
        if !b.free(p, r * 1.4) {
            continue;
        }
        let c = if b.rng.chance(0.5) { t.pop } else { t.pop2 };
        let act = [Moves::Float as u32 as f32, b.rng.range(0.0, 6.0), 0.4, 0.8];
        b.solid(kit.ball, How::SOLID, p, Quat::IDENTITY, Vec3::new(r * 1.7, r * 2.0, r * 1.7), c, mul(c, 0.7), Stuff::Gloss, 0.7).act = act;
        b.solid(kit.ray, How::SET, p - Vec3::Y * r, Quat::IDENTITY, Vec3::new(0.025, 3.0, 1.0), t.ink, t.ink, Stuff::Matte, 0.0).act = act;
    }
    rig
}

fn screens(b: &mut Builder) -> Rig {
    let t = b.tones;
    let mut rig = Rig::new();
    let dark = mix([0.004; 3], mul(t.air, 0.03), 0.75);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.4, 0.8, 0.6).normalize().to_array(), 0.85);
        g.key = [0.42, 0.42, 0.46, 0.008];
        g.high = four(mix([0.045; 3], mul(t.air, 0.25), 0.6), 0.0);
        g.low = four(mix([0.03; 3], mul(t.pop, 0.06), 0.5), 0.0);
        g.rim = four(mix(t.pop2, t.air, 0.5), 0.9);
        g.sky_high = four(mul(dark, 0.5), 0.0);
        g.sky_low = four(mul(dark, 0.8), 2.0);
        g.fog = [0.014, 14.0, 0.8, 0.0];
        g.ground = [0.0, 0.55, 5.0, 4.0];
        g.ground_a = four([0.03, 0.03, 0.034], 0.05);
        g.dust = [1.0, 0.02, 0.6, 9.0];
        g.dust_col = [0.7, 0.8, 1.0, 0.35];
        rig.dust = 160;
    }
    rig.post.bloom = [0.85, 0.75, 0.1, 0.0];
    rig.post.grade = [1.06, 1.05, 1.02, 0.55];
    rig.post.broken[0] = 0.0025;
    let (lo, hi) = b.extent();
    let back = b.depths().0 - 4.2;
    let step = 2.75;
    let (x0, x1) = (lo.x - 13.0, hi.x + 13.0);
    let n = ((x1 - x0) / step) as i32;
    for col in 0..n {
        let x = x0 + (col as f32 + 0.5) * step;
        let mut y = 0.0;
        for row in 0..6 {
            if b.rng.chance(0.06 + row as f32 * 0.05) {
                y += 2.1;
                continue;
            }
            let big = b.rng.range(0.82, 1.08);
            let (w, h) = (2.5 * big, 2.0 * big);
            let turn = ry(b.rng.range(-13.0, 13.0));
            let at = Vec3::new(x + b.rng.range(-0.15, 0.15), y + h * 0.5, back + b.rng.range(-0.5, 0.4));
            b.television(at, turn, w, h);
            y += h;
        }
    }
    rig
}
