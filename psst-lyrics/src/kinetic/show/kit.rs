//! The solids sets and props are built from, cut once for the life of the engine.

use glam::Vec2;

use super::{crew::Crew, folk::Folk, motion::rand, onair::Gates};
use crate::space::{
    mesh::{self, Body, Mesh},
    Engine, MeshId,
};

#[derive(Clone, Copy, Debug)]
pub struct Kit {
    pub quad: MeshId,
    pub cube: MeshId,
    /// A cube with rounded edges.
    pub block: MeshId,
    pub drum: MeshId,
    pub cone: MeshId,
    pub ball: MeshId,
    /// The same with far fewer sides, for soft things there are many of: clouds.
    pub puff: MeshId,
    /// A thick ring and a thin one, lying across z.
    pub donut: MeshId,
    pub hoop: MeshId,
    /// The inside of a pipe along z.
    pub pipe: MeshId,
    /// A gate with a round head, one wide, standing on y = 0, and a pointed one.
    pub arch: MeshId,
    pub gothic: MeshId,
    /// A square frame, one across.
    pub frame: MeshId,
    pub star: MeshId,
    /// A round plate one across, its face toward +z, and plates with a hole through them: round,
    /// square and with six sides.
    pub plate: MeshId,
    pub rings: [MeshId; 3],
    /// A beam of light hanging from its root along −y: the quad moved down.
    pub ray: MeshId,
    /// Sheets of paper with torn edges, one across: whole, frayed, a corner gone, ripped.
    pub sheets: [MeshId; 4],
    pub heart: MeshId,
    /// The body of an electric guitar, its neck toward +y.
    pub guitar: MeshId,
    /// A palm leaf, from the origin along x.
    pub frond: MeshId,
    /// What a music show is set in.
    pub gates: Gates,
    /// Whoever came to hear it.
    pub folk: Folk,
    /// Who keeps the house of a song that plays there.
    pub crew: Option<Crew>,
}

/// How wide the hole of a holed plate is against the plate.
pub const HOLE: f32 = 0.36;

/// The outline of a sheet of paper one across that has been torn: `rough` along its edges,
/// and more of it gone from a corner or from its foot.
fn torn(seed: u32, rough: f32, corner: f32, foot: f32) -> Mesh {
    let mut ring: Vec<Vec2> = Vec::new();
    let sides = [(Vec2::new(-0.5, -0.5), Vec2::X), (Vec2::new(0.5, -0.5), Vec2::Y), (Vec2::new(0.5, 0.5), Vec2::NEG_X), (Vec2::new(-0.5, 0.5), Vec2::NEG_Y)];
    let n = 18;
    for (s, (from, along)) in sides.into_iter().enumerate() {
        let inward = Vec2::new(-along.y, along.x);
        for i in 0..n {
            let k = (s * n + i) as u32;
            let step = (i as f32 + 0.35 * (rand(seed, k) - 0.5)) / n as f32;
            let mut at = from + along * step + inward * rough * rand(seed, 100 + k) * if i % 5 == 2 { 1.7 } else { 0.8 };
            if s == 0 {
                at.y += foot * (0.35 + 0.65 * rand(seed, 200 + (i as u32) / 2));
            }
            // The corner up on the right, off along a ragged line.
            let over = at.x + at.y - (1.0 - corner);
            if corner > 0.0 && over > 0.0 {
                at -= Vec2::splat(over * 0.5 + 0.02 * rand(seed, 300 + k));
            }
            ring.push(at);
        }
    }
    let flat = Body {
        depth: 0.0,
        bevel: 0.0,
        tolerance: 0.004,
    };
    let mut mesh = mesh::extrude(vec![ring], flat).unwrap_or_else(mesh::quad);
    for v in &mut mesh.vertices {
        v.uv = [v.pos[0] + 0.5, 0.5 - v.pos[1]];
    }
    mesh
}

/// A heart in a unit box.
fn heart() -> Vec<Vec2> {
    let n = 56;
    let mut ring: Vec<Vec2> = (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            Vec2::new(16.0 * t.sin().powi(3) / 32.0, (y + 2.5) / 29.0)
        })
        .collect();
    ring.reverse();
    ring
}

/// A closed curve through `points`.
pub(super) fn smooth_ring(points: &[[f32; 2]], fine: usize) -> Vec<Vec2> {
    let n = points.len();
    let at = |i: usize| Vec2::from(points[i % n]);
    let mut out = Vec::with_capacity(n * fine);
    for i in 0..n {
        let (a, b, c, d) = (at(i + n - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..fine {
            let t = k as f32 / fine as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push((b * 2.0 + (c - a) * t + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2 + (b * 3.0 - a - c * 3.0 + d) * t3) * 0.5);
        }
    }
    out
}

/// The outline of a guitar's body: a waist, two horns of different lengths.
const GUITAR: [[f32; 2]; 20] = [
    [0.0, -0.5],
    [0.27, -0.46],
    [0.45, -0.33],
    [0.47, -0.15],
    [0.35, 0.01],
    [0.32, 0.13],
    [0.39, 0.27],
    [0.41, 0.4],
    [0.31, 0.41],
    [0.17, 0.26],
    [0.0, 0.21],
    [-0.16, 0.27],
    [-0.27, 0.43],
    [-0.4, 0.5],
    [-0.45, 0.37],
    [-0.38, 0.18],
    [-0.35, 0.02],
    [-0.45, -0.14],
    [-0.46, -0.32],
    [-0.28, -0.46],
];

/// How far a ring of `n` corners strays from a circle `r` in radius.
fn strays(n: usize, r: f32) -> f32 {
    r * (1.0 - (std::f32::consts::PI / n as f32).cos())
}

impl Kit {
    /// What a mesh of the kit is called, for whoever checks the staging.
    pub fn name(&self, id: MeshId) -> &'static str {
        let all = [
            (self.quad, "quad"),
            (self.cube, "cube"),
            (self.block, "block"),
            (self.drum, "drum"),
            (self.cone, "cone"),
            (self.ball, "ball"),
            (self.puff, "puff"),
            (self.donut, "donut"),
            (self.hoop, "hoop"),
            (self.pipe, "pipe"),
            (self.arch, "arch"),
            (self.gothic, "gothic"),
            (self.frame, "frame"),
            (self.star, "star"),
            (self.plate, "plate"),
            (self.rings[0], "ring"),
            (self.rings[1], "ring"),
            (self.rings[2], "ring"),
            (self.ray, "ray"),
            (self.heart, "heart"),
            (self.guitar, "guitar"),
            (self.frond, "frond"),
        ];
        let other = match id {
            _ if self.sheets.contains(&id) => "sheet",
            _ if self.gates.has(id) => "gate",
            _ if self.folk.has(id) => "person",
            _ => self.crew.and_then(|c| c.name(id)).unwrap_or("letter"),
        };
        all.iter().find(|m| m.0 == id).map_or(other, |m| m.1)
    }

    pub fn new(engine: &mut Engine) -> Self {
        let solid = |rings: Vec<Vec<Vec2>>| {
            mesh::extrude(
                rings,
                Body {
                    depth: 1.0,
                    bevel: 0.012,
                    tolerance: 0.004,
                },
            )
            .unwrap_or_else(mesh::cube)
        };
        let gate = |head: &dyn Fn(f32, f32) -> Vec<Vec2>| {
            // Up the outside, over the head, down, and back along the inside.
            let mut ring = vec![Vec2::new(0.5, 0.0)];
            ring.extend(head(0.5, 1.2));
            ring.push(Vec2::new(-0.5, 0.0));
            ring.push(Vec2::new(-0.38, 0.0));
            let mut inner = head(0.38, 1.2);
            inner.reverse();
            ring.extend(inner);
            ring.push(Vec2::new(0.38, 0.0));
            solid(vec![ring])
        };
        let round = |r: f32, y: f32| -> Vec<Vec2> {
            (0..=20)
                .map(|i| {
                    let a = i as f32 / 20.0 * std::f32::consts::PI;
                    Vec2::new(a.cos() * r, y + a.sin() * r)
                })
                .collect()
        };
        let pointed = |r: f32, y: f32| -> Vec<Vec2> {
            // Two arcs, each struck from the other side's foot.
            let mut out: Vec<Vec2> = (0..=12)
                .map(|i| {
                    let a = i as f32 / 12.0 * (std::f32::consts::PI / 3.0);
                    Vec2::new(-r + a.cos() * 2.0 * r, y + a.sin() * 2.0 * r)
                })
                .collect();
            let other: Vec<Vec2> = out.iter().rev().skip(1).map(|p| Vec2::new(-p.x, p.y)).collect();
            out.extend(other);
            out
        };
        let square = |h: f32| vec![Vec2::new(-h, -h), Vec2::new(h, -h), Vec2::new(h, h), Vec2::new(-h, h)];
        let mut hole = square(0.455);
        hole.reverse();
        let star: Vec<Vec2> = (0..10)
            .map(|i| {
                let a = i as f32 / 10.0 * std::f32::consts::TAU + std::f32::consts::FRAC_PI_2;
                Vec2::new(a.cos(), a.sin()) * if i % 2 == 0 { 0.5 } else { 0.22 }
            })
            .collect();
        let regular = |n: usize, r: f32, turn: f32, back: bool| -> Vec<Vec2> {
            let mut ring: Vec<Vec2> = (0..n).map(|i| Vec2::from_angle((i as f32 / n as f32 + turn) * std::f32::consts::TAU) * r).collect();
            if back {
                ring.reverse();
            }
            ring
        };
        let holed = |n: usize, r: f32, turn: f32| solid(vec![regular(n, r, turn, false), regular(n, r * HOLE, turn, true)]);
        let plate = |n: usize| {
            let mut plate = solid(vec![regular(n, 0.5, 0.0, false)]);
            for v in plate.vertices.iter_mut().filter(|v| v.normal[2] > 100) {
                v.uv = [v.pos[0] + 0.5, 0.5 - v.pos[1]];
            }
            plate
        };
        let mut ray: Mesh = mesh::quad();
        for v in &mut ray.vertices {
            v.pos[1] -= 0.5;
        }
        // Round shapes come in several cuts: a fine one for what fills the picture, coarse
        // ones for what is far off.
        let mut cuts = |all: Vec<(Mesh, f32)>| engine.add_cuts(&all.iter().map(|(m, strays)| (m, *strays)).collect::<Vec<_>>());
        let bevel = 0.07;
        let block = cuts(vec![
            (mesh::rounded_cube(bevel, 2), strays(16, bevel)),
            (mesh::rounded_cube(bevel, 1), strays(8, bevel)),
            // Its corners are off by this much.
            (mesh::cube(), bevel * 0.73),
        ]);
        let drum = cuts([96, 56, 32, 18, 10].map(|n| (mesh::cylinder(n), strays(n, 0.5))).into());
        let cone = cuts([72, 40, 22, 12].map(|n| (mesh::cone(n, 0.5, 0.0), strays(n, 0.5))).into());
        let ball = cuts([(72, 44), (40, 24), (26, 16), (17, 10), (10, 7)].map(|(a, d)| (mesh::sphere(a, d), strays(a.min(d * 2), 0.5))).into());
        // Its outline may be off by a pixel.
        let puff = cuts([(28, 16), (18, 11), (12, 8)].map(|(a, d)| (mesh::sphere(a, d), strays(a, 0.5) * 0.4)).into());
        let ring = |thin: f32, all: [(usize, usize); 4]| all.map(|(a, t)| (mesh::torus(a, t, thin), strays(a, 0.5 + thin).max(strays(t, thin)))).into();
        let donut = cuts(ring(0.16, [(72, 28), (48, 18), (28, 11), (16, 7)]));
        let hoop = cuts(ring(0.012, [(96, 10), (64, 7), (36, 5), (20, 3)]));
        let plate = cuts([96, 40, 18].map(|n| (plate(n), strays(n, 0.5))).into());
        let washer = cuts([96, 40, 18].map(|n| (holed(n, 0.5, 0.0), strays(n, 0.5))).into());
        Self {
            quad: engine.add(&mesh::quad()),
            cube: engine.add(&mesh::cube()),
            block,
            drum,
            cone,
            ball,
            puff,
            donut,
            hoop,
            pipe: engine.add(&mesh::tube(48)),
            arch: engine.add(&gate(&round)),
            gothic: engine.add(&gate(&pointed)),
            frame: engine.add(&solid(vec![square(0.5), hole])),
            star: engine.add(&solid(vec![star])),
            plate,
            rings: [washer, engine.add(&holed(4, 0.5, 0.125)), engine.add(&holed(6, 0.5, 0.0))],
            ray: engine.add(&ray),
            sheets: [torn(1, 0.004, 0.0, 0.0), torn(2, 0.02, 0.0, 0.0), torn(3, 0.012, 0.34, 0.0), torn(4, 0.014, 0.0, 0.3)].map(|m| engine.add(&m)),
            heart: engine.add(&solid(vec![heart()])),
            guitar: engine.add(&solid(vec![smooth_ring(&GUITAR, 4)])),
            frond: engine.add(&mesh::frond()),
            gates: Gates::new(engine),
            folk: Folk::new(engine),
            crew: None,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A kit whose meshes are only numbers.
    pub fn kit() -> Kit {
        let m = MeshId;
        Kit {
            quad: m(0),
            cube: m(1),
            block: m(2),
            drum: m(3),
            cone: m(4),
            ball: m(5),
            donut: m(6),
            hoop: m(7),
            pipe: m(8),
            arch: m(9),
            gothic: m(10),
            frame: m(11),
            star: m(12),
            ray: m(13),
            sheets: [m(14), m(15), m(16), m(17)],
            plate: m(18),
            rings: [m(19), m(20), m(21)],
            heart: m(22),
            guitar: m(23),
            frond: m(24),
            puff: m(25),
            gates: Gates::numbered(400),
            folk: Folk::numbered(100),
            crew: Some(Crew::numbered(200)),
        }
    }
}
