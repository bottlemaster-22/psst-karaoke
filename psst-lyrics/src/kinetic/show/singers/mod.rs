//! Two singers of our own for the songs that virtual singers sing: Nixie and Ohm. They dance
//! to what is heard, look at whoever watches and sing the words that are sung.

mod bones;
mod dance;
mod sculpt;
mod wardrobe;

use glam::{Mat3, Quat, Vec3};
use std::sync::OnceLock;

pub use bones::{Posed, Skeleton, Stance};

use crate::space::{mesh::Mesh, Doll, Engine, Figure, Globals, List, MeshId, Post};
use bones::{BONES, HALO};
use wardrobe as wear;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Nixie,
    Ohm,
}

impl Who {
    pub const ALL: [Who; 2] = [Who::Nixie, Who::Ohm];
}

/// How far each cut of them may stray from the round, in metres.
const CUTS: [f32; 5] = [sculpt::FINE, 0.0018, 0.0048, 0.013, 0.034];
/// They are seen moving: a cut does from a little closer than it would for a thing at rest.
const LOOSE: f32 = 0.6;

struct Models {
    cuts: [Vec<Mesh>; 2],
    bones: [Skeleton; 2],
}

/// Both of them, modelled once. See that it happens off the interface's thread.
fn models() -> &'static Models {
    static MODELS: OnceLock<Models> = OnceLock::new();
    MODELS.get_or_init(|| {
        let started = std::time::Instant::now();
        let cuts = std::thread::scope(|scope| {
            let jobs = Who::ALL.map(|who| CUTS.map(|strays| scope.spawn(move || wear::model(who, strays))));
            jobs.map(|cuts| cuts.into_iter().map(|j| j.join().unwrap_or_default()).collect())
        });
        log::info!("Dynamic Lyrics: the singers modelled in {:.0} ms", started.elapsed().as_secs_f32() * 1e3);
        Models { cuts, bones: Who::ALL.map(|who| Skeleton::new(wear::trails(who))) }
    })
}

/// How a face is at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    /// Where the eyes look: to the figure's left, and up, −1..1.
    pub gaze: [f32; 2],
    /// How open each eye is.
    pub open: [f32; 2],
    /// How open the mouth is, how wide, how round, and how much it smiles.
    pub mouth: [f32; 4],
    /// The brows: up on the left, up on the right, cross; and the lower lids up.
    pub brows: [f32; 4],
}

impl Face {
    pub const CALM: Face = Face { gaze: [0.0, 0.0], open: [1.0; 2], mouth: [0.0, 0.42, 0.0, 0.55], brows: [0.0; 4] };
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
    /// How much of them is not there.
    pub gone: f32,
}

const SKIN: f32 = 1.0;
const HAIR: f32 = 2.0;
const FACE: f32 = 3.0;
const SHINY: f32 = 4.0;
const LAMP: f32 = 5.0;
const METER: f32 = 6.0;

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

/// An ink: what sort of thing it is, its colour, its shade.
fn ink(sort: f32, color: u32, shade: u32) -> [[f32; 4]; 4] {
    let (c, s) = (hex(color), hex(shade));
    [[c[0], c[1], c[2], sort], [s[0], s[1], s[2], 0.0], [c[0], c[1], c[2], 2.0], [0.0, 1.0, 0.0, 0.1]]
}

/// Lit by itself.
fn lamp(sort: f32, color: u32, glow: f32) -> [[f32; 4]; 4] {
    let mut i = ink(sort, color, color);
    i[1][3] = glow;
    i[3][1] = 0.0;
    i
}

/// Another colour from `from` on along the piece, over `soft` of it.
fn turning(mut i: [[f32; 4]; 4], color: u32, from: f32, soft: f32, glow: f32) -> [[f32; 4]; 4] {
    let c = hex(color);
    i[2] = [c[0], c[1], c[2], from];
    i[3][3] = soft;
    i[1][3] = glow;
    i
}

fn gloss(mut i: [[f32; 4]; 4], much: f32) -> [[f32; 4]; 4] {
    i[3][0] = much;
    i
}

fn inks(who: Who) -> [[[f32; 4]; 4]; 16] {
    let mut all = [ink(0.0, 0x808080, 0x404040); 16];
    let mut put = |i: u8, with: [[f32; 4]; 4]| all[i as usize] = with;
    match who {
        Who::Nixie | Who::Ohm => {
            put(wear::SKIN, ink(SKIN, 0xFCE0CE, 0xDE9F92));
            put(wear::FACE, ink(FACE, 0xFCE0CE, 0xDE9F92));
            put(wear::HAIR, gloss(turning(ink(HAIR, 0xF5EADC, 0xB29CC2), 0xFF9A32, 0.7, 0.3, 0.5), 0.75));
            put(wear::COAT, gloss(ink(0.0, 0x4B52D6, 0x2A2A80), 0.2));
            put(wear::LINING, ink(0.0, 0xFF8436, 0xB8431F));
            put(wear::SHIRT, ink(0.0, 0x2D2B3C, 0x171624));
            put(wear::LEGS, ink(0.0, 0xE6E0EA, 0x9A91C4));
            put(wear::SHOE, gloss(ink(0.0, 0x4B52D6, 0x2A2A80), 0.2));
            put(wear::SOLE, ink(0.0, 0xE6E0EA, 0x9A91C4));
            put(wear::GLOW, lamp(LAMP, 0xFFA23C, 1.7));
            let mut cloth = turning(ink(0.0, 0xFF9331, 0xC04A26), 0xFFE27A, 0.72, 11.0, 0.9);
            cloth[3][2] = 1.0;
            put(wear::CLOTH, cloth);
            put(wear::TRIM, ink(0.0, 0x24243A, 0x131320));
            put(wear::METER, lamp(METER, 0xFFA23C, 1.9));
            put(wear::METAL, gloss(ink(SHINY, 0xC9CCDA, 0x6A6C86), 0.8));
            put(wear::GLOVE, ink(0.0, 0x24243A, 0x131320));
        }
    }
    all
}

/// What of a face stays as it is.
fn features(who: Who) -> [[f32; 4]; 12] {
    let mut f = [[0.0; 4]; 12];
    let four = |c: u32, w: f32| {
        let c = hex(c);
        [c[0], c[1], c[2], w]
    };
    let chin = 1.447;
    match who {
        Who::Nixie | Who::Ohm => {
            f[1] = four(0x9A3A12, 0.0);
            f[2] = four(0xFFB03A, 0.0);
            f[3] = four(0x43283A, 0.4);
            f[7] = [0.0352, chin + 0.1005, 0.0195, 0.93];
            f[8] = [chin + 0.0415, chin + 0.0715, 1.0, 0.1];
            f[9] = four(0xFFA23C, 1.6);
            f[10] = four(0xF29A8E, chin + 0.129);
        }
    }
    let halo = Vec3::new(0.0, 1.6, -0.15);
    f[11] = [halo.x, halo.y, halo.z, 0.055];
    f
}

/// The singers as the graphics card knows them.
#[derive(Clone, Copy, Debug)]
pub struct Singers {
    meshes: [MeshId; 2],
}

impl Singers {
    pub fn new(engine: &mut Engine) -> Self {
        let models = models();
        let meshes = [0, 1].map(|who| {
            let cuts: Vec<(&Mesh, f32)> = models.cuts[who].iter().zip(CUTS).map(|(m, strays)| (m, if strays <= sculpt::FINE { 0.0 } else { strays * LOOSE })).collect();
            engine.add_cuts(&cuts)
        });
        engine.call_dolls();
        Self { meshes }
    }

    pub fn bones(who: Who) -> &'static Skeleton {
        &models().bones[who as usize]
    }

    /// One of them, posed, where `spot` is.
    pub fn figure(&self, who: Who, posed: &Posed, face: &Face, spot: &Spot, light: &Light) -> Figure {
        let bones = Self::bones(who);
        let turn = Mat3::from_quat(Quat::from_rotation_y(spot.yaw)) * spot.size;
        let mut doll = Doll { bones: [[[0.0; 4]; 3]; BONES], inks: inks(who), face: features(who) };
        let rows = turn.transpose();
        for (i, out) in doll.bones.iter_mut().enumerate() {
            let own = posed.rows(bones, i);
            for (r, row) in [rows.x_axis, rows.y_axis, rows.z_axis].into_iter().enumerate() {
                for k in 0..4 {
                    out[r][k] = row.x * own[0][k] + row.y * own[1][k] + row.z * own[2][k];
                }
                out[r][3] += spot.foot[r];
            }
        }
        doll.face[0] = [light.gone, light.tint, light.rim, 1.0];
        doll.face[4] = [face.gaze[0], face.gaze[1], face.open[0], face.open[1]];
        doll.face[5] = face.mouth;
        doll.face[6] = face.brows;
        let middle = spot.foot + turn * (posed.at[0] + Vec3::Y * 0.02);
        Figure { mesh: self.meshes[who as usize], doll, middle, radius: 1.35 * spot.size }
    }
}

/// One of them by herself in plain stage light, to judge her: as she was modelled when `beat`
/// is below 0, dancing `number` of the dances otherwise.
pub fn alone(engine: &mut Engine, who: usize, beat: f32, number: usize, stage: bool) -> (List, Vec<Figure>, Globals, Post) {
    let singers = Singers::new(engine);
    engine.has_dolls(true);
    let who = Who::ALL[who.min(1)];
    let bones = Singers::bones(who);
    let (posed, face) = if beat < 0.0 { (Posed::rest(bones), Face::CALM) } else { dance::show(bones, number, beat) };
    let spot = Spot { foot: Vec3::ZERO, yaw: 0.0, size: 1.0 };
    let figure = singers.figure(who, &posed, &face, &spot, &Light { tint: 0.35, rim: 0.9, gone: 0.0 });
    let mut list = List::default();
    let mut rig = super::world::Rig::new();
    if stage {
        lights(engine, &mut list);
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
    let _ = HALO;
    (list, vec![figure], rig.globals, rig.post)
}

/// A few lamps behind whoever is looked at alone.
fn lights(engine: &mut Engine, list: &mut List) {
    use crate::space::{Act, Air, Body, How, Stuff};
    use glam::Mat4;
    let kit = super::kit::Kit::new(engine);
    let (amber, blue, pink) = (hex(0xFF8A2A), hex(0x3B48FF), hex(0xE0359A));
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
    for (r, color, much) in [(1.15, amber, 2.2), (1.9, blue, 1.5), (2.7, pink, 1.1)] {
        put(kit.hoop, How::SET, Vec3::Y * 0.012, flat, Vec3::new(r * 2.0, r * 2.0, 0.09), color, 1.0, glow(much), [0.0; 4]);
    }
    for k in 0..44 {
        let at = (k as f32 + 0.5) / 44.0 * 2.0 - 1.0;
        let angle = at * 1.9;
        let high = 3.4 - 1.5 * at.abs();
        let p = Vec3::new(5.6 * angle.sin(), high * 0.5, 1.2 - 5.6 * angle.cos());
        put(kit.cube, How::SET, p, Quat::from_rotation_y(-angle), Vec3::new(0.14, high, 0.1), if k % 5 == 2 { amber } else if k % 2 == 0 { blue } else { pink }, 1.0, glow(0.9), [Act::Bar as u32 as f32, k as f32, 0.6, 0.0]);
    }
    for k in 0..6 {
        let x = (k as f32 - 2.5) * 1.7;
        let head = Vec3::new(x, 5.2, -3.4);
        put(kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(1.5, 7.5, 1.4), [amber, blue, pink][k % 3], 0.3, [Air::Beam as u32 as f32, 1.0, 0.0, 0.0], [Act::Sweep as u32 as f32, k as f32 * 0.9, 0.5, 0.9]);
    }
    put(kit.quad, How::LIGHT, Vec3::new(0.0, 1.6, -3.6), Quat::IDENTITY, Vec3::new(9.0, 6.0, 1.0), blue, 0.16, [Air::Glow as u32 as f32, 1.0, 0.0, 0.0], [0.0; 4]);
}
