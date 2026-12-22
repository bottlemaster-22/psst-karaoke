//! The solids sets and props are built from, cut once for the life of the engine.

use glam::Vec2;

use super::motion::rand;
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
        ];
        all.iter().find(|m| m.0 == id).map_or(if self.sheets.contains(&id) { "sheet" } else { "letter" }, |m| m.1)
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
        let mut plate = solid(vec![regular(96, 0.5, 0.0, false)]);
        for v in plate.vertices.iter_mut().filter(|v| v.normal[2] > 100) {
            v.uv = [v.pos[0] + 0.5, 0.5 - v.pos[1]];
        }
        let mut ray: Mesh = mesh::quad();
        for v in &mut ray.vertices {
            v.pos[1] -= 0.5;
        }
        Self {
            quad: engine.add(&mesh::quad()),
            cube: engine.add(&mesh::cube()),
            block: engine.add(&mesh::rounded_cube(0.07)),
            drum: engine.add(&mesh::cylinder(56)),
            cone: engine.add(&mesh::cone(48, 0.5, 0.0)),
            ball: engine.add(&mesh::sphere(40, 24)),
            donut: engine.add(&mesh::torus(56, 20, 0.16)),
            hoop: engine.add(&mesh::torus(72, 8, 0.012)),
            pipe: engine.add(&mesh::tube(48)),
            arch: engine.add(&gate(&round)),
            gothic: engine.add(&gate(&pointed)),
            frame: engine.add(&solid(vec![square(0.5), hole])),
            star: engine.add(&solid(vec![star])),
            plate: engine.add(&plate),
            rings: [holed(96, 0.5, 0.0), holed(4, 0.5, 0.125), holed(6, 0.5, 0.0)].map(|m| engine.add(&m)),
            ray: engine.add(&ray),
            sheets: [torn(1, 0.004, 0.0, 0.0), torn(2, 0.02, 0.0, 0.0), torn(3, 0.012, 0.34, 0.0), torn(4, 0.014, 0.0, 0.3)].map(|m| engine.add(&m)),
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
        }
    }
}
