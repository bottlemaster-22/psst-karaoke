//! How our singers are made: heads, hands and hair, and what each of them wears. Everything is
//! modelled as it is when nothing is asked of the skeleton, arms half way down.

use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

use super::{
    bones::*,
    sculpt::{read, v, Hang, Key, Sculpt, Spot, Tube},
    Who,
};
use crate::{
    kinetic::show::motion::{lerp, sat, smooth},
    space::mesh::Mesh,
};

// The inks a figure is drawn in; what colour each is, is up to whoever wears it.
pub const SKIN: u8 = 0;
pub const FACE: u8 = 1;
pub const HAIR: u8 = 2;
pub const COAT: u8 = 3;
pub const LINING: u8 = 4;
pub const SHIRT: u8 = 5;
pub const LEGS: u8 = 6;
pub const SHOE: u8 = 7;
pub const SOLE: u8 = 8;
pub const GLOW: u8 = 9;
pub const CLOTH: u8 = 10;
pub const TRIM: u8 = 11;
pub const METER: u8 = 12;
pub const METAL: u8 = 13;
pub const GLOVE: u8 = 14;

/// Where the chin is, and how far above it things are.
const CHIN: f32 = 1.447;
/// The head from the chin up: how far it reaches to the side, ahead and back, and where its
/// middle is.
const SKULL: [[f32; 5]; 13] = [
    [0.0, 0.0105, 0.0795, 0.0605, 0.07],
    [0.006, 0.0215, 0.0862, 0.04, 0.062],
    [0.018, 0.0355, 0.0888, 0.012, 0.047],
    [0.036, 0.0505, 0.0896, -0.02, 0.03],
    [0.058, 0.0622, 0.09, -0.049, 0.014],
    [0.082, 0.0702, 0.0896, -0.071, 0.003],
    [0.106, 0.0752, 0.0874, -0.086, -0.004],
    [0.132, 0.0778, 0.0872, -0.095, -0.006],
    [0.16, 0.0768, 0.083, -0.097, -0.007],
    [0.188, 0.069, 0.0685, -0.088, -0.008],
    [0.212, 0.0522, 0.0465, -0.066, -0.009],
    [0.228, 0.0285, 0.02, -0.037, -0.009],
    [0.2345, 0.004, -0.005, -0.013, -0.009],
];

/// A place on the head, or `out` off it: `up` above the chin, `az` round from the front toward
/// the left, in radians.
fn on_skull(up: f32, az: f32, out: f32) -> Vec3 {
    let [_, wide, front, back, mid] = read(&SKULL, up);
    let (s, c) = az.sin_cos();
    let bend = |x: f32| x.signum() * x.abs().powf(0.9);
    let deep = if c > 0.0 { front - mid } else { mid - back };
    let off = v(bend(s) * wide, 0.0, bend(c) * deep);
    // Off the crown is up as much as out.
    let over = sat((up - 0.17) / 0.06);
    let way = v(s, over * 1.4, c).normalize();
    v(0.0, CHIN + up, mid) + off + way * out
}

/// Where hair falls that hangs about the head: below the cheeks it goes straight down.
fn about_head(up: f32, az: f32, out: f32) -> Vec3 {
    let mut p = on_skull(up.max(0.1), az, out);
    p.y += (up - 0.1).min(0.0);
    p
}

fn head_middle() -> Vec3 {
    v(0.0, CHIN + 0.125, -0.006)
}

// ------------------------------------------------------------------------------ what hangs on what

/// By height, from the hips to the head.
fn trunk(p: Vec3) -> Hang {
    let up = |from: f32, to: f32| smooth((p.y - from) / (to - from));
    let (a, b, c, d) = (up(0.99, 1.09), up(1.11, 1.23), up(1.372, 1.42), up(1.452, 1.495));
    Hang::of(&[(HIPS, 1.0 - a), (SPINE, a - b), (CHEST, b - c), (NECK, c - d), (HEAD, d)])
}

/// The same for what lies over the shoulders and goes with them.
fn over_shoulders(p: Vec3) -> Hang {
    let i = u8::from(p.x < 0.0);
    let k = smooth((p.x.abs() - 0.045) / 0.115) * smooth((p.y - 1.19) / 0.15);
    let arm = smooth((p.x.abs() - 0.135) / 0.06) * smooth((p.y - 1.2) / 0.12) * 0.45;
    trunk(p).toward(Hang::of(&[(CLAV + i, 1.0 - arm), (ARM + i, arm)]), k * 0.85)
}

/// How far down an arm something is, from the shoulder.
fn down_arm(side: usize, p: Vec3) -> f32 {
    let [along, ..] = arm_axes(side);
    let s = sign(side);
    (p - v(0.15 * s, 1.352, -0.008)).dot(along)
}

fn arm(side: usize, p: Vec3) -> Hang {
    let i = side as u8;
    let d = down_arm(side, p);
    let up = |from: f32, to: f32| smooth((d - from) / (to - from));
    let (elbow, wrist) = (ARM_LONG[0], ARM_LONG[0] + ARM_LONG[1]);
    let (a, b, c, e) = (up(-0.055, 0.06), up(elbow - 0.05, elbow + 0.05), up(elbow + 0.06, wrist - 0.05), up(wrist - 0.012, wrist + 0.012));
    Hang::of(&[(CLAV + i, 1.0 - a), (ARM + i, a - b), (FORE + i, b - c), (TWIST + i, c - e), (HAND + i, e)])
}

fn leg(side: usize, p: Vec3) -> Hang {
    let i = side as u8;
    let down = |from: f32, to: f32| smooth((from - p.y) / (from - to));
    let (a, b) = (down(0.965, 0.82), down(0.615, 0.385));
    Hang::of(&[(HIPS, 1.0 - a), (THIGH + i, a - b), (SHIN + i, b)])
}

fn foot(side: usize, p: Vec3) -> Hang {
    let i = side as u8;
    Hang::over(FOOT + i, TOE + i, smooth((p.z - 0.07) / 0.06))
}

/// Along a length of cloth.
fn along_trail(which: usize, t: f32) -> Hang {
    let f = t * LINKS as f32;
    let j = f.round().clamp(1.0, LINKS as f32 - 1.0);
    let k = smooth((f - j + 0.4) / 0.8);
    Hang::over(trail(which, j as usize - 1), trail(which, j as usize), k)
}

/// Hair: its root stays on the head, its end comes after.
fn hair(az: f32, t: f32) -> Hang {
    let loose = smooth((t - 0.12) / 0.8) * 0.9;
    let (s, c) = az.sin_cos();
    let left = sat(s) * sat(1.3 - c.abs());
    let right = sat(-s) * sat(1.3 - c.abs());
    Hang::on(HEAD).toward(Hang::of(&[(LOCK, left), (LOCK + 1, right), (LOCK + 2, sat(c) * 0.8), (LOCK + 3, sat(-c))]), loose)
}

// ------------------------------------------------------------------------------ the parts they share

/// A head without hair: the face is drawn on it by the shader.
fn head(c: &mut Sculpt) {
    let rows = c.steps(26).max(8);
    let around = c.sides(0.078, 14).next_multiple_of(2);
    let on = Hang::on(HEAD);
    let spot = |at: Vec3, up: f32| Spot { at, hang: on, ink: FACE, t: sat(up / 0.235), deep: 0.0 };
    let rings: Vec<Vec<Spot>> = (0..=rows)
        .map(|i| {
            // Closer together toward the chin, where it turns fast.
            let k = i as f32 / rows as f32;
            let up = 0.2325 * (0.35 * k * k + 0.65 * k);
            (0..around)
                .map(|j| {
                    let az = j as f32 / around as f32 * TAU;
                    let mut p = on_skull(up, az, 0.0);
                    if p.z > 0.05 {
                        // The nose.
                        let from = up - 0.0725;
                        let y = from / if from > 0.0 { 0.017 } else { 0.0055 };
                        p.z += 0.0098 * (-(p.x / 0.0062).powi(2) - y * y).exp();
                    }
                    spot(p, up)
                })
                .collect()
        })
        .collect();
    let from = c.count();
    c.sheet(&rings, true, [Some(spot(v(0.0, CHIN - 0.0012, 0.069), 0.0)), Some(spot(v(0.0, CHIN + 0.235, -0.009), 0.235))]);
    // Light falls on a face as on something simpler, or every hollow would throw a shadow.
    let middle = v(0.0, CHIN + 0.104, -0.012);
    c.face(from, |p, n| {
        let q = p - middle;
        let round = (q / v(0.078 * 0.078, 0.122 * 0.122, 0.095 * 0.095)).normalize();
        n.lerp(round, 0.86 * smooth((p.y - CHIN - 0.001) / 0.012))
    });
    for side in 0..2 {
        let s = sign(side);
        let at = v(0.0775 * s, CHIN + 0.104, -0.006);
        let turn = Quat::from_rotation_y(-0.35 * s) * Quat::from_rotation_x(-0.18);
        c.ball(SKIN, at, v(0.007, 0.0205, 0.0125), turn, on);
        c.ball(SKIN, at + v(0.004 * s, 0.002, -0.002), v(0.0065, 0.0165, 0.009), turn, on);
    }
    let neck: [Key; 5] = [(v(0.0, 1.33, -0.022), 0.05, 0.045), (v(0.0, 1.375, -0.018), 0.037, 0.036), (v(0.0, 1.415, -0.013), 0.0315, 0.0325), (v(0.0, 1.45, -0.009), 0.031, 0.034), (v(0.0, 1.49, -0.008), 0.034, 0.036)];
    c.tube(&Tube { deep: &|p, _| smooth((p.y - 1.405) / 0.03) * 0.75, ..Tube::new(SKIN, &neck, &|p, _| trunk(p)) });
}

/// A hand with its fingers straight, from the wrist on.
fn hand(c: &mut Sculpt, side: usize, palm_ink: u8, finger_ink: u8, tip_ink: u8) {
    let i = side as u8;
    let bones = Skeleton::new([still(CHEST), still(CHEST)]);
    let [along, palm, thumb] = arm_axes(side);
    let at = |bone: u8| bones.joint[bone as usize];
    let wrist = at(HAND + i);
    let p = |d: f32, across: f32, up: f32| wrist + along * d + thumb * across - palm * up;
    let front = move |_: Vec3| thumb;
    let body: [Key; 5] = [(p(-0.03, 0.0, 0.0), 0.0165, 0.0195), (p(0.0, 0.0005, 0.0), 0.0145, 0.02), (p(0.03, 0.001, 0.001), 0.0135, 0.0275), (p(0.064, 0.0, 0.002), 0.0125, 0.034), (p(0.088, 0.0, 0.001), 0.0095, 0.033)];
    c.tube(&Tube { front: &front, square: 2.5, steps: 3, round: [0.0, 0.5], ..Tube::new(palm_ink, &body, &|m, _| arm(side, m)) });
    for which in 0..5 {
        let (near, far) = (finger(side, which, 0), finger(side, which, 1));
        let (a, b) = (at(near), at(far));
        let (r, long) = [(0.0098, 0.03), (0.0083, 0.037), (0.0086, 0.042), (0.0082, 0.038), (0.0071, 0.03)][which];
        let way = (b - a).normalize();
        let end = b + way * long;
        // Within the palm at its root.
        let root = a - way * if which == 0 { 0.016 } else { 0.012 };
        let keys: [Key; 5] = [(root, r * 1.05, r * 1.08), (a, r, r * 1.05), (b, r * 0.94, r), (b.lerp(end, 0.55), r * 0.84, r * 0.9), (end, r * 0.62, r * 0.68)];
        let far_from = a.distance(b);
        let hang = move |m: Vec3, _: f32| {
            let d = (m - a).dot(way);
            let k = smooth((d - far_from + 0.007) / 0.014);
            let j = smooth((d + 0.009) / 0.016);
            Hang::of(&[(HAND + i, 1.0 - j), (near, j - k), (far, k)])
        };
        c.tube(&Tube { front: &front, steps: 2, round: [0.0, 0.9], ..Tube::new(finger_ink, &keys, &hang) });
        if tip_ink != finger_ink {
            // A nail.
            let on = b.lerp(end, 0.86) - palm * (r * 0.52) * if which == 0 { 0.4 } else { 1.0 } + if which == 0 { thumb * r * 0.35 } else { Vec3::ZERO };
            let turn = Quat::from_mat3(&glam::Mat3::from_cols(way, -palm, way.cross(-palm)));
            c.ball(tip_ink, on, v(0.0072, 0.0032, 0.0052) * (r / 0.0085), turn, Hang::on(far));
        }
    }
}

/// Cloth that is not there, for a skeleton only asked where its joints are.
pub fn still(from: u8) -> Trail {
    Trail { from, points: std::array::from_fn(|j| v(0.0, 1.3 - 0.1 * j as f32, -0.2)), face: Vec3::NEG_Z, late: 0.05 }
}

/// A lock of hair along `path`, as wide and as thick as `size` says there, its flat side out.
fn lock(c: &mut Sculpt, ink: u8, az: f32, path: &[Vec3], size: &[[f32; 2]], t: [f32; 2]) {
    let keys: Vec<Key> = path.iter().zip(size).map(|(p, s)| (*p, s[0], s[1])).collect();
    let middle = head_middle();
    let front = move |p: Vec3| {
        let q = p - middle;
        v(q.x, q.y.max(-0.02), q.z).normalize_or(Vec3::Z)
    };
    let hang = move |_: Vec3, k: f32| hair(az, lerp(t[0], t[1], k));
    // A ridge along the middle of it, so that light breaks there.
    let ridge = |_: f32, a: f32| 1.0 + 0.16 * a.sin().max(0.0).powi(6);
    c.tube(&Tube { front: &front, square: 1.75, steps: 4, round: [0.2, 0.0], swell: &ridge, edge: 0.62, t, ..Tube::new(ink, &keys, &hang) });
}

/// Hair that lies close: the crown down to an edge that is somewhere else at each side of the
/// head.
fn cap(c: &mut Sculpt, ink: u8, out: f32, edge: impl Fn(f32) -> f32) {
    let rows = c.steps(12).max(4);
    let around = c.sides(0.09, 12);
    let rings: Vec<Vec<Spot>> = (0..=rows)
        .map(|i| {
            let k = i as f32 / rows as f32;
            (0..around)
                .map(|j| {
                    let az = j as f32 / around as f32 * TAU;
                    let up = lerp(edge(az), 0.2335, k.powf(0.8));
                    let thin = if i == 0 { 0.2 } else { 1.0 };
                    Spot { at: on_skull(up, az, out * thin), hang: Hang::on(HEAD), ink, t: 0.4 * (1.0 - k), deep: if i == 0 { 0.5 } else { 0.0 } }
                })
                .collect()
        })
        .collect();
    let top = Spot { at: v(0.0, CHIN + 0.2345 + out, -0.009), hang: Hang::on(HEAD), ink, t: 0.0, deep: 0.0 };
    c.sheet(&rings, true, [None, Some(top)]);
}

/// Cloth with thickness wrapped round the body and open in front: `levels` say how far round it
/// reaches at each height (up, to the side, ahead, back, half the gap in degrees), with an
/// inside of its own ink.
fn wrap(c: &mut Sculpt, inks: [u8; 2], levels: &[[f32; 5]], rows: usize, thick: f32, puff: impl Fn(f32, f32) -> f32, hang: impl Fn(Vec3) -> Hang, middle: f32) {
    let rows = c.steps(rows).max(4);
    let wide = levels.iter().map(|l| l[1].max(l[2])).fold(0.0, f32::max);
    let half = c.sides(wide, 10);
    let (from, to) = (levels[0][0], levels[levels.len() - 1][0]);
    let rings: Vec<Vec<Spot>> = (0..=rows)
        .map(|i| {
            let k = i as f32 / rows as f32;
            let up = lerp(from, to, k);
            let [_, side, front, back, gap] = read(levels, up);
            let gap = gap.to_radians();
            let end = i == 0 || i == rows;
            // Round the outside, and back along the inside.
            (0..half * 2)
                .map(|j| {
                    let outer = j < half;
                    let q = if outer { j as f32 } else { (half * 2 - 1 - j) as f32 } / (half - 1) as f32;
                    let az = lerp(gap, TAU - gap, q);
                    let (s, co) = az.sin_cos();
                    let fold = puff(up, az);
                    let edge = (1.0 - (q * 2.0 - 1.0).abs()).min(0.06) / 0.06;
                    let off = if end { thick * 0.5 } else if outer { fold * edge } else { thick };
                    let bend = |x: f32| x.signum() * x.abs().powf(0.86);
                    let deep = if co > 0.0 { front } else { back };
                    let at = v(bend(s) * (side - off), up, middle + bend(co) * (deep - off));
                    Spot { at, hang: hang(at), ink: inks[usize::from(!outer)], t: k, deep: if outer { sat(fold / thick) * 0.35 } else { 0.45 } }
                })
                .collect()
        })
        .collect();
    c.sheet(&rings, true, [None, None]);
}

/// A shoe on a thick sole: `tall` is how far up the leg it goes.
fn shoe(c: &mut Sculpt, side: usize, inks: [u8; 4], thick: f32) {
    let s = sign(side);
    let ankle = v(0.098 * s, 0.0, -0.012);
    let [upper, sole, strip, cap_ink] = inks;
    // Round the sole from the toes: how far ahead, how far out.
    let outline = |a: f32, grow: f32, long: f32| {
        let (sn, cs) = a.sin_cos();
        let ahead = if cs > 0.0 { 0.172 * long } else { 0.075 };
        let z = cs.signum() * cs.abs().powf(0.82) * (ahead + grow);
        let k = sat((z + 0.075) / 0.24);
        let wide = lerp(0.036, 0.0485, smooth(k * 1.5)) + grow;
        // Bent inward a little, as feet are.
        let x = sn.signum() * sn.abs().powf(0.8) * wide + (0.006 * k - 0.002) * s;
        v(x, 0.0, z + 0.014)
    };
    let around = c.sides(0.12, 12);
    let ring = |y: f32, grow: f32, long: f32, ink: u8, t: f32, collar: f32| -> Vec<Spot> {
        (0..around)
            .map(|j| {
                let a = j as f32 / around as f32 * TAU;
                let flat = outline(a, grow, long);
                let (sn, cs) = a.sin_cos();
                let round = v(sn * 0.041, 0.0, cs * 0.046 - 0.004);
                let mut at = ankle + flat.lerp(round, collar);
                // The toes of the sole curl up.
                at.y = y + 0.012 * smooth((flat.z - 0.09) / 0.1) * (1.0 - collar);
                Spot { at, hang: foot(side, at), ink, t, deep: 0.0 }
            })
            .collect()
    };
    let flip = |mut rows: Vec<Vec<Spot>>| {
        // Drawn round the other way, for `a` runs from the toes to the left.
        for r in &mut rows {
            if s < 0.0 {
                r.reverse();
            }
        }
        rows
    };
    let _ = flip;
    let h = thick;
    let under = vec![ring(0.0, -0.004, 1.0, sole, 0.0, 0.0), ring(0.004, 0.0015, 1.0, sole, 0.0, 0.0), ring(h * 0.36, 0.003, 1.0, strip, 0.0, 0.0), ring(h * 0.62, 0.003, 1.0, sole, 0.0, 0.0), ring(h * 0.92, 0.001, 1.0, sole, 0.0, 0.0), ring(h, -0.003, 1.0, sole, 0.0, 0.0)];
    let mid = |y: f32| Spot { at: ankle + v(0.0, y, 0.05), hang: Hang::on(FOOT + side as u8), ink: sole, t: 0.0, deep: 0.0 };
    c.sheet(&under, true, [Some(mid(0.0)), Some(mid(h))]);
    let _ = cap_ink;
    let body = vec![
        ring(h * 0.8, -0.0035, 0.985, upper, 0.0, 0.0),
        ring(h + 0.012, -0.0025, 0.98, upper, 0.1, 0.0),
        ring(h + 0.028, -0.005, 0.93, upper, 0.2, 0.0),
        ring(h + 0.043, -0.009, 0.78, upper, 0.35, 0.05),
        ring(h + 0.057, -0.011, 0.6, upper, 0.5, 0.22),
        ring(h + 0.072, -0.012, 0.44, upper, 0.7, 0.55),
        ring(h + 0.09, -0.012, 0.36, upper, 0.85, 0.9),
        ring(h + 0.108, -0.012, 0.3, upper, 1.0, 1.0),
    ];
    let top = Spot { at: ankle + v(0.0, h + 0.1, -0.004), hang: Hang::on(FOOT + side as u8), ink: upper, t: 1.0, deep: 1.0 };
    c.sheet(&body, true, [None, Some(top)]);
    // Laces over the instep.
    for k in 0..4 {
        let u = k as f32 / 3.0;
        let at = ankle + v(0.002 * s, h + lerp(0.041, 0.079, u), lerp(0.116, 0.05, u));
        let across: [Key; 3] = [(at + v(-0.021, -0.006, 0.0), 0.004, 0.0032), (at + v(0.0, 0.0015, 0.004), 0.0042, 0.0034), (at + v(0.021, -0.006, 0.0), 0.004, 0.0032)];
        c.tube(&Tube { steps: 2, front: &|_| v(0.0, 0.6, 0.8), ..Tube::new(cap_ink, &across, &|m, _| foot(side, m)) });
    }
}

// ------------------------------------------------------------------------------ Nixie

/// Where Nixie's scarf hangs.
fn scarf() -> [Trail; 2] {
    let end = |s: f32, long: f32, back: f32| {
        let at = [(0.03, 0.0, -0.09), (0.075, -0.1, -0.15), (0.115, -0.23, -0.175), (0.145, -0.36, -0.185), (0.165, -0.49, -0.19), (0.18, -0.62, -0.19), (0.19, -0.75, -0.19)];
        at.map(|(x, y, z)| v(x * s, 1.405 + y * long, z + back))
    };
    [Trail { from: CHEST, points: end(1.0, 1.0, 0.0), face: Vec3::NEG_Z, late: 0.055 }, Trail { from: CHEST, points: end(-0.85, 0.86, -0.02), face: Vec3::NEG_Z, late: 0.05 }]
}

/// Nixie: cream hair cut at the jaw that burns amber at its ends, a padded jacket, wide
/// trousers, a scarf that trails after her, and a ring of light behind her head that keeps the
/// level of the music.
fn nixie(c: &mut Sculpt) {
    head(c);
    // The crown, and its edge along the brow, the temples and the nape.
    cap(c, HAIR, 0.0125, |az| {
        // How far round from the brow, 0..1.
        let round = az.sin().atan2(az.cos()).abs() / PI;
        lerp(0.186, 0.04, smooth((round - 0.2) / 0.24))
    });
    let deg = |a: f32| a.to_radians();
    // Over the brow, parted on her right.
    let part = -26.0;
    for (to, low, wide) in [(-66.0, 0.046, 0.019), (-46.0, 0.095, 0.02), (-32.0, 0.121, 0.0135), (-15.0, 0.1185, 0.021), (2.0, 0.127, 0.0155), (19.0, 0.1125, 0.0235), (39.0, 0.104, 0.0185), (60.0, 0.044, 0.0215f32)] {
        let from = part + (to - part) * 0.34;
        let at = |k: f32, up: f32, out: f32| on_skull(up, deg(lerp(from, to, k)), out);
        let path = [at(0.0, 0.222, 0.012), at(0.32, 0.2, 0.019), at(0.62, lerp(low, 0.2, 0.62), 0.0225), at(0.86, lerp(low, 0.2, 0.26), 0.0185), at(1.03, low, 0.0125)];
        let size = [[wide * 0.62, 0.006], [wide * 0.98, 0.0095], [wide * 1.05, 0.0098], [wide * 0.72, 0.0072], [0.0012, 0.0012]];
        lock(c, HAIR, deg(to), &path, &size, [0.0, 0.62]);
    }
    // Down the sides to the jaw, the left one longer, their ends turned in.
    for (az, low, wide, out) in [(-80.0, 0.004, 0.024, 0.019), (82.0, -0.026, 0.025, 0.021f32)] {
        let at = |up: f32, out: f32, turn: f32| about_head(up, deg(az + turn), out);
        let path = [at(0.21, 0.013, 0.0), at(0.168, 0.0225, 0.0), at(0.11, out + 0.008, 0.0), at(0.058, out + 0.011, 4.0 * f32::signum(-az)), at(lerp(low, 0.058, 0.4), out + 0.004, 12.0 * f32::signum(-az)), at(low, out - 0.012, 20.0 * f32::signum(-az))];
        let size = [[0.012, 0.007], [wide * 0.92, 0.011], [wide * 1.05, 0.0125], [wide * 0.95, 0.0115], [wide * 0.62, 0.0085], [0.0012, 0.0012]];
        lock(c, HAIR, deg(az), &path, &size, [0.0, 1.0]);
    }
    // Round the back: a layer that hangs and a shorter one over it.
    for k in 0..11 {
        let az = lerp(104.0, 256.0, k as f32 / 10.0);
        let low = -0.004 + 0.007 * ((k * 7 % 5) as f32 - 2.0) * 0.6 - 0.014 * (1.0 - sat((az - 104.0) / 60.0));
        let at = |up: f32, out: f32| about_head(up, deg(az), out);
        let path = [at(0.205, 0.012), at(0.15, 0.0235), at(0.088, 0.0305), at(0.036, 0.0275), at(low, 0.0095)];
        lock(c, HAIR, deg(az), &path, &[[0.014, 0.007], [0.0255, 0.0115], [0.029, 0.0125], [0.022, 0.0095], [0.0012, 0.0012]], [0.0, 1.0]);
    }
    for k in 0..8 {
        let az = lerp(96.0, 264.0, k as f32 / 7.0);
        let at = |up: f32, out: f32| on_skull(up, deg(az), out);
        let path = [at(0.226, 0.0125), at(0.19, 0.023), at(0.143, 0.0335), at(0.1, 0.037), at(0.068 + 0.006 * ((k * 3 % 4) as f32 - 1.5), 0.031)];
        lock(c, HAIR, deg(az), &path, &[[0.011, 0.006], [0.026, 0.0105], [0.031, 0.0115], [0.022, 0.0085], [0.0012, 0.0012]], [0.0, 0.72]);
    }
    // One hair that will not lie down.
    let up = [on_skull(0.23, 0.2, 0.012), v(0.012, CHIN + 0.262, 0.004), v(0.036, CHIN + 0.279, 0.012), v(0.062, CHIN + 0.268, 0.018)];
    lock(c, HAIR, 0.2, &up, &[[0.007, 0.004], [0.0075, 0.0036], [0.0055, 0.003], [0.0008, 0.0008]], [0.05, 0.95]);

    // A close black top, and the jacket over it.
    let body: [Key; 8] = [
        (v(0.0, 0.985, 0.002), 0.112, 0.088),
        (v(0.0, 1.05, 0.003), 0.101, 0.08),
        (v(0.0, 1.12, 0.004), 0.109, 0.086),
        (v(0.0, 1.2, 0.003), 0.122, 0.0985),
        (v(0.0, 1.265, 0.0), 0.127, 0.1),
        (v(0.0, 1.325, -0.006), 0.12, 0.081),
        (v(0.0, 1.37, -0.012), 0.066, 0.054),
        (v(0.0, 1.412, -0.013), 0.037, 0.038),
    ];
    c.tube(&Tube { round: [0.0, 0.0], ..Tube::new(SHIRT, &body, &|p, _| over_shoulders(p)) });
    let quilt = |up: f32, _: f32| {
        // Padded in rows, a seam between them.
        let row = ((up - 1.062) / 0.062).fract().abs();
        0.0115 * (1.0 - (1.0 - (row * 2.0 - 1.0).abs().powi(4)).sqrt())
    };
    wrap(
        c,
        [COAT, LINING],
        &[
            [1.04, 0.15, 0.128, 0.128, 33.0],
            [1.062, 0.166, 0.142, 0.143, 33.0],
            [1.11, 0.189, 0.158, 0.16, 32.0],
            [1.18, 0.192, 0.162, 0.162, 29.0],
            [1.25, 0.187, 0.158, 0.154, 26.0],
            [1.31, 0.17, 0.137, 0.134, 24.0],
            [1.35, 0.138, 0.107, 0.108, 25.0],
            [1.385, 0.092, 0.078, 0.082, 32.0],
            [1.402, 0.074, 0.066, 0.074, 36.0],
        ],
        30,
        0.014,
        quilt,
        over_shoulders,
        -0.004,
    );
    // Its two edges are lit.
    for side in 0..2 {
        let s = sign(side);
        let at = |up: f32, side_: f32, front: f32, gap: f32| {
            let (sn, cs) = f32::to_radians(gap).sin_cos();
            v(sn.powf(0.86) * (side_ - 0.004) * s, up, -0.004 + cs.powf(0.86) * (front - 0.004))
        };
        let line: [Key; 7] = [
            (at(1.05, 0.158, 0.135, 33.0), 0.0042, 0.0042),
            (at(1.11, 0.189, 0.158, 31.5), 0.0042, 0.0042),
            (at(1.18, 0.192, 0.162, 28.5), 0.0042, 0.0042),
            (at(1.25, 0.187, 0.158, 25.5), 0.0042, 0.0042),
            (at(1.31, 0.17, 0.137, 23.5), 0.0042, 0.0042),
            (at(1.35, 0.138, 0.107, 24.5), 0.0042, 0.0042),
            (at(1.385, 0.092, 0.078, 31.5), 0.004, 0.004),
        ];
        c.tube(&Tube { steps: 3, ..Tube::new(GLOW, &line, &|p, _| over_shoulders(p)) });

        // Sleeves, padded the same way, gathered at the wrist.
        let [along, palm, _] = arm_axes(side);
        let shoulder = v(0.15 * s, 1.352, -0.008);
        let p = |d: f32, sag: f32| shoulder + along * d + palm * sag;
        let sleeve: [Key; 9] = [
            (p(-0.075, 0.018), 0.062, 0.066),
            (p(-0.02, 0.008), 0.079, 0.08),
            (p(0.06, 0.004), 0.077, 0.079),
            (p(0.15, 0.003), 0.071, 0.074),
            (p(0.235, 0.002), 0.067, 0.07),
            (p(0.315, 0.004), 0.069, 0.072),
            (p(0.395, 0.006), 0.068, 0.071),
            (p(0.452, 0.003), 0.055, 0.057),
            (p(0.476, 0.0), 0.034, 0.036),
        ];
        let padded = |t: f32, _: f32| {
            let row = (t * 9.6 + 0.35).fract();
            0.9 + 0.13 * (1.0 - (row * 2.0 - 1.0).abs().powi(4)).sqrt()
        };
        c.tube(&Tube { steps: 7, square: 2.15, round: [0.0, 0.0], swell: &padded, ..Tube::new(COAT, &sleeve, &|m, _| arm(side, m)) });
        let cuff: [Key; 4] = [(p(0.466, 0.0), 0.034, 0.036), (p(0.472, 0.0), 0.0375, 0.0395), (p(0.488, 0.0), 0.0375, 0.0395), (p(0.494, 0.0), 0.031, 0.033)];
        c.tube(&Tube { steps: 2, round: [0.0, 0.0], ..Tube::new(TRIM, &cuff, &|m, _| arm(side, m)) });
        // A lit ring round the upper arm.
        let band: [Key; 3] = [(p(0.108, 0.003), 0.0775, 0.08), (p(0.113, 0.003), 0.0805, 0.083), (p(0.118, 0.003), 0.0775, 0.08)];
        c.tube(&Tube { steps: 2, round: [0.0, 0.0], ..Tube::new(GLOW, &band, &|m, _| arm(side, m)) });
        hand(c, side, SKIN, SKIN, GLOW);

        // Trousers cut wide, with a stripe down the outside.
        let x = 0.088 * s;
        let leg_keys: [Key; 10] = [
            (v(x * 0.9, 0.925, 0.002), 0.045, 0.05),
            (v(x * 0.96, 0.885, 0.003), 0.069, 0.078),
            (v(x * 1.01, 0.8, 0.004), 0.086, 0.0955),
            (v(x * 1.06, 0.67, 0.008), 0.083, 0.0905),
            (v(x * 1.07, 0.52, 0.012), 0.08, 0.0855),
            (v(x * 1.09, 0.38, 0.006), 0.085, 0.092),
            (v(x * 1.11, 0.24, 0.0), 0.095, 0.103),
            (v(x * 1.12, 0.13, -0.004), 0.104, 0.112),
            (v(x * 1.12, 0.085, -0.005), 0.106, 0.114),
            (v(x * 1.12, 0.078, -0.005), 0.098, 0.106),
        ];
        let folds = |t: f32, a: f32| {
            let low = smooth((t - 0.55) / 0.4);
            1.0 + 0.026 * (a * 3.0 + 9.0 * t + s).sin() * (0.35 + low) + 0.018 * (a * 5.0 - 13.0 * t).sin() * low
        };
        c.tube(&Tube { steps: 4, square: 2.2, round: [0.0, 0.0], swell: &folds, deep: &|p, _| smooth((0.86 - p.y) / 0.02) * smooth((p.y - 0.78) / 0.05) * smooth((0.05 - p.x.abs()) / 0.03) * 0.5, ..Tube::new(LEGS, &leg_keys, &|m, _| leg(side, m)) });
        // Dark up inside of it.
        let inside: [Key; 3] = [(v(x * 1.12, 0.08, -0.005), 0.097, 0.105), (v(x * 1.12, 0.12, -0.005), 0.088, 0.096), (v(x * 1.11, 0.17, -0.003), 0.045, 0.045)];
        c.tube(&Tube { steps: 1, square: 2.2, round: [-1.0, 0.0], front: &|_| Vec3::Z, deep: &|_, _| 1.0, ..Tube::new(TRIM, &inside, &|m, _| leg(side, m)) });
        let out = |y: f32, r: f32| v(x * 1.0 + (r + 0.001) * s, y, 0.004);
        let stripe: [Key; 8] = [(out(0.9, 0.055), 0.003, 0.009), (out(0.86, 0.074), 0.004, 0.014), (out(0.8, 0.0875), 0.004, 0.016), (out(0.67, 0.0885), 0.004, 0.0165), (out(0.52, 0.0865), 0.004, 0.0165), (out(0.38, 0.0932), 0.004, 0.018), (out(0.24, 0.105), 0.004, 0.02), (out(0.09, 0.117), 0.004, 0.021)];
        c.tube(&Tube { steps: 4, square: 3.0, front: &|_| Vec3::Z, ..Tube::new(COAT, &stripe, &|m, _| leg(side, m)) });
        shoe(c, side, [SHOE, SOLE, GLOW, CLOTH], 0.036);
    }
    // The top is long and cut on the slant, with a lit hem.
    let low = |x: f32| 0.795 - 0.26 * x;
    let skirt = |p: Vec3| {
        let i = u8::from(p.x < 0.0);
        let k = smooth((0.962 - p.y) / 0.13) * 0.94 * smooth(p.x.abs() / 0.062);
        trunk(p).toward(Hang::on(HIPS), smooth((1.02 - p.y) / 0.05)).toward(Hang::on(THIGH + i), k)
    };
    let (rows, around) = (c.steps(12).max(4), c.sides(0.19, 14));
    let level = [[0.0, 0.108, 0.084], [0.16, 0.13, 0.1], [0.36, 0.168, 0.116], [0.62, 0.189, 0.125], [1.0, 0.202, 0.135f32]];
    let hem = |k: f32, a: f32, off: f32, ink: u8, deep: f32| {
        let [_, wide, front] = read(&level, k);
        let (s, co) = a.sin_cos();
        let fold = 1.0 + 0.022 * (a * 6.0 + 0.7).sin() * k;
        let bend = |x: f32| x.signum() * x.abs().powf(0.88);
        let (x, z) = (bend(s) * (wide - off) * fold, bend(co) * (front - off) * fold + 0.002);
        let at = v(x, lerp(1.035, low(x), k), z);
        Spot { at, hang: skirt(at), ink, t: k, deep }
    };
    let ring = |k: f32, off: f32, ink: u8, deep: f32| -> Vec<Spot> { (0..around).map(|j| hem(k, j as f32 / around as f32 * TAU, off, ink, deep)).collect() };
    let mut cloth: Vec<Vec<Spot>> = (0..rows).map(|i| ring(i as f32 / rows as f32 * 0.955, 0.0, SHIRT, 0.0)).collect();
    cloth.push(ring(0.955, 0.0, SHIRT, 0.0));
    let lit = vec![ring(0.957, -0.0008, GLOW, 0.0), ring(0.985, -0.0012, GLOW, 0.0), ring(1.0, 0.001, GLOW, 0.0)];
    let under = vec![ring(1.0, 0.004, SHIRT, 1.0), ring(0.8, 0.007, SHIRT, 1.0), ring(0.5, 0.008, SHIRT, 1.0)];
    for mut part in [cloth, lit, under] {
        // Down, or up again on the inside: from there they run the other way.
        for row in &mut part {
            row.reverse();
        }
        c.sheet(&part, true, [None, None]);
    }
    // The hips, and a belt.
    let hips: [Key; 4] = [(v(0.0, 0.83, 0.002), 0.085, 0.07), (v(0.0, 0.87, 0.001), 0.125, 0.088), (v(0.0, 0.94, 0.0), 0.128, 0.09), (v(0.0, 1.0, 0.001), 0.105, 0.08)];
    c.tube(&Tube { square: 2.2, round: [0.6, 0.0], deep: &|_, _| 1.0, ..Tube::new(TRIM, &hips, &|p, _| trunk(p).toward(Hang::on(HIPS), smooth((1.02 - p.y) / 0.05))) });
    let belt: [Key; 4] = [(v(0.0, 1.012, 0.002), 0.12, 0.092), (v(0.0, 1.016, 0.002), 0.127, 0.098), (v(0.0, 1.04, 0.002), 0.1225, 0.095), (v(0.0, 1.044, 0.002), 0.114, 0.087)];
    c.tube(&Tube { square: 2.2, steps: 2, round: [0.0, 0.0], ..Tube::new(TRIM, &belt, &|p, _| trunk(p)) });
    c.ball(GLOW, v(0.0, 1.028, 0.099), v(0.017, 0.0105, 0.006), Quat::IDENTITY, Hang::over(HIPS, SPINE, 0.35));

    // The scarf: twice round the neck, and its two ends.
    for (k, (y, r, thick, tilt)) in [(1.388, 0.071, 0.034, 0.05), (1.427, 0.064, 0.03, -0.07f32)].into_iter().enumerate() {
        let n = 12;
        let round: Vec<Key> = (0..=n + 1)
            .map(|i| {
                let a = i as f32 / n as f32 * TAU + 2.4 + k as f32;
                let (sn, cs) = a.sin_cos();
                (v(sn * r, y - 0.012 * cs + tilt * sn * 0.2, -0.008 + cs * (r + 0.004)), 0.026 + 0.003 * (a * 2.0).sin(), thick)
            })
            .collect();
        let fold = move |t: f32, a: f32| 1.0 + 0.09 * (a * 4.0 + t * 23.0).sin();
        c.tube(&Tube { steps: 3, front: &|_| Vec3::Y, swell: &fold, round: [0.4; 2], t: [0.0, 0.05], ..Tube::new(CLOTH, &round, &|p, _| Hang::over(CHEST, NECK, if p.y > 1.4 { 0.6 } else { 0.3 })) });
    }
    for (k, t) in scarf().iter().enumerate() {
        let keys: Vec<Key> = t.points.iter().enumerate().map(|(j, p)| (*p, [0.03, 0.042, 0.05, 0.054, 0.057, 0.06, 0.062][j], [0.018, 0.011, 0.0075, 0.006, 0.005, 0.005, 0.0045][j])).collect();
        c.tube(&Tube { steps: 5, square: 2.6, front: &|_| Vec3::NEG_Z, round: [0.4, 0.1], ..Tube::new(CLOTH, &keys, &|_, u| along_trail(k, u)) });
    }
    halo(c, 0.158, 0.012);
}

/// A ring of bars behind the head, whose outer ends the shader moves with the music.
fn halo(c: &mut Sculpt, r: f32, long: f32) {
    let middle = v(0.0, 1.6, -0.15);
    let on = Hang::on(HALO);
    let n = 32;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let half = 0.0058;
        let (s, co) = a.sin_cos();
        let (out, side) = (v(s, co, 0.0), v(co, -s, 0.0));
        let row = |d: f32, w: f32, end: f32| -> Vec<Spot> {
            [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .map(|(x, z)| Spot { at: middle + out * d + side * (x * w) + Vec3::Z * (z * 0.0045), hang: on, ink: METER, t: i as f32 / 32.0, deep: end })
                .collect()
        };
        let tip = |d: f32, end: f32| Spot { at: middle + out * d, hang: on, ink: METER, t: i as f32 / 32.0, deep: end };
        let mut rows = [row(r, half, 0.0), row(r + long, half * 1.12, 1.0)];
        for row in &mut rows {
            row.reverse();
        }
        c.sheet(&rows, true, [Some(tip(r, 0.0)), Some(tip(r + long, 1.0))]);
    }
    let ring: Vec<Key> = (0..=16)
        .map(|i| {
            let (s, co) = (i as f32 / 16.0 * TAU).sin_cos();
            (middle + v(s, co, 0.0) * (r - 0.011), 0.0022, 0.0022)
        })
        .collect();
    c.tube(&Tube { steps: 3, round: [0.0, 0.0], ..Tube::new(GLOW, &ring, &|_, _| on) });
}

// ------------------------------------------------------------------------------

/// Where the cloth of one of them hangs.
pub fn trails(who: Who) -> [Trail; 2] {
    match who {
        Who::Nixie => scarf(),
        Who::Ohm => scarf(),
    }
}

/// One of them, cut to stray from the round by no more than `strays`.
pub fn model(who: Who, strays: f32) -> Mesh {
    let mut c = Sculpt::new(strays);
    match who {
        Who::Nixie | Who::Ohm => nixie(&mut c),
    }
    c.done()
}

const _: f32 = PI;
