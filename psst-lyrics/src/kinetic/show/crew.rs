//! The band of the house: four robots in worn shells over the same steel frame, made up for
//! this app. They stand about, keep their eyes on whoever looks, and move a little with the
//! beat. That happens in the shader: a corner's `uv.x` says which bone it hangs on, and the
//! joints are at the same places in all of them (`crew` in `space.wgsl`).

use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    sync::OnceLock,
};

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    clay::{v, Clay, Key, Pen},
    motion::{lerp, out, rand, sat},
    world::{luma, mix, mul, Tones},
};
use crate::kinetic::film::Film;
use crate::space::{
    mesh::{self, Mesh, Vertex},
    Act, Body, Camera, Engine, Globals, How, List, MeshId, Post, Stuff,
};

/// Who there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// Hornsworth, the ram whose house it is: a cook's hat between his horns.
    Ram,
    /// Miss Hoo, the owl, who sings: eyes like camera lenses, a string of pearls.
    Owl,
    /// Gertie, the goose who flies: a long scarf, goggles, rather too many teeth.
    Goose,
    /// Old Tusk, the walrus, who should have been mended long ago.
    Walrus,
}

impl Who {
    pub const ALL: [Who; 4] = [Who::Ram, Who::Owl, Who::Goose, Who::Walrus];

    /// How much higher its head sits than the others'.
    fn neck(self) -> f32 {
        if self == Who::Goose { 0.4 } else { 0.0 }
    }

    pub fn called(self) -> &'static str {
        match self {
            Who::Ram => "HORNSWORTH",
            Who::Owl => "MISS HOO",
            Who::Goose => "GERTIE",
            Who::Walrus => "OLD TUSK",
        }
    }
}

/// What each is made of: the shell and its trimmings, what is bone or black, steel, and light.
const SHELL: usize = 0;
const BONE: usize = 1;
const STEEL: usize = 2;
const LIGHT: usize = 3;

/// Bones, as the shader counts them.
const BODY: f32 = 0.0;
const LEFT: f32 = 1.0;
const RIGHT: f32 = 2.0;
const HEAD: f32 = 3.0;
const JAW: f32 = 4.0;
const LIDS: f32 = 5.0;

/// Where the joints are: the neck and the jaw's hinge on the middle line, the left shoulder, and
/// how high and how far forward the eyes sit. The shader has the same.
const SHOULDER: Vec3 = Vec3::new(0.58, 1.74, 0.0);
const EYES: [f32; 2] = [2.6, 0.36];

/// The shell in its own colour, its trimmings, and between the two.
const SKIN: Pen = Pen::new(SHELL, BODY, 1.0);
const TRIM: Pen = Pen::new(SHELL, BODY, 0.0);
const IVORY: Pen = Pen::new(BONE, BODY, 0.0);
const BLACK: Pen = Pen::new(BONE, BODY, 1.0);
const METAL: Pen = Pen::new(STEEL, BODY, 0.0);
const LAMP: Pen = Pen::new(LIGHT, BODY, 0.0);

const PLAIN: Quat = Quat::IDENTITY;

fn arm_of(s: f32) -> f32 {
    if s > 0.0 { LEFT } else { RIGHT }
}

fn rx(d: f32) -> Quat {
    Quat::from_rotation_x(d.to_radians())
}

fn ry(d: f32) -> Quat {
    Quat::from_rotation_y(d.to_radians())
}

fn rz(d: f32) -> Quat {
    Quat::from_rotation_z(d.to_radians())
}

/// A trunk standing on the middle line: how high, how wide, how deep.
fn trunk(c: &mut Clay, pen: Pen, rings: &[[f32; 3]]) {
    let keys: Vec<Key> = rings.iter().map(|[y, x, z]| (v(0.0, *y, 0.0), *x, *z)).collect();
    c.loft(pen, Vec3::Z, 4, 2.15, [0.5, 0.5], &keys, |p| p);
}

/// A head along z: how far forward, how high its middle, how wide and how tall.
fn skull(c: &mut Clay, pen: Pen, round: [f32; 2], rings: &[[f32; 4]], shape: impl Fn(Vec3) -> Vec3) {
    let keys: Vec<Key> = rings.iter().map(|[z, y, x, h]| (v(0.0, *y, *z), *x, *h)).collect();
    c.loft(pen, Vec3::Y, 4, 2.1, round, &keys, shape);
}

/// The steel they all share: a spine, hips, a neck with rings.
fn frame(c: &mut Clay, neck: [f32; 2]) {
    c.limb(METAL, &[(v(0.0, 0.98, 0.0), 0.08), (v(0.0, 1.4, 0.0), 0.08)]);
    c.rod(METAL, 0.075, v(0.0, neck[0], 0.0), v(0.0, neck[1], 0.0));
    let n = ((neck[1] - neck[0]) / 0.07) as i32;
    for i in 0..n {
        let y = neck[0] + 0.05 + i as f32 * 0.07;
        c.hoop(METAL, v(0.0, y, 0.0), rx(90.0), [0.092; 2], [0.022; 2]);
    }
}

/// A leg: thigh and shin in shells, a knee that shows its steel.
fn leg(c: &mut Clay, s: f32, stout: f32, shin: Pen) {
    let x = 0.26 * s;
    c.limb(SKIN, &[(v(x * 0.94, 0.98, 0.0), 0.16 * stout), (v(x, 0.86, 0.01), 0.2 * stout), (v(x * 1.03, 0.71, 0.02), 0.155 * stout)]);
    c.ball(METAL, v(x * 1.04, 0.605, 0.02), Vec3::splat(0.085), PLAIN);
    c.rod(METAL, 0.045, v(x * 1.04, 0.7, 0.02), v(x * 1.04, 0.14, 0.0));
    c.limb(shin, &[(v(x * 1.05, 0.5, 0.01), 0.125 * stout), (v(x * 1.06, 0.38, 0.0), 0.165 * stout), (v(x * 1.06, 0.26, 0.0), 0.125 * stout)]);
}

/// An arm hung from the shoulder: an elbow and a wrist, in shells or without the lower one.
fn arm(c: &mut Clay, s: f32, elbow: Vec3, wrist: Vec3, stout: f32, bare: bool) {
    let bone = arm_of(s);
    let steel = METAL.on(bone);
    let skin = SKIN.on(bone);
    let side = |p: Vec3| v(p.x * s, p.y, p.z);
    let (a, e, w) = (side(SHOULDER), side(elbow), side(wrist));
    c.ball(steel, a, Vec3::splat(0.12), PLAIN);
    c.rod(steel, 0.05, a, e);
    c.ball(steel, e, Vec3::splat(0.08), PLAIN);
    let on = |a: Vec3, b: Vec3, k: f32| a + (b - a) * k;
    c.limb(skin, &[(on(a, e, 0.17), 0.125 * stout), (on(a, e, 0.45), 0.155 * stout), (on(a, e, 0.8), 0.115 * stout)]);
    if bare {
        // Two rods and a piston, a wire that has come loose.
        let across = (w - e).cross(Vec3::Z).normalize_or(Vec3::X) * 0.045;
        c.rod(steel, 0.028, e + across, w + across);
        c.rod(steel, 0.028, e - across, w - across);
        c.rod(steel, 0.045, on(e, w, 0.3) + Vec3::Z * 0.05, on(e, w, 0.65) + Vec3::Z * 0.05);
        c.rod(BLACK.on(bone), 0.012, on(e, w, 0.1) + across * 2.0, on(e, w, 0.9) + across * 2.4 + Vec3::Z * 0.06);
        c.ball(steel, w, Vec3::splat(0.07), PLAIN);
    } else {
        c.rod(steel, 0.04, e, w);
        c.limb(skin, &[(on(e, w, 0.2), 0.11 * stout), (on(e, w, 0.5), 0.15 * stout), (on(e, w, 0.88), 0.105 * stout)]);
    }
}

/// A hand with three fingers and a thumb, hanging half closed.
fn hand(c: &mut Clay, pen: Pen, s: f32, wrist: Vec3, elbow: Vec3, size: f32) {
    let pen = pen.on(arm_of(s));
    let side = |p: Vec3| v(p.x * s, p.y, p.z);
    let (w, e) = (side(wrist), side(elbow));
    let down = (w - e).normalize_or(Vec3::NEG_Y);
    // Its back looks outward.
    let out = (Vec3::X * s - down * down.dot(Vec3::X * s)).normalize_or(Vec3::X);
    let front = out.cross(down) * s;
    let palm = w + down * 0.1 * size;
    let turn = Quat::from_mat3(&glam::Mat3::from_cols(front * s, -down, out));
    // From afar it is a mitten.
    if c.far() {
        c.ball(pen, palm + down * 0.07 * size, v(0.12, 0.19, 0.075) * size, turn);
        return;
    }
    c.ball(pen, palm, v(0.105, 0.115, 0.06) * size, turn);
    for i in 0..3 {
        let f = (i as f32 - 1.0) * 0.066 * size;
        let root = palm + down * 0.075 * size + front * f;
        let bend = root + down * 0.095 * size - out * 0.012 * size;
        let tip = bend + (down * 0.62 - out * 0.62 + front * 0.15) * 0.1 * size;
        c.limb(pen, &[(root, 0.034 * size), (bend, 0.036 * size), (tip, 0.026 * size)]);
    }
    let root = palm + front * 0.085 * size - down * 0.03 * size;
    c.limb(pen, &[(root, 0.036 * size), (root + (front * 0.75 + down * 0.45 - out * 0.3) * 0.09 * size, 0.036 * size), (root + (front * 0.75 + down * 1.35 - out * 0.8) * 0.1 * size, 0.026 * size)]);
}

/// How an eye is made: how far out, how large, how much of it glows, how far the lids are open
/// and how they slant.
struct Eye {
    x: f32,
    r: f32,
    glow: [f32; 2],
    open: f32,
    slant: f32,
    up: f32,
}

/// An eye in its socket, with a lid that can shut.
fn eye(c: &mut Clay, s: f32, e: &Eye) {
    let at = v(e.x * s, EYES[0] + e.up, EYES[1]);
    let r = |k: f32| Vec3::splat(e.r * k);
    let [pupil, iris] = e.glow.map(f32::to_radians);
    c.cap(IVORY.on(HEAD), at, r(1.0), PLAIN, [iris - 0.1, 2.0]);
    c.cap(BLACK.on(HEAD), at, r(1.03), PLAIN, [iris - 0.02, iris + 0.12]);
    c.cap(LAMP.on(HEAD), at, r(1.045), PLAIN, [pupil, iris]);
    c.cap(BLACK.on(HEAD), at, r(1.06), PLAIN, [0.0, pupil + 0.02]);
    // The light it catches.
    c.cap(IVORY.on(HEAD), at, r(1.08), ry(12.0) * rx(-15.0), [0.0, pupil * 0.42]);
    // The socket behind it.
    c.cap(BLACK.on(HEAD), at - Vec3::Z * e.r * 0.3, r(1.2), PLAIN, [0.7, 2.2]);
    // The upper lid lies back over the top; the lower one stays.
    let lid = rz(-e.slant * s) * rx(-90.0 - e.open);
    c.cap(SKIN.on(LIDS), at, r(1.14), lid, [0.0, FRAC_PI_2]);
    c.cap(SKIN.on(HEAD), at, r(1.13), rz(e.slant * 0.4 * s) * rx(90.0 + 52.0), [0.0, FRAC_PI_2]);
}

/// A ring of soft balls: wool, pearls, a pompom's fringe.
#[allow(clippy::too_many_arguments)]
fn string(c: &mut Clay, pen: Pen, mid: Vec3, reach: [f32; 2], n: usize, r: f32, uneven: f32, seed: u32) {
    // From afar half as many do, half as large again.
    let (n, r) = if c.far() { (n.div_ceil(2), r * 1.45) } else { (n, r) };
    for i in 0..n {
        let (s, z) = ((i as f32 + 0.3 * uneven * (rand(seed, i as u32) - 0.5)) / n as f32 * TAU).sin_cos();
        let k = 1.0 + uneven * (rand(seed + 1, i as u32) - 0.5);
        let at = mid + v(s * reach[0], uneven * r * (rand(seed + 2, i as u32) - 0.5), z * reach[1]);
        c.soft(pen, at, r * k);
    }
}

/// Hornsworth, the ram.
fn ram(c: &mut Clay) {
    let head = SKIN.on(HEAD);
    frame(c, [1.9, 2.2]);
    trunk(c, SKIN, &[[1.17, 0.28, 0.22], [1.27, 0.43, 0.35], [1.45, 0.52, 0.42], [1.62, 0.53, 0.42], [1.78, 0.45, 0.35], [1.9, 0.3, 0.25]]);
    trunk(c, SKIN, &[[0.93, 0.3, 0.22], [1.03, 0.36, 0.28], [1.11, 0.31, 0.24]]);
    // His front, with three buttons.
    c.ball(TRIM, v(0.0, 1.5, 0.125), v(0.365, 0.35, 0.335), PLAIN);
    for y in [1.64, 1.49, 1.34] {
        c.ball(BLACK, v(0.0, y, 0.452 - (y - 1.5).abs() * 0.12), v(0.042, 0.042, 0.022), PLAIN);
    }
    for s in [-1.0, 1.0] {
        leg(c, s, 1.0, SKIN);
        string(c, IVORY, v(0.276 * s, 0.25, 0.0), [0.13, 0.13], 9, 0.06, 0.4, 40);
        // Split hooves.
        for t in [-1.0f32, 1.0] {
            let x = 0.276 * s + 0.082 * t;
            c.loft(BLACK, Vec3::Y, 3, 2.6, [0.7, 0.6], &[(v(x, 0.1, -0.12), 0.085, 0.1), (v(x, 0.105, 0.08), 0.095, 0.105), (v(x + 0.01 * t, 0.075, 0.3), 0.07, 0.07)], |p| p);
        }
        let (elbow, wrist) = if s > 0.0 { (v(0.79, 1.3, 0.05), v(0.74, 1.02, 0.34)) } else { (v(0.8, 1.27, -0.02), v(0.86, 0.9, 0.1)) };
        arm(c, s, elbow, wrist, 1.0, false);
        hand(c, SKIN, s, wrist, elbow, 1.15);
        let cuff = v(wrist.x * s, wrist.y, wrist.z) + (v(elbow.x * s, elbow.y, elbow.z) - v(wrist.x * s, wrist.y, wrist.z)) * 0.12;
        string(c, IVORY.on(arm_of(s)), cuff, [0.105, 0.105], 8, 0.055, 0.4, 50);
    }
    // Wool about his neck, a cook's cloth over it.
    string(c, IVORY, v(0.0, 1.87, 0.0), [0.4, 0.33], 17, 0.105, 0.5, 10);
    string(c, IVORY, v(0.0, 1.985, 0.0), [0.29, 0.25], 13, 0.1, 0.5, 20);
    c.loft(TRIM, Vec3::Z, 4, 2.6, [0.2, 0.3], &[(v(0.0, 1.98, 0.3), 0.2, 0.03), (v(0.0, 1.86, 0.43), 0.17, 0.03), (v(0.0, 1.7, 0.485), 0.05, 0.025)], |p| p);
    c.ball(TRIM, v(0.0, 1.985, 0.36), v(0.085, 0.07, 0.07), PLAIN);
    // His head: skull and muzzle in one, flat below where the teeth are.
    let floor = |y: f32| move |p: Vec3| v(p.x, if p.z > -0.05 { p.y.max(y - 0.5 * (0.05 - p.z).max(0.0)) } else { p.y }, p.z);
    skull(
        c,
        head,
        [0.6, 0.55],
        &[[-0.4, 2.55, 0.17, 0.17], [-0.27, 2.57, 0.36, 0.33], [-0.06, 2.57, 0.45, 0.41], [0.12, 2.55, 0.44, 0.39], [0.27, 2.49, 0.355, 0.32], [0.42, 2.4, 0.275, 0.225], [0.58, 2.36, 0.255, 0.18], [0.7, 2.345, 0.22, 0.15]],
        floor(2.25),
    );
    skull(c, SKIN.on(JAW), [0.5, 0.6], &[[-0.04, 2.19, 0.26, 0.1], [0.16, 2.155, 0.275, 0.125], [0.4, 2.14, 0.25, 0.115], [0.6, 2.145, 0.19, 0.09]], |p| v(p.x, p.y.min(2.2), p.z));
    c.teeth(IVORY.on(HEAD), v(0.0, 2.262, 0.2), [0.212, 0.5], 1.25, 12, -0.07, false);
    c.teeth(IVORY.on(JAW), v(0.0, 2.19, 0.18), [0.19, 0.44], 1.25, 11, 0.062, false);
    c.ball(BLACK.on(HEAD), v(0.0, 2.247, 0.27), v(0.2, 0.012, 0.4), PLAIN);
    c.ball(BLACK.on(JAW), v(0.0, 2.2, 0.24), v(0.18, 0.01, 0.36), PLAIN);
    c.ball(BLACK.on(HEAD), v(0.0, 2.2, 0.05), v(0.2, 0.13, 0.13), PLAIN);
    c.ball(BLACK.on(HEAD), v(0.0, 2.44, 0.755), v(0.115, 0.065, 0.065), PLAIN);
    for s in [-1.0, 1.0] {
        eye(c, s, &Eye { x: 0.195, r: 0.125, glow: [15.0, 38.0], open: 34.0, slant: 13.0, up: 0.0 });
        // Brows of wool, low on the inside.
        c.loft(IVORY.on(HEAD), Vec3::Z, 3, 2.0, [0.8, 0.8], &[(v(0.075 * s, 2.735, 0.4), 0.034, 0.03), (v(0.2 * s, 2.79, 0.385), 0.048, 0.035), (v(0.33 * s, 2.805, 0.29), 0.03, 0.028)], |p| p);
        // His ears hang out from under the horns.
        let ear = [(v(0.36 * s, 2.5, 0.06), 0.05, 0.035), (v(0.52 * s, 2.44, 0.1), 0.105, 0.035), (v(0.68 * s, 2.34, 0.15), 0.1, 0.03), (v(0.8 * s, 2.23, 0.18), 0.035, 0.02)];
        c.loft(head, Vec3::Z, 4, 2.0, [0.5, 0.8], &ear, |p| p);
        let inner = ear.map(|(p, a, b)| (p + v(0.0, 0.0, 0.022), a * 0.62, b * 0.7));
        c.loft(TRIM.on(HEAD), Vec3::Z, 4, 2.0, [0.5, 0.8], &inner, |p| p);
        // The horns: up out of the crown, back and out, down, and round to the front again.
        let n = 44;
        let horn: Vec<(Vec3, f32, f32)> = (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                let a = (68.0 + 400.0 * u).to_radians();
                let r = 0.4 * (1.0 - u) + 0.1 * u;
                let x = 0.27 + 0.33 * smooth(u / 0.4) + 0.1 * u;
                let thick = (0.145 * (1.0 - u) + 0.024) * (1.0 + if i % 2 == 0 { 0.07 } else { -0.05 });
                (v((x - 0.6 * r * a.cos()) * s, 2.64 + r * a.sin(), -0.1 + 0.8 * r * a.cos()), thick, thick)
            })
            .collect();
        c.loft(IVORY.on(HEAD).painted(0.22).banded(0.08, 2), Vec3::X, 1, 2.2, [0.0, 0.8], &horn, |p| p);
    }
    // A tuft before the hat, and the hat a little to one side.
    for (i, x) in [-0.17f32, -0.06, 0.06, 0.17].into_iter().enumerate() {
        c.ball(IVORY.on(HEAD), v(x, 2.9 - x.abs() * 0.12, 0.19 - x.abs() * 0.2), Vec3::splat(0.085 + 0.012 * (i % 2) as f32), PLAIN);
    }
    let hat = rz(-11.0) * rx(-5.0);
    c.turned(IVORY.on(HEAD), v(0.015, 2.9, -0.03), hat, &[[0.0, 0.0], [0.205, 0.0], [0.205, 0.0], [0.21, 0.19], [0.21, 0.19]], None);
    c.turned(IVORY.on(HEAD), v(0.015, 2.9, -0.03), hat, &[[0.205, 0.17], [0.29, 0.22], [0.335, 0.31], [0.32, 0.41], [0.22, 0.48], [0.0, 0.5]], Some((11.0, 0.055)));
    c.hoop(TRIM.on(HEAD), v(0.015, 2.9, -0.03) + hat * v(0.0, 0.04, 0.0), hat * rx(90.0), [0.208; 2], [0.014, 0.035]);
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A wing hung like an arm: a flat blade with feathers in rows down its back edge.
fn wing(c: &mut Clay, s: f32, long: f32, wide: f32, out: f32) {
    let bone = arm_of(s);
    c.ball(METAL.on(bone), v(SHOULDER.x * s, SHOULDER.y, SHOULDER.z), Vec3::splat(0.12), PLAIN);
    let at = |k: f32| v((0.62 + out * (k * PI * 0.62).sin()) * s, 1.8 - long * k, -0.02 - 0.1 * k * k);
    // Flat to the side of the body: thin along x, wide along z.
    let keys = [(at(0.0), 0.12, 0.11), (at(0.2), wide * 0.92, 0.095), (at(0.5), wide, 0.075), (at(0.78), wide * 0.72, 0.055), (at(0.95), wide * 0.35, 0.035)];
    c.loft(SKIN.on(bone), Vec3::X * s, 4, 2.1, [0.7, 0.7], &keys, |p| p);
    for (row, (from, n, deep, paint)) in [(0.42f32, 5, 0.36f32, 0.55f32), (0.62, 5, 0.38, 0.85), (0.8, 4, 0.36, 0.55)].into_iter().enumerate() {
        if c.far() {
            continue;
        }
        for i in 0..n {
            let k = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
            let z = -k * wide * (0.8 - 0.16 * row as f32) - 0.03;
            let top = at(from) + v((0.05 - 0.012 * row as f32) * s, 0.0, z);
            let low = at((from + deep * (1.0 - 0.16 * k * k) / long).min(1.12)) + v((0.02 + 0.03 * row as f32) * s, -0.02, z * 1.12 - 0.05);
            let mid = top.lerp(low, 0.55) + v(0.02 * s, 0.0, 0.0);
            c.loft(SKIN.on(bone).painted(paint), Vec3::X * s, 2, 2.0, [0.5, 0.9], &[(top, 0.05, 0.024), (mid, 0.068, 0.024), (low, 0.03, 0.014)], |p| p);
        }
    }
}

/// Miss Hoo, the owl.
fn owl(c: &mut Clay) {
    let body = [[1.02, 0.3, 0.26], [1.14, 0.5, 0.42], [1.36, 0.62, 0.53], [1.58, 0.61, 0.52], [1.77, 0.49, 0.42], [1.9, 0.34, 0.3]];
    let reach = |y: f32| -> [f32; 2] {
        let i = body.iter().rposition(|r| r[0] <= y).unwrap_or(0).min(body.len() - 2);
        let k = ((y - body[i][0]) / (body[i + 1][0] - body[i][0])).clamp(0.0, 1.0);
        [1, 2].map(|j| body[i][j] + (body[i + 1][j] - body[i][j]) * smooth(k))
    };
    frame(c, [1.88, 2.22]);
    trunk(c, SKIN, &body);
    // Feathers down her front, each row over the one below it.
    for row in (0..7).step_by(if c.far() { 2 } else { 1 }) {
        let y = 1.17 + 0.095 * row as f32;
        let [x, z] = reach(y);
        let n = [4, 5, 6, 6, 6, 5, 4][row];
        for i in 0..n {
            let a = (i as f32 + 0.5 - n as f32 * 0.5) * 0.31 * if row % 2 == 0 { 1.0 } else { 1.02 };
            let out = v(a.sin() * z, 0.0, a.cos() * x).normalize();
            let at = v(a.sin() * x, y, a.cos() * z) * 1.0 + out * 0.012;
            let turn = Quat::from_rotation_arc(Vec3::Z, out) * rx(-14.0);
            c.ball(TRIM.painted(if row % 2 == 0 { 0.0 } else { 0.24 }), at, v(0.105, 0.115, 0.035), turn);
        }
    }
    for s in [-1.0f32, 1.0] {
        let x = 0.26 * s;
        c.limb(SKIN.painted(0.8), &[(v(x, 0.98, 0.0), 0.2), (v(x * 1.04, 0.84, 0.01), 0.2), (v(x * 1.06, 0.68, 0.02), 0.11)]);
        c.rod(METAL, 0.045, v(x * 1.06, 0.7, 0.02), v(x * 1.06, 0.12, 0.0));
        for y in [0.24f32, 0.36, 0.48] {
            c.hoop(METAL, v(x * 1.06, y, 0.005), rx(90.0), [0.058; 2], [0.018; 2]);
        }
        // Three toes before, one behind, claws on all of them.
        for (a, long) in [(-30.0f32, 0.3f32), (0.0, 0.34), (30.0, 0.3), (180.0, 0.2)] {
            let d = Quat::from_rotation_y(a.to_radians() + 0.06 * s) * Vec3::Z;
            let root = v(x * 1.06, 0.1, 0.0);
            c.limb(TRIM.painted(0.12), &[(root, 0.062), (root + d * long * 0.55 - Vec3::Y * 0.02, 0.058), (root + d * long - Vec3::Y * 0.045, 0.042)]);
            c.limb(BLACK, &[(root + d * (long + 0.02) - Vec3::Y * 0.035, 0.03), (root + d * (long + 0.1) - Vec3::Y * 0.07, 0.01)]);
        }
        wing(c, s, 0.98, 0.27, 0.13);
    }
    // Pearls.
    string(c, IVORY, v(0.0, 1.93, 0.01), [0.33, 0.31], 20, 0.05, 0.0, 0);
    // Her head: nearly a ball, two dishes on it.
    let head = SKIN.on(HEAD);
    c.loft(head, Vec3::Z, 4, 2.15, [0.55, 0.45], &[(v(0.0, 2.17, -0.05), 0.33, 0.3), (v(0.0, 2.32, -0.05), 0.5, 0.4), (v(0.0, 2.55, -0.05), 0.57, 0.43), (v(0.0, 2.78, -0.05), 0.51, 0.39), (v(0.0, 2.93, -0.05), 0.31, 0.26)], |p| p);
    for s in [-1.0, 1.0] {
        let turn = ry(13.0 * s) * rx(90.0);
        let at = v(0.235 * s, EYES[0], 0.36);
        c.turned(TRIM.on(HEAD), at, turn, &[[0.0, -0.05], [0.13, -0.02], [0.225, 0.035], [0.265, 0.075], [0.265, 0.075], [0.285, 0.05], [0.29, -0.08]], Some((24.0, 0.012)));
        c.hoop(METAL.on(HEAD), at + turn * v(0.0, 0.07, 0.0), turn * rx(90.0), [0.272; 2], [0.018; 2]);
        c.hoop(METAL.on(HEAD), at + turn * v(0.0, 0.035, 0.0), turn * rx(90.0), [0.19; 2], [0.02; 2]);
        eye(c, s, &Eye { x: 0.235, r: 0.16, glow: [17.0, 48.0], open: 44.0, slant: 9.0, up: 0.0 });
        // Tufts that run up from the brow like horns.
        for (k, (lift, paint)) in [(0.0f32, 1.0f32), (-0.035, 0.6)].into_iter().enumerate() {
            let keys = [(v(0.045 * s, 2.72 + lift, 0.39), 0.035, 0.03), (v(0.25 * s, 2.9 + lift, 0.33), 0.075, 0.035), (v(0.45 * s, 3.06 + lift, 0.17), 0.075, 0.035), (v((0.66 - 0.05 * k as f32) * s, 3.28 + lift * 2.0, -0.02), 0.015, 0.012)];
            c.loft(head.painted(paint), Vec3::Z, 4, 2.0, [0.6, 0.6], &keys, |p| p);
        }
        // A blush of rust where the dish meets the cheek.
        c.ball(TRIM.on(HEAD).painted(0.5), v(0.43 * s, 2.3, 0.13), v(0.1, 0.1, 0.06), ry(50.0 * s));
    }
    let beak = IVORY.on(HEAD).painted(0.3);
    c.loft(beak, Vec3::X, 4, 2.0, [0.4, 0.7], &[(v(0.0, 2.56, 0.4), 0.06, 0.055), (v(0.0, 2.48, 0.5), 0.085, 0.085), (v(0.0, 2.36, 0.55), 0.07, 0.07), (v(0.0, 2.24, 0.505), 0.012, 0.012)], |p| p);
    c.loft(beak.on(JAW), Vec3::X, 3, 2.0, [0.4, 0.7], &[(v(0.0, 2.33, 0.36), 0.05, 0.085), (v(0.0, 2.27, 0.44), 0.05, 0.075), (v(0.0, 2.225, 0.47), 0.015, 0.02)], |p| p);
    c.ball(BLACK.on(HEAD), v(0.0, 2.34, 0.4), v(0.07, 0.08, 0.06), PLAIN);
}

/// Gertie, the goose.
fn goose(c: &mut Clay) {
    let up = Who::Goose.neck();
    let head = SKIN.on(HEAD);
    trunk(c, SKIN, &[[1.0, 0.28, 0.27], [1.12, 0.46, 0.43], [1.32, 0.56, 0.5], [1.52, 0.51, 0.44], [1.7, 0.36, 0.31], [1.84, 0.24, 0.21]]);
    c.limb(METAL, &[(v(0.0, 0.98, 0.0), 0.08), (v(0.0, 1.3, 0.0), 0.08)]);
    // A neck in two pieces, its steel bare between them.
    c.limb(SKIN, &[(v(0.0, 1.8, 0.0), 0.2), (v(0.0, 1.96, 0.0), 0.16), (v(0.0, 2.1, 0.0), 0.145)]);
    frame_neck(c, 2.1, 2.36);
    c.limb(head, &[(v(0.0, 2.38, 0.0), 0.14), (v(0.0, 2.55, 0.0), 0.135), (v(0.0, 2.74, 0.02), 0.15)]);
    // Her head, small, and a long flat beak.
    skull(
        c,
        head,
        [0.7, 0.4],
        &[[-0.2, 2.9, 0.12, 0.12], [-0.08, 2.92, 0.215, 0.21], [0.08, 2.94, 0.255, 0.25], [0.22, 2.93, 0.24, 0.23], [0.34, 2.89, 0.19, 0.17], [0.41, 2.87, 0.16, 0.13]],
        |p| p,
    );
    let bill = TRIM.on(HEAD);
    skull(c, bill, [0.3, 0.6], &[[0.36, 2.885, 0.165, 0.1], [0.5, 2.87, 0.155, 0.07], [0.7, 2.85, 0.145, 0.055], [0.88, 2.843, 0.105, 0.042]], |p| v(p.x, p.y.max(2.825), p.z));
    c.ball(bill, v(0.0, 2.955, 0.46), v(0.07, 0.06, 0.07), PLAIN);
    skull(c, TRIM.on(JAW), [0.3, 0.6], &[[0.3, 2.77, 0.125, 0.04], [0.5, 2.76, 0.135, 0.05], [0.7, 2.76, 0.125, 0.045], [0.83, 2.765, 0.085, 0.03]], |p| v(p.x, p.y.min(2.79), p.z));
    c.teeth(IVORY.on(HEAD), v(0.0, 2.832, 0.38), [0.132, 0.5], 1.4, 19, -0.052, true);
    c.teeth(IVORY.on(JAW), v(0.0, 2.785, 0.38), [0.115, 0.44], 1.4, 17, 0.046, true);
    c.ball(BLACK.on(HEAD), v(0.0, 2.825, 0.55), v(0.12, 0.01, 0.32), PLAIN);
    c.ball(BLACK.on(JAW), v(0.0, 2.792, 0.52), v(0.1, 0.008, 0.3), PLAIN);
    c.ball(BLACK.on(HEAD), v(0.0, 2.8, 0.3), v(0.13, 0.07, 0.08), PLAIN);
    for s in [-1.0, 1.0] {
        // Nostrils.
        c.ball(BLACK.on(HEAD), v(0.05 * s, 2.918, 0.62), v(0.016, 0.014, 0.045), rx(8.0));
        eye(c, s, &Eye { x: 0.135, r: 0.1, glow: [17.0, 42.0], open: 40.0, slant: 11.0, up });
        // Goggles pushed up on her head.
        let turn = ry(16.0 * s) * rx(-48.0);
        let at = v(0.115 * s, 3.17, 0.17);
        c.hoop(METAL.on(HEAD), at, turn, [0.1; 2], [0.022, 0.035]);
        c.cap(BLACK.on(HEAD), at - turn * Vec3::Z * 0.035, v(0.095, 0.095, 0.06), turn, [0.0, FRAC_PI_2]);
        c.hoop(TRIM.on(HEAD).painted(0.65), v(0.0, 3.045, 0.0), rz(3.0 * s) * rx(66.0), [0.237, 0.262], [0.014, 0.034]);
        // Legs, webbed feet.
        let x = 0.25 * s;
        c.limb(SKIN, &[(v(x, 0.96, 0.0), 0.18), (v(x * 1.04, 0.82, 0.01), 0.17), (v(x * 1.06, 0.68, 0.02), 0.1)]);
        c.ball(METAL, v(x * 1.06, 0.6, 0.02), Vec3::splat(0.075), PLAIN);
        c.limb(TRIM, &[(v(x * 1.06, 0.52, 0.02), 0.06), (v(x * 1.08, 0.34, 0.0), 0.055), (v(x * 1.08, 0.12, -0.02), 0.065)]);
        c.loft(TRIM.painted(0.1), Vec3::Y, 3, 2.0, [0.5, 0.35], &[(v(x * 1.08, 0.05, -0.1), 0.06, 0.05), (v(x * 1.1, 0.045, 0.12), 0.14, 0.035), (v(x * 1.12, 0.035, 0.36), 0.23, 0.022)], |p| p);
        for a in [-28.0f32, 0.0, 28.0] {
            let d = Quat::from_rotation_y(a.to_radians()) * Vec3::Z;
            let root = v(x * 1.08, 0.075, -0.04);
            c.limb(TRIM, &[(root, 0.045), (root + d * 0.24, 0.04), (root + d * 0.47 - Vec3::Y * 0.025, 0.026)]);
        }
        wing(c, s, 1.02, 0.24, 0.17);
    }
    // Her tail.
    for (a, long) in [(-26.0f32, 0.3f32), (0.0, 0.38), (26.0, 0.3)] {
        let d = Quat::from_rotation_y(a.to_radians()) * Vec3::NEG_Z;
        c.loft(SKIN.painted(0.8), Vec3::Y, 3, 2.0, [0.4, 0.8], &[(v(0.0, 1.2, -0.36) + d * 0.03, 0.1, 0.05), (v(0.0, 1.3, -0.4) + d * long * 0.6, 0.11, 0.035), (v(0.0, 1.42, -0.44) + d * long, 0.03, 0.015)], |p| p);
    }
    // The scarf, twice round and one end hanging.
    let cloth = TRIM.painted(0.0);
    c.hoop(cloth, v(0.0, 1.9, 0.015), rz(4.0) * rx(83.0), [0.215, 0.215], [0.085, 0.07]);
    c.hoop(cloth.painted(0.3), v(0.0, 2.01, 0.01), rz(-6.0) * rx(95.0), [0.19, 0.19], [0.075, 0.06]);
    let end = [(v(0.12, 1.92, 0.24), 0.045, 0.07), (v(0.17, 1.78, 0.39), 0.026, 0.1), (v(0.2, 1.56, 0.51), 0.024, 0.11), (v(0.21, 1.34, 0.565), 0.024, 0.115), (v(0.2, 1.12, 0.56), 0.02, 0.12)];
    c.loft(cloth.banded(0.9, 3), Vec3::X, 6, 3.0, [0.3, 0.2], &end, |p| p);
}

/// Rings of steel up a neck that shows.
fn frame_neck(c: &mut Clay, from: f32, to: f32) {
    c.rod(METAL, 0.07, v(0.0, from - 0.06, 0.0), v(0.0, to + 0.06, 0.0));
    let n = ((to - from) / 0.055) as i32;
    for i in 0..n {
        let y = from + (i as f32 + 0.5) * (to - from) / n as f32;
        c.hoop(METAL, v(0.0, y, 0.0), rx(90.0), [0.085; 2], [0.02; 2]);
    }
}

/// Old Tusk, the walrus.
fn walrus(c: &mut Clay) {
    let head = SKIN.on(HEAD);
    trunk(c, SKIN, &[[0.94, 0.4, 0.36], [1.06, 0.6, 0.52], [1.28, 0.73, 0.64], [1.52, 0.71, 0.61], [1.73, 0.58, 0.5], [1.9, 0.42, 0.37]]);
    // Shorts, and braces that hold them up.
    let shorts = [[0.86f32, 0.36f32, 0.32f32], [0.95, 0.49, 0.43], [1.08, 0.655, 0.57], [1.2, 0.725, 0.632]];
    trunk(c, TRIM, &shorts);
    c.hoop(TRIM.painted(0.5), v(0.0, 1.22, 0.0), rx(90.0), [0.72, 0.625], [0.03, 0.045]);
    for s in [-1.0, 1.0] {
        let strap = [(v(0.27 * s, 1.2, 0.6), 0.014, 0.055), (v(0.28 * s, 1.4, 0.62), 0.014, 0.055), (v(0.27 * s, 1.6, 0.54), 0.014, 0.055), (v(0.25 * s, 1.78, 0.42), 0.014, 0.055), (v(0.22 * s, 1.92, 0.26), 0.014, 0.05)];
        c.loft(TRIM.painted(0.15), Vec3::X, 3, 4.0, [0.2, 0.2], &strap, |p| p);
        c.ball(IVORY, v(0.27 * s, 1.24, 0.632), v(0.04, 0.04, 0.02), rx(-6.0));
    }
    // Rolls of a neck there is not much of.
    c.hoop(SKIN, v(0.0, 1.97, 0.0), rx(90.0), [0.33, 0.29], [0.11, 0.085]);
    c.hoop(SKIN.painted(0.9), v(0.0, 2.1, 0.0), rx(90.0), [0.3, 0.27], [0.1, 0.075]);
    skull(
        c,
        head,
        [0.6, 0.6],
        &[[-0.4, 2.51, 0.18, 0.18], [-0.26, 2.52, 0.4, 0.36], [-0.03, 2.53, 0.51, 0.44], [0.16, 2.51, 0.49, 0.4], [0.3, 2.43, 0.39, 0.3], [0.41, 2.365, 0.3, 0.21]],
        |p| p,
    );
    // Whisker pads, a nose, tusks from under them.
    for s in [-1.0, 1.0] {
        c.ball(TRIM.on(HEAD).painted(0.55), v(0.15 * s, 2.35, 0.47), v(0.205, 0.165, 0.185), ry(14.0 * s));
        for (i, (dx, dy)) in [(0.06f32, 0.05f32), (0.13, 0.02), (0.05, -0.03), (0.13, -0.05), (0.19, -0.01)].into_iter().enumerate() {
            let root = v((0.12 + dx) * s, 2.35 + dy, 0.645 - dx * 0.42);
            c.ball(BLACK.on(HEAD), root, Vec3::splat(0.014), PLAIN);
            let far = root + v((0.2 + dx * 0.8) * s, -0.1 - 0.03 * i as f32 + dy, 0.07);
            c.limb(METAL.on(HEAD), &[(root, 0.0075), (root.lerp(far, 0.5) + Vec3::Y * 0.03, 0.006), (far, 0.0035)]);
        }
        let long = if s > 0.0 { 1.0 } else { 0.72 };
        let tusk = [(v(0.145 * s, 2.3, 0.5), 0.066), (v(0.165 * s, 2.3 - 0.24 * long, 0.58), 0.06), (v(0.18 * s, 2.3 - 0.48 * long, 0.6), 0.046), (v(0.17 * s, 2.3 - 0.7 * long, 0.56), if long < 1.0 { 0.034 } else { 0.014 })];
        c.limb(IVORY.on(HEAD).painted(0.06), &tusk);
        // Heavy brows.
        c.loft(IVORY.on(HEAD), Vec3::Z, 3, 2.0, [0.8, 0.8], &[(v(0.09 * s, 2.74, 0.41), 0.045, 0.04), (v(0.24 * s, 2.77, 0.375), 0.06, 0.045), (v(0.4 * s, 2.69, 0.25), 0.035, 0.03)], |p| p);
        // Legs that are hardly seen, flippers for feet.
        let x = 0.3 * s;
        c.limb(SKIN, &[(v(x, 0.86, 0.0), 0.2), (v(x * 1.03, 0.66, 0.01), 0.21), (v(x * 1.05, 0.44, 0.0), 0.17)]);
        c.rod(METAL, 0.05, v(x * 1.05, 0.5, 0.0), v(x * 1.05, 0.12, 0.0));
        c.loft(SKIN.painted(0.9), Vec3::Y, 3, 2.2, [0.6, 0.4], &[(v(x * 1.05, 0.12, -0.12), 0.13, 0.11), (v(x * 1.12, 0.1, 0.1), 0.2, 0.09), (v(x * 1.2, 0.055, 0.36), 0.25, 0.05)], |p| p);
        for t in [-0.13f32, 0.0, 0.13] {
            c.limb(BLACK, &[(v(x * 1.2 + t, 0.07, 0.42), 0.02), (v(x * 1.2 + t * 1.15, 0.05, 0.5), 0.012)]);
        }
    }
    c.ball(BLACK.on(HEAD), v(0.0, 2.495, 0.6), v(0.115, 0.075, 0.065), PLAIN);
    skull(c, SKIN.on(JAW), [0.4, 0.6], &[[0.02, 2.13, 0.22, 0.09], [0.22, 2.11, 0.22, 0.095], [0.42, 2.125, 0.15, 0.075]], |p| v(p.x, p.y.min(2.175), p.z));
    c.teeth(IVORY.on(JAW), v(0.0, 2.165, 0.12), [0.15, 0.36], 0.75, 5, 0.055, false);
    c.ball(BLACK.on(HEAD), v(0.0, 2.2, 0.2), v(0.21, 0.05, 0.26), PLAIN);
    // One good eye; in place of the other a hole with something small alight in it.
    let good = Eye { x: 0.225, r: 0.115, glow: [16.0, 40.0], open: 27.0, slant: -8.0, up: 0.0 };
    eye(c, 1.0, &good);
    let at = v(-good.x, EYES[0], EYES[1]);
    c.ball(BLACK.on(HEAD), at + Vec3::Z * 0.055, v(0.115, 0.105, 0.075), ry(-14.0));
    c.hoop(METAL.on(HEAD), at + v(-0.012, 0.0, 0.105), ry(-22.0), [0.105, 0.095], [0.014, 0.014]);
    c.ball(LAMP.on(HEAD), at + v(-0.02, 0.0, 0.13), Vec3::splat(0.022), PLAIN);
    c.rod(METAL.on(HEAD), 0.008, at + v(0.02, 0.05, 0.1), at + v(-0.05, -0.12, 0.17));
    // An arm in its shell, and one without.
    let (elbow, wrist) = (v(0.93, 1.3, 0.06), v(0.92, 0.95, 0.2));
    arm(c, 1.0, elbow, wrist, 1.25, false);
    let flat = [(v(0.92, 0.95, 0.2), 0.11, 0.075), (v(0.92, 0.8, 0.27), 0.15, 0.06), (v(0.9, 0.64, 0.33), 0.1, 0.035)];
    c.loft(SKIN.on(LEFT), Vec3::X, 4, 2.2, [0.5, 0.7], &flat, |p| p);
    let (elbow, wrist) = (v(0.93, 1.3, 0.02), v(0.98, 0.93, 0.14));
    arm(c, -1.0, elbow, wrist, 1.2, true);
    hand(c, METAL, -1.0, wrist, elbow, 1.1);
    // The hat he was given on some birthday.
    let hat = rz(17.0) * rx(-7.0);
    let foot = v(-0.12, 2.9, -0.03);
    c.turned(TRIM.on(HEAD), foot, hat, &[[0.0, 0.0], [0.19, 0.0], [0.19, 0.0], [0.0, 0.5]], None);
    for k in [0.18f32, 0.42, 0.66] {
        c.hoop(IVORY.on(HEAD), foot + hat * v(0.0, 0.5 * k, 0.0), hat * rx(90.0), [0.19 * (1.0 - k) + 0.004; 2], [0.008, 0.016]);
    }
    c.ball(IVORY.on(HEAD), foot + hat * v(0.0, 0.51, 0.0), Vec3::splat(0.06), PLAIN);
}

/// How far each cut of them may stray from the round. They are looked at in the dark: some more
/// than strays elsewhere will do.
const CUTS: [f32; 5] = [0.0018, 0.0045, 0.0115, 0.03, 0.08];
const DARK: f32 = 0.36;

/// One cut of one of them: its meshes by what they are made of.
fn model(who: Who, strays: f32) -> Vec<Mesh> {
    let mut c = Clay::new(4, strays);
    match who {
        Who::Ram => ram(&mut c),
        Who::Owl => owl(&mut c),
        Who::Goose => goose(&mut c),
        Who::Walrus => walrus(&mut c),
    }
    c.done()
}

/// What hangs and lies about in their house. All of it has its origin where it is hung or
/// stands, and its second colour outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// A lamp one high, its wire up to the origin; the inside of its shade is the first colour.
    Lamp,
    /// A paper hat one high.
    Hat,
    /// A flag one high, seen from both sides.
    Flag,
    /// A length of curtain one wide and one high about the origin, its folds toward +z.
    Drape,
    /// The hands of a clock, one long.
    Hour,
    Minute,
}

impl Item {
    const ALL: [Item; 6] = [Item::Lamp, Item::Hat, Item::Flag, Item::Drape, Item::Hour, Item::Minute];

    /// How far its cuts stray.
    fn cuts(self) -> &'static [f32] {
        match self {
            Item::Lamp => &[0.0015, 0.009],
            // Dozens of them stand on the tables.
            Item::Hat => &[0.005, 0.03],
            _ => &[0.002],
        }
    }

    fn model(self, strays: f32) -> Mesh {
        let (inside, outside) = (Pen::new(0, BODY, 0.0), Pen::new(0, BODY, 1.0));
        let turned = |points: &[[f32; 2]], pens: &[(Pen, usize)], more: &dyn Fn(&mut Clay)| {
            let mut c = Clay::new(1, strays);
            let mut from = 0;
            for (pen, n) in pens {
                c.turned(*pen, Vec3::ZERO, PLAIN, &points[from..from + n], None);
                from += n;
            }
            more(&mut c);
            c.done().remove(0)
        };
        let flat = |ring: &[[f32; 2]], depth: f32| {
            let body = mesh::Body { depth, bevel: 0.0, tolerance: 0.004 };
            mesh::extrude(vec![ring.iter().map(|p| Vec2::from(*p)).collect()], body).unwrap_or_else(mesh::quad)
        };
        match self {
            Item::Lamp => turned(
                &[[0.31, -1.0], [0.3, -0.965], [0.2, -0.87], [0.07, -0.81], [0.055, -0.76], [0.0, -0.75], [0.0, -0.83], [0.06, -0.835], [0.185, -0.885], [0.285, -0.97], [0.31, -1.0]],
                &[(outside, 6), (inside, 5)],
                &|c| {
                    c.rod(outside, 0.0065, v(0.0, 0.0, 0.0), v(0.0, -0.77, 0.0));
                    c.ball(inside, v(0.0, -0.915, 0.0), Vec3::splat(0.065), PLAIN);
                },
            ),
            Item::Hat => turned(&[[0.36, 0.0], [0.345, 0.0], [0.345, 0.0], [0.004, 0.93]], &[(outside, 4)], &|c| {
                for k in [0.2f32, 0.45, 0.7] {
                    c.hoop(inside, v(0.0, 0.93 * k, 0.0), rx(90.0), [0.345 * (1.0 - k) + 0.006; 2], [0.012, 0.03]);
                }
                c.ball(inside, v(0.0, 0.95, 0.0), Vec3::splat(0.075), PLAIN);
            }),
            Item::Flag => {
                let mut flag = flat(&[[-0.44, 0.0], [0.0, -1.0], [0.44, 0.0]], 0.0);
                let n = flag.vertices.len() as u32;
                let back: Vec<Vertex> = flag.vertices.iter().map(|p| Vertex { normal: [p.normal[0], p.normal[1], -p.normal[2], p.normal[3]], ..*p }).collect();
                let turned: Vec<u32> = flag.indices.as_chunks::<3>().0.iter().flat_map(|t| [t[0] + n, t[2] + n, t[1] + n]).collect();
                flag.vertices.extend(back);
                flag.indices.extend(turned);
                flag
            }
            Item::Drape => {
                // Folds of cloth: round where they stand out, sharp where they meet.
                let (folds, fine) = (5, 9);
                let n = folds * fine;
                let mut out = Mesh::default();
                for i in 0..=n {
                    let a = i as f32 / fine as f32 * PI;
                    let (s, c) = a.sin_cos();
                    let up = s.abs().powf(0.75);
                    let across = Vec3::new(-c * s.signum() * 1.1, 0.0, 0.35 + 0.65 * up).normalize_or(Vec3::Z) * 127.0;
                    let x = i as f32 / n as f32 - 0.5;
                    for (row, y) in [-0.5f32, 0.5].into_iter().enumerate() {
                        // It hangs wider at its foot than where it is gathered.
                        out.vertices.push(Vertex {
                            pos: [x, y, up * if row == 0 { 1.0 } else { 0.6 }],
                            normal: [across.x as i8, 0, across.z as i8, ((1.0 - up) * 127.0) as i8],
                            uv: [0.0, 0.0],
                        });
                    }
                }
                for i in 0..n as u32 {
                    let a = i * 2;
                    out.indices.extend([a, a + 2, a + 3, a, a + 3, a + 1]);
                }
                out
            }
            Item::Hour => flat(&[[-0.055, -0.16], [0.055, -0.16], [0.05, 0.62], [0.13, 0.62], [0.0, 1.0], [-0.13, 0.62], [-0.05, 0.62]], 1.0),
            Item::Minute => flat(&[[-0.04, -0.2], [0.04, -0.2], [0.022, 1.0], [-0.022, 1.0]], 1.0),
        }
    }
}

struct Models {
    /// Each of the band in every cut, by what it is made of.
    band: [Vec<Vec<Mesh>>; 4],
    items: Vec<Vec<Mesh>>,
}

/// All of it, modelled once. It takes a moment: see that it happens off the interface's thread.
fn models() -> &'static Models {
    static MODELS: OnceLock<Models> = OnceLock::new();
    MODELS.get_or_init(|| {
        let started = std::time::Instant::now();
        let all = std::thread::scope(|scope| {
            let band = Who::ALL.map(|who| scope.spawn(move || CUTS.map(|strays| model(who, strays)).into()));
            let items = Item::ALL.iter().map(|i| i.cuts().iter().map(|strays| i.model(*strays)).collect()).collect();
            Models { band: band.map(|t| t.join().unwrap_or_default()), items }
        });
        log::info!("Dynamic Lyrics: the band of the house built in {:.0} ms", started.elapsed().as_secs_f32() * 1e3);
        all
    })
}

/// Has the band modelled if a film plays in their house, and the dances of whoever sings it
/// read and tried in the order they are danced in, on whatever thread this is.
pub fn wake(film: &Film) {
    let dancers = super::singers::dancers(film);
    if !dancers.is_empty() {
        super::singers::Steps::of(film, &film.music, 0.0, &dancers);
    }
    if film.theme.is_some() {
        models();
    }
}

/// The band and what is about them as the graphics card knows it.
#[derive(Clone, Copy, Debug)]
pub struct Crew {
    meshes: [[MeshId; 4]; 4],
    pub lamp: MeshId,
    pub hat: MeshId,
    pub flag: MeshId,
    pub drape: MeshId,
    /// The short one and the long one.
    pub hands: [MeshId; 2],
}

impl Crew {
    pub fn new(engine: &mut Engine) -> Self {
        let models = models();
        let meshes = [0, 1, 2, 3].map(|who| {
            [0, 1, 2, 3].map(|of| {
                let cuts: Vec<(&Mesh, f32)> = models.band[who].iter().zip(CUTS).filter_map(|(m, strays)| Some((m.get(of)?, strays * DARK))).collect();
                engine.add_cuts(&cuts)
            })
        });
        let mut item = |i: Item| {
            let cuts: Vec<(&Mesh, f32)> = models.items[i as usize].iter().zip(i.cuts().iter().copied()).collect();
            engine.add_cuts(&cuts)
        };
        Self {
            meshes,
            lamp: item(Item::Lamp),
            hat: item(Item::Hat),
            flag: item(Item::Flag),
            drape: item(Item::Drape),
            hands: [item(Item::Hour), item(Item::Minute)],
        }
    }

    /// What one of its meshes is called, for whoever checks the staging.
    pub fn name(&self, id: MeshId) -> Option<&'static str> {
        let items = [(self.lamp, "lamp"), (self.hat, "hat"), (self.flag, "flag"), (self.drape, "curtain"), (self.hands[0], "hand"), (self.hands[1], "hand")];
        items.into_iter().find(|i| i.0 == id).map(|i| i.1).or_else(|| self.meshes.iter().flatten().any(|m| *m == id).then_some("robot"))
    }

    /// The box one of its meshes hides things behind, all four of a robot the same one.
    pub fn bounds(&self, id: MeshId) -> Option<(Vec3, Vec3)> {
        Some(match self.name(id)? {
            "robot" => (v(-0.8, 0.0, -0.5), v(0.8, 3.1, 0.55)),
            "lamp" => (v(-0.31, -1.0, -0.31), v(0.31, -0.75, 0.31)),
            "hat" => (v(-0.35, 0.0, -0.35), v(0.35, 1.0, 0.35)),
            "flag" => (v(-0.44, -1.0, -0.01), v(0.44, 0.0, 0.01)),
            "curtain" => (v(-0.5, -0.5, 0.0), v(0.5, 0.5, 1.0)),
            _ => (v(-0.13, -0.2, -1.0), v(0.13, 1.0, 0.0)),
        })
    }

    /// Puts one of them down: its feet at `foot`, `size` times as large as it was made, turned
    /// `yaw` to the left.
    #[allow(clippy::too_many_arguments)]
    pub fn stand(&self, list: &mut List, who: Who, foot: Vec3, yaw: f32, size: f32, paint: &Paint, seed: f32) {
        self.put(list, who, Mat4::from_scale_rotation_translation(Vec3::splat(size), Quat::from_rotation_y(yaw), foot), paint, seed, 1.0);
    }

    /// The same, turned any way: for one that is seen only in part.
    #[allow(clippy::too_many_arguments)]
    pub fn bust(&self, list: &mut List, who: Who, foot: Vec3, turn: Quat, size: f32, paint: &Paint, seed: f32) {
        self.put(list, who, Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, foot), paint, seed, 1.0);
    }

    /// One of them at the lens, `since` it went for it.
    pub fn pounce(&self, list: &mut List, who: Who, camera: &Camera, since: f32, paint: &Paint) {
        const BIG: f32 = 2.6;
        let [right, up, fwd] = camera.axes();
        // From down the hall to where its face is all there is to see.
        let far = lerp(12.0, BIG * (0.62 / camera.spread.max(0.2)).max(1.18), out(sat(since / 0.2)));
        let tick = (since * 34.0).max(0.0) as u32;
        let shaken = |k: u32| (rand(tick, k) - 0.5) * 0.17;
        let foot = camera.eye + fwd * far + right * shaken(1) + up * (shaken(2) - (2.36 + who.neck()) * BIG);
        let m = Mat4::from_cols((right * BIG).extend(0.0), (up * BIG).extend(0.0), (-fwd * BIG).extend(0.0), foot.extend(1.0)) * Mat4::from_rotation_z(shaken(3) * 0.4);
        let paint = Paint { keep: paint.keep.max(0.34), glow: paint.glow * 1.5, ..*paint };
        self.put(list, who, m, &paint, 0.37, 2.0);
    }

    /// `act`: 1 for one that goes about its business, 2 for one that does not.
    #[allow(clippy::too_many_arguments)]
    fn put(&self, list: &mut List, who: Who, m: Mat4, paint: &Paint, seed: f32, act: f32) {
        let k = Who::ALL.iter().position(|w| *w == who).unwrap_or(0);
        for (of, mesh) in self.meshes[k].into_iter().enumerate() {
            let mut b = Body::new(m);
            let [color, side] = paint.of(who, of);
            b.color = [color[0], color[1], color[2], 1.0];
            b.side = [side[0], side[1], side[2], 0.0];
            b.mat = match of {
                SHELL => [Stuff::Worn as u32 as f32, 0.1, 1.0 + paint.keep, 0.0],
                BONE => [Stuff::Gloss as u32 as f32, 0.42, 1.0 + paint.keep * 1.6, 0.0],
                STEEL => [Stuff::Metal as u32 as f32, 0.7, 1.2, 0.0],
                _ => [Stuff::Glow as u32 as f32, 0.0, 0.0, paint.glow],
            };
            b.fx[1] = if of == LIGHT { 0.5 } else { 0.0 };
            b.fx[3] = seed;
            b.act = [Act::Crew as u32 as f32, seed, act, who.neck()];
            list.push(mesh, if of == LIGHT { How::SET } else { How::SOLID }, b);
        }
    }
}

/// The colours the band is painted in.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    /// What their eyes burn in, and how brightly.
    pub eyes: [f32; 3],
    pub glow: f32,
    /// The colours of the song their shells and trimmings lean to.
    pub lean: [[f32; 3]; 2],
    /// How much of their own colour stays where no light falls.
    pub keep: f32,
}

impl Paint {
    pub fn new(t: &Tones) -> Self {
        let bright = |c: [f32; 3]| mul(c, 1.0 / c[0].max(c[1]).max(c[2]).max(0.05));
        Self { eyes: mix(bright(t.pop), [1.0, 0.86, 0.6], 0.25), glow: 3.0, lean: [t.pop2, t.pop], keep: 0.08 }
    }

    /// The two colours of one of them, of one material.
    fn of(&self, who: Who, of: usize) -> [[f32; 3]; 2] {
        // Felt and paint that were bright once: linear.
        let (shell, trim) = match who {
            Who::Ram => ([0.17, 0.052, 0.034], [0.42, 0.25, 0.105]),
            Who::Owl => ([0.05, 0.035, 0.1], [0.36, 0.3, 0.33]),
            Who::Goose => ([0.3, 0.31, 0.3], [0.5, 0.17, 0.03]),
            Who::Walrus => ([0.05, 0.085, 0.098], [0.33, 0.05, 0.045]),
        };
        // Like the song's, as bright as they are.
        let like = |c: [f32; 3], to: [f32; 3], k: f32| mix(c, mul(to, luma(c) / luma(to).max(0.04)).map(|v| v.min(0.8)), k);
        match of {
            SHELL => [like(trim, self.lean[1], 0.3), like(shell, self.lean[0], 0.25)],
            BONE => [[0.62, 0.56, 0.44], [0.012, 0.01, 0.012]],
            STEEL => [[0.46, 0.45, 0.43], [0.2, 0.19, 0.18]],
            _ => [self.eyes, self.eyes],
        }
    }
}

/// The four of them in a row, or one alone, for a look at them: in plain light, or as the house
/// is at night.
pub fn lineup(engine: &mut Engine, who: Option<usize>, night: bool) -> (List, Globals, Post) {
    let crew = Crew::new(engine);
    let tones = Tones { pop: [1.0, 0.36, 0.08], pop2: [0.32, 0.12, 0.72], deco: [0.1, 0.5, 0.5], air: [0.1, 0.08, 0.3], ink: [0.9; 3], ground: [0.02; 3] };
    let mut list = List::default();
    let mut paint = Paint::new(&tones);
    if !night {
        paint.keep = 0.0;
        paint.glow = 1.2;
    }
    for (k, one) in Who::ALL.into_iter().enumerate().filter(|(k, _)| who.is_none_or(|w| w == *k)) {
        let x = if who.is_some() { 0.0 } else { (k as f32 - 1.5) * 2.5 };
        crew.stand(&mut list, one, Vec3::new(x, 0.0, 0.0), 0.0, 1.0, &paint, 0.13 + 0.21 * k as f32);
    }
    list.seal();
    let mut rig = super::world::Rig::new();
    let g = &mut rig.globals;
    if night {
        g.light = [-0.35, 0.8, 0.5, 1.0];
        g.key = [0.9, 0.62, 0.36, 0.006];
        g.high = [0.02, 0.018, 0.035, 0.0];
        g.low = [0.012, 0.01, 0.018, 0.0];
        g.rim = [0.32, 0.12, 0.72, 0.8];
        g.sky_low = [0.006, 0.005, 0.012, 3.0];
        g.sky_high = [0.002, 0.002, 0.004, 0.0];
        g.ground_a = [0.02, 0.02, 0.022, 0.0];
        g.ground = [0.0, 0.3, 0.0, 1.0];
    } else {
        g.light = [-0.45, 0.75, 0.62, 1.0];
        g.key = [1.6, 1.55, 1.5, 0.006];
        g.high = [0.6, 0.6, 0.62, 0.0];
        g.low = [0.3, 0.28, 0.26, 0.0];
        g.rim = [1.0, 1.0, 1.0, 0.15];
        g.sky_low = [0.42, 0.42, 0.43, 3.0];
        g.sky_high = [0.3, 0.3, 0.31, 0.0];
        g.ground_a = [0.4, 0.4, 0.4, 0.0];
    }
    let l = Vec3::new(g.light[0], g.light[1], g.light[2]).normalize();
    g.light[..3].copy_from_slice(&l.to_array());
    (list, rig.globals, rig.post)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// How high the tallest of them stands, and how far it reaches to each side of its middle.
    const TALL: f32 = 3.5;
    const WIDE: f32 = 1.15;

    impl Crew {
        /// Meshes that are only numbers.
        pub fn numbered(from: u32) -> Self {
            let item = |i: u32| MeshId(from + 16 + i);
            Self {
                meshes: [0, 1, 2, 3].map(|w| [0, 1, 2, 3].map(|of| MeshId(from + w * 4 + of))),
                lamp: item(0),
                hat: item(1),
                flag: item(2),
                drape: item(3),
                hands: [item(4), item(5)],
            }
        }
    }

    #[test]
    fn everyone_is_whole() {
        for (who, cuts) in Who::ALL.iter().zip(&models().band) {
            let mut before = usize::MAX;
            for (k, cut) in cuts.iter().enumerate() {
                assert_eq!(cut.len(), 4);
                let triangles: usize = cut.iter().map(|m| m.indices.len() / 3).sum();
                println!("{who:?} cut {k}: {triangles} triangles, {:?}", cut.iter().map(|m| m.indices.len() / 3).collect::<Vec<_>>());
                assert!(triangles < before, "{who:?} is no coarser in cut {k}");
                assert!(triangles < [42_000, 20_000, 11_000, 8_000, 4_000][k], "{who:?} cut {k} has {triangles}");
                before = triangles;
                for (of, mesh) in cut.iter().enumerate() {
                    assert!(!mesh.indices.is_empty(), "{who:?} has nothing of {of}");
                    let (lo, hi) = mesh.bounds();
                    assert!(lo.is_finite() && hi.is_finite());
                    // On its feet, and within what it is said to take.
                    assert!(lo.y > -0.03 && hi.y < TALL, "{who:?} {of} reaches from {lo} to {hi}");
                    assert!(lo.x > -WIDE && hi.x < WIDE, "{who:?} {of} reaches from {lo} to {hi}");
                    for v in &mesh.vertices {
                        assert!((0.0..=5.0).contains(&v.uv[0]) && v.uv[0].fract() == 0.0, "{who:?}: a bone called {}", v.uv[0]);
                        assert!((0.0..=1.0).contains(&v.uv[1]));
                    }
                }
            }
        }
    }

    #[test]
    fn what_lies_about_is_whole() {
        let crew = Crew::numbered(0);
        let ids = [crew.lamp, crew.hat, crew.flag, crew.drape, crew.hands[0], crew.hands[1]];
        for ((item, cuts), id) in Item::ALL.iter().zip(&models().items).zip(ids) {
            assert_eq!(cuts.len(), item.cuts().len());
            let (a, b) = crew.bounds(id).unwrap();
            for mesh in cuts {
                println!("{item:?}: {} triangles", mesh.indices.len() / 3);
                assert!(!mesh.indices.is_empty() && mesh.indices.len() < 4500, "{item:?} has {} corners", mesh.indices.len());
                let (lo, hi) = mesh.bounds();
                // The wire of a lamp hides nothing.
                assert!(lo.cmpge(a - 0.03).all() && hi.min(v(9.0, if *item == Item::Lamp { -0.75 } else { 9.0 }, 9.0)).cmple(b + 0.03).all(), "{item:?} reaches from {lo} to {hi}");
            }
        }
    }

    /// The joints are where the shader turns them.
    #[test]
    fn the_shader_has_the_same_joints() {
        let source = include_str!("../../shaders/space.wgsl");
        for said in [
            format!("const SHOULDER: vec2<f32> = vec2<f32>({:?}, {:?});", SHOULDER.x, SHOULDER.y),
            format!("const EYES: vec2<f32> = vec2<f32>({:?}, {:?});", EYES[0], EYES[1]),
        ] {
            assert!(source.contains(&said), "the shader does not say {said}");
        }
        for (bone, name) in [(LEFT, "LEFT"), (RIGHT, "RIGHT"), (HEAD, "HEAD"), (JAW, "JAW"), (LIDS, "LIDS")] {
            assert!(source.contains(&format!("const {name}: f32 = {bone:?};")), "the shader counts {name} differently");
        }
    }
}
