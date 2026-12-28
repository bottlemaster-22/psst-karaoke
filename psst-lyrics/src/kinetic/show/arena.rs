//! Two places for those who sing by themselves: a hall with thousands of sticks of light swung
//! in time, and a world made of a song's notes, each lit as it is played.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};

use super::{
    folk,
    motion::{lerp, rand},
    singers::{hex, Who},
    world::{four, luma, mix, mul, rx, rz, Builder, Rig},
};
use crate::{
    kinetic::{
        director::hash,
        film::{Film, Mood, Role},
    },
    space::{Act as Moves, Air, How, Stuff},
};

/// How far the beat runs over the floor of [`roll`] each time, and after how many of them it is
/// back. The shader has the same.
const STEP: f32 = 4.0;
const ROUND: f32 = 8.0;
/// How wide one of its lanes is.
const LANE: f32 = 1.1;

/// What shines behind Miku, behind Teto and behind both of them: never a colour of their own,
/// which would swallow them.
const LIT: [[[u32; 3]; 4]; 3] = [
    [[0xFF2E93, 0x7A3BFF, 0xFFD23F], [0x5A3BFF, 0xFF4FA8, 0x3D9BFF], [0xFF6A2A, 0xFF2E7A, 0xFFE04A], [0xB03BFF, 0xFF3D8B, 0x3D7BFF]],
    [[0x2D6BFF, 0x12D9E8, 0xFFD23F], [0x18C4F0, 0x6A3BFF, 0xFFE04A], [0x7A3BFF, 0x22D8FF, 0xFFB02A], [0x2F4BFF, 0x9A3BFF, 0x3DE8F0]],
    [[0x7A3BFF, 0xFFC53A, 0x3D7BFF], [0x3D5BFF, 0xFFD84A, 0x9A3BFF], [0xFFA02A, 0x7A3BFF, 0xFFE45A], [0x9A3BFF, 0x3D7BFF, 0xFFD23F]],
];

/// The light of a stage of theirs at `at`: another one for each kind of part a song has, and
/// the same whenever that is back.
pub fn lights(film: &Film, at: f32) -> Option<[[f32; 3]; 3]> {
    let own = match film.voices[..] {
        [_, _, ..] => 2,
        [Who::Miku] => 0,
        [Who::Teto] => 1,
        [] => return None,
    };
    let part = match film.scenes.get(film.scene_at(at)).map(|s| s.role) {
        Some(Role::Chorus) => 0,
        Some(Role::Verse) | None => 1,
        Some(Role::Bridge | Role::Break) => 2,
        _ => 3,
    };
    let turn = hash(&film.track_id) as usize;
    let k = if film.mood == Mood::Bleak { [3, 1][(part + turn) % 2] } else { (part + turn) % 4 };
    Some(LIT[own][k].map(hex))
}

fn lit(b: &Builder) -> [[f32; 3]; 3] {
    lights(b.film, b.stations.first().map_or(0.0, |s| s.start) + 0.01).unwrap_or([b.tones.pop, b.tones.pop2, b.tones.air])
}

/// The darkest of them, for the air and whatever is in the shade.
fn deep(all: [[f32; 3]; 3]) -> [f32; 3] {
    all.into_iter().min_by(|a, b| luma(*a).total_cmp(&luma(*b))).unwrap_or(all[0])
}

/// The colour everybody holds up: that of whoever sings.
fn theirs(b: &Builder) -> [[f32; 3]; 2] {
    match b.film.voices[..] {
        [a, c, ..] => [a.colors()[0], c.colors()[0]],
        [a] => [a.colors()[0]; 2],
        [] => [b.tones.pop, b.tones.pop2],
    }
}

/// A sun of sound over the stage, towers of light to its sides, lamps through the haze; before
/// it all and round behind it everybody with a stick of light, swung on the beat.
pub fn arena(b: &mut Builder) -> Rig {
    let kit = *b.kit;
    let [first, second, third] = lit(b);
    let own = theirs(b);
    let deep = deep([first, second, third]);
    let mut rig = Rig::new();
    let dark = mix([0.0025; 3], mul(deep, 0.016), 0.8);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.35, 0.85, 0.65).normalize().to_array(), 0.8);
        g.key = [0.74, 0.72, 0.76, 0.007];
        g.high = four(mix(mul(deep, 0.2), [0.05; 3], 0.45), 0.0);
        g.low = four(mix(mul(first, 0.09), [0.03; 3], 0.5), 0.0);
        g.rim = four(mix(first, [1.0; 3], 0.25), 1.2);
        g.sky_high = four(mul(dark, 0.5), 0.0);
        g.sky_low = four(mix(dark, mul(deep, 0.035), 0.7), 3.0);
        g.sun_col = four(mul(first, 0.05), 30.0);
        g.fog = [0.008, 26.0, 0.55, 0.0];
        g.ground = [0.0, 0.78, 6.0, 1.5];
        g.ground_a = four(mix([0.012; 3], dark, 0.5), 0.02);
        g.ground_b = four(mix([0.02; 3], mul(first, 0.05), 0.6), 0.0);
        g.dust = [1.0, 0.03, 0.8, 11.0];
        g.dust_col = four(mix(first, [1.0; 3], 0.4), 0.35);
        rig.dust = 200;
    }
    rig.post.bloom = [0.85, 1.0, 0.25, 0.0];
    rig.post.grade = [1.08, 1.06, 1.1, 0.5];
    let (lo, hi) = b.extent();
    let x0 = b.stations.iter().map(|s| s.base.x).sum::<f32>() / b.stations.len().max(1) as f32;
    let (deepest, nearest) = b.depths();
    let back = deepest - 5.0;
    let half = ((hi.x - lo.x) * 0.5 + 3.0).max(14.0);
    let glow = |color: [f32; 3], much: f32| -> [f32; 4] { four(mul(color, much / luma(color).max(0.12).sqrt()), 1.0) };

    // The sun: rings, and the sound standing off them all the way round.
    let mid = Vec3::new(x0, 8.4, back);
    for (r, color, much, beat) in [(4.4, first, 1.5, 0.9), (5.9, second, 1.0, 0.5), (8.0, first, 1.9, 0.7)] {
        b.lamp(kit.hoop, mid, Quat::IDENTITY, Vec3::new(r * 2.0, r * 2.0, r * 1.2), color, much, beat);
    }
    let n = 84;
    for k in 0..n {
        let a = (k as f32 + 0.5) / n as f32 * TAU;
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        let len = 3.4;
        let root = mid + out * 8.35;
        if (root + out * len).y < 0.4 || root.y < 0.4 {
            continue;
        }
        let c = mix(first, second, (a.sin() * 0.5 + 0.5) * 0.8);
        // The same on both sides.
        let id = (k as i32 * 2 - n + 1).abs();
        b.lamp(kit.cube, root + out * len * 0.5, Quat::from_rotation_z(-a), Vec3::new(0.2, len, 0.12), c, 1.15, 0.5).act = [Moves::Bar as u32 as f32, id as f32, 0.8, 0.0];
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, mid - Vec3::Z * 0.6, Quat::IDENTITY, Vec3::new(34.0, 30.0, 1.0), first, 0.2, 1.0);
    b.air(Air::Glow, kit.quad, How::LIGHT, mid - Vec3::Z * 0.4, Quat::IDENTITY, Vec3::splat(10.0), mix(first, [1.0; 3], 0.4), 0.16, 1.0);

    // Towers of light, lower the farther out they stand.
    for s in [-1.0f32, 1.0] {
        for k in 0..6 {
            let x = x0 + s * (13.0 + k as f32 * 2.1);
            let high = 11.5 - k as f32 * 1.15;
            let z = back + 0.4 + k as f32 * 0.9;
            let c = if k % 3 == 1 { third } else { mix(second, first, k as f32 / 5.0) };
            b.solid(kit.block, How::SET, Vec3::new(x, high * 0.5, z - 0.3), Quat::IDENTITY, Vec3::new(1.3, high + 0.5, 0.4), [0.01; 3], [0.01; 3], Stuff::Gloss, 0.5);
            for (dx, id) in [(-0.3, 0), (0.3, 1)] {
                let body = b.lamp(kit.cube, Vec3::new(x + dx, high * 0.5, z), Quat::IDENTITY, Vec3::new(0.34, high - 0.3, 0.1), c, 0.85, 0.5);
                body.act = [Moves::Bar as u32 as f32, (k * 2 + id) as f32, 0.7, 0.0];
            }
        }
        // Thin beams standing up in a fan, and the lamps they come from.
        for k in 0..5 {
            let foot = Vec3::new(x0 + s * (9.6 + k as f32 * 0.7), 0.25, back + 2.2);
            let lean = s * (-34.0 + 15.0 * k as f32);
            let c = [first, second, own[0], third, first][k];
            let act = [Moves::Sweep as u32 as f32, k as f32 * 0.55 + if s > 0.0 { PI } else { 0.0 }, 0.16, 0.8 + 0.4 * b.energy];
            b.air(Air::Beam, kit.ray, How::LIGHT, foot, rz(180.0 + lean), Vec3::new(0.9, 24.0, 0.9), c, 0.32, 1.0).act = act;
            b.solid(kit.drum, How::SET, foot - Vec3::Y * 0.12, Quat::IDENTITY, Vec3::new(0.42, 0.26, 0.42), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5);
            b.air(Air::Glow, kit.quad, How::LIGHT, foot, Quat::IDENTITY, Vec3::splat(1.5), c, 0.8, 1.0);
        }
    }
    // The lamps overhead, on a ring.
    let top = (hi.y + 3.0).max(13.5);
    let over = Vec3::new(x0, top, back + 7.0);
    b.solid(kit.hoop, How::SET, over, rx(90.0), Vec3::new(25.0, 13.0, 14.0), [0.09; 3], [0.09; 3], Stuff::Gloss, 0.5);
    for k in 0..9 {
        let a = lerp(-1.35, 1.35, k as f32 / 8.0);
        let head = over + Vec3::new(a.sin() * 12.4, -0.35, -a.cos() * 6.4);
        let c = [first, mix(first, [1.0; 3], 0.7), second, own[k % 2]][k % 4];
        let act = [Moves::Sweep as u32 as f32, k as f32 * 0.8, 0.42, 0.6 + 0.5 * b.energy];
        b.solid(kit.drum, How::SET, head, Quat::IDENTITY, Vec3::new(0.55, 0.65, 0.55), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5).act = act;
        b.air(Air::Glow, kit.quad, How::LIGHT, head - Vec3::Y * 0.4, Quat::IDENTITY, Vec3::splat(1.9), c, 0.9, 1.0);
        b.air(Air::Beam, kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(2.9, top + 5.0, 2.6), c, 0.27, 1.0).act = act;
    }

    // Everybody. Round the back they sit in rows, one above the other, and only their sticks can
    // be seen: swung together, those farther round a little later.
    let bpm = b.film.music.tempo;
    // There and back in four beats, or in eight where those are quick.
    let pace = if bpm > 150.0 { 0.25 } else { 0.5 };
    let stick = |b: &mut Builder, at: Vec3, size: f32, late: f32| {
        let r = b.rng.f();
        let c = if r < 0.62 { own[0] } else if r < 0.8 { mix(own[0], [1.0; 3], 0.55) } else { own[1] };
        let how = How { clear: false, casts: false, mirrored: false };
        let shine = b.rng.range(0.7, 1.15);
        let body = b.put(kit.cube, how, at, Quat::IDENTITY, Vec3::new(0.085, 0.62, 0.085) * size);
        body.color = glow(c, shine);
        body.side = four(c, 0.0);
        body.mat = [Stuff::Glow as u32 as f32, 0.0, 0.0, 1.35];
        body.fx[1] = 0.35;
        body.act = [Moves::Lean as u32 as f32, late, 0.62, pace];
    };
    let seats = Vec3::new(x0, 0.0, back + 10.0);
    for row in 0..11 {
        let r = half + 14.0 + row as f32 * 2.0;
        let high = 1.6 + row as f32 * 1.42;
        let n = (r * 3.7 / 1.25) as i32;
        for k in 0..n {
            let a = ((k as f32 + 0.5 + b.rng.range(-0.32, 0.32)) / n as f32 - 0.5) * 3.7;
            let at = seats + Vec3::new(a.sin() * r, high + b.rng.range(-0.3, 0.3), -a.cos() * r);
            if b.rng.chance(0.12) {
                continue;
            }
            let late = b.rng.range(-0.05, 0.05) - a.abs() * 0.1 - row as f32 * 0.02;
            stick(b, at, 1.3, late);
        }
    }
    // The edge of the stage, and those before it.
    let edge = nearest + 1.6;
    rig.globals.low[3] = edge;
    let wide = half * 2.0 + 60.0;
    b.solid(kit.cube, How::SET, Vec3::new(x0, -1.5, edge - 0.2), Quat::IDENTITY, Vec3::new(wide, 3.0, 0.4), [0.01; 3], [0.01; 3], Stuff::Gloss, 0.3);
    b.lamp(kit.cube, Vec3::new(x0, -0.1, edge + 0.01), Quat::IDENTITY, Vec3::new(wide, 0.06, 0.05), own[0], 1.9, 0.6);
    folk::crowd(b, Some((x0, half, edge)));
    // Farther back only what they hold up.
    for row in 0..14 {
        let z = edge + 9.0 + row as f32 * 1.25;
        let n = ((half * 2.0 + 12.0 + row as f32) / 1.2) as i32;
        for k in 0..n {
            let x = x0 + (k as f32 + 0.5 - n as f32 * 0.5 + b.rng.range(-0.3, 0.3)) * 1.2;
            let at = Vec3::new(x, 0.35 + b.rng.range(-0.25, 0.25), z + b.rng.range(-0.3, 0.3));
            if b.free(at, 0.5) {
                let late = b.rng.range(-0.06, 0.06) - (x - x0).abs() * 0.006;
                stick(b, at, 1.0, late);
            }
        }
    }
    rig
}

/// Lanes run away under the feet, twelve to an octave, with the notes of a tune lying on them; the
/// beat goes over them and lights each as it is played. Staves stand along both sides, and at the
/// end of it all is the voice itself.
pub fn roll(b: &mut Builder) -> Rig {
    let kit = *b.kit;
    let [first, second, third] = lit(b);
    let deep = deep([first, second, third]);
    let mut rig = Rig::new();
    let dark = mix([0.004; 3], mul(deep, 0.03), 0.8);
    let haze = mix(mul(deep, 0.12), mul(first, 0.05), 0.35);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.45, 0.8, 0.6).normalize().to_array(), 0.85);
        g.key = [0.72, 0.7, 0.76, 0.006];
        g.high = four(mix(mul(deep, 0.32), [0.08; 3], 0.4), 0.0);
        g.low = four(mix(mul(first, 0.12), [0.05; 3], 0.4), 0.0);
        g.rim = four(mix(first, [1.0; 3], 0.3), 0.9);
        g.sky_high = four(mul(dark, 0.7), 1.0);
        g.sky_low = four(mix(dark, haze, 0.8), 2.6);
        g.fog = [0.017, 22.0, 0.92, 0.0];
        g.ground = [0.0, 0.42, 9.0, LANE];
        g.ground_a = four(mix([0.03; 3], mul(deep, 0.07), 0.6), 0.0);
        g.ground_b = four(first, 0.5);
        g.dust = [1.0, 0.025, 0.5, 13.0];
        g.dust_col = four(mix(first, [1.0; 3], 0.3), 0.5);
        rig.dust = 180;
    }
    rig.post.bloom = [0.88, 0.85, 0.12, 0.0];
    rig.post.grade = [1.06, 1.05, 1.1, 0.45];
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    let half = ((hi.x - lo.x) * 0.5 + 3.4).max(9.5);
    let (from, to) = (hi.z + 12.0, lo.z - 58.0);
    let play = |z: f32, much: f32| [Moves::Play as u32 as f32, z / STEP, much, ROUND];
    let seed = hash(&b.film.track_id) as u32;

    // The tune on the floor: a voice that wanders up and down, and chords below it.
    let lanes = ((half + 16.0) / LANE) as i32;
    let mut at = 0i32;
    let mut z = from;
    let mut k = 0;
    while z > to {
        let beats = [0.5, 1.0, 1.0, 2.0, 1.5][(rand(seed, 3 * k) * 5.0) as usize % 5];
        let long = beats * STEP;
        at = (at + (rand(seed, 3 * k + 1) * 9.0) as i32 - 4).clamp(-lanes, lanes);
        let voices: &[(i32, usize)] = if rand(seed, 3 * k + 2) < 0.4 { &[(0, 0), (-7, 1), (-12, 1), (12, 2)] } else { &[(0, 0), (-12, 1)] };
        for (off, which) in voices {
            // Far lanes have notes of their own.
            for far in [0, 19, -19] {
                let lane = at + off + far;
                if lane.abs() > lanes {
                    continue;
                }
                let x = mid + (lane as f32 + 0.5) * LANE;
                let p = Vec3::new(x, 0.07, z - long * 0.5);
                if !(0..3).all(|i| b.free(p + Vec3::Z * long * 0.45 * (i as f32 - 1.0), 0.25)) {
                    continue;
                }
                let c = [first, second, third][*which];
                let body = b.lamp(kit.block, p, Quat::IDENTITY, Vec3::new(LANE * 0.8, 0.16, long - 0.3), mix(c, [1.0; 3], 0.06), 0.42, 0.0);
                body.act = play(z, 2.6);
            }
        }
        z -= long;
        k += 1;
    }

    // Five lines along either side, notes on them.
    for s in [-1.0f32, 1.0] {
        let x = mid + s * (half + 2.0);
        for floor in 0..2 {
            let foot = 2.6 + floor as f32 * 7.4;
            let x = x + s * floor as f32 * 1.6;
            for l in 0..5 {
                let y = foot + l as f32 * 0.95;
                b.lamp(kit.cube, Vec3::new(x, y, (from + to) * 0.5), Quat::IDENTITY, Vec3::new(0.05, 0.05, from - to), mix(second, [1.0; 3], 0.35), 0.5, 0.25);
            }
            // Bars across them, every four beats.
            let mut z = (from / (STEP * 4.0)).floor() * STEP * 4.0;
            while z > to {
                b.lamp(kit.cube, Vec3::new(x, foot + 1.9, z), Quat::IDENTITY, Vec3::new(0.05, 3.85, 0.05), mix(second, [1.0; 3], 0.35), 0.5, 0.25).act = play(z, 1.4);
                z -= STEP * 4.0;
            }
            let own = seed ^ (floor * 2 + u32::from(s > 0.0)) * 7919;
            let mut z = from - 1.0;
            let mut k = 0;
            while z > to {
                let step = (rand(own, 2 * k) * 9.0) as i32;
                let y = foot + step as f32 * 0.475;
                let c = if rand(own, 2 * k + 1) < 0.7 { first } else { third };
                let up = if step < 4 { 1.0 } else { -1.0 };
                let act = play(z, 2.4);
                let head = Vec3::new(x - s * 0.12, y, z);
                b.lamp(kit.ball, head, rx(-20.0), Vec3::new(0.34, 0.72, 0.98), c, 0.62, 0.0).act = act;
                b.lamp(kit.cube, head + Vec3::new(0.0, up * 1.35, -up * 0.42), Quat::IDENTITY, Vec3::new(0.09, 2.7, 0.09), c, 0.62, 0.0).act = act;
                if rand(own, 2 * k + 1) > 0.45 {
                    b.lamp(kit.cube, head + Vec3::new(0.0, up * 2.45, -up * 0.42 - 0.42), rx(up * 38.0), Vec3::new(0.09, 0.2, 1.05), c, 0.62, 0.0).act = act;
                }
                z -= STEP * [0.5, 1.0, 1.0, 1.5][(rand(own, 900 + k) * 4.0) as usize % 4];
                k += 1;
            }
        }
    }

    // The voice, as it looks: louder and softer, the same up as down.
    let end = to - 6.0;
    let n = 110;
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let x = mid + u * (half + 34.0);
        let wave = (u * 9.0 + 0.6).sin() * 0.5 + (u * 23.0).sin() * 0.3 + (u * 61.0 + 1.3).sin() * 0.2;
        let high = (0.6 + 12.0 * wave.abs() * (1.0 - u * u).max(0.0).sqrt() + 1.4 * rand(seed, 400 + k)).min(11.0);
        let c = mix(first, second, u.abs());
        for up in [1.0f32, -1.0] {
            let body = b.lamp(kit.cube, Vec3::new(x, 11.5 + up * high * 0.5, end), if up > 0.0 { Quat::IDENTITY } else { rz(180.0) }, Vec3::new(0.62, high, 0.2), c, 1.5, 0.4);
            body.act = [Moves::Bar as u32 as f32, (k % 24) as f32, 0.55, 0.0];
        }
    }
    b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(mid, 11.0, end - 1.0), Quat::IDENTITY, Vec3::new(half * 5.0 + 60.0, 38.0, 1.0), mix(first, second, 0.4), 0.3, 1.0);
    rig
}
