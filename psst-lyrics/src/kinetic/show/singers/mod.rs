//! The two virtual singers, for the songs that are theirs: Hatsune Miku and Kasane Teto, as
//! the models of `assets/singers` have them. They dance to what is heard, look at whoever
//! watches and sing the words that are sung.

mod bones;
mod clear;
mod dance;
mod free;
mod hues;
mod model;
mod moves;
mod part;
mod place;
mod voice;

use std::sync::OnceLock;

use glam::{Mat3, Quat, Vec3};

pub use self::{
    bones::Whole,
    dance::Dancer,
    free::{along, freed},
    hues::{before, day, lights, night},
    part::{look, room, share, sung_by, Dance, Steps},
    place::{anew, centred, keeps, settle, tied, Before, Place, Share},
};
use self::voice::sing;
pub use crate::kinetic::voices::Singer as Who;
use super::{encoded, lifted, linear, world::Tones};
use crate::kinetic::film::Film;
use crate::space::{Act, Air, Body, Doll, Engine, Figure, Globals, How, List, Post, Stuff, BONES};
use model::SHAPES;

/// Everybody who dances in a film.
pub fn dancers(film: &Film) -> Vec<&'static Dancer> {
    film.voices.iter().filter_map(|who| who.dancer()).collect()
}

impl Who {
    /// What each can do. The first one to ask waits for it to be read.
    pub fn dancer(self) -> Option<&'static Dancer> {
        static BOTH: [OnceLock<Option<Dancer>>; 2] = [OnceLock::new(), OnceLock::new()];
        BOTH[self as usize]
            .get_or_init(|| {
                let (bones, shapes) = model::skeleton(self as usize)?;
                let moves = moves::Moves::read(self as usize, &bones)?;
                // Teto was modelled drowsy, with a straight mouth: nobody dances like that.
                let (wakes, grins) = if self == Who::Teto { (0.3, 0.6) } else { (0.0, 0.0) };
                Some(Dancer { bones, shapes, moves, wakes, grins, ways: Default::default() })
            })
            .as_ref()
    }

    /// The colours of whatever light is theirs.
    pub fn colors(self) -> [[f32; 3]; 3] {
        match self {
            Who::Miku => [0x1FD8CF, 0x3B6BFF, 0xE0359A],
            Who::Teto => [0xFF2F55, 0x6A3BFF, 0xFF8A2A],
        }
        .map(hex)
    }

    /// How the light of a stage falls on them.
    pub fn light(self, gone: f32, all: f32, glow: f32) -> Light {
        Light { tint: 0.35, rim: if self == Who::Teto { 1.35 } else { 0.95 }, gone, aura: self.colors()[0], glow, all }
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

impl Spot {
    /// Where `at` of somebody who stands here is in the world.
    pub fn over(&self, at: Vec3) -> Vec3 {
        self.foot + Quat::from_rotation_y(self.yaw) * at * self.size
    }

    /// So much of the way over to `to`, 0..1, turning the short way.
    pub fn toward(&self, to: &Spot, k: f32) -> Spot {
        use std::f32::consts::{PI, TAU};
        let turn = (to.yaw - self.yaw + PI).rem_euclid(TAU) - PI;
        Spot { foot: self.foot.lerp(to.foot, k), yaw: self.yaw + turn * k, size: self.size + (to.size - self.size) * k }
    }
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
    /// How much of them is nothing but light in that colour.
    pub all: f32,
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
    let mut doll = Doll { bones: [[[0.0; 4]; 3]; BONES], shapes: [[0.0; 4]; 4], look: [light.gone, light.tint, light.rim, 1.0], aura: [light.aura[0], light.aura[1], light.aura[2], light.glow], paint: [1.0, 1.0, 1.0, light.all] };
    for ((out, rest), (at, turned)) in doll.bones.iter_mut().zip(&dancer.bones.joint).zip(whole.at.iter().zip(&whole.turn)) {
        let own = bones::rows(*at, *turned, *rest);
        for (r, row) in [rows.x_axis, rows.y_axis, rows.z_axis].into_iter().enumerate() {
            for k in 0..4 {
                out[r][k] = row.x * own[0][k] + row.y * own[1][k] + row.z * own[2][k];
            }
            out[r][3] += spot.foot[r];
        }
    }
    // Those that show, in the pairs the shader takes; the strongest where there are too many.
    let mut show: Vec<[f32; 2]> = dancer.shapes.iter().zip(face.shapes).filter_map(|(row, much)| row.filter(|_| much.abs() > 0.004).map(|row| [row as f32, much])).collect();
    show.sort_by(|a, b| b[1].abs().total_cmp(&a[1].abs()));
    for (pair, own) in doll.shapes.as_flattened_mut().chunks_exact_mut(2).zip(&show) {
        pair.copy_from_slice(own);
    }
    let middle = spot.foot + turn * (whole.at[bones::HIPS as usize] + Vec3::Y * 0.02);
    Figure { model: who as usize, doll, size: spot.size, middle, radius: 1.35 * spot.size }
}

/// Where a joint of one of them is in the world.
fn joint(figure: &Figure, dancer: &Dancer, bone: u8) -> Vec3 {
    let (rows, rest) = (&figure.doll.bones[bone as usize], dancer.bones.at(bone).extend(1.0));
    Vec3::from(rows.map(|r| glam::Vec4::from(r).dot(rest)))
}

/// Where the joints of the body of one of them are, as far apart as in somebody of the usual size.
pub fn joints(figure: &Figure) -> Vec<Vec3> {
    let Some(dancer) = Who::ALL[figure.model].dancer() else { return Vec::new() };
    (0..bones::CORE as u8).map(|bone| joint(figure, dancer, bone) / figure.size).collect()
}

/// The parts of one of them as they stand in the world, each from one point to another and so
/// thick: for whoever checks what they hide.
pub fn lumps(figure: &Figure) -> Vec<(Vec3, Vec3, f32)> {
    use bones::*;
    let Some(dancer) = Who::ALL[figure.model].dancer() else { return Vec::new() };
    let at = |bone: u8| joint(figure, dancer, bone);
    let (chest, head) = (at(CHEST), at(HEAD));
    let crown = head + (head - at(NECK)).normalize_or(Vec3::Y) * 0.14 * figure.size;
    let mut out = vec![(at(HIPS), chest, 0.13), (chest, head, 0.1), (crown, crown, 0.13)];
    for s in 0..2 {
        out.extend([(ARM, FORE, 0.045), (FORE, HAND, 0.045), (THIGH, SHIN, 0.075), (SHIN, FOOT, 0.055)].map(|(a, b, r)| (at(a + s), at(b + s), r)));
    }
    // Whatever hangs, joint after joint.
    let hair: Vec<Vec3> = (CORE as u8..dancer.bones.joint.len() as u8).map(at).collect();
    out.extend(hair.windows(2).filter(|w| w[0].distance(w[1]) < 0.3 * figure.size).map(|w| (w[0], w[1], 0.05)));
    out.into_iter().map(|(a, b, r)| (a, b, r * figure.size)).collect()
}

/// What somebody on the way over to another place leaves behind in the air, seen from `eye`: a
/// ribbon of light from every hand and foot and the ends of their hair.
pub fn trail(list: &mut List, kit: &super::kit::Kit, place: &Place, figure: &Figure, t: f32, eye: Vec3) {
    use bones::*;
    let much = place.streaks(t);
    let (Some(over), Some(dancer), true) = (place.came, place.who.dancer(), much > 0.02) else { return };
    let (now, then) = (place.stands(t), place.stands((t - 0.1).max(over.at)));
    let [own, second, _] = place.who.colors();
    // The last joints of the hair are farthest from the head.
    let ends: [u8; 2] = match place.who {
        Who::Miku => [84, 126],
        Who::Teto => [111, 121],
    };
    let told = [(HEAD, 0.2), (CHEST, 0.2), (HIPS, 0.16), (HAND, 0.07), (HAND + 1, 0.07), (SHIN, 0.09), (SHIN + 1, 0.09), (FOOT, 0.06), (FOOT + 1, 0.06), (ends[0], 0.09), (ends[1], 0.09)];
    for (k, (bone, wide)) in told.into_iter().enumerate() {
        let head = joint(figure, dancer, bone.min(dancer.bones.joint.len() as u8 - 1));
        let way = (head - now.foot) - (then.foot - now.foot) - (head - now.foot) * (then.size / now.size);
        let way = way.clamp_length_max(3.2 * now.size);
        let long = way.length();
        if long < 0.12 * now.size {
            continue;
        }
        let x = way / long;
        let y = (eye - head).cross(x).normalize_or(Vec3::Y);
        let place = glam::Mat4::from_cols(way.extend(0.0), (y * wide * now.size).extend(0.0), x.cross(y).extend(0.0), (head - way * 0.5).extend(1.0));
        let b = list.add(kit.quad, How::LIGHT, Body::new(place));
        let color = if k % 3 == 1 { second } else { own };
        b.color = [color[0], color[1], color[2], 0.75 * much];
        b.side = [color[0], color[1], color[2], 0.0];
        b.mat = [Air::Streak as u32 as f32, 1.0, 0.0, 0.4];
        b.fx = [0.0, 0.6, 0.0, 0.0];
    }
}

/// The light one of them stands in, now at `at`: a ring in their colour with a glow inside, and
/// others that spread from it, each since so many beats and so strong. On a page it is `print`.
pub fn limelight(list: &mut List, kit: &super::kit::Kit, place: &Place, at: &Spot, gone: f32, rings: &[(f32, f32)], print: Option<[f32; 3]>) {
    use glam::Mat4;
    let [own, second, _] = place.who.colors();
    let size = at.size;
    let foot = at.foot + Vec3::Y * 0.012 * size;
    let there = 1.0 - gone;
    let mut put = |mesh, how, wide: f32, up: f32, color: [f32; 3], alpha: f32, mat: [f32; 4], hole: f32| {
        // A drum stands upright as it is made, all else faces whoever looks and is laid down.
        let (scale, turn) = if mesh == kit.drum {
            (Vec3::new(wide, 0.05, wide), Quat::IDENTITY)
        } else {
            (Vec3::new(wide, wide, 0.05), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
        };
        let b = list.add(mesh, how, Body::new(Mat4::from_scale_rotation_translation(scale * size, turn, foot + Vec3::Y * up * size)));
        b.color = [color[0], color[1], color[2], alpha];
        b.side = [color[0], color[1], color[2], 0.0];
        b.mat = mat;
        b.fx = [0.0, 0.6, hole, 0.0];
    };
    if let Some(color) = print {
        // Up on letters there is no room for it.
        if at.foot.y > 0.1 {
            return;
        }
        let matte = [Stuff::Matte as u32 as f32, 0.0, 1.0, 0.0];
        put(kit.plate, How::SET, 1.7 * there.max(0.02), 0.0, color, 1.0, matte, 0.0);
        for (since, _) in rings.iter().copied().filter(|(since, hard)| *hard > 0.02 && (0.0..1.0).contains(since)) {
            put(kit.hoop, How::SET, 1.7 + 1.1 * super::motion::out(since), 0.0, color, 1.0, matte, 0.0);
        }
        return;
    }
    if place.floats {
        // Nothing else to stand on: a disc of dark glass with the ring round it.
        put(kit.drum, How::SOLID, 1.16 * there.max(0.02), -0.03, [0.012, 0.012, 0.02], 1.0, [Stuff::Gloss as u32 as f32, 0.0, 0.0, 0.6], 0.0);
    }
    put(kit.hoop, How::SET, 1.2 * there.max(0.02), 0.0, own, 1.0, [Stuff::Glow as u32 as f32, 0.0, 0.0, 1.5], 0.0);
    let air = |air: Air| [air as u32 as f32, 1.0, 0.0, 0.0];
    put(kit.quad, How::LIGHT, 2.6, 0.006, own, 0.34 * there, air(Air::Glow), 0.0);
    for (since, hard) in rings.iter().copied().filter(|(since, hard)| *hard > 0.02 && (0.0..1.0).contains(since)) {
        // Thinner the wider it is.
        put(kit.quad, How::LIGHT, 1.2 + 1.9 * super::motion::out(since), 0.01, second, 0.9 * hard * (1.0 - since) * there, air(Air::Ring), 0.93 + 0.055 * since);
    }
}

/// A colour as a screen has it, as light.
pub fn hex(c: u32) -> [f32; 3] {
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
        figure(who, dancer, &whole, &face, &spot, &who.light(0.0, 0.0, 0.0))
    });
    let mut list = List::default();
    let mut rig = super::world::Rig::new();
    if stage {
        shine(engine, &mut list, who.colors());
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
fn shine(engine: &mut Engine, list: &mut List, [own, blue, pink]: [[f32; 3]; 3]) {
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
