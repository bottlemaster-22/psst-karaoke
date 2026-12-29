//! The set of a music show, built in one hue for one song: gates one behind the other, each a step
//! brighter than the last and with a line of light along its edge, and at their end a disc that
//! turns and opens on the light behind it. The camera flies through them from line to line.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec2, Vec3};

use super::{
    desk::{Group, Worked},
    motion::{lerp, sat, smooth},
    singers,
    world::{four, luma, mix, mul, rx, ry, Builder, Rig},
};
use crate::{
    kinetic::{director::hash, film::Role, palette},
    space::{
        mesh::{Mesh, Vertex},
        Act as Moves, Air, Camera, Engine, How, MeshId, Stuff,
    },
};

/// What the set is made of. A gate is as wide to either side of its middle as it is high and
/// stands on y = 0: a round one, one like an old screen, and one with its corners cut off.
#[derive(Clone, Copy, Debug)]
pub struct Gates {
    /// Their faces, the inner edge in the first colour and the outer one in the second.
    faces: [MeshId; 3],
    /// The line of light along the inner edge.
    lines: [MeshId; 3],
    /// Rays going up and out from one point, from the first colour into the second.
    fan: MeshId,
    /// A disc cut into strips from side to side, each about its own middle.
    blinds: [MeshId; BLINDS],
    /// A disc cut into rings.
    rings: [MeshId; RINGS],
    /// Something flat and upright with a colour to either side.
    slat: MeshId,
}

/// How wide the face of a gate is against its opening.
const FACE: f32 = 0.2;
/// How round each kind of gate is: 2 is a circle, more is squarer. The last has corners.
const ROUND: [f32; 3] = [2.0, 4.2, f32::MAX];
/// How much wider the last gate is than the first.
const WIDER: f32 = 0.4;
/// How high each kind is against half its width.
const RISE: [f32; 3] = [1.0, 0.86, 0.9];
const BLINDS: usize = 11;
const RINGS: usize = 4;
/// How many rays there are to half a turn, with the gaps between them.
const RAYS: usize = 15;

/// The inner edge of a gate from its right foot over the top to the left.
fn edge(kind: usize) -> Vec<Vec2> {
    if ROUND[kind] == f32::MAX {
        return [[1.0, 0.0], [1.0, 0.56], [0.58, 1.0], [-0.58, 1.0], [-1.0, 0.56], [-1.0, 0.0]].map(Vec2::from).to_vec();
    }
    let n = 56;
    let p = 2.0 / ROUND[kind];
    (0..=n)
        .map(|i| {
            let (s, c) = (i as f32 / n as f32 * PI).sin_cos();
            Vec2::new(c.signum() * c.abs().powf(p), s.max(0.0).powf(p))
        })
        .collect()
}

/// Half the width of the gate of this kind whose edge runs through `p`.
fn reach(kind: usize, p: Vec2) -> f32 {
    let (x, y) = (p.x.abs(), p.y.max(0.0) / RISE[kind]);
    if ROUND[kind] == f32::MAX {
        return x.max(y).max((x + y) / 1.57);
    }
    (x.powf(ROUND[kind]) + y.powf(ROUND[kind])).powf(1.0 / ROUND[kind])
}

/// A band that follows an edge: rows of points across it, each so far out from the edge and so
/// deep, with how much of the second colour it has and which way it looks, outward and forward.
fn band(edge: &[Vec2], rows: &[(f32, f32, f32, [f32; 2])]) -> Mesh {
    let mut mesh = Mesh::default();
    let n = edge.len();
    let out = |a: Vec2, b: Vec2| Vec2::new((b - a).y, -(b - a).x).normalize_or_zero();
    for i in 0..n - 1 {
        let own = out(edge[i], edge[i + 1]);
        // Curves shade smoothly from one piece to the next, corners stay sharp.
        let near = |other: Option<Vec2>| other.filter(|o| o.dot(own) > 0.9).map_or(own, |o| (o + own).normalize());
        let ends = [near((i > 0).then(|| out(edge[i - 1], edge[i]))), near((i + 2 < n).then(|| out(edge[i + 1], edge[i + 2])))];
        for pair in rows.windows(2) {
            let at = mesh.vertices.len() as u32;
            for (p, away) in [edge[i], edge[i + 1]].into_iter().zip(ends) {
                for (off, deep, part, [side, front]) in pair {
                    let normal = (away * *side).extend(*front).normalize_or(Vec3::Z) * 127.0;
                    let q = p * (1.0 + off);
                    mesh.vertices.push(Vertex { pos: [q.x, q.y, -deep], normal: [normal.x as i8, normal.y as i8, normal.z as i8, (part * 127.0) as i8], uv: [0.0, *deep] });
                }
            }
            mesh.indices.extend([at, at + 1, at + 3, at, at + 3, at + 2]);
        }
    }
    mesh
}

fn join(all: impl IntoIterator<Item = Mesh>) -> Mesh {
    let mut whole = Mesh::default();
    for mesh in all {
        let at = whole.vertices.len() as u32;
        whole.vertices.extend(mesh.vertices);
        whole.indices.extend(mesh.indices.into_iter().map(|i| i + at));
    }
    whole
}

/// Something thin with a colour to either side, between two lines of points.
fn sheet(pairs: &[(Vec2, Vec2)]) -> Mesh {
    let mut mesh = Mesh::default();
    for (z, part) in [(127i8, 0i8), (-127, 127)] {
        for two in pairs.windows(2) {
            let at = mesh.vertices.len() as u32;
            let corners = [two[0].0, two[0].1, two[1].1, two[1].0];
            mesh.vertices.extend(corners.map(|p| Vertex { pos: [p.x, p.y, 0.03 * f32::from(z.signum())], normal: [0, 0, z, part], uv: [0.5, 0.0] }));
            mesh.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
        }
    }
    mesh
}

fn fan() -> Mesh {
    let mut mesh = Mesh::default();
    let part = PI / RAYS as f32;
    for ray in (0..RAYS).step_by(2) {
        for k in 0..3 {
            let ends = [0.0, 1.0].map(|e| Vec2::from_angle((ray as f32 + (k as f32 + e) / 3.0) * part));
            let at = mesh.vertices.len() as u32;
            for (r, own) in [(0.0, 0.0), (0.45, 0.6), (1.0, 1.0)] {
                mesh.vertices.extend(ends.map(|d| Vertex { pos: [d.x * r, d.y * r, 0.0], normal: [0, 0, 127, (own * 127.0) as i8], uv: [0.5, 0.0] }));
            }
            mesh.indices.extend([0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4].map(|i| i + at));
        }
    }
    mesh
}

/// The middle of a strip of the disc.
fn strip(k: usize) -> f32 {
    (2 * k + 1) as f32 / BLINDS as f32 - 1.0
}

impl Gates {
    pub fn new(engine: &mut Engine) -> Self {
        let faces = [0, 1, 2].map(|kind| {
            let edge = edge(kind);
            // The wall of the opening, the face, its outer corner broken, and the outside.
            let inside = band(&edge, &[(0.0, 1.0, 1.0, [-1.0, 0.0]), (0.0, 0.4, 0.6, [-1.0, 0.0]), (0.0, 0.0, 0.0, [-1.0, 0.0])]);
            let face = band(&edge, &[(0.0, 0.0, 0.0, [0.0, 1.0]), (FACE * 0.35, 0.0, 0.5, [0.0, 1.0]), (FACE - 0.006, 0.0, 1.0, [0.0, 1.0])]);
            let lip = band(&edge, &[(FACE - 0.006, 0.0, 0.7, [0.5, 1.0]), (FACE, 0.06, 0.7, [1.0, 0.5])]);
            let outside = band(&edge, &[(FACE, 0.06, 1.0, [1.0, 0.0]), (FACE, 1.0, 1.0, [1.0, 0.0])]);
            engine.add(&join([inside, face, lip, outside]))
        });
        let lines = [0, 1, 2].map(|kind| engine.add(&band(&edge(kind), &[(-0.013, 1.0, 0.0, [-1.0, 0.0]), (-0.013, 0.0, 0.0, [-1.0, 0.4]), (0.007, 0.0, 0.0, [0.0, 1.0])])));
        let blinds = std::array::from_fn(|k| {
            let half = 1.0 / BLINDS as f32 - 0.007;
            let pairs: Vec<_> = (0..=6)
                .map(|i| {
                    let x = lerp(-half, half, i as f32 / 6.0);
                    let y = (1.0 - (strip(k) + x).powi(2)).max(0.0).sqrt();
                    (Vec2::new(x, -y), Vec2::new(x, y))
                })
                .collect();
            engine.add(&sheet(&pairs))
        });
        let rings = std::array::from_fn(|k| {
            let step = 1.0 / RINGS as f32;
            let (from, to) = (k as f32 * step + if k == 0 { 0.0 } else { 0.012 }, (k + 1) as f32 * step - 0.012);
            let pairs: Vec<_> = (0..=56).map(|i| Vec2::from_angle(i as f32 / 56.0 * TAU)).map(|d| (d * from, d * to)).collect();
            engine.add(&sheet(&pairs))
        });
        let slat = engine.add(&sheet(&[-0.5f32, 0.5].map(|x| (Vec2::new(x, -0.5), Vec2::new(x, 0.5)))));
        Self { faces, lines, fan: engine.add(&fan()), blinds, rings, slat }
    }

    pub fn has(&self, mesh: MeshId) -> bool {
        [&self.faces[..], &self.lines[..], &self.blinds[..], &self.rings[..], &[self.fan, self.slat]].iter().any(|all| all.contains(&mesh))
    }

    /// For tests: meshes that are only numbers.
    #[cfg(test)]
    pub fn numbered(from: u32) -> Self {
        let id = |k: usize| MeshId(from + k as u32);
        Self {
            faces: std::array::from_fn(id),
            lines: std::array::from_fn(|k| id(3 + k)),
            fan: id(6),
            blinds: std::array::from_fn(|k| id(7 + k)),
            rings: std::array::from_fn(|k| id(7 + BLINDS + k)),
            slat: id(7 + BLINDS + RINGS),
        }
    }
}

/// What a camera sees at one moment that nothing may stand before.
struct Sight {
    camera: Camera,
    boxes: Vec<([f32; 4], f32)>,
}

fn sights(b: &Builder) -> Vec<Sight> {
    let mut out = Vec::new();
    for s in b.stations.iter().filter(|s| s.apart.is_none()) {
        for k in [0.02, 0.3, 0.6, 0.98] {
            let camera = s.pose(lerp(s.start, s.end, k), b.aspect).camera();
            let far = |at: Vec3| (at - camera.eye).dot(camera.axes()[2]);
            let words = s.words().filter_map(|p| Some((p.seen(&camera, b.aspect)?, far(p.middle()))));
            let who = s.places.iter().filter_map(|p| Some((p.seen(&camera, b.aspect)?, far(p.spot.foot))));
            let boxes = words.chain(who).collect();
            out.push(Sight { camera, boxes });
        }
    }
    out
}

/// Paint of the hue of `c`, so light.
fn paint(c: [f32; 3], l: f32) -> [f32; 3] {
    let lab = palette::oklab(super::encoded(c));
    let (much, h) = (lab[1].hypot(lab[2]), palette::hue(lab));
    // A yellow in the shade is an orange: only darker it would be olive.
    let h = if (70.0..112.0).contains(&h) { h - 42.0 * smooth((0.86 - l) / 0.4) } else { h };
    super::linear(palette::lch(l, if much < 0.03 { much } else { 0.25 }, h))
}

/// The set as it stands for one part of the song.
struct Set {
    kind: usize,
    /// Where the disc is, and where the row begins before the first line.
    end: f32,
    from: f32,
    /// Half the width of the first gate.
    wide: f32,
    /// How far out what stands in it reaches, and where.
    need: Vec<(f32, f32)>,
    /// What it is painted in: how light the inner and the outer edge of a gate are, for the first
    /// and the last.
    hue: [f32; 3],
    light: [[f32; 2]; 2],
}

impl Set {
    /// How far down the row `z` is.
    fn along(&self, z: f32) -> f32 {
        sat((self.from - z) / (self.from - self.end))
    }

    /// Half the width of the opening at `z`: one straight line from the first gate to the last,
    /// wider toward the end, or that would be out of sight from the first lines.
    fn half(&self, z: f32) -> f32 {
        self.wide * (1.0 + WIDER * self.along(z))
    }

    fn tones(&self, z: f32) -> [[f32; 3]; 2] {
        let k = self.along(z);
        [0, 1].map(|e| paint(self.hue, lerp(self.light[0][e], self.light[1][e], k)))
    }

    /// Whether a gate so wide is out of everybody's way at `z`.
    fn stands(&self, b: &Builder, sights: &[Sight], edge: &[Vec2], z: f32, w: f32) -> bool {
        let rise = RISE[self.kind];
        let hides = || {
            sights.iter().any(|s| {
                edge.iter().any(|p| {
                    [1.0, 1.0 + FACE * 0.5, 1.0 + FACE].iter().any(|o| {
                        let (x, y, far) = s.camera.project(Vec3::new(p.x * w * o, p.y * w * rise * o, z), b.aspect);
                        far > 0.05 && s.boxes.iter().any(|(q, deep)| far < deep - 0.4 && x > q[0] && x < q[2] && y > q[1] && y < q[3])
                    })
                })
            })
        };
        let hit = b.clear.iter().any(|(p, r, q, s)| {
            (0..=6).any(|k| {
                let k = k as f32 / 6.0;
                let (at, r) = (p.lerp(*q, k), lerp(*r, *s, k));
                let own = reach(self.kind, Vec2::new(at.x, at.y));
                (at.z - z).abs() < r.min(0.9) + 0.6 && own + 0.7 > w && own - 0.7 < w * (1.0 + FACE)
            })
        });
        let cuts = self.need.iter().any(|(at, own)| (at - z).abs() < 1.3 && own + 0.2 > w);
        !hit && !cuts && !hides()
    }

    /// Where gates stand, each with half its width: a wider one where it would otherwise be
    /// before a line or in the camera's way, and none where that is no help.
    fn row(&self, b: &Builder, gap: f32) -> Vec<(f32, f32)> {
        let sights = sights(b);
        let edge = edge(self.kind);
        let n = ((self.from - self.end) / gap) as usize;
        (0..n)
            .map(|i| self.end + 1.2 + i as f32 * gap)
            .filter_map(|z| {
                let w = self.half(z);
                [1.0, 1.22, 1.5, 1.85].iter().map(|k| w * k).find(|&w| self.stands(b, &sights, &edge, z, w)).map(|w| (z, w))
            })
            .collect()
    }
}

/// The set, bright where the song sings and dark but for its own lights where it doesn't.
pub fn onair(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let seed = hash(&b.film.track_id);
    let kind = (seed % 3) as usize;
    let start = b.stations.first().map_or(0.0, |s| s.start) + 0.01;
    let role = b.film.scenes.get(b.film.scene_at(start)).map_or(Role::Verse, |s| s.role);
    let loud = matches!(role, Role::Chorus | Role::Break);
    let [first, second, third] = singers::lights(b.film, start).unwrap_or([t.pop, t.pop2, t.air]);
    let dark = luma(t.ground) < 0.03;
    let l = palette::oklab(super::encoded(t.ground))[0];
    let bright = l > 0.62;
    let shift = if loud { 0.0 } else { -0.05 };

    let need = b
        .stations
        .iter()
        .filter(|s| s.apart.is_none())
        .flat_map(|s| {
            let words = s.words().flat_map(|p| p.corners());
            let who = s.places.iter().flat_map(|p| [-0.8, 0.8].map(|x| p.spot.foot + Vec3::new(x, 1.75, 0.0) * p.spot.size));
            words.chain(who).collect::<Vec<_>>()
        })
        .map(|p| (p.z, reach(kind, Vec2::new(p.x, p.y))))
        .collect::<Vec<_>>();
    let (deepest, nearest) = b.depths();
    let from = b.stations.iter().filter(|s| s.apart.is_none()).map(|s| s.pose(s.start, b.aspect).camera().eye.z).fold(nearest, f32::max) + 2.0;
    let end = deepest - 14.0;
    let wide = need.iter().map(|(z, w)| (w + 0.8) / (1.0 + WIDER * sat((from - z) / (from - end)))).fold(8.0, f32::max).min(10.5);
    let set = Set {
        kind,
        end,
        from,
        wide,
        need,
        hue: if dark { first } else { t.ground },
        light: if dark {
            [[0.34, 0.12], [0.44, 0.17]]
        } else if bright {
            [[l * 0.86, l * 0.56], [l * 1.06, l * 0.86]].map(|e| e.map(|v| (v + shift).min(0.94)))
        } else {
            [[l * 1.02, l * 0.56], [l * 1.36, l * 0.98]].map(|e| e.map(|v| v + shift))
        },
    };

    let mut rig = if dark { Rig::new() } else { Rig::flat(t.ground, 0.42) };
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.4, 0.8, 0.62).normalize().to_array(), 0.75);
        // Rays over the floor from the foot of the disc.
        g.ground[2] = 10.0;
        g.ground[3] = RAYS as f32 * 0.5;
        g.pool = [0.0, set.end, 9.0, 0.0];
        if dark {
            let deep = [first, second, third].into_iter().min_by(|a, b| luma(*a).total_cmp(&luma(*b))).unwrap_or(first);
            g.key = [0.8, 0.77, 0.76, 0.007];
            g.high = four(mix(mul(deep, 0.2), [0.05; 3], 0.4), 0.0);
            g.low = four(mix(mul(first, 0.1), [0.03; 3], 0.5), 0.0);
            g.rim = four(mix(second, [1.0; 3], 0.2), 1.2);
            g.sky_high = four(mul(t.ground, 0.2), 0.0);
            g.sky_low = four(mix(mul(t.ground, 0.8), mul(first, 0.08), 0.5), 2.4);
            g.fog = [0.012, 16.0, 0.7, 0.0];
            g.ground[1] = 0.7;
            g.ground_a = four(mul(t.ground, 0.5), 0.02);
            g.ground_b = four(mul(t.ground, 1.1), 0.0);
        } else {
            g.rim = four(mix(second, [1.0; 3], 0.4), 0.7);
            g.sky_high = four(paint(t.ground, l * 0.5), 0.0);
            g.sky_low = four(paint(t.ground, (l * 1.08 + shift).min(0.94)), 3.0);
            g.ground[1] = 0.45;
            g.ground_a = four(paint(t.ground, l * 0.84 + shift), 0.0);
            g.ground_b = four(paint(t.ground, (l * 1.04 + shift).min(0.94)), 0.0);
            g.fog = [0.010, 18.0, 0.45, 0.0];
        }
    }
    rig.post.bloom = if dark { [0.85, 0.9, 0.25, 0.0] } else { [0.95, 0.5, 0.2, 0.0] };
    rig.post.grade = [1.03, 1.05, 1.06, 0.45];

    // The light in the disc, and what is before it: letters are read against either.
    let spark = {
        let of = |c: [f32; 3]| palette::oklab(super::encoded(c));
        let own = palette::hue(of(set.hue));
        let far = |c: [f32; 3]| {
            let d = (palette::hue(of(c)) - own).abs() % 360.0;
            d.min(360.0 - d)
        };
        // Not a grey one, and no yellow or lime that has to be dark: it would be mud.
        let good = |c: [f32; 3]| of(c)[1].hypot(of(c)[2]) > 0.07 && far(c) > 25.0 && (bright || !(75.0..150.0).contains(&palette::hue(of(c))));
        let c = if dark { third } else { t.pop2 };
        let others = [first, second, third].into_iter().filter(|c| good(*c));
        let c = if good(c) { c } else { others.max_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(c) };
        let h = palette::hue(of(c));
        // On yellow or orange the next step of the same fire, not a pink.
        if bright && !dark && (18.0..115.0).contains(&own) && !(35.0..315.0).contains(&h) {
            super::linear(palette::lch(0.6, 0.25, 30.0))
        } else {
            c
        }
    };
    let [front, light] = if dark { [0.45, 0.58] } else if bright { [0.62, 0.74] } else { [0.44, 0.62] }.map(|l| paint(spark, l));

    let shine = {
        let h = palette::hue(palette::oklab(super::encoded(set.hue)));
        super::linear(if dark { palette::lch(0.8, 0.16, h) } else { palette::lch(0.94, 0.12, h) })
    };
    // Closer or wider apart, for one song and another.
    let gates = set.row(b, [3.6, 4.2, 5.0][(seed / 9 % 3) as usize]);
    let rise = RISE[kind];
    // The nearest first: they hide the others, which then need no painting.
    for (i, &(z, w)) in gates.iter().enumerate().rev() {
        let k = set.along(z);
        let [inner, outer] = set.tones(z);
        // The last ones stand in the light of the disc.
        let inner = mix(inner, light, 0.55 * k.powi(5));
        let at = Vec3::new(0.0, 0.0, z);
        // From the disc toward whoever watches, half a beat from each to the next.
        let chase = [Moves::Chase as u32 as f32, i as f32 * -0.5, if loud { 2.4 } else { 1.2 }, if loud { 4.0 } else { 8.0 }];
        let face = b.solid(kit.gates.faces[kind], How::SET, at, Quat::IDENTITY, Vec3::new(w, w * rise, 1.1), inner, outer, Stuff::Matte, -0.01);
        face.mat[3] = if dark { 0.25 } else { 0.06 };
        face.act = chase;
        let size = Vec3::new(w, w * rise, 0.2);
        // Every second line is on from first to last, the others come with the chorus, and so
        // does the second colour round the outside, all of it for the last one.
        // They are painted, not lamps, or one that is off would be a black line.
        let line = b.solid(kit.gates.lines[kind], How::SET, at + Vec3::Z * 0.04, Quat::IDENTITY, size, shine, shine, Stuff::Matte, -0.01);
        [line.mat[2], line.mat[3]] = if dark { [0.0, 0.7] } else { [1.85, 0.3] };
        // While they dance the gates take turns: two by two these, and the next bar those.
        let group = match (loud && dark, i % 2 == 0) {
            (true, _) if i % 4 < 2 => Group::Even,
            (true, _) => Group::Odd,
            (_, true) => Group::Floor,
            _ => Group::High,
        };
        line.on(group).act = chase;
        if dark || loud {
            let k = 1.0 + FACE;
            let round = b.solid(kit.gates.lines[kind], How::SET, at + Vec3::Z * 0.02, Quat::IDENTITY, Vec3::new(w * k, w * k * rise, 0.2), front, front, Stuff::Matte, -0.01);
            [round.mat[2], round.mat[3]] = if dark { [0.0, 0.8] } else { [1.75, 0.4] };
            round.on(if i % 2 == 0 { Group::High } else { Group::Last }).act = chase;
        }
    }
    slats(b, &set, &gates, dark, loud);

    // The disc, and the rays going out from it over the wall behind.
    let foot = Vec3::new(0.0, 0.0, set.end);
    // Half of it, risen from the floor, or all of it, hung up in the last gate.
    let hung = seed / 27 % 2 == 1;
    let r = set.half(set.end) * if hung { 0.44 } else { 0.86 };
    let mid = foot + Vec3::Y * if hung { r * 1.08 } else { 0.0 };
    disc(b, mid, r, front, light, (seed / 3 % 3) as usize, if loud { 8.0 } else { 0.0 });
    let [inner, outer] = if dark { [mul(light, 0.3), mul(t.ground, 0.4)] } else { [paint(t.ground, (l * 1.12 + shift).min(0.95)), paint(t.ground, l * 0.6)] };
    b.solid(kit.gates.fan, How::SET, foot - Vec3::Z * 1.6, Quat::IDENTITY, Vec3::new(34.0, 34.0, 1.0), inner, outer, Stuff::Matte, -0.01).mat[2] = 1.9;
    if dark {
        b.air(Air::Glow, kit.quad, How::LIGHT, mid + Vec3::new(0.0, if hung { 0.0 } else { r * 0.35 }, 0.8), Quat::IDENTITY, Vec3::splat(r * 3.2), light, 0.32, 1.0).on(Group::Back);
    }
    inlays(b, &set, shine, dark);
    // By day beams are only seen where all lamps are up.
    if dark || loud {
        beams(b, &set, &gates, if dark { shine } else { mix(shine, [1.0; 3], 0.5) }, dark);
    }
    rig
}

/// A low round floor within the floor, its edge lit, for whoever has a bay to themselves, or one
/// for the two of them.
fn inlays(b: &mut Builder, set: &Set, shine: [f32; 3], dark: bool) {
    let kit = *b.kit;
    let stations = b.stations;
    let mut there: Vec<(Vec3, f32)> = Vec::new();
    for s in stations.iter().filter(|s| s.apart.is_none() && !s.places.is_empty()) {
        let n = s.places.len() as f32;
        let mid = s.places.iter().map(|p| p.spot.foot).sum::<Vec3>() / n;
        let mid = Vec3::new(mid.x, 0.0, mid.z);
        let r = s.places.iter().map(|p| p.spot.foot.distance(mid) + 1.05 * p.spot.size).fold(0.0, f32::max);
        // Two that cross would be a tangle of lines.
        if there.iter().any(|(at, own)| at.distance(mid) < own + r + 0.6) {
            continue;
        }
        there.push((mid, r));
        let k = set.along(mid.z);
        for (step, (wide, l)) in [(1.16, 0.3), (1.0, 0.85)].into_iter().enumerate() {
            let y = 0.006 * (step + 1) as f32;
            let c = paint(set.hue, lerp(lerp(set.light[0][1], set.light[1][1], k), lerp(set.light[0][0], set.light[1][0], k), l));
            b.solid(kit.plate, How::SET, Vec3::new(mid.x, y, mid.z), rx(-90.0), Vec3::new(wide * r * 2.0, wide * r * 2.0, 0.004), c, c, Stuff::Matte, -0.01).mat[2] = if step == 0 { 0.6 } else { 0.0 };
            let line = b.solid(kit.hoop, How::SET, Vec3::new(mid.x, y, mid.z), rx(90.0), Vec3::new(wide * r * 2.0, wide * r * 2.0, 0.4), shine, shine, Stuff::Matte, -0.01);
            [line.mat[2], line.mat[3]] = if dark { [0.0, 0.6] } else { [1.85, 0.25] };
            line.on(if step == 0 { Group::High } else { Group::Floor }).act = [Moves::Chase as u32 as f32, 0.0, 0.0, 4.0];
        }
    }
}

/// Two soft beams across a bay, from lamps on the shoulders of the gate behind it. Not in
/// two bays that are close: haze before haze is grey, and dear to paint.
fn beams(b: &mut Builder, set: &Set, gates: &[(f32, f32)], color: [f32; 3], dark: bool) {
    let kit = *b.kit;
    let mut hung = Vec::new();
    let mids: Vec<Vec3> = b.stations.iter().filter(|s| s.apart.is_none()).map(|s| s.base).collect();
    for mid in mids {
        let Some(&(z, w)) = gates.iter().filter(|(z, _)| *z < mid.z - 1.0).max_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
        if hung.iter().any(|h: &f32| (h - z).abs() < 9.0) {
            continue;
        }
        hung.push(z);
        let i = hung.len() as f32;
        // Where the edge is on its way from the side to the top.
        let p = edge(set.kind).into_iter().max_by(|a, b| (a.x * 0.8 + a.y).total_cmp(&(b.x * 0.8 + b.y))).unwrap_or(Vec2::ONE) * Vec2::new(w, w * RISE[set.kind]) * 0.97;
        for s in [-1.0f32, 1.0] {
            let head = Vec3::new(s * p.x, p.y, z + 0.35);
            let to = Vec3::new(mid.x - s * 1.2, 0.0, head.z) - head;
            let turn = Quat::from_rotation_z(to.x.atan2(-to.y));
            let phase = i * 1.3 + if s > 0.0 { PI } else { 0.0 };
            b.solid(kit.drum, How::SET, head, turn, Vec3::new(0.5, 0.6, 0.5), paint(set.hue, set.light[0][1] * 0.45), [0.015; 3], Stuff::Matte, -0.01).act = [Moves::Sweep as u32 as f32, phase, 0.05, 0.6];
            b.air(Air::Beam, kit.ray, How::LIGHT, head, turn, Vec3::new(3.0, to.length() * 1.1, 1.0), color, if dark { 0.45 } else { 0.22 }, 1.0).on(Group::Beams).act = [Moves::Sweep as u32 as f32, phase, 0.05, 0.6];
            b.air(Air::Glow, kit.quad, How::LIGHT, head + Vec3::Z * 0.4, Quat::IDENTITY, Vec3::splat(1.1), color, 0.8, 1.0).on(Group::Beams);
        }
    }
}

/// Tall slats along both sides from gate to gate, dark on one side and bright on the other,
/// turning one after the other.
fn slats(b: &mut Builder, set: &Set, gates: &[(f32, f32)], dark: bool, loud: bool) {
    const BANK: usize = 2;
    let kit = *b.kit;
    for (g, two) in gates.windows(2).enumerate().rev() {
        let [(z, w), (next, other)] = [two[0], two[1]];
        // None beside a gate that had to make room: they would stand there like a wall.
        if next - z > 5.8 || w.max(other) > set.half(z) * 1.1 {
            continue;
        }
        let w = w.max(other);
        // Lower beside a round gate, or they would look over its shoulders.
        let high = w * RISE[set.kind] * if ROUND[set.kind] < 3.0 { 0.5 } else { 0.8 };
        for k in (0..BANK).rev() {
            let z = lerp(z, next, (k as f32 + 0.75) / (BANK as f32 + 0.5));
            let [l, _] = [0, 1].map(|e| lerp(set.light[0][e], set.light[1][e], set.along(z)));
            for s in [-1.0f32, 1.0] {
                let at = Vec3::new(s * (w * (1.0 + FACE * 0.6) + 0.5), high * 0.5, z);
                let slat = b.put(kit.gates.slat, How::SET, at, ry(s * -40.0), Vec3::new(1.4, high, 1.0));
                slat.color = four(paint(set.hue, l * 1.04), 1.0);
                slat.side = four(paint(set.hue, l * 0.6), 0.0);
                slat.mat = [Stuff::Matte as u32 as f32, -0.01, if dark { 0.0 } else { 1.7 }, if dark { 0.16 } else { 0.0 }];
                slat.act = [Moves::Slat as u32 as f32, (g * BANK + k) as f32 * -0.25, PI, if loud { 8.0 } else { 16.0 }];
            }
        }
    }
}

/// What stands at the end of the row: a disc of strips that open on the light behind them, one of
/// rings that turn, or one with the song's cover on it. `every` is after how many beats it moves.
#[allow(clippy::too_many_arguments)]
fn disc(b: &mut Builder, foot: Vec3, r: f32, color: [f32; 3], light: [f32; 3], kind: usize, every: f32) {
    let kit = *b.kit;
    let back = mul(color, 0.45);
    let turn = if every > 0.0 { PI } else { 0.0 };
    let paint = [Stuff::Glow as u32 as f32, 0.0, 0.0, 1.0];
    if kind < 2 {
        b.lamp(kit.plate, foot - Vec3::Z * 0.7, Quat::IDENTITY, Vec3::new(r * 1.96, r * 1.96, 0.1), light, 1.1, 0.3);
    }
    match kind {
        0 => {
            for (k, mesh) in kit.gates.blinds.into_iter().enumerate() {
                let out = k.abs_diff(BLINDS / 2) as f32;
                let body = b.put(mesh, How::SET, foot + Vec3::X * strip(k) * r, Quat::IDENTITY, Vec3::new(r, r, 1.0));
                (body.color, body.side, body.mat) = (four(color, 1.0), four(back, 0.0), paint);
                body.act = [Moves::Slat as u32 as f32, out * 0.25, turn, every.max(1.0)];
            }
        }
        1 => {
            for (k, mesh) in kit.gates.rings.into_iter().enumerate() {
                let c = if k % 2 == 0 { color } else { mul(color, 0.6) };
                let body = b.put(mesh, How::SET, foot, Quat::IDENTITY, Vec3::new(r, r, 1.0));
                (body.color, body.side, body.mat) = (four(c, 1.0), four(back, 0.0), paint);
                body.act = [Moves::Slat as u32 as f32, k as f32 * 0.5, turn, every.max(1.0)];
            }
        }
        _ => {
            let shown = b.shown(0, 1.0);
            let body = b.put(kit.plate, How::SET, foot, Quat::IDENTITY, Vec3::new(r * 2.0, r * 2.0, 0.2));
            (body.color, body.side) = (four(light, 1.0), four(mul(color, 0.22), 0.0));
            body.mat = [Stuff::Dots as u32 as f32, 0.0, 1.0, 0.25];
            body.fx[1] = 34.0;
            body.act = shown;
        }
    }
    b.lamp(kit.hoop, foot + Vec3::Z * 0.3, Quat::IDENTITY, Vec3::new(r * 2.02, r * 2.02, r * 1.3), mix(light, [1.0; 3], 0.5), 1.4, 0.4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_is_as_wide_as_whatever_touches_its_edge() {
        for kind in 0..ROUND.len() {
            for p in edge(kind) {
                let w = reach(kind, p * Vec2::new(6.0, 6.0 * RISE[kind]));
                assert!((w - 6.0).abs() < 0.12, "kind {kind} at {p}: {w}");
            }
        }
    }
}
