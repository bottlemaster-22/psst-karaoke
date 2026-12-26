//! Modelling bodies that bend. Tubes and sheets like the rest of the stage's modelling, but
//! every corner hangs on up to three bones, knows how far along its piece it lies, and is given
//! to one of the inks the figure is drawn in.

use glam::Vec3;
use std::f32::consts::{PI, TAU};

use super::bones::BONES;
use crate::kinetic::show::motion::sat;
use crate::space::mesh::{Mesh, Vertex};

pub fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The bones a corner hangs on, and how much on each: together 1.
#[derive(Clone, Copy, Debug)]
pub struct Hang([(u8, f32); 3]);

impl Hang {
    pub const fn on(bone: u8) -> Self {
        Self([(bone, 1.0), (bone, 0.0), (bone, 0.0)])
    }

    /// From `a` over to `b` as `k` goes from 0 to 1.
    pub fn over(a: u8, b: u8, k: f32) -> Self {
        Self::of(&[(a, 1.0 - k), (b, k)])
    }

    /// The three it hangs on most.
    pub fn of(all: &[(u8, f32)]) -> Self {
        let mut top = [(0u8, 0.0f32); 3];
        for &(bone, much) in all {
            if let Some(same) = top.iter_mut().find(|t| t.1 > 0.0 && t.0 == bone) {
                same.1 += much;
                continue;
            }
            let least = (0..3).min_by(|a, b| top[*a].1.total_cmp(&top[*b].1)).unwrap_or(0);
            if much > top[least].1 {
                top[least] = (bone, much);
            }
        }
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        let sum: f32 = top.iter().map(|t| t.1).sum();
        if sum <= 0.0 {
            return Self::on(all.first().map_or(0, |a| a.0));
        }
        Self(top.map(|(b, m)| (if m > 0.0 { b } else { top[0].0 }, m / sum)))
    }

    /// Some of the way over to another.
    pub fn toward(self, other: Hang, k: f32) -> Self {
        let mut all = [(0u8, 0.0f32); 6];
        for i in 0..3 {
            all[i] = (self.0[i].0, self.0[i].1 * (1.0 - k));
            all[i + 3] = (other.0[i].0, other.0[i].1 * k);
        }
        Self::of(&all)
    }

    pub fn bones(&self) -> [(u8, f32); 3] {
        self.0
    }
}

/// A corner in the making.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: Vec3,
    pub hang: Hang,
    pub ink: u8,
    /// How far along its piece it is, 0..1.
    pub t: f32,
    /// How deep in a fold or under something, 0..1.
    pub deep: f32,
}

/// A place along a tube: its middle, how far it reaches across and how far toward its front.
pub type Key = (Vec3, f32, f32);

/// A body along a curve.
pub struct Tube<'a> {
    pub ink: u8,
    pub keys: &'a [Key],
    /// Steps from one key to the next in the finest cut.
    pub steps: usize,
    /// 2 for round, more for a body with corners, less for a leaf.
    pub square: f32,
    /// How far each end bulges; below 0 it stays open.
    pub round: [f32; 2],
    /// Where its front is, at a place along it.
    pub front: &'a dyn Fn(Vec3) -> Vec3,
    pub hang: &'a dyn Fn(Vec3, f32) -> Hang,
    /// How much fatter it is, so far along and so far round: 0 across, a quarter turn the front.
    pub swell: &'a dyn Fn(f32, f32) -> f32,
    pub shape: &'a dyn Fn(Vec3) -> Vec3,
    pub deep: &'a dyn Fn(Vec3, f32) -> f32,
    /// How much darker it is along its two sides, so that one piece stands off from the next.
    pub edge: f32,
    /// What its `t` starts and ends at.
    pub t: [f32; 2],
}

fn same(p: Vec3) -> Vec3 {
    p
}

fn even(_: f32, _: f32) -> f32 {
    1.0
}

fn open(_: Vec3, _: f32) -> f32 {
    0.0
}

fn ahead(_: Vec3) -> Vec3 {
    Vec3::Z
}

impl<'a> Tube<'a> {
    pub fn new(ink: u8, keys: &'a [Key], hang: &'a dyn Fn(Vec3, f32) -> Hang) -> Self {
        Self { ink, keys, steps: 4, square: 2.0, round: [0.8; 2], front: &ahead, hang, swell: &even, shape: &same, deep: &open, edge: 0.0, t: [0.0, 1.0] }
    }
}

/// A curve through `b` and `c`, coming from `a` and going on to `d`.
pub fn curve(a: Vec3, b: Vec3, c: Vec3, d: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    (b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2 + (b * 3.0 - a - c * 3.0 + d) * t3) * 0.5
}

/// A table of numbers read between its rows, smoothly. The first column is where a row stands.
pub fn read<const N: usize>(table: &[[f32; N]], at: f32) -> [f32; N] {
    let n = table.len();
    let i = table.iter().rposition(|r| r[0] <= at).unwrap_or(0).min(n - 2);
    let t = sat((at - table[i][0]) / (table[i + 1][0] - table[i][0]).max(1e-6));
    let row = |k: isize| &table[k.clamp(0, n as isize - 1) as usize];
    let (a, b, c, d) = (row(i as isize - 1), row(i as isize), row(i as isize + 1), row(i as isize + 2));
    std::array::from_fn(|k| {
        // How steep it is in each row, by the rows on both sides of it.
        let run = |p: &[f32; N], q: &[f32; N]| if (q[0] - p[0]).abs() < 1e-6 { 0.0 } else { (q[k] - p[k]) / (q[0] - p[0]) };
        let wide = c[0] - b[0];
        let (m, l) = (run(a, c) * wide, run(b, d) * wide);
        let (t2, t3) = (t * t, t * t * t);
        b[k] * (2.0 * t3 - 3.0 * t2 + 1.0) + m * (t3 - 2.0 * t2 + t) + c[k] * (3.0 * t2 - 2.0 * t3) + l * (t3 - t2)
    })
}

/// A figure in the making, whose round pieces may stray from the round by `strays`.
pub struct Sculpt {
    spots: Vec<Spot>,
    normals: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    strays: f32,
}

/// The finest cut there is.
pub const FINE: f32 = 0.0007;

impl Sculpt {
    pub fn new(strays: f32) -> Self {
        Self { spots: Vec::new(), normals: Vec::new(), triangles: Vec::new(), strays }
    }

    /// Whether something `r` in reach is too small to be seen in so coarse a cut.
    pub fn lost(&self, r: f32) -> bool {
        self.strays > 0.004 && r < self.strays * 0.7
    }

    /// How many sides it takes to go round something `r` in reach.
    pub fn sides(&self, r: f32, least: usize) -> usize {
        let half = (1.0 - self.strays / r.max(1e-3)).clamp(0.0, 1.0).acos();
        ((PI / half.max(0.08)).ceil() as usize).max(least)
    }

    /// So many steps, fewer in a coarse cut.
    pub fn steps(&self, n: usize) -> usize {
        ((n as f32 * (FINE / self.strays).powf(0.36)).round() as usize).max(1)
    }

    /// Rows of the same number of corners joined one to the next, and closed at an end by a
    /// point where there is one. Seen from where the rows go, each runs against the clock.
    pub fn sheet(&mut self, rows: &[Vec<Spot>], around: bool, ends: [Option<Spot>; 2]) {
        let first = self.spots.len();
        let Some(n) = rows.first().map(|r| r.len() as u32).filter(|n| *n > 1) else { return };
        let (from, start, last) = (first as u32, self.triangles.len(), rows.len() as u32);
        for row in rows {
            debug_assert_eq!(row.len() as u32, n);
            self.spots.extend_from_slice(row);
        }
        for i in 0..last - 1 {
            for j in 0..n - u32::from(!around) {
                let k = (j + 1) % n;
                let (a, b) = (from + i * n + j, from + i * n + k);
                let (c, d) = (from + (i + 1) * n + k, from + (i + 1) * n + j);
                // The first corner says what ink a triangle has: that of the row it starts from.
                self.triangles.push([a, b, c]);
                self.triangles.push([a, c, d]);
            }
        }
        for (e, end) in ends.into_iter().enumerate() {
            let Some(spot) = end else { continue };
            let i = if e == 0 { 0 } else { last - 1 };
            let tip = self.spots.len() as u32;
            self.spots.push(spot);
            for j in 0..n - u32::from(!around) {
                let (a, b) = (from + i * n + j, from + i * n + (j + 1) % n);
                self.triangles.push(if e == 0 { [b, a, tip] } else { [a, b, tip] });
            }
        }
        // Smooth over the whole piece.
        self.normals.resize(self.spots.len(), Vec3::ZERO);
        for t in &self.triangles[start..] {
            let [a, b, c] = t.map(|i| self.spots[i as usize].at);
            let across = (b - a).cross(c - a);
            for &i in t {
                self.normals[i as usize] += across;
            }
        }
        for n in &mut self.normals[first..] {
            *n = n.normalize_or(Vec3::Y);
        }
    }

    /// Changes the way the corners made since `from` face.
    pub fn face(&mut self, from: usize, to: impl Fn(Vec3, Vec3) -> Vec3) {
        for (spot, n) in self.spots[from..].iter().zip(&mut self.normals[from..]) {
            *n = to(spot.at, *n).normalize_or(*n);
        }
    }

    /// How many corners there are, to say later which came after.
    pub fn count(&self) -> usize {
        self.spots.len()
    }

    pub fn tube(&mut self, tube: &Tube) {
        let keys = tube.keys;
        let n = keys.len();
        let wide = keys.iter().map(|k| k.1.max(k.2)).fold(0.0, f32::max);
        if n < 2 || self.lost(wide) {
            return;
        }
        let steps = self.steps(tube.steps);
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
        // Middles, reaches and how far along.
        let mut line: Vec<(Vec3, Vec3, f32)> = Vec::with_capacity((n - 1) * steps + 1);
        for i in 0..n - 1 {
            let (a, b, c, d) = (key(i as isize - 1), key(i as isize), key(i as isize + 1), key(i as isize + 2));
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                line.push((curve(a.0, b.0, c.0, d.0, t), curve(a.1, b.1, c.1, d.1, t).max(Vec3::splat(0.0006)), 0.0));
            }
        }
        let end = key(n as isize - 1);
        line.push((end.0, end.1.max(Vec3::splat(0.0006)), 0.0));
        let m = line.len();
        let mut run = 0.0;
        for i in 1..m {
            run += line[i].0.distance(line[i - 1].0);
            line[i].2 = run;
        }
        for l in &mut line {
            l.2 /= run.max(1e-6);
        }
        let way = |i: usize| (line[(i + 1).min(m - 1)].0 - line[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
        let bows: &[f32] = if wide > self.strays * 30.0 { &[0.55, 1.05] } else { &[0.8] };
        let mut all: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::with_capacity(m + bows.len() * 2);
        let bow = |i: usize, to: Vec3, a: f32, k: f32| {
            let (at, r, t) = line[i];
            (at + to * r.x.min(r.y) * k * a.sin(), r * a.cos(), way(i), t)
        };
        if tube.round[0] > 0.0 {
            all.extend(bows.iter().rev().map(|a| bow(0, -way(0), *a, tube.round[0])));
        }
        all.extend((0..m).map(|i| (line[i].0, line[i].1, way(i), line[i].2)));
        if tube.round[1] > 0.0 {
            all.extend(bows.iter().map(|a| bow(m - 1, way(m - 1), *a, tube.round[1])));
        }
        let spot = |at: Vec3, middle: Vec3, t: f32| Spot {
            at: (tube.shape)(at),
            hang: (tube.hang)(middle, t),
            ink: tube.ink,
            t: tube.t[0] + (tube.t[1] - tube.t[0]) * t,
            deep: sat((tube.deep)(at, t)),
        };
        let rows: Vec<Vec<Spot>> = all
            .iter()
            .map(|&(at, r, way, t)| {
                let side = (tube.front)(at).cross(way).normalize_or(Vec3::X);
                let up = way.cross(side);
                (0..around)
                    .map(|j| {
                        let a = j as f32 / around as f32 * TAU;
                        let (s, c) = a.sin_cos();
                        let bend = |x: f32| x.signum() * x.abs().powf(2.0 / tube.square);
                        let more = (tube.swell)(t, a);
                        let mut spot = spot(at + (side * bend(c) * r.x + up * bend(s) * r.y) * more, at, t);
                        spot.deep = sat(spot.deep + tube.edge * sat((c.abs() - 0.45) / 0.5));
                        spot
                    })
                    .collect()
            })
            .collect();
        let tip = |i: usize, to: Vec3, k: f32| {
            let (at, r, t) = line[i];
            spot(at + to * r.x.min(r.y) * k, at, t)
        };
        let ends = [
            (tube.round[0] >= 0.0).then(|| tip(0, -way(0), tube.round[0])),
            (tube.round[1] >= 0.0).then(|| tip(m - 1, way(m - 1), tube.round[1])),
        ];
        self.sheet(&rows, true, ends);
    }

    /// A ball, squashed to `r`.
    pub fn ball(&mut self, ink: u8, at: Vec3, r: Vec3, turn: glam::Quat, hang: Hang) {
        if self.lost(r.max_element()) {
            return;
        }
        let around = self.sides(r.max_element(), 5);
        let rows = (around / 2).max(3);
        let spot = |p: Vec3, t: f32| Spot { at: at + turn * (p * r), hang, ink, t, deep: 0.0 };
        let rings: Vec<Vec<Spot>> = (1..rows)
            .map(|i| {
                let t = i as f32 / rows as f32;
                let (s, c) = (t * PI).sin_cos();
                (0..around)
                    .map(|j| {
                        let (x, z) = (j as f32 / around as f32 * TAU).sin_cos();
                        spot(v(x * s, -c, z * s), t)
                    })
                    .collect()
            })
            .collect();
        self.sheet(&rings, true, [Some(spot(Vec3::NEG_Y, 0.0)), Some(spot(Vec3::Y, 1.0))]);
    }

    /// The figure as the graphics card takes it: which bones and how much in `uv`, the ink in
    /// the fourth number of the normal. `doll.wgsl` takes it apart again.
    pub fn done(self) -> Mesh {
        let mut mesh = Mesh::default();
        mesh.vertices.reserve(self.spots.len());
        for (spot, normal) in self.spots.iter().zip(&self.normals) {
            let [(a, much), (b, more), (c, _)] = spot.hang.bones();
            debug_assert!([a, b, c].iter().all(|b| (*b as usize) < BONES));
            let first = (much * 127.0).round().clamp(0.0, 127.0);
            let second = (more * 127.0).round().clamp(0.0, 127.0 - first);
            let deep = (sat(spot.deep) * 63.0).round();
            let along = (sat(spot.t) * 1023.0).round();
            let n = *normal * 127.0;
            mesh.vertices.push(Vertex {
                pos: spot.at.to_array(),
                normal: [n.x as i8, n.y as i8, n.z as i8, spot.ink as i8],
                uv: [a as f32 + 64.0 * b as f32 + 4096.0 * c as f32 + 262_144.0 * deep, first + 128.0 * second + 16_384.0 * along],
            });
        }
        mesh.indices = self.triangles.into_iter().flatten().collect();
        mesh
    }
}
