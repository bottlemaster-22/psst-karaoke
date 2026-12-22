//! Record sleeves standing in space: covers turned about their upright middle and seen in
//! perspective, drawn as one small mesh each.

use egui::{
    epaint::{Mesh, Vertex, WHITE_UV},
    pos2, vec2, Color32, Pos2, Rect, Shape, TextureHandle, TextureId, Vec2,
};

/// How far the eye stands from the glass, in points. Shorter is more dramatic.
const FOCAL: f32 = 900.0;

/// Where a sleeve stands: its middle, right and down from the point the eye looks at, how far
/// behind the glass, and how far it is turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Radians; positive sends the right edge away.
    pub turn: f32,
    pub size: f32,
}

impl Pose {
    /// Where a point of the sleeve, 0..1 across and down, lands on screen.
    pub fn project(&self, eye: Pos2, u: f32, v: f32) -> Pos2 {
        let (sin, cos) = self.turn.sin_cos();
        let across = (u - 0.5) * self.size;
        let near = FOCAL / (FOCAL + self.z + across * sin).max(1.0);
        eye + vec2(
            (self.x + across * cos) * near,
            (self.y + (v - 0.5) * self.size) * near,
        )
    }

    /// The upright box around it on screen.
    pub fn bounds(&self, eye: Pos2) -> Rect {
        let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        Rect::from_points(&corners.map(|(u, v)| self.project(eye, u, v)))
    }
}

/// The part of a texture that fills a square, like CSS `object-fit: cover`.
fn square_of(texture: &TextureHandle) -> Rect {
    let [w, h] = texture.resolution();
    let (w, h) = (w as f32, h as f32);
    let (x, y) = if w > h {
        ((1.0 - h / w) * 0.5, 0.0)
    } else {
        (0.0, (1.0 - w / h) * 0.5)
    };
    Rect::from_min_max(pos2(x, y), pos2(1.0 - x, 1.0 - y))
}

/// A cover standing at `pose`. `tint` darkens or fades it.
pub fn sleeve(eye: Pos2, pose: &Pose, texture: Option<&TextureHandle>, radius: f32, tint: Color32) -> Shape {
    let (id, uv) = match texture {
        Some(texture) => (texture.id(), Some(square_of(texture))),
        None => (TextureId::default(), None),
    };
    Shape::mesh(card(eye, pose, id, uv, radius, tint, 1.2))
}

/// The soft shadow a sleeve throws on the ones behind it.
pub fn shade(eye: Pos2, pose: &Pose, spread: f32, offset: Vec2, color: Color32) -> Shape {
    Shape::mesh(card(eye + offset, pose, TextureId::default(), None, 10.0, color, spread))
}

/// A rounded square in perspective with an edge that fades out over `feather` points. Split
/// finely enough that the picture on it does not bend.
fn card(
    eye: Pos2,
    pose: &Pose,
    texture: TextureId,
    uv: Option<Rect>,
    radius: f32,
    color: Color32,
    feather: f32,
) -> Mesh {
    const ARC: usize = 5;
    const MIDDLE: usize = 5;
    const ACROSS: usize = 9;
    let r = (radius / pose.size.max(1.0)).clamp(0.001, 0.5);

    // Rows from top to bottom: how far down, how far in the edge is there, and which way out
    // of the shape is, for its left side.
    let mut rows: Vec<(f32, f32, Vec2)> = Vec::with_capacity(2 * (ARC + 1) + MIDDLE);
    for i in 0..=ARC {
        let a = std::f32::consts::FRAC_PI_2 * (1.0 - i as f32 / ARC as f32);
        rows.push((r - r * a.sin(), r - r * a.cos(), vec2(-a.cos(), -a.sin())));
    }
    for i in 1..MIDDLE {
        let v = r + (1.0 - 2.0 * r) * i as f32 / MIDDLE as f32;
        rows.push((v, 0.0, vec2(-1.0, 0.0)));
    }
    for i in 0..=ARC {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / ARC as f32;
        rows.push((1.0 - r + r * a.sin(), r - r * a.cos(), vec2(-a.cos(), a.sin())));
    }

    let mut mesh = Mesh::with_texture(texture);
    let uv_at = |u: f32, v: f32| match uv {
        Some(uv) => pos2(uv.left() + uv.width() * u, uv.top() + uv.height() * v),
        None => WHITE_UV,
    };
    for &(v, inset, _) in &rows {
        for i in 0..=ACROSS {
            let u = inset + (1.0 - 2.0 * inset) * i as f32 / ACROSS as f32;
            mesh.vertices.push(Vertex {
                pos: pose.project(eye, u, v),
                uv: uv_at(u, v),
                color,
            });
        }
    }
    let stride = ACROSS as u32 + 1;
    for row in 0..rows.len() as u32 - 1 {
        for i in 0..ACROSS as u32 {
            let k = row * stride + i;
            mesh.indices
                .extend([k, k + 1, k + stride, k + 1, k + stride + 1, k + stride]);
        }
    }

    // The outline, clockwise, each point with its way out; then a ring that fades to nothing.
    let last = rows.len() as u32 - 1;
    let mut outline: Vec<(u32, Vec2)> = Vec::new();
    for i in 0..stride {
        outline.push((i, vec2(0.0, -1.0)));
    }
    for (row, &(_, _, out)) in rows.iter().enumerate().skip(1) {
        outline.push((row as u32 * stride + stride - 1, vec2(-out.x, out.y)));
    }
    for i in (0..stride - 1).rev() {
        outline.push((last * stride + i, vec2(0.0, 1.0)));
    }
    for (row, &(_, _, out)) in rows.iter().enumerate().skip(1).rev().skip(1) {
        outline.push((row as u32 * stride, out));
    }
    let ring = mesh.vertices.len() as u32;
    for &(k, out) in &outline {
        let v = mesh.vertices[k as usize];
        mesh.vertices.push(Vertex {
            pos: v.pos + out * feather,
            uv: v.uv,
            color: Color32::TRANSPARENT,
        });
    }
    let n = outline.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (outline[i].0, outline[j].0);
        let (c, d) = (ring + i as u32, ring + j as u32);
        mesh.indices.extend([a, d, b, a, c, d]);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: Pos2 = pos2(400.0, 300.0);

    #[test]
    fn flat_on_the_glass_is_a_plain_square() {
        let pose = Pose { x: 10.0, y: -20.0, z: 0.0, turn: 0.0, size: 200.0 };
        let r = pose.bounds(EYE);
        assert_eq!(r, Rect::from_center_size(pos2(410.0, 280.0), vec2(200.0, 200.0)));
    }

    #[test]
    fn the_far_edge_is_shorter() {
        let pose = Pose { x: 0.0, y: 0.0, z: 60.0, turn: 0.6, size: 300.0 };
        let left = pose.project(EYE, 0.0, 1.0).y - pose.project(EYE, 0.0, 0.0).y;
        let right = pose.project(EYE, 1.0, 1.0).y - pose.project(EYE, 1.0, 0.0).y;
        assert!(right < left * 0.95, "{left} {right}");
    }

    #[test]
    fn meshes_are_sound() {
        let pose = Pose { x: 0.0, y: 0.0, z: 0.0, turn: 0.4, size: 300.0 };
        let mesh = card(EYE, &pose, TextureId::default(), None, 14.0, Color32::WHITE, 20.0);
        assert!(mesh.is_valid());
        // Every triangle turns the same way, so none is folded over another.
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].pos);
            let area = (b - a).x * (c - a).y - (b - a).y * (c - a).x;
            assert!(area > -0.01, "{a:?} {b:?} {c:?}: {area}");
        }
    }
}
