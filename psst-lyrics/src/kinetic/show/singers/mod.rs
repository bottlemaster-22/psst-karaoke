//! The two virtual singers, for the songs that are theirs: Hatsune Miku and Kasane Teto, as
//! the models of `assets/singers` have them. They dance to what is heard, look at whoever
//! watches and sing the words that are sung.

mod bones;
mod dance;
mod loose;
mod model;

use std::sync::OnceLock;

use glam::{Mat3, Quat, Vec3};

pub use dance::Dancer;
pub use loose::Whole;

use crate::space::{Doll, Engine, Figure, Globals, List, Post, BONES};
use model::SHAPES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Miku,
    Teto,
}

impl Who {
    pub const ALL: [Who; 2] = [Who::Miku, Who::Teto];

    /// What each can do. The first one to ask waits for it to be read.
    pub fn dancer(self) -> Option<&'static Dancer> {
        static BOTH: [OnceLock<Option<Dancer>>; 2] = [OnceLock::new(), OnceLock::new()];
        BOTH[self as usize]
            .get_or_init(|| {
                let (bones, rows) = model::skeleton(self as usize)?;
                Some(Dancer::new(bones, rows))
            })
            .as_ref()
    }
}

/// The shapes a face takes, as [`SHAPES`] has them.
pub mod shape {
    pub const A: usize = 0;
    pub const I: usize = 1;
    pub const U: usize = 2;
    pub const E: usize = 3;
    pub const O: usize = 4;
    pub const BLINK: usize = 5;
    pub const LAUGH: usize = 6;
    /// The left eye's, and the next one is the right one's.
    pub const WINK: usize = 7;
    pub const GRIN: usize = 9;
    pub const SMILE: usize = 10;
    pub const BROWS_UP: usize = 11;
    pub const BROWS_GLAD: usize = 12;
    pub const BROWS_SAD: usize = 13;
    pub const BROWS_CROSS: usize = 14;
    pub const WIDE: usize = 15;
    pub const SPARKLE: usize = 16;
    pub const DROWSY: usize = 17;
    pub const SHOUT: usize = 18;
}

/// How a face is at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    /// Where the eyes look: to her left, and up, −1..1.
    pub gaze: [f32; 2],
    /// How much of each shape.
    pub shapes: [f32; SHAPES.len()],
}

impl Face {
    pub const CALM: Face = Face { gaze: [0.0; 2], shapes: [0.0; SHAPES.len()] };
}

/// Where one of them stands.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub foot: Vec3,
    /// Turned to the left, in radians.
    pub yaw: f32,
    pub size: f32,
}

/// How the stage falls on them.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// How much they take on the colours of the light, and how bright the light behind them is.
    pub tint: f32,
    pub rim: f32,
    /// How much of them is not there, and the colour they come and go in.
    pub gone: f32,
    pub aura: [f32; 3],
    /// How much they glow by themselves on the beat.
    pub glow: f32,
}

/// Has what draws them made, off to the side.
pub fn call(engine: &mut Engine, who: &[Who]) {
    let which: Vec<usize> = who.iter().map(|w| *w as usize).collect();
    engine.call_dolls(&which, model::load);
}

/// One of them, posed, where `spot` is.
pub fn figure(who: Who, dancer: &Dancer, whole: &Whole, face: &Face, spot: &Spot, light: &Light) -> Figure {
    let turn = Mat3::from_quat(Quat::from_rotation_y(spot.yaw)) * spot.size;
    let rows = turn.transpose();
    let mut doll = Doll { bones: [[[0.0; 4]; 3]; BONES], shapes: [[0.0; 4]; 4], look: [light.gone, light.tint, light.rim, 1.0], aura: [light.aura[0], light.aura[1], light.aura[2], light.glow], paint: [1.0, 1.0, 1.0, 0.0] };
    for ((out, rest), (at, turned)) in doll.bones.iter_mut().zip(&dancer.bones.joint).zip(whole.at.iter().zip(&whole.turn)) {
        let own = bones::rows(*at, *turned, *rest);
        for (r, row) in [rows.x_axis, rows.y_axis, rows.z_axis].into_iter().enumerate() {
            for k in 0..4 {
                out[r][k] = row.x * own[0][k] + row.y * own[1][k] + row.z * own[2][k];
            }
            out[r][3] += spot.foot[r];
        }
    }
    // Those that show, in the pairs the shader takes.
    let mut free = doll.shapes.as_flattened_mut().chunks_exact_mut(2);
    for (row, much) in dancer.shapes.iter().zip(face.shapes) {
        if let (Some(row), true) = (row, much.abs() > 0.004) {
            let Some(pair) = free.next() else { break };
            pair.copy_from_slice(&[*row as f32, much]);
        }
    }
    let middle = spot.foot + turn * (whole.at[bones::HIPS as usize] + Vec3::Y * 0.02);
    Figure { model: who as usize, doll, size: spot.size, middle, radius: 1.35 * spot.size }
}

/// A colour as a screen has it, as light.
fn hex(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| {
        let x = (c >> s & 255) as f32 / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// One of them by herself in plain stage light, to judge her: as she was modelled when `beat`
/// is below 0, dancing `number` of the dances otherwise. Below −1 it is one face after another.
pub fn alone(engine: &mut Engine, who: usize, beat: f32, number: usize, stage: bool) -> (List, Vec<Figure>, Globals, Post) {
    let who = Who::ALL[who.min(1)];
    call(engine, &[who]);
    engine.has_dolls(true);
    let colors = match who {
        Who::Miku => [0x1FD8CF, 0x3B6BFF, 0xE0359A],
        Who::Teto => [0xFF2F55, 0x6A3BFF, 0xFF8A2A],
    };
    let figures = who.dancer().map(|dancer| {
        let (whole, face) = if beat < 0.0 {
            let mut face = Face::CALM;
            if let Some(one) = face.shapes.get_mut((-beat - 2.0).max(-1.0) as usize).filter(|_| beat <= -2.0) {
                *one = 1.0;
            }
            (Whole::rest(&dancer.bones), face)
        } else {
            dancer.show(number, beat)
        };
        let spot = Spot { foot: Vec3::ZERO, yaw: 0.0, size: 1.0 };
        figure(who, dancer, &whole, &face, &spot, &Light { tint: 0.35, rim: if who == Who::Teto { 1.35 } else { 0.95 }, gone: 0.0, aura: hex(colors[0]), glow: 0.0 })
    });
    let mut list = List::default();
    let mut rig = super::world::Rig::new();
    if stage {
        lights(engine, &mut list, colors.map(hex));
    }
    list.seal();
    let g = &mut rig.globals;
    g.light = [-0.42, 0.72, 0.62, 1.0];
    g.key = [1.25, 1.2, 1.3, 0.005];
    g.high = [0.3, 0.22, 0.62, 0.0];
    g.low = [0.16, 0.1, 0.3, 0.0];
    g.rim = [0.35, 0.55, 1.0, 0.7];
    g.sky_low = [0.2, 0.06, 0.3, 3.0];
    g.sky_high = [0.03, 0.02, 0.11, 0.0];
    g.ground = [0.0, 0.35, 0.0, 1.0];
    g.ground_a = [0.05, 0.035, 0.1, 0.0];
    let l = Vec3::new(g.light[0], g.light[1], g.light[2]).normalize();
    g.light[..3].copy_from_slice(&l.to_array());
    if stage {
        g.key = [1.1, 1.05, 1.15, 0.005];
        g.high = [0.16, 0.12, 0.42, 0.0];
        g.low = [0.12, 0.05, 0.16, 0.0];
        g.sky_low = [0.035, 0.012, 0.085, 3.0];
        g.sky_high = [0.006, 0.004, 0.02, 4.0];
        g.fog = [0.02, 9.0, 0.6, 0.0];
        g.ground = [0.0, 0.75, 7.0, 0.9];
        g.ground_a = [0.012, 0.01, 0.03, 0.02];
        g.dust = [1.0, 0.03, 0.8, 9.0];
        g.dust_col = [0.9, 0.6, 0.4, 0.35];
        rig.post.bloom = [0.85, 1.0, 0.25, 0.0];
    }
    (list, figures.into_iter().collect(), rig.globals, rig.post)
}

/// A few lamps behind whoever is looked at alone.
fn lights(engine: &mut Engine, list: &mut List, [own, blue, pink]: [[f32; 3]; 3]) {
    use crate::space::{Act, Air, Body, How, Stuff};
    use glam::Mat4;
    let kit = super::kit::Kit::new(engine);
    let mut put = |mesh, how, at: Vec3, turn: Quat, size: Vec3, color: [f32; 3], alpha: f32, mat: [f32; 4], act: [f32; 4]| {
        let b = list.add(mesh, how, Body::new(Mat4::from_scale_rotation_translation(size, turn, at)));
        b.color = [color[0], color[1], color[2], alpha];
        b.side = [color[0], color[1], color[2], 0.0];
        b.mat = mat;
        b.act = act;
        b.fx[1] = 0.6;
    };
    let glow = |much: f32| [Stuff::Glow as u32 as f32, 0.0, 0.0, much];
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (r, color, much) in [(1.15, own, 2.2), (1.9, blue, 1.5), (2.7, pink, 1.1)] {
        put(kit.hoop, How::SET, Vec3::Y * 0.012, flat, Vec3::new(r * 2.0, r * 2.0, 0.09), color, 1.0, glow(much), [0.0; 4]);
    }
    for k in 0..44 {
        let at = (k as f32 + 0.5) / 44.0 * 2.0 - 1.0;
        let angle = at * 1.9;
        let high = 3.4 - 1.5 * at.abs();
        let p = Vec3::new(5.6 * angle.sin(), high * 0.5, 1.2 - 5.6 * angle.cos());
        put(kit.cube, How::SET, p, Quat::from_rotation_y(-angle), Vec3::new(0.14, high, 0.1), if k % 5 == 2 { own } else if k % 2 == 0 { blue } else { pink }, 1.0, glow(0.9), [Act::Bar as u32 as f32, k as f32, 0.6, 0.0]);
    }
    for k in 0..6 {
        let x = (k as f32 - 2.5) * 1.7;
        let head = Vec3::new(x, 5.2, -3.4);
        put(kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(1.5, 7.5, 1.4), [own, blue, pink][k % 3], 0.3, [Air::Beam as u32 as f32, 1.0, 0.0, 0.0], [Act::Sweep as u32 as f32, k as f32 * 0.9, 0.5, 0.9]);
    }
    put(kit.quad, How::LIGHT, Vec3::new(0.0, 1.6, -3.6), Quat::IDENTITY, Vec3::new(9.0, 6.0, 1.0), blue, 0.16, [Air::Glow as u32 as f32, 1.0, 0.0, 0.0], [0.0; 4]);
}
