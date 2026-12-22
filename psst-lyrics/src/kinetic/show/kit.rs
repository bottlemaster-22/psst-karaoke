//! The solids sets and props are built from, cut once for the life of the engine.

use glam::Vec2;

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
    /// A beam of light hanging from its root along −y: the quad moved down.
    pub ray: MeshId,
}

impl Kit {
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
            ray: engine.add(&ray),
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
        }
    }
}
