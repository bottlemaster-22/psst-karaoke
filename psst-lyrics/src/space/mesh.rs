//! Meshes for the 3D stage: letters cut from their font outlines and given a body, and the
//! few plain solids the sets are built from. Every mesh is made once and drawn as instances.

use bytemuck::{Pod, Zeroable};
use cosmic_text::Command;
use glam::{Vec2, Vec3};
use lyon_tessellation::{
    math::{point, Point},
    path::Path,
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers,
};

/// A corner of a mesh. `normal[3]` says which part of the body it is on: 0 the face that is
/// read, 127 its sides and back.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4],
    /// On a face, where on it; on a side, how far round and how deep (0 front, 1 back).
    pub uv: [f32; 2],
}

/// Which part of a body a vertex is on.
const FACE: f32 = 0.0;
const SIDE: f32 = 1.0;

impl Vertex {
    fn new(pos: Vec3, normal: Vec3, part: f32, uv: Vec2) -> Self {
        let n = normal.normalize_or_zero() * 127.0;
        Self {
            pos: pos.to_array(),
            normal: [n.x as i8, n.y as i8, n.z as i8, (part * 127.0) as i8],
            uv: uv.to_array(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, part: f32, uv: [Vec2; 4]) {
        let at = self.vertices.len() as u32;
        for (p, uv) in corners.into_iter().zip(uv) {
            self.vertices.push(Vertex::new(p, normal, part, uv));
        }
        self.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
    }

    /// The box round it: its lowest and highest corners.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.vertices.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), v| {
            let p = Vec3::from_array(v.pos);
            (a.min(p), b.max(p))
        })
    }
}

/// How a letter is given its body, in the units of its outline.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// How deep it goes; 0 for a flat letter without sides.
    pub depth: f32,
    /// How far its front edge is rounded off.
    pub bevel: f32,
    /// The most a flattened curve may stray from the real one.
    pub tolerance: f32,
}

/// Curves of an outline as closed rings of points, y up.
pub fn flatten(commands: &[Command], scale: f32, tolerance: f32) -> Vec<Vec<Vec2>> {
    let mut rings: Vec<Vec<Vec2>> = Vec::new();
    let mut ring: Vec<Vec2> = Vec::new();
    let v = |p: &cosmic_text::Command| -> [Vec2; 3] {
        let f = |x: f32, y: f32| Vec2::new(x, y) * scale;
        match p {
            Command::MoveTo(a) | Command::LineTo(a) => [f(a.x, a.y), Vec2::ZERO, Vec2::ZERO],
            Command::QuadTo(a, b) => [f(a.x, a.y), f(b.x, b.y), Vec2::ZERO],
            Command::CurveTo(a, b, c) => [f(a.x, a.y), f(b.x, b.y), f(c.x, c.y)],
            Command::Close => [Vec2::ZERO; 3],
        }
    };
    let finish = |ring: &mut Vec<Vec2>, rings: &mut Vec<Vec<Vec2>>| {
        let done = std::mem::take(ring);
        let mut clean: Vec<Vec2> = Vec::with_capacity(done.len());
        for p in done {
            if clean.last().is_none_or(|q| q.distance_squared(p) > 1e-9) {
                clean.push(p);
            }
        }
        while clean.len() > 1 && clean[0].distance_squared(clean[clean.len() - 1]) <= 1e-9 {
            clean.pop();
        }
        if clean.len() >= 3 {
            rings.push(clean);
        }
    };
    for command in commands {
        let [a, b, c] = v(command);
        match command {
            Command::MoveTo(_) => {
                finish(&mut ring, &mut rings);
                ring.push(a);
            }
            Command::LineTo(_) => ring.push(a),
            Command::QuadTo(..) => {
                let p = ring.last().copied().unwrap_or(a);
                // A quadratic strays at most a quarter of its second difference per squared
                // step from its chord.
                let bend = (p - 2.0 * a + b).length();
                let n = ((bend / (4.0 * tolerance)).sqrt().ceil() as usize).clamp(1, 24);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    ring.push(p * u * u + a * 2.0 * u * t + b * t * t);
                }
            }
            Command::CurveTo(..) => {
                let p = ring.last().copied().unwrap_or(a);
                let bend = (p - 2.0 * a + b).length().max((a - 2.0 * b + c).length());
                let n = ((bend * 0.75 / tolerance).sqrt().ceil() as usize).clamp(1, 32);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    ring.push(p * u * u * u + a * 3.0 * u * u * t + b * 3.0 * u * t * t + c * t * t * t);
                }
            }
            Command::Close => finish(&mut ring, &mut rings),
        }
    }
    finish(&mut ring, &mut rings);
    rings
}

fn area(ring: &[Vec2]) -> f32 {
    let mut sum = 0.0;
    for i in 0..ring.len() {
        sum += ring[i].perp_dot(ring[(i + 1) % ring.len()]);
    }
    sum * 0.5
}

/// A body for the shape the rings enclose: its face at z = 0 looking along +z, its back at
/// z = −1 (depth is given per instance by scaling z), the edge of its face rounded off.
pub fn extrude(mut rings: Vec<Vec<Vec2>>, body: Body) -> Option<Mesh> {
    if rings.is_empty() {
        return None;
    }
    // Outer rings run anticlockwise and holes clockwise, whichever way the font has them, so
    // the inside is always on the left.
    if rings.iter().map(|r| area(r)).sum::<f32>() < 0.0 {
        for ring in &mut rings {
            ring.reverse();
        }
    }
    let solid = body.depth > 0.0;
    let rounding = if solid { body.bevel } else { 0.0 };
    let mut mesh = Mesh::default();
    // The face, set in from the outline by the rounding.
    let mut path = Path::builder();
    let mut insets: Vec<Vec<Vec2>> = Vec::with_capacity(rings.len());
    for ring in &rings {
        let n = ring.len();
        let inset: Vec<Vec2> = (0..n)
            .map(|i| {
                if rounding <= 0.0 {
                    return ring[i];
                }
                let a = edge_normal(ring[(i + n - 1) % n], ring[i]);
                let b = edge_normal(ring[i], ring[(i + 1) % n]);
                // Along the corner's bisector, no further than twice the rounding at a spike.
                let mid = (a + b).normalize_or(a);
                let reach = (1.0 / mid.dot(a).max(0.5)).min(2.0);
                ring[i] - mid * rounding * reach
            })
            .collect();
        path.begin(point(inset[0].x, inset[0].y));
        for p in &inset[1..] {
            path.line_to(point(p.x, p.y));
        }
        path.end(true);
        insets.push(inset);
    }
    let mut face: VertexBuffers<Point, u32> = VertexBuffers::new();
    FillTessellator::new()
        .tessellate_path(
            &path.build(),
            &FillOptions::non_zero().with_tolerance(body.tolerance),
            &mut BuffersBuilder::new(&mut face, |v: FillVertex| v.position()),
        )
        .ok()?;
    if face.indices.is_empty() {
        return None;
    }
    let winding = {
        let p = |i: u32| {
            let v = face.vertices[i as usize];
            Vec2::new(v.x, v.y)
        };
        let t = &face.indices;
        (0..t.len() / 3)
            .map(|k| (p(t[k * 3 + 1]) - p(t[k * 3])).perp_dot(p(t[k * 3 + 2]) - p(t[k * 3])))
            .sum::<f32>()
    };
    let caps: &[(f32, f32)] = if solid { &[(0.0, 1.0), (-1.0, -1.0)] } else { &[(0.0, 1.0)] };
    for &(z, side) in caps {
        let at = mesh.vertices.len() as u32;
        let part = if side > 0.0 { FACE } else { SIDE };
        for v in &face.vertices {
            mesh.vertices.push(Vertex::new(
                Vec3::new(v.x, v.y, z),
                Vec3::Z * side,
                part,
                if side > 0.0 { Vec2::new(v.x, v.y) } else { Vec2::ONE },
            ));
        }
        for t in face.indices.as_chunks::<3>().0 {
            if (winding > 0.0) == (side > 0.0) {
                mesh.indices.extend([at + t[0], at + t[1], at + t[2]]);
            } else {
                mesh.indices.extend([at + t[0], at + t[2], at + t[1]]);
            }
        }
    }
    if !solid {
        return Some(mesh);
    }
    // The rounding of the face, the sides, and the rounding of the back.
    let lip = (rounding / body.depth).min(0.45);
    for (ring, inset) in rings.iter().zip(&insets) {
        let n = ring.len();
        let mut along = 0.0;
        for i in 0..n {
            let j = (i + 1) % n;
            let (a, b) = (ring[i], ring[j]);
            let normal = edge_normal(a, b);
            // Curves shade smoothly from one facet to the next; real corners stay sharp.
            let smooth = |other: Vec2| if normal.dot(other) > 0.8 { (normal + other).normalize_or(normal) } else { normal };
            let na = smooth(edge_normal(ring[(i + n - 1) % n], a));
            let nb = smooth(edge_normal(b, ring[(j + 1) % n]));
            let len = a.distance(b);
            let (ua, ub) = (along, along + len);
            along += len;
            let p = |v: Vec2, z: f32| Vec3::new(v.x, v.y, z);
            let n3 = |v: Vec2| Vec3::new(v.x, v.y, 0.0);
            let mut strip = |c: [Vec3; 4], n: [Vec3; 4], part: [f32; 4], d: [f32; 4]| {
                let at = mesh.vertices.len() as u32;
                let u = [ua, ub, ub, ua];
                for k in 0..4 {
                    mesh.vertices.push(Vertex::new(c[k], n[k], part[k], Vec2::new(u[k], d[k])));
                }
                mesh.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
            };
            if rounding > 0.0 {
                strip(
                    [p(ring[i], -lip), p(ring[j], -lip), p(inset[j], 0.0), p(inset[i], 0.0)],
                    [n3(na) + Vec3::Z * 0.35, n3(nb) + Vec3::Z * 0.35, n3(nb) + Vec3::Z * 1.6, n3(na) + Vec3::Z * 1.6],
                    [0.5, 0.5, FACE, FACE],
                    [lip, lip, 0.0, 0.0],
                );
                strip(
                    [p(inset[i], -1.0), p(inset[j], -1.0), p(ring[j], -1.0 + lip), p(ring[i], -1.0 + lip)],
                    [n3(na) - Vec3::Z, n3(nb) - Vec3::Z, n3(nb), n3(na)],
                    [SIDE; 4],
                    [1.0, 1.0, 1.0 - lip, 1.0 - lip],
                );
            }
            strip(
                [p(a, -1.0 + lip), p(b, -1.0 + lip), p(b, -lip), p(a, -lip)],
                [n3(na), n3(nb), n3(nb), n3(na)],
                [SIDE; 4],
                [1.0 - lip, 1.0 - lip, lip, lip],
            );
        }
    }
    Some(mesh)
}

/// A round tube bent along each ring, `thin` in radius, lying in z = 0: a letter as a neon
/// sign has it.
pub fn piped(rings: &[Vec<Vec2>], thin: f32, sides: usize) -> Option<Mesh> {
    let mut mesh = Mesh::default();
    for ring in rings {
        let ring = thinned(ring, thin * 0.6);
        let n = ring.len();
        if n < 3 {
            continue;
        }
        let at = mesh.vertices.len() as u32;
        let mut along = 0.0;
        for i in 0..=n {
            let p = ring[i % n];
            let a = edge_normal(ring[(i + n - 1) % n], p);
            let b = edge_normal(p, ring[(i + 1) % n]);
            let out = (a + b).normalize_or(a);
            let reach = (1.0 / out.dot(a).max(0.6)).min(1.6);
            for k in 0..sides {
                let (s, c) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                let normal = Vec3::new(out.x * c, out.y * c, s);
                let pos = Vec3::new(p.x + out.x * c * thin * reach, p.y + out.y * c * thin * reach, s * thin);
                mesh.vertices.push(Vertex::new(pos, normal, FACE, Vec2::new(along, k as f32 / sides as f32)));
            }
            along += p.distance(ring[(i + 1) % n]);
        }
        let w = sides as u32;
        for i in 0..n as u32 {
            for k in 0..w {
                let (a, b) = (at + i * w + k, at + i * w + (k + 1) % w);
                mesh.indices.extend([a, a + w, b + w, a, b + w, b]);
            }
        }
    }
    (!mesh.indices.is_empty()).then_some(mesh)
}

/// A ring with a point at least every `most` across, and a few up and down.
pub fn stepped(ring: &[Vec2], most: f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(ring.len() * 2);
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let d = (b - a).abs();
        let n = (d.x / most).max(d.y / (most * 4.0)).ceil().clamp(1.0, 64.0) as usize;
        out.extend((0..n).map(|k| a.lerp(b, k as f32 / n as f32)));
    }
    out
}

/// A ring without the points closer together than `least`.
fn thinned(ring: &[Vec2], least: f32) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if out.last().is_none_or(|q| q.distance(p) >= least) {
            out.push(p);
        }
    }
    while out.len() > 3 && out[0].distance(out[out.len() - 1]) < least {
        out.pop();
    }
    out
}

/// The way out of the shape from the edge `a` → `b`, whose left side is inside.
fn edge_normal(a: Vec2, b: Vec2) -> Vec2 {
    let d = (b - a).normalize_or_zero();
    Vec2::new(d.y, -d.x)
}

/// A flat square, one unit across, looking along +z.
pub fn quad() -> Mesh {
    let mut mesh = Mesh::default();
    mesh.quad(
        [
            Vec3::new(-0.5, -0.5, 0.0),
            Vec3::new(0.5, -0.5, 0.0),
            Vec3::new(0.5, 0.5, 0.0),
            Vec3::new(-0.5, 0.5, 0.0),
        ],
        Vec3::Z,
        FACE,
        [Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)],
    );
    mesh
}

/// A cube one unit across about its middle. The side at +z is its face.
pub fn cube() -> Mesh {
    let mut mesh = Mesh::default();
    let uv = [Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)];
    for (n, u, v) in [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ] {
        let c = n * 0.5;
        let corners = [
            c - u * 0.5 - v * 0.5,
            c + u * 0.5 - v * 0.5,
            c + u * 0.5 + v * 0.5,
            c - u * 0.5 + v * 0.5,
        ];
        mesh.quad(corners, n, if n == Vec3::Z { FACE } else { SIDE }, uv);
    }
    mesh
}

/// A cube with every edge rounded off by `r`, in `fine` steps from a face to the middle of
/// an edge, for blocks and cabinets.
pub fn rounded_cube(r: f32, fine: usize) -> Mesh {
    // Each face is a grid whose outer rows wrap round the edges, turning by the same angle
    // at every step.
    let turn = |i: usize| r * (1.0 - (std::f32::consts::FRAC_PI_4 * (1.0 - i as f32 / fine as f32)).tan());
    let near: Vec<f32> = (0..=fine).map(|i| -0.5 + turn(i)).collect();
    let steps: Vec<f32> = near.iter().copied().chain(near.iter().rev().map(|v| -v)).collect();
    let mut mesh = Mesh::default();
    for (n, u, v) in [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ] {
        let at = mesh.vertices.len() as u32;
        let part = if n == Vec3::Z { FACE } else { SIDE };
        for &y in &steps {
            for &x in &steps {
                let flat = n * 0.5 + u * x + v * y;
                let core = flat.clamp(Vec3::splat(-0.5 + r), Vec3::splat(0.5 - r));
                let normal = (flat - core).normalize_or(n);
                mesh.vertices
                    .push(Vertex::new(core + normal * r, normal, part, Vec2::new(x + 0.5, 0.5 - y)));
            }
        }
        let w = steps.len() as u32;
        for y in 0..w - 1 {
            for x in 0..w - 1 {
                let i = at + y * w + x;
                mesh.indices.extend([i, i + 1, i + w + 1, i, i + w + 1, i + w]);
            }
        }
    }
    mesh
}

/// A cylinder standing along y, one unit high and across; its top is its face.
pub fn cylinder(n: usize) -> Mesh {
    cone(n, 0.5, 0.5)
}

/// A cylinder that is `bottom` in radius at its foot and `top` at its head.
pub fn cone(n: usize, bottom: f32, top: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let slope = bottom - top;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let b = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        let (da, db) = (Vec3::new(a.sin(), 0.0, a.cos()), Vec3::new(b.sin(), 0.0, b.cos()));
        let at = mesh.vertices.len() as u32;
        let (ua, ub) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        for (d, r, y, u, v) in [
            (da, bottom, -0.5, ua, 1.0),
            (db, bottom, -0.5, ub, 1.0),
            (db, top, 0.5, ub, 0.0),
            (da, top, 0.5, ua, 0.0),
        ] {
            mesh.vertices
                .push(Vertex::new(d * r + Vec3::Y * y, d + Vec3::Y * slope, SIDE, Vec2::new(u, v)));
        }
        mesh.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
    }
    for (r, y, n3, part) in [(top, 0.5, Vec3::Y, FACE), (bottom, -0.5, Vec3::NEG_Y, SIDE)] {
        if r <= 0.0 {
            continue;
        }
        let at = mesh.vertices.len() as u32;
        mesh.vertices.push(Vertex::new(Vec3::Y * y, n3, part, Vec2::splat(0.5)));
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.sin(), 0.0, a.cos());
            mesh.vertices.push(Vertex::new(
                d * r + Vec3::Y * y,
                n3,
                part,
                Vec2::new(0.5 + d.x * 0.5, 0.5 + d.z * 0.5),
            ));
        }
        for i in 0..n as u32 {
            let (a, b) = (at + 1 + i, at + 1 + (i + 1) % n as u32);
            if n3.y > 0.0 {
                mesh.indices.extend([at, a, b]);
            } else {
                mesh.indices.extend([at, b, a]);
            }
        }
    }
    mesh
}

/// A ball one unit across.
pub fn sphere(across: usize, down: usize) -> Mesh {
    let mut mesh = Mesh::default();
    for y in 0..=down {
        let v = y as f32 / down as f32;
        let (sp, cp) = (v * std::f32::consts::PI).sin_cos();
        for x in 0..=across {
            let u = x as f32 / across as f32;
            let (st, ct) = (u * std::f32::consts::TAU).sin_cos();
            let n = Vec3::new(sp * st, cp, sp * ct);
            mesh.vertices.push(Vertex::new(n * 0.5, n, FACE, Vec2::new(u, v)));
        }
    }
    let w = across as u32 + 1;
    for y in 0..down as u32 {
        for x in 0..across as u32 {
            let i = y * w + x;
            mesh.indices.extend([i, i + w, i + w + 1, i, i + w + 1, i + 1]);
        }
    }
    mesh
}

/// A ring lying across z, one unit across its middle line, `thin` in radius.
pub fn torus(around: usize, tube: usize, thin: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..=around {
        let (sa, ca) = (i as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
        let out = Vec3::new(ca, sa, 0.0);
        for j in 0..=tube {
            let (sb, cb) = (j as f32 / tube as f32 * std::f32::consts::TAU).sin_cos();
            let n = out * cb + Vec3::Z * sb;
            mesh.vertices.push(Vertex::new(
                out * 0.5 + n * thin,
                n,
                FACE,
                Vec2::new(i as f32 / around as f32, j as f32 / tube as f32),
            ));
        }
    }
    let w = tube as u32 + 1;
    for i in 0..around as u32 {
        for j in 0..tube as u32 {
            let k = i * w + j;
            mesh.indices.extend([k, k + w, k + w + 1, k, k + w + 1, k + 1]);
        }
    }
    mesh
}

/// A palm leaf, one long from the origin along x, its tip hanging: slim leaflets to either side
/// of a rib. It is seen from both sides.
pub fn frond() -> Mesh {
    let mut mesh = Mesh::default();
    let rib = |s: f32| Vec3::new(s * (1.0 - 0.14 * s), 0.36 * s - 0.66 * s * s, 0.0);
    let mut both = |a: Vec3, b: Vec3, c: Vec3, uv: [f32; 3]| {
        let up = (b - a).cross(c - a).normalize_or(Vec3::Y);
        for (points, n) in [([a, b, c], up), ([a, c, b], -up)] {
            let at = mesh.vertices.len() as u32;
            for (p, v) in points.into_iter().zip(uv) {
                mesh.vertices.push(Vertex::new(p, n, FACE, Vec2::new(p.x, v)));
            }
            mesh.indices.extend([at, at + 1, at + 2]);
        }
    };
    let n = 13;
    for i in 0..n {
        let (a, b) = (0.06 + 0.94 * i as f32 / n as f32, 0.06 + 0.94 * (i as f32 + 0.82) / n as f32);
        let (p, q) = (rib(a), rib(b));
        // Short at its root and at its tip.
        let long = 0.4 * (std::f32::consts::PI * (0.14 + 0.82 * a)).sin().max(0.0).powf(0.7);
        for side in [-1.0, 1.0] {
            let tip = (p + q) * 0.5 + Vec3::new(long * 0.62, -long * 0.42, side * long);
            both(p, q, tip, [0.0, 0.0, 1.0]);
        }
        let wide = Vec3::Z * 0.016 * (1.2 - a);
        both(p - wide, p + wide, q, [0.0; 3]);
    }
    both(rib(0.0) - Vec3::Z * 0.02, rib(0.0) + Vec3::Z * 0.02, rib(0.1), [0.0; 3]);
    mesh
}

/// An open umbrella one across, its rim at y = 0: eight cloths stretched flat between its ribs,
/// each cut in a little at the rim. It is seen from both sides.
pub fn brolly() -> Mesh {
    let mut mesh = Mesh::default();
    let rib = |i: usize, t: f32| {
        let (s, c) = (i as f32 / 8.0 * std::f32::consts::TAU).sin_cos();
        let (far, up) = (t * 1.22).sin_cos();
        Vec3::new(s * far * 0.532, (up - 0.344) * 0.46, c * far * 0.532)
    };
    let steps = [0.0, 0.42, 0.76, 1.0];
    for i in 0..8 {
        for (k, two) in steps.windows(2).enumerate() {
            let (a, b, c, d) = (rib(i, two[1]), rib(i + 1, two[1]), rib(i + 1, two[0]), rib(i, two[0]));
            let up = (b - a).cross(c - a).normalize_or(Vec3::Y);
            let uv = [Vec2::new(0.0, two[1]), Vec2::new(1.0, two[1]), Vec2::new(1.0, two[0]), Vec2::new(0.0, two[0])];
            if k + 2 < steps.len() {
                mesh.quad([a, b, c, d], up, FACE, uv);
                mesh.quad([b, a, d, c], -up, SIDE, [uv[1], uv[0], uv[3], uv[2]]);
            } else {
                // The last strip in two halves: its rim runs in between the ribs.
                let rim = (a + b) * 0.5 * 0.95 + Vec3::Y * 0.022;
                let top = (c + d) * 0.5;
                let mid = |k: usize| (uv[k] + uv[(k ^ 1)]) * 0.5;
                for (p, q) in [([a, rim, top, d], [uv[0], mid(0), mid(2), uv[3]]), ([rim, b, c, top], [mid(0), uv[1], uv[2], mid(2)])] {
                    mesh.quad(p, up, FACE, q);
                    mesh.quad([p[1], p[0], p[3], p[2]], -up, SIDE, [q[1], q[0], q[3], q[2]]);
                }
            }
        }
    }
    mesh
}

/// The inside of a tube along z, one unit across and long, its wall looking in.
pub fn tube(n: usize) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let b = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        let (da, db) = (Vec3::new(a.cos(), a.sin(), 0.0), Vec3::new(b.cos(), b.sin(), 0.0));
        let at = mesh.vertices.len() as u32;
        let (ua, ub) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        for (d, z, u, v) in [(da, 0.5, ua, 0.0), (db, 0.5, ub, 0.0), (db, -0.5, ub, 1.0), (da, -0.5, ua, 1.0)] {
            mesh.vertices.push(Vertex::new(d * 0.5 + Vec3::Z * z, -d, SIDE, Vec2::new(u, v)));
        }
        mesh.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
    }
    mesh
}

/// A flat shape from its corners, given a body.
pub fn cut(points: &[[f32; 2]], bevel: f32) -> Option<Mesh> {
    extrude(
        vec![points.iter().map(|p| Vec2::from_array(*p)).collect()],
        Body {
            depth: 1.0,
            bevel,
            tolerance: 0.01,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(mesh: &Mesh) -> f32 {
        let p = |i: u32| Vec3::from_array(mesh.vertices[i as usize].pos);
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) / 6.0)
            .sum()
    }

    /// A closed body whose triangles all look outward encloses its own volume, positive.
    #[test]
    fn solids_are_closed_and_look_outward() {
        for (name, mesh, want, slack) in [
            ("cube", cube(), 1.0, 1e-3),
            ("rounded cube", rounded_cube(0.1, 2), 1.0, 0.05),
            ("cylinder", cylinder(48), std::f32::consts::PI * 0.25, 0.01),
            ("sphere", sphere(32, 20), std::f32::consts::PI / 6.0, 0.02),
            ("torus", torus(48, 16, 0.1), std::f32::consts::PI.powi(2) * 0.01, 0.01),
        ] {
            let v = volume(&mesh);
            assert!((v - want).abs() < slack, "{name}: volume {v}, expected {want}");
        }
    }

    #[test]
    fn a_letter_with_a_hole_gets_a_closed_body() {
        // A square ring, wound both ways fonts wind them.
        let outer = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(0.0, 1.0)];
        let mut inner = vec![Vec2::new(0.25, 0.25), Vec2::new(0.75, 0.25), Vec2::new(0.75, 0.75), Vec2::new(0.25, 0.75)];
        inner.reverse();
        let body = Body { depth: 1.0, bevel: 0.02, tolerance: 0.01 };
        for flip in [false, true] {
            let mut rings = vec![outer.clone(), inner.clone()];
            if flip {
                for r in &mut rings {
                    r.reverse();
                }
            }
            let mesh = extrude(rings, body).unwrap();
            let v = volume(&mesh);
            assert!((v - 0.75).abs() < 0.02, "flip {flip}: volume {v}");
        }
        let flat = extrude(vec![outer], Body { depth: 0.0, bevel: 0.0, tolerance: 0.01 }).unwrap();
        assert_eq!(flat.indices.len(), 6);
    }
}
