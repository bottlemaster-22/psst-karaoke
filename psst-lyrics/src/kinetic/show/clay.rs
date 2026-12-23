//! Modelling: shapes with many parts joined into a few meshes. A thing is built up from lofts,
//! balls and turned pieces, each given to one of its materials, hung on one of its bones and
//! painted in one of two colours; what lies deep in a fold is found and darkened at the end.

use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

use crate::space::mesh::{Mesh, Vertex};

pub fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// What a piece is made of, what it hangs on and how it is painted.
#[derive(Clone, Copy, Debug)]
pub struct Pen {
    /// Which of the meshes it goes into.
    pub of: usize,
    pub bone: f32,
    /// 0 the first colour of that mesh, 1 the second, or between them.
    pub part: f32,
    /// Another paint in turns with the first, so many rings of each.
    pub bands: Option<(f32, usize)>,
}

impl Pen {
    pub const fn new(of: usize, bone: f32, part: f32) -> Self {
        Self { of, bone, part, bands: None }
    }

    pub fn on(self, bone: f32) -> Self {
        Self { bone, ..self }
    }

    pub fn painted(self, part: f32) -> Self {
        Self { part, ..self }
    }

    pub fn banded(self, other: f32, rings: usize) -> Self {
        Self { bands: Some((other, rings.max(1))), ..self }
    }

    fn at(&self, ring: usize) -> f32 {
        match self.bands {
            Some((other, n)) if (ring / n) % 2 == 1 => other,
            _ => self.part,
        }
    }
}

/// A place along a loft: its middle, and how far it reaches to the side and up from there.
pub type Key = (Vec3, f32, f32);

#[derive(Default)]
struct Part {
    at: Vec<Vec3>,
    normal: Vec<Vec3>,
    own: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

/// A thing in the making, whose round pieces may stray from the round by `strays`.
pub struct Clay {
    parts: Vec<Part>,
    strays: f32,
}

fn curve(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2 + (b * 3.0 - a - c * 3.0 + d) * t3) * 0.5
}

impl Clay {
    pub fn new(parts: usize, strays: f32) -> Self {
        Self { parts: (0..parts).map(|_| Part::default()).collect(), strays }
    }

    /// How many sides it takes to go round something `r` in reach.
    fn sides(&self, r: f32, least: usize) -> usize {
        let half = (1.0 - self.strays / r.max(1e-3)).clamp(0.0, 1.0).acos();
        ((PI / half.max(0.05)).ceil() as usize).max(least)
    }

    /// Whether this is the cut for what is far off, where only the outline tells.
    pub fn far(&self) -> bool {
        self.strays > 0.05
    }

    /// Whether something `r` in reach is too small to be seen in so coarse a cut.
    fn lost(&self, r: f32) -> bool {
        self.strays > 0.02 && r < self.strays * 0.8
    }

    /// So many steps along something `size` in reach, fewer for a small thing and in a coarse cut.
    fn steps(&self, n: usize, size: f32) -> usize {
        ((n as f32 * (0.0025 / self.strays * size / 0.25).sqrt().min(1.0)).round() as usize).max(1)
    }

    /// Rings of the same number of corners joined one to the next, and closed at both ends by a
    /// point where there is one. The rings run round against the clock seen from where they go.
    fn rings(&mut self, pen: Pen, rings: &[Vec<Vec3>], ends: [Option<Vec3>; 2], closed: bool) {
        let part = &mut self.parts[pen.of];
        let first = part.at.len();
        let n = rings.first().map_or(0, Vec::len) as u32;
        let from = first as u32;
        for (i, ring) in rings.iter().enumerate() {
            part.at.extend_from_slice(ring);
            part.own.extend(ring.iter().map(|_| [pen.bone, pen.at(i)]));
        }
        let start = part.triangles.len();
        let last = rings.len() as u32;
        for i in 0..last - u32::from(!closed) {
            let next = (i + 1) % last;
            for j in 0..n {
                let k = (j + 1) % n;
                let (a, b) = (from + i * n + j, from + i * n + k);
                let (c, d) = (from + next * n + k, from + next * n + j);
                // The first corner says what colour a triangle has: that of the lower ring.
                part.triangles.push([a, b, c]);
                part.triangles.push([a, c, d]);
            }
        }
        for (e, end) in ends.into_iter().enumerate() {
            let Some(p) = end else { continue };
            let i = if e == 0 { 0 } else { last - 1 };
            let tip = part.at.len() as u32;
            part.at.push(p);
            part.own.push([pen.bone, pen.at(i as usize)]);
            for j in 0..n {
                let (a, b) = (from + i * n + j, from + i * n + (j + 1) % n);
                part.triangles.push(if e == 0 { [b, a, tip] } else { [a, b, tip] });
            }
        }
        // Smooth over the whole piece.
        part.normal.resize(part.at.len(), Vec3::ZERO);
        for t in &part.triangles[start..] {
            let [a, b, c] = t.map(|i| part.at[i as usize]);
            let across = (b - a).cross(c - a);
            for &i in t {
                part.normal[i as usize] += across;
            }
        }
        for n in &mut part.normal[first..] {
            *n = n.normalize_or(Vec3::Y);
        }
    }

    /// A body along a curve through `keys`, its way across there given by `front`: a key's first
    /// reach runs along `front` × the way it goes, its second toward `front`. `square` is 2 for
    /// round, more for a body with corners; `round` how far each end bulges.
    #[allow(clippy::too_many_arguments)]
    pub fn loft(&mut self, pen: Pen, front: Vec3, steps: usize, square: f32, round: [f32; 2], keys: &[Key], shape: impl Fn(Vec3) -> Vec3) {
        let n = keys.len();
        if n < 2 {
            return;
        }
        let wide = keys.iter().map(|k| k.1.max(k.2)).fold(0.0, f32::max);
        if self.lost(wide * 1.6) {
            return;
        }
        // A long winding thing takes fewer turns.
        let few: Vec<Key> = if self.far() && n > 12 { keys.iter().step_by(4).chain(&keys[n - 1..]).copied().collect() } else { Vec::new() };
        let keys = if few.is_empty() { keys } else { &few };
        let n = keys.len();
        let long = keys.windows(2).map(|k| k[0].0.distance(k[1].0)).fold(0.0, f32::max);
        let steps = self.steps(steps, wide.max(long * 0.5));
        let around = self.sides(wide, 5);
        let key = |i: isize| -> (Vec3, Vec3) {
            let of = |k: &Key| (k.0, Vec3::new(k.1, k.2, 0.0));
            let (first, last) = (of(&keys[0]), of(&keys[n - 1]));
            if i < 0 {
                let next = of(&keys[1]);
                (first.0 * 2.0 - next.0, first.1 * 2.0 - next.1)
            } else if i as usize >= n {
                let before = of(&keys[n - 2]);
                (last.0 * 2.0 - before.0, last.1 * 2.0 - before.1)
            } else {
                of(&keys[i as usize])
            }
        };
        let mut line: Vec<(Vec3, Vec3)> = Vec::with_capacity((n - 1) * steps + 1);
        for i in 0..n - 1 {
            let (a, b, c, d) = (key(i as isize - 1), key(i as isize), key(i as isize + 1), key(i as isize + 2));
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                line.push((curve(a.0, b.0, c.0, d.0, t), curve(a.1, b.1, c.1, d.1, t).max(Vec3::splat(0.002))));
            }
        }
        line.push(key(n as isize - 1));
        let m = line.len();
        let way = |i: usize| (line[(i + 1).min(m - 1)].0 - line[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
        // Each end goes on a little way and closes.
        let wide = keys[0].1.min(keys[0].2).max(keys[n - 1].1.min(keys[n - 1].2));
        let bows: &[f32] = if wide > self.strays * 60.0 { &[0.5, 0.95, 1.25] } else if wide > self.strays * 20.0 { &[0.6, 1.15] } else { &[0.8] };
        let mut all: Vec<(Vec3, Vec3, Vec3)> = Vec::with_capacity(m + bows.len() * 2);
        let bow = |i: usize, to: Vec3, a: f32, k: f32| {
            let (at, r) = line[i];
            (at + to * r.x.min(r.y) * k * a.sin(), r * a.cos(), way(i))
        };
        if round[0] > 0.0 {
            all.extend(bows.iter().rev().map(|a| bow(0, -way(0), *a, round[0])));
        }
        all.extend((0..m).map(|i| (line[i].0, line[i].1, way(i))));
        if round[1] > 0.0 {
            all.extend(bows.iter().map(|a| bow(m - 1, way(m - 1), *a, round[1])));
        }
        let rings: Vec<Vec<Vec3>> = all
            .iter()
            .map(|(at, r, way)| {
                let side = front.cross(*way).normalize_or(Vec3::X);
                let up = way.cross(side);
                (0..around)
                    .map(|j| {
                        let (s, c) = (j as f32 / around as f32 * TAU).sin_cos();
                        let bend = |x: f32| x.signum() * x.abs().powf(2.0 / square);
                        shape(*at + side * bend(c) * r.x + up * bend(s) * r.y)
                    })
                    .collect()
            })
            .collect();
        let tip = |i: usize, to: Vec3, k: f32| {
            let (at, r) = line[i];
            shape(at + to * r.x.min(r.y) * k)
        };
        let ends = [Some(tip(0, -way(0), round[0])), Some(tip(m - 1, way(m - 1), round[1]))];
        self.rings(pen, &rings, ends, false);
    }

    /// A round limb with round ends.
    pub fn limb(&mut self, pen: Pen, keys: &[(Vec3, f32)]) {
        let keys: Vec<Key> = keys.iter().map(|(at, r)| (*at, *r, *r)).collect();
        let way = (keys[keys.len() - 1].0 - keys[0].0).normalize_or(Vec3::Y);
        let front = if way.z.abs() > 0.8 { Vec3::Y } else { Vec3::Z };
        self.loft(pen, front, 3, 2.0, [0.8, 0.8], &keys, |p| p);
    }

    /// A plain rod.
    pub fn rod(&mut self, pen: Pen, r: f32, from: Vec3, to: Vec3) {
        let way = (to - from).normalize_or(Vec3::Y);
        let front = if way.z.abs() > 0.8 { Vec3::Y } else { Vec3::Z };
        self.loft(pen, front, 1, 2.0, [0.3, 0.3], &[(from, r, r), (to, r, r)], |p| p);
    }

    /// A ball `r` in reach each way before it is turned.
    pub fn ball(&mut self, pen: Pen, at: Vec3, r: Vec3, turn: Quat) {
        if !self.lost(r.max_element()) {
            self.cap(pen, at, r, turn, [0.0, PI]);
        }
    }

    /// A ball of something soft, where nobody looks how round it is.
    pub fn soft(&mut self, pen: Pen, at: Vec3, r: f32) {
        if self.lost(r) {
            return;
        }
        self.strays *= 3.0;
        self.cap(pen, at, Vec3::splat(r), Quat::IDENTITY, [0.0, PI]);
        self.strays /= 3.0;
    }

    /// The part of such a ball between two angles from its own +z.
    pub fn cap(&mut self, pen: Pen, at: Vec3, r: Vec3, turn: Quat, [from, to]: [f32; 2]) {
        let around = self.sides(r.max_element() * if to < 1.0 { to.sin() } else { 1.0 }, 6);
        let down = ((around as f32 * 0.5 * (to - from) / PI).round() as usize).max(2);
        let point = |a: f32, j: usize| {
            let (sb, cb) = (j as f32 / around as f32 * TAU).sin_cos();
            at + turn * (Vec3::new(a.sin() * cb, a.sin() * sb, a.cos()) * r)
        };
        let tips = [from <= 1e-3, to >= PI - 1e-3];
        let rows: Vec<f32> = (0..=down).map(|i| from + (to - from) * i as f32 / down as f32).collect();
        // From the far end to the near one, for the corners to run the right way round.
        let rings: Vec<Vec<Vec3>> = rows
            .iter()
            .enumerate()
            .rev()
            .filter(|(i, _)| !(*i == 0 && tips[0] || *i == down && tips[1]))
            .map(|(_, a)| (0..around).map(|j| point(*a, j)).collect())
            .collect();
        let ends = [tips[1].then(|| point(PI, 0)), tips[0].then(|| point(0.0, 0))];
        self.rings(pen, &rings, ends, false);
    }

    /// Something turned on a lathe about its own y: from the foot up, how wide and how high. A
    /// point said twice makes a hard edge. `folds` are pleats round it, and how deep.
    pub fn turned(&mut self, pen: Pen, at: Vec3, turn: Quat, profile: &[[f32; 2]], folds: Option<(f32, f32)>) {
        let around = self.sides(profile.iter().map(|p| p[0]).fold(0.0, f32::max), folds.map_or(7, |f| f.0 as usize * 2));
        let ring = |[r, y]: [f32; 2]| -> Vec<Vec3> {
            (0..around)
                .map(|j| {
                    let a = j as f32 / around as f32 * TAU;
                    let k = folds.map_or(1.0, |(n, deep)| 1.0 + deep * (a * n).cos());
                    at + turn * Vec3::new(a.sin() * r * k, y, a.cos() * r * k)
                })
                .collect()
        };
        let mut from = 0;
        for i in 0..profile.len() {
            let hard = i + 1 < profile.len() && profile[i] == profile[i + 1];
            if !hard && i + 1 < profile.len() {
                continue;
            }
            let run = &profile[from..=i];
            from = i + 1;
            if run.len() < 2 {
                continue;
            }
            let (a, z) = (run[0], run[run.len() - 1]);
            let tip = |p: [f32; 2]| (p[0] <= 1e-4).then(|| at + turn * Vec3::Y * p[1]);
            let ends = [tip(a), tip(z)];
            let inner = &run[usize::from(ends[0].is_some())..run.len() - usize::from(ends[1].is_some())];
            if inner.is_empty() {
                continue;
            }
            let rings: Vec<Vec<Vec3>> = inner.iter().map(|p| ring(*p)).collect();
            self.rings(pen, &rings, ends, false);
        }
    }

    /// A ring about its own z, `big` to its middle line; what it is thick is given along the
    /// ring's own plane and across it.
    pub fn hoop(&mut self, pen: Pen, at: Vec3, turn: Quat, big: [f32; 2], thick: [f32; 2]) {
        if self.lost(thick[0].max(thick[1]) * 2.0) {
            return;
        }
        let around = self.sides(big[0].max(big[1]), 9);
        let tube = self.sides(thick[0].max(thick[1]), 4);
        let rings: Vec<Vec<Vec3>> = (0..around)
            .map(|i| {
                let (s, c) = (i as f32 / around as f32 * TAU).sin_cos();
                let out = Vec3::new(c, s, 0.0);
                (0..tube)
                    .map(|j| {
                        let (sb, cb) = (-(j as f32) / tube as f32 * TAU).sin_cos();
                        at + turn * (Vec3::new(c * big[0], s * big[1], 0.0) + out * cb * thick[0] + Vec3::Z * sb * thick[1])
                    })
                    .collect()
            })
            .collect();
        self.rings(pen, &rings, [None, None], true);
    }

    /// Teeth along the rim of a jaw: half an oval round `mid`, its reach to the side and forward,
    /// `n` of them `high` long, up or down, `sharp` or broad.
    #[allow(clippy::too_many_arguments)]
    pub fn teeth(&mut self, pen: Pen, mid: Vec3, reach: [f32; 2], span: f32, n: usize, high: f32, sharp: bool) {
        // From afar they are one bar.
        if self.far() {
            let at = |a: f32| mid + Vec3::new((a * span).sin() * reach[0], high * 0.4, (a * span).cos() * reach[1]);
            let bar = [-0.9, -0.45, 0.0, 0.45, 0.9].map(|a| (at(a), high.abs() * 0.4, high.abs() * 0.3));
            self.loft(pen, Vec3::Z, 1, 3.0, [0.2, 0.2], &bar, |p| p);
            return;
        }
        for i in 0..n {
            let a = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let (s, c) = (a * span).sin_cos();
            let at = mid + Vec3::new(s * reach[0], 0.0, c * reach[1]);
            let out = Vec3::new(s * reach[1], 0.0, c * reach[0]).normalize_or(Vec3::Z);
            // As wide as there is room for, the ones in front the widest.
            let step = 2.0 * span / n as f32 * Vec3::new(c * reach[0], 0.0, s * reach[1]).length();
            let wide = step * 0.46;
            let own = high * (1.0 - 0.16 * ((i * 7 + 3) % 5) as f32 / 4.0);
            let tip = if sharp { 0.12 } else { 0.8 };
            let keys = [(at, wide, wide * 0.7), (at + Vec3::Y * own * 0.55, wide * if sharp { 0.72 } else { 1.0 }, wide * 0.62), (at + Vec3::Y * own, wide * tip, wide * 0.6 * tip)];
            self.loft(pen, out, 1, if sharp { 2.0 } else { 3.2 }, [0.0, 0.5], &keys, |p| p);
        }
    }

    /// How much light is kept from each corner by what stands round it, 0 none, 1 all of it.
    fn depths(&self) -> Vec<Vec<f32>> {
        const CELL: f32 = 0.06;
        const REACH: usize = 8;
        let (lo, hi) = self.parts.iter().flat_map(|p| &p.at).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        if lo.x > hi.x {
            return self.parts.iter().map(|_| Vec::new()).collect();
        }
        let lo = lo - CELL * (REACH as f32 + 2.0);
        let size = ((hi - lo) / CELL + REACH as f32 + 3.0).as_uvec3();
        let cell = |p: Vec3| -> usize {
            let q = ((p - lo) / CELL).as_uvec3().min(size - 1);
            (q.x + size.x * (q.y + size.y * q.z)) as usize
        };
        let mut full = vec![false; (size.x * size.y * size.z) as usize];
        for part in &self.parts {
            for t in &part.triangles {
                let [a, b, c] = t.map(|i| part.at[i as usize]);
                let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
                let n = (long / (CELL * 0.7)).ceil().clamp(1.0, 24.0) as usize;
                for i in 0..=n {
                    for j in 0..=n - i {
                        let (s, u) = (i as f32 / n as f32, j as f32 / n as f32);
                        full[cell(a + (b - a) * s + (c - a) * u)] = true;
                    }
                }
            }
        }
        // Ways out spread evenly over a sphere.
        let ways: Vec<Vec3> = (0..26)
            .map(|i| {
                let y = 1.0 - (i as f32 + 0.5) / 13.0;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let (s, c) = (i as f32 * 2.399_963).sin_cos();
                Vec3::new(c * r, y, s * r)
            })
            .collect();
        self.parts
            .iter()
            .map(|part| {
                part.at
                    .iter()
                    .zip(&part.normal)
                    .map(|(p, n)| {
                        let (mut shut, mut all) = (0.0, 0.0);
                        for d in &ways {
                            let k = n.dot(*d);
                            if k < 0.12 {
                                continue;
                            }
                            // More comes from above than from the floor.
                            let k = k * (1.15 + 0.5 * d.y);
                            all += k;
                            let met = (1..=REACH).find(|s| full[cell(*p + *n * CELL * 1.25 + *d * CELL * *s as f32)]);
                            if let Some(s) = met {
                                shut += k * (1.0 - (s - 1) as f32 / REACH as f32);
                            }
                        }
                        (shut / all.max(1e-3) * 1.7).clamp(0.0, 1.0)
                    })
                    .collect()
            })
            .collect()
    }

    /// The meshes, one for each material.
    pub fn done(self) -> Vec<Mesh> {
        let depths = self.depths();
        self.parts
            .into_iter()
            .zip(depths)
            .map(|(part, deep)| Mesh {
                vertices: part
                    .at
                    .iter()
                    .zip(&part.normal)
                    .zip(&part.own)
                    .zip(&deep)
                    .map(|(((p, n), [bone, paint]), deep)| {
                        let n = *n * 127.0;
                        Vertex {
                            pos: p.to_array(),
                            normal: [n.x as i8, n.y as i8, n.z as i8, (paint * 127.0) as i8],
                            uv: [*bone, *deep],
                        }
                    })
                    .collect(),
                indices: part.triangles.into_iter().flatten().collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face of a closed piece looks out of it, however it was made.
    #[test]
    fn pieces_are_not_inside_out() {
        let pen = Pen::new(0, 0.0, 0.0);
        type Make = fn(&mut Clay, Pen);
        let all: [(&str, Make); 8] = [
            ("loft up", |c, p| c.loft(p, Vec3::Z, 3, 2.0, [0.5, 0.5], &[(v(0.0, 0.0, 0.0), 0.3, 0.2), (v(0.0, 1.0, 0.0), 0.3, 0.2)], |p| p)),
            ("loft forward", |c, p| c.loft(p, Vec3::Y, 3, 2.6, [0.5, 0.0], &[(v(0.0, 0.0, 0.0), 0.3, 0.2), (v(0.0, 0.1, 1.0), 0.2, 0.2)], |p| p)),
            ("limb down", |c, p| c.limb(p, &[(v(0.0, 1.0, 0.0), 0.2), (v(0.3, 0.0, 0.1), 0.1)])),
            ("ball", |c, p| c.ball(p, v(1.0, 0.0, 0.0), v(0.5, 0.3, 0.2), Quat::from_rotation_y(0.7))),
            ("turned", |c, p| c.turned(p, v(0.0, 2.0, 0.0), Quat::from_rotation_z(0.3), &[[0.0, 0.0], [0.4, 0.0], [0.4, 0.0], [0.3, 0.5], [0.3, 0.5], [0.0, 0.6]], None)),
            ("hoop", |c, p| c.hoop(p, v(0.0, 0.0, 0.0), Quat::from_rotation_x(0.4), [0.5, 0.4], [0.1, 0.08])),
            ("teeth up", |c, p| c.teeth(p, v(0.0, 0.0, 0.0), [0.3, 0.4], 1.2, 5, 0.1, false)),
            ("teeth down", |c, p| c.teeth(p, v(0.0, 0.0, 0.0), [0.3, 0.4], 1.2, 5, -0.1, true)),
        ];
        for (name, make) in all {
            for strays in [0.0025, 0.008, 0.022] {
                let mut clay = Clay::new(1, strays);
                make(&mut clay, pen);
                let mesh = clay.done().remove(0);
                // The room it holds, by its faces: less than nothing when they look in.
                let at = |i: u32| Vec3::from(mesh.vertices[i as usize].pos);
                let room: f32 = mesh.indices.as_chunks::<3>().0.iter().map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2]))) / 6.0).sum();
                assert!(room > 1e-5, "{name} at {strays} holds {room}");
            }
        }
    }
}
