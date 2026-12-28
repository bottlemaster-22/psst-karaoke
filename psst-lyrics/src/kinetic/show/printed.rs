//! The pages between the stages of whoever sings: floor and wall of one colour without a seam,
//! light hard from one side, and behind them one large shape of print, another for every picture.

use glam::{Mat4, Quat, Vec3};

use super::{
    apart::{contrast, Paint},
    letters::Make,
    motion::{lerp, rand},
    staging::{Stager, DEG},
    station::{Come, Finish, Go, Prop, Station},
    sung::SIZE,
    world::{luma, mix, mul, Rig},
};
use crate::{
    kinetic::{film::Fx, palette},
    space::{Body, Camera, How, MeshId, Stuff},
    tongue,
};

/// A picture of a line, as it is in the middle of its time.
pub(super) struct Shown {
    pub cam: Camera,
    pub foot: Vec3,
    /// Where in it they stand: left at -1, right at 1.
    pub side: f32,
    pub from: f32,
    pub until: f32,
    pub first: bool,
    pub last: bool,
    pub seed: u32,
    /// Its longest word.
    pub word: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// A disc that comes apart into dots toward its foot.
    Sun,
    /// Another colour from a slanting line on.
    Slant,
    /// A sheet of it, not quite straight.
    Board,
    /// Bars across.
    Bars,
    /// A word, larger than the picture.
    Word,
}

const SHAPES: [Shape; 5] = [Shape::Sun, Shape::Slant, Shape::Board, Shape::Bars, Shape::Word];

/// Light on a page: exactly its colour on floor and wall alike, and less of it in a shadow, which
/// falls to the side away from `side`.
fn rig(ground: [f32; 3], side: f32) -> Rig {
    let mut rig = Rig::flat(ground, 0.5);
    let toward = Vec3::new(side * 0.66, 0.5, 0.9).normalize();
    let g = &mut rig.globals;
    g.light = [toward.x, toward.y, toward.z, 1.0];
    let key = 0.325 / toward.y;
    g.key = [key, key, key, 0.0028];
    g.high = [0.675, 0.675, 0.675, 0.0];
    g.rim = [1.0, 1.0, 1.0, 0.0];
    g.ground[1] = 0.0;
    g.fog = [0.0, 60.0, 0.0, 0.0];
    rig.floor = true;
    rig.flat = None;
    rig.post.bloom = [1.0, 0.0, 0.0, 0.0];
    rig.post.grade = [1.0, 1.0, 1.0, 0.1];
    rig.post.shade = [0.6, 0.6, 0.62, 0.055];
    rig
}

impl Stager<'_> {
    /// Puts a line that stands apart on its page.
    pub(super) fn printed(&mut self, st: &mut Station, shown: &[Shown]) {
        let Some((p, other)) = self.apart else { return };
        // Behind all there is of it, with room to dance.
        let back = st
            .pieces
            .iter()
            .flat_map(|q| {
                let far = q.deep + (q.trail.0 as f32 * -q.trail.1.z).max(0.0);
                q.corners().map(|c| c.z - far)
            })
            .fold(0.0, f32::min);
        let wall = (back - 0.4).min(-1.25 * SIZE);
        st.wall = Some(wall);
        // The shadow falls away from the words.
        st.apart = Some(rig(p.ground, -shown.first().map_or(1.0, |s| if s.side == 0.0 { 1.0 } else { s.side })));
        self.wall(st, Vec3::new(0.0, 0.0, wall), 0.0, glam::Vec2::new(160.0, 90.0), Stuff::Matte, p.ground, p.ground);
        let loud = self.loud(&p, &other);
        let soft = soft(p.ground, loud);
        st.print = Some(loud);
        let from = (self.r(761) * SHAPES.len() as f32) as usize;
        let step = 1 + (self.r(762) * 3.0) as usize;
        for (k, s) in shown.iter().enumerate() {
            let mut shape = SHAPES[(from + k * step) % SHAPES.len()];
            if shape == Shape::Word && s.word.is_none() {
                shape = Shape::Sun;
            }
            self.behind(st, s, shape, wall, [p.ground, loud, soft]);
        }
    }

    /// The colour of what is printed on `p`: the other one of the page's where all that is read
    /// reads on that as well and nobody's hair is lost in it, or as much darker as that takes.
    fn loud(&self, p: &Paint, other: &Paint) -> [f32; 3] {
        let lab = |c: [f32; 3]| palette::oklab(super::encoded(c));
        let far = |a: [f32; 3], b: [f32; 3]| {
            let (a, b) = (lab(a), lab(b));
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
        };
        let hair: Vec<[f32; 3]> = self.film.voices.iter().map(|w| w.colors()[0]).collect();
        let fits = |c: [f32; 3]| contrast(p.ink, c) >= 2.6 && (contrast(p.key, c) >= 2.4 || contrast(p.key, c) >= 1.5 && far(p.key, c) >= 0.28) && far(c, p.ground) >= 0.09 && hair.iter().all(|h| far(*h, c) >= 0.2);
        let own = [other.ground, self.tones.deco, p.key];
        [1.0, 0.62, 0.4, 0.24]
            .iter()
            .flat_map(|k| own.map(|c| mul(c, *k)))
            .find(|c| fits(*c))
            .unwrap_or_else(|| soft(p.ground, p.ink))
    }

    /// One large thing behind a picture.
    fn behind(&mut self, st: &mut Station, s: &Shown, shape: Shape, wall: f32, [ground, loud, soft]: [[f32; 3]; 3]) {
        let r = |k: u32| rand(s.seed, 940 + k);
        let [right, up, fwd] = s.cam.axes();
        let aspect = self.aspect;
        // What of the wall is at a point of the picture, and half the picture's height there.
        let on = |x: f32, y: f32| {
            let d = fwd + right * x * s.cam.spread * aspect + up * y * s.cam.spread;
            s.cam.eye + d * ((wall - s.cam.eye.z) / d.z.min(-0.05))
        };
        let (x, y, _) = s.cam.project(s.foot + Vec3::Y * 1.3 * SIZE, aspect);
        let head = on(x, y);
        let h = (head - s.cam.eye).dot(fwd) * s.cam.spread;
        let kit = self.kit;
        let (from, until) = (if s.first { self.shot.start - 2.0 } else { s.from }, if s.last { f32::MAX } else { s.until });
        let come = if s.first || self.calm { Come::Light } else { Come::Hit };
        let go = if s.last { Go::Stay } else { Go::Cut };
        let put = |st: &mut Station, mesh: MeshId, at: Vec3, over: f32, lean: f32, size: [f32; 2], color: [f32; 3], dots: f32| {
            let mut body = Body::new(Mat4::IDENTITY);
            body.color = [color[0], color[1], color[2], 1.0];
            body.side = if dots > 0.0 { [ground[0], ground[1], ground[2], 0.0] } else { [color[0], color[1], color[2], 0.0] };
            body.mat = [if dots > 0.0 { Stuff::Halftone } else { Stuff::Matte } as u32 as f32, 0.0, 1.0, 0.0];
            body.fx[2] = dots;
            st.props.push(Prop {
                mesh,
                how: How::SET,
                body,
                place: Mat4::from_rotation_translation(Quat::from_rotation_z(lean), at.with_z(wall + over)) * Mat4::from_scale(Vec3::new(size[0], size[1], 1.0)),
                on: from,
                off: until,
                come,
                go,
                from: Vec3::ZERO,
                seed: s.seed,
            });
        };
        let side = if s.side == 0.0 { if r(0) < 0.5 { -1.0 } else { 1.0 } } else { s.side };
        match shape {
            Shape::Sun => {
                let wide = 1.7 * h * lerp(0.92, 1.08, r(1));
                let at = head + Vec3::Y * 0.06 * h;
                put(st, kit.plate, at, 0.05, 0.0, [wide; 2], loud, 1.0 / (0.052 * h));
                put(st, kit.hoop, at, 0.04, 0.0, [wide * 1.16; 2], soft, 0.0);
            }
            Shape::Slant => {
                // It begins just before them, seen from the words.
                let lean = lerp(13.0, 27.0, r(1)) * if r(2) < 0.5 { -1.0 } else { 1.0 } * DEG;
                let way = Vec3::new(lean.cos(), lean.sin(), 0.0) * side;
                let edge = head - way * lerp(0.05, 0.3, r(3)) * h;
                put(st, kit.quad, edge + way * 40.0, 0.05, lean, [80.0, 160.0], loud, 0.0);
                put(st, kit.quad, edge - way * 0.13 * h, 0.05, lean, [0.05 * h, 160.0], loud, 0.0);
            }
            Shape::Board => {
                let lean = lerp(3.5, 8.0, r(1)) * if r(2) < 0.5 { -1.0 } else { 1.0 } * DEG;
                let at = on(x + 0.08 * side, (y - 0.12).clamp(-0.2, 0.3));
                let size = [1.22 * h, 1.62 * h];
                let off = Vec3::new(-0.1 * side, -0.1, 0.0) * h;
                put(st, kit.quad, at + off, 0.04, lean, size, soft, 0.0);
                put(st, kit.quad, at, 0.06, lean, size, loud, 0.0);
            }
            Shape::Bars => {
                let lean = lerp(16.0, 34.0, r(1)) * if r(2) < 0.5 { -1.0 } else { 1.0 } * DEG;
                let way = Vec3::new(-lean.sin(), lean.cos(), 0.0);
                let middle = on(0.0, 0.0);
                let mut at = -1.9 * h;
                for k in 0..7 {
                    let high = [0.3, 0.07, 0.17, 0.05, 0.36, 0.1, 0.22][(k + (r(3) * 7.0) as usize) % 7] * h;
                    put(st, kit.quad, middle + way * (at + high * 0.5), 0.05, lean, [160.0, high], if k % 2 == 0 { loud } else { soft }, 0.0);
                    at += high + lerp(0.2, 0.42, r(4 + k as u32)) * h;
                }
            }
            Shape::Word => {
                let Some(i) = s.word else { return };
                let b = self.block(&[i], 1.0, 4.0, 1);
                if b.h <= 0.0 {
                    return;
                }
                let (a, points) = (st.pieces.len(), st.points.len());
                // So high that it goes past the picture, or as wide as twice that.
                let k = (1.35 * h / b.h).min(3.4 * h * aspect / b.w.max(0.01));
                let middle = on(-0.16 * side, 0.02);
                let lean = lerp(-7.0, 7.0, r(1)) * DEG;
                let at = Mat4::from_rotation_translation(Quat::from_rotation_z(lean), middle.with_z(wall + 0.05)) * Mat4::from_scale(Vec3::splat(k)) * Mat4::from_translation(Vec3::new(0.0, -b.h * 0.5, 0.0));
                self.lay(st, &b, at, |_| Mat4::IDENTITY);
                st.points.truncate(points);
                for q in &mut st.pieces[a..] {
                    q.of = usize::MAX;
                    q.finish = Finish { face: loud, side: loud, stuff: Stuff::Matte, gloss: 0.0, keep: 1.0, glow: 0.0, make: Make::Flat };
                    q.deep = 0.01;
                    q.strong = false;
                    q.fx = Fx::None;
                    q.trail = (0, Vec3::ZERO);
                    (q.come, q.on, q.off, q.go) = (come, s.from.max(self.shot.start - 0.3), until, go);
                    q.sung = q.on;
                }
            }
        }
    }
}

/// A tone between `ground` and what is printed on it.
fn soft(ground: [f32; 3], loud: [f32; 3]) -> [f32; 3] {
    if luma(ground) < 0.03 {
        return mix(ground, loud, 0.35);
    }
    let dark = mul(ground, 0.72);
    if luma(loud) > luma(ground) { mix(ground, loud, 0.4) } else { dark }
}

/// The longest of some words.
pub(super) fn longest(words: &[usize], text: impl Fn(usize) -> String) -> Option<usize> {
    words.iter().copied().map(|i| (tongue::length(&text(i)), i)).filter(|w| w.0 >= 3).max_by_key(|w| w.0).map(|w| w.1)
}
