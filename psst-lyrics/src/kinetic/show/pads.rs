//! The machine that plays the song, as large as a stage: they dance on its pads.
//!
//! The floor is its field of pads, a column to each step of the tune, and the beat runs over
//! them from left to right. Behind it stands the machine itself: a key to each column, knobs,
//! faders, the meters of what it plays and the song's name on a display. How that is arranged is
//! another for each song.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};

use super::{
    desk::{Group, Worked},
    encoded,
    kit::Kit,
    letters::Make,
    linear,
    motion::{lerp, rand},
    singers,
    world::{four, mix, mul, rx, ry, rz, shaded, Builder, Rig},
};
use crate::{
    kinetic::{director::hash, film::Role, palette},
    space::{Act as Moves, Air, Body, How, List, Stuff},
};

/// From one pad to the next, how much of that is pad, and how high up they are. The walk has the
/// same height, and the shader draws all that are dark.
const PITCH: f32 = 2.4;
const PAD: f32 = 2.18;
const TOP: f32 = 0.16;
/// The beat is back in a column after so many of them, two columns to each. The shader has the
/// same.
const ROUND: f32 = 4.0;
/// How many columns the front of the machine is wide.
const FRONT: i32 = 12;
/// There to be seen, but neither in the shadows nor in the floor.
const PLAIN: How = How { clear: false, casts: false, mirrored: false };

/// The colours of the place: the song's three, the most of it first, and the one of them that is
/// blue or violet for its lines and whatever is hardly lit; and its air.
#[derive(Clone, Copy)]
struct Lights {
    all: [[f32; 3]; 3],
    cool: [f32; 3],
    air: [f32; 3],
}

impl Lights {
    fn new(b: &Builder, at: f32, quiet: bool) -> Self {
        let all = singers::lights(b.film, at).unwrap_or([b.tones.pop, b.tones.pop2, b.tones.air]);
        let hue = |c: [f32; 3]| palette::hue(palette::oklab(encoded(c)));
        let off = |c: &[f32; 3]| (hue(*c) - 278.0).abs();
        let near = all.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(all[0]);
        // Without one of those the night is violet all the same.
        let night = hue(near).clamp(252.0, 304.0);
        let cool = if off(&near) < 34.0 { near } else { linear(palette::lch(0.58, 0.24, night)) };
        // Lamps that are half down: a yellow one is amber then.
        let all = if quiet { all.map(|c| mul(shaded(c, 0.4), 2.5)) } else { all };
        Self { all, cool, air: linear(palette::lch(0.5, 0.15, night)) }
    }

    /// What the machine is made of, `k` as light as it can be.
    fn shell(&self, k: f32) -> [f32; 3] {
        mul(mix([0.006; 3], mul(self.air, 0.05), 0.7), k)
    }

    /// What can be taken hold of on it.
    fn grip(&self) -> [f32; 3] {
        mix([0.012; 3], mul(self.air, 0.09), 0.6)
    }
}

/// One side of the machine that faces the field: the middle of its foot, and how it stands.
#[derive(Clone, Copy)]
struct Board {
    at: Vec3,
    turn: Quat,
    wide: f32,
    high: f32,
}

impl Board {
    /// `x` across it, `y` up it, `z` out of it.
    fn on(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.at + self.turn * Vec3::new(x, y, z)
    }

    /// The next one, as wide as this and `high`, from its upper edge on and leaned back by so
    /// much.
    fn above(&self, high: f32, lean: f32) -> Self {
        Self { at: self.on(0.0, self.high, 0.0), turn: Quat::from_rotation_arc(Vec3::X, self.turn * Vec3::X) * rx(-lean), high, ..*self }
    }
}

fn act(kind: Moves, phase: f32, much: f32, speed: f32) -> [f32; 4] {
    [kind as u32 as f32, phase, much, speed]
}

/// Lit as the beat runs over a column, and again whenever it is back.
fn played(column: f32, much: f32) -> [f32; 4] {
    act(Moves::Play, -column * 0.5, much, ROUND)
}

/// How much of the time an act takes belongs to parts of the song like `role`.
fn share(b: &Builder, role: Role) -> f32 {
    let (Some(first), Some(last)) = (b.stations.first(), b.stations.last()) else { return 0.0 };
    let of = |from: f32, to: f32| (to.min(last.end) - from.max(first.start)).max(0.0);
    b.film.scenes.iter().filter(|s| s.role == role).map(|s| of(s.start, s.end)).sum::<f32>() / (last.end - first.start).max(0.1)
}

pub fn pads(b: &mut Builder) -> Rig {
    let start = b.stations.first().map_or(0.0, |s| s.start) + 0.01;
    let l = Lights::new(b, start, share(b, Role::Chorus) + share(b, Role::Break) < 0.5);
    let first = l.all[0];
    let seed = hash(&b.film.track_id) as u32;
    let mut rig = Rig::new();
    let dark = mix([0.002; 3], mul(l.air, 0.014), 0.9);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.35, 0.85, 0.65).normalize().to_array(), 0.85);
        g.key = [0.72, 0.72, 0.78, 0.007];
        g.high = four(mix(mul(l.air, 0.3), [0.05; 3], 0.25), 0.0);
        g.low = four(mix(mul(l.air, 0.14), [0.03; 3], 0.3), 0.0);
        g.rim = four(mix(l.cool, [1.0; 3], 0.3), 1.1);
        g.sky_high = four(mul(dark, 0.6), 0.0);
        g.sky_low = four(mix(dark, mul(l.air, 0.09), 0.85), 2.2);
        g.fog = [0.014, 21.0, 0.8, 0.0];
        g.ground = [TOP, 0.7, 10.0, PITCH];
        g.ground_a = four(mix([0.01; 3], mul(l.air, 0.03), 0.6), 0.25);
        g.ground_b = four(mix(l.cool, [1.0; 3], 0.12), 0.9);
        g.dust = [1.0, 0.03, 0.7, 12.0];
        g.dust_col = four(mix(first, [1.0; 3], 0.4), 0.4);
        rig.dust = 180;
    }
    rig.post.bloom = [0.85, 0.95, 0.2, 0.0];
    rig.post.grade = [1.07, 1.06, 1.1, 0.48];

    let (lo, hi) = b.extent();
    let (deepest, nearest) = b.depths();
    // It stands on the lines between the pads, the middle of it between two columns.
    let line = |v: f32| (v / PITCH).round() * PITCH;
    let mid = line((lo.x + hi.x) * 0.5);
    let foot = line(deepest - 7.0);
    let half = ((hi.x - lo.x) * 0.5 + 12.0).max(24.0);
    field(b, &l, seed, [mid - half, mid + half], [foot, nearest + 5.0]);
    machine(b, &l, seed, Vec3::new(mid, 0.0, foot));
    rig
}

/// The light in a pad: `much` of it when it is dark, and by how much more of that it is lit as
/// it is played. Some of it falls on the pads beside it, unless it is one of many.
fn pad<'a>(list: &'a mut List, kit: &Kit, at: Vec3, color: [f32; 3], much: f32, edge: f32, spills: bool) -> &'a mut Body {
    let wide = if spills { 1.6 } else { 1.04 };
    let body = list.add(kit.quad, How::CLEAR, Body::new(Mat4::from_scale_rotation_translation(Vec3::splat(PAD * wide), rx(-90.0), at.with_y(TOP + 0.012))));
    body.color = four(color, 0.62);
    body.side = four(color, 0.0);
    body.mat = [Air::Pad as u32 as f32, 1.0, 0.0, much];
    body.fx = [0.0, 0.0, wide, edge];
    body
}

/// The pads under somebody who dances, in their own colour: the one they are on lit with every
/// beat, and those beside it by turns.
pub fn stepped(list: &mut List, kit: &Kit, foot: Vec3, own: [f32; 3], there: f32, beat: f32, hard: f32) {
    let cell = |v: f32| (v / PITCH).floor();
    let (x, z) = (cell(foot.x), cell(foot.z));
    let since = beat.rem_euclid(1.0);
    let odd = beat.rem_euclid(2.0) >= 1.0;
    for (i, k) in [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let at = Vec3::new((x + i + 0.5) * PITCH, 0.0, (z + k + 0.5) * PITCH);
        // How much of them is on it.
        let off = (at.x - foot.x).abs().max((at.z - foot.z).abs()) / PITCH;
        let on = (1.0 - (off - 0.35).max(0.0) / 0.5).clamp(0.0, 1.0);
        let turn = if (i + k) as i32 == 0 && (i, k) != (0.0, 0.0) || i * k == 1.0 { 0.0 } else { 0.5 * f32::from(u8::from((i != 0.0) == odd)) };
        let kick = (-since * 3.0).exp() * hard;
        let much = on * (0.45 + 1.7 * kick) + (1.0 - on) * turn * kick;
        if much * there > 0.02 {
            pad(list, kit, at, own, much, on, true).color[3] *= there;
        }
    }
}

/// The pads that have something to play.
fn field(b: &mut Builder, l: &Lights, seed: u32, x: [f32; 2], z: [f32; 2]) {
    let kit = *b.kit;
    let feet: Vec<Vec3> = b.stations.iter().flat_map(|s| &s.places).map(|p| p.spot.foot).collect();
    let [from, to] = x.map(|x| (x / PITCH).round() as i32);
    let [back, front] = z.map(|z| (z / PITCH).round() as i32);
    let broken = share(b, Role::Break);
    let start = b.stations.first().map_or(0.0, |s| s.start);
    let before = b.film.scenes.iter().filter(|s| s.role == Role::Break && s.start < start - 0.5).count();
    let shows = [seed as usize % 4 + before, (seed as usize / 4) % 3 + 1 + seed as usize % 4 + before].map(|k| SHOWS[k % 4]);
    for r in back..front {
        for c in from..to {
            let at = Vec3::new((c as f32 + 0.5) * PITCH, 0.0, (r as f32 + 0.5) * PITCH);
            if let Some(voice) = plays(seed, c, r - back).filter(|_| broken < 0.85) {
                let body = pad(&mut b.list, &kit, at, l.all[voice], 0.1, 1.0, true);
                body.act = played(c as f32, 20.0);
                body.on(Group::Floor);
            }
            if broken < 0.2 {
                continue;
            }
            // Out from whoever is nearest.
            let Some(near) = feet.iter().min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at))) else { continue };
            let off = (at - Vec3::new((near.x / PITCH).floor() + 0.5, 0.0, (near.z / PITCH).floor() + 0.5) * PITCH) / PITCH;
            for (show, group) in shows.into_iter().zip([Group::Even, Group::Odd]) {
                let reach = off.x.abs().max(off.z.abs());
                if reach > if group == Group::Even { 9.5 } else { 5.5 } {
                    continue;
                }
                let (phase, round, which) = show.at(off);
                let color = mix(l.all[which], l.all[1 - which], (reach / 9.0).min(1.0) * 0.6);
                let body = pad(&mut b.list, &kit, at, color, 0.08, 0.0, false);
                body.act = act(Moves::Play, -phase, 22.0, round);
                body.on(group);
            }
        }
    }
}

/// What the field does while nobody sings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Show {
    /// Rings out from the feet.
    Rings,
    /// Slanting rows, from left to right.
    Wave,
    /// Every other pad, and then the others.
    Checks,
    /// Arms that go round whoever dances.
    Wheel,
}

const SHOWS: [Show; 4] = [Show::Rings, Show::Wave, Show::Checks, Show::Wheel];

impl Show {
    /// When a pad `off` from the one somebody dances on is lit, in beats, after how many it is
    /// lit again, and in which of the first two colours.
    fn at(self, off: Vec3) -> (f32, f32, usize) {
        let (x, z) = (off.x.round(), off.z.round());
        match self {
            Show::Rings => (x.abs().max(z.abs()) * 0.5, 2.0, 0),
            Show::Wave => ((x + z * 0.5) * 0.5, 4.0, 0),
            Show::Checks => ((x + z).rem_euclid(2.0), 2.0, (x + z).rem_euclid(2.0) as usize),
            Show::Wheel => (z.atan2(x) / PI * 4.0, 4.0, usize::from(z > 0.0)),
        }
    }
}

/// Which of three voices a pad plays, if any: a kick on every beat, a snare on every other, what
/// ticks between them, and a tune that wanders over the rows behind.
fn plays(seed: u32, column: i32, row: i32) -> Option<usize> {
    let step = column.rem_euclid(8);
    match row.rem_euclid(7) {
        0 => (step % 2 == 0).then_some(0),
        1 => (step % 4 == 2).then_some(1),
        2 => (step % 2 == 1).then_some(2),
        r @ 4..=6 => {
            let turn = column.div_euclid(16) * 31 + row.div_euclid(7) * 7;
            let at = column.rem_euclid(16) as u32;
            let high = (rand(seed ^ turn as u32, 100 + at) * 5.0) as i32;
            (high == r - 4).then_some(0)
        }
        _ => None,
    }
}

/// A plain plate, `k` as light as the machine gets.
fn plate(b: &mut Builder, l: &Lights, on: &Board, k: f32) {
    let shell = l.shell(k);
    let kit = *b.kit;
    // So large and flat that an edge of light would run all over it.
    b.solid(kit.cube, How::SET, on.on(0.0, on.high * 0.5, -0.5), on.turn, Vec3::new(on.wide, on.high, 1.0), shell, mul(shell, 0.4), Stuff::Gloss, -1.0);
}

/// A line of light across a board, and what it throws on that above it.
fn seam(b: &mut Builder, on: &Board, y: f32, color: [f32; 3], glow: f32, throws: f32, group: Group) {
    let kit = *b.kit;
    b.lamp(kit.cube, on.on(0.0, y, 0.03), on.turn, Vec3::new(on.wide, 0.07, 0.07), color, glow, 0.2).on(group);
    if throws != 0.0 {
        b.air(Air::Glow, kit.quad, How::LIGHT, on.on(0.0, y, 0.09), on.turn, Vec3::new(on.wide * 1.5, throws, 1.0), color, 0.3, 1.0).on(group);
    }
}

fn machine(b: &mut Builder, l: &Lights, seed: u32, foot: Vec3) {
    let kit = *b.kit;
    let [first, second, third] = l.all;
    let wide = FRONT as f32 * PITCH;
    let any = |k: u32| rand(seed, 40 + k);

    // A key at the end of each column, struck as the beat is there.
    let keys = Board { at: foot, turn: rx(-46.0), wide, high: 2.1 };
    plate(b, l, &keys, 0.7);
    let col = (foot.x / PITCH).round() as i32;
    for k in 0..FRONT {
        let c = col - FRONT / 2 + k;
        let x = (k as f32 + 0.5 - FRONT as f32 * 0.5) * PITCH;
        b.solid(kit.block, How::SET, keys.on(x, 1.05, 0.12), keys.turn, Vec3::new(1.56, 1.56, 0.36), l.grip(), l.grip(), Stuff::Gloss, 0.7);
        let color = if c.rem_euclid(4) == 0 { first } else { l.cool };
        let body = pad(&mut b.list, &kit, Vec3::ZERO, color, 0.12, 1.0, true);
        let place = Body::new(Mat4::from_scale_rotation_translation(Vec3::splat(1.44 * 1.6), keys.turn, keys.on(x, 1.05, 0.32)));
        body.rows = place.rows;
        body.act = played(c as f32, 16.0);
        body.on(Group::Floor);
    }

    // The knobs, on what leans back.
    let shelf = keys.above(4.7, 30.0);
    plate(b, l, &shelf, 0.9);
    seam(b, &shelf, 0.0, l.cool, 0.9, 3.4, Group::Back);
    let n = 5;
    for k in 0..n {
        let x = (k as f32 - (n - 1) as f32 * 0.5) * wide / n as f32;
        knob(b, l, &shelf, x, 2.45, 1.8, any(k), if k % 2 == 0 { first } else { second });
    }

    // The meters, with the song's name over the lowest of them.
    let wall = shelf.above(9.5, 3.0);
    plate(b, l, &wall, 0.35);
    seam(b, &wall, 0.0, l.cool, 1.0, 5.0, Group::Back);
    seam(b, &wall, wall.high, l.cool, 1.0, 0.0, Group::Back);
    meters(b, l, &wall, wide - 1.2, 0.5, wall.high - 1.0, 36);
    display(b, l, &wall, 0.0, 6.6, 11.0, 3.0, third);

    // Its two ends come round the field, with faders on them.
    for s in [-1.0f32, 1.0] {
        let turn = ry(-s * 34.0);
        let hinge = foot + Vec3::new(s * wide * 0.5, 0.0, 0.0);
        let long = 16.0;
        let side = Board { at: hinge + turn * Vec3::X * (s * long * 0.5), turn: turn * rx(-9.0), wide: long, high: 12.5 };
        plate(b, l, &side, 0.8);
        seam(b, &side, 0.4, l.cool, 0.9, 7.0, Group::Sides);
        seam(b, &side, side.high, l.cool, 0.9, 0.0, Group::Sides);
        for k in 0..5 {
            fader(b, l, &side, (k as f32 - 2.0) * 2.9, 1.8, 8.6, any(20 + k + if s > 0.0 { 20 } else { 0 }), [first, second][k as usize % 2]);
        }
    }

    // What of its light hangs in the air before and behind it.
    b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::new(0.0, 14.0, -9.0), Quat::IDENTITY, Vec3::new(78.0, 34.0, 1.0), l.cool, 0.2, 1.0).on(Group::Back);
    b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::new(0.0, 2.0, 1.5), Quat::IDENTITY, Vec3::new(50.0, 7.0, 1.0), l.cool, 0.14, 1.0).on(Group::Floor);
}

/// The song's name in lamps behind dark glass.
#[allow(clippy::too_many_arguments)]
fn display(b: &mut Builder, l: &Lights, on: &Board, x: f32, y: f32, wide: f32, high: f32, color: [f32; 3]) {
    let kit = *b.kit;
    b.solid(kit.block, How::SET, on.on(x, y, 0.3), on.turn, Vec3::new(wide, high, 0.6), [0.004, 0.004, 0.008], [0.004; 3], Stuff::Gloss, 0.8);
    let title = b.film.title.to_uppercase();
    let m = Mat4::from_rotation_translation(on.turn, on.on(x, y, 0.62));
    b.sign(&title, b.film.typo.small, Make::Flat, m, wide * 0.86, high * 0.5, mix(color, [1.0; 3], 0.2), 1.1, 0.2);
    let _ = l;
}

/// A knob as tall as whoever dances: a line of light on it, a ring of it round its foot, and
/// lamps as far round as it goes, one after the other.
#[allow(clippy::too_many_arguments)]
fn knob(b: &mut Builder, l: &Lights, on: &Board, x: f32, y: f32, r: f32, at: f32, color: [f32; 3]) {
    let kit = *b.kit;
    let stand = on.turn * rx(90.0);
    let body = l.grip();
    let tall = r * 0.62;
    b.air(Air::Glow, kit.quad, How::LIGHT, on.on(x, y, 0.04), on.turn, Vec3::splat(r * 4.2), color, 0.26, 1.0).on(Group::Back);
    b.lamp(kit.hoop, on.on(x, y, 0.05), on.turn, Vec3::new(r * 1.84, r * 1.84, 2.0), color, 1.2, 0.5).on(Group::Back);
    b.solid(kit.drum, How::SET, on.on(x, y, tall * 0.5), stand, Vec3::new(r * 1.62, tall, r * 1.62), body, mul(body, 0.8), Stuff::Gloss, 0.8);
    b.solid(kit.plate, How::SET, on.on(x, y, tall + 0.03), on.turn, Vec3::new(r * 1.44, r * 1.44, 0.06), mul(l.air, 0.5), mul(l.air, 0.3), Stuff::Metal, 0.8);
    let turn = lerp(-130.0, 130.0, at);
    let line = on.turn * rz(-turn);
    b.lamp(kit.cube, on.on(x, y, tall + 0.09) + line * Vec3::Y * (r * 0.44), line, Vec3::new(0.13, r * 0.62, 0.05), mix(color, [1.0; 3], 0.3), 1.4, 0.4).on(Group::Back);
    let n = 13;
    for k in 0..n {
        let u = k as f32 / (n - 1) as f32;
        let a = lerp(-130.0, 130.0, u).to_radians();
        let p = on.on(x + a.sin() * r * 1.16, y + a.cos() * r * 1.16, 0.04);
        let lamp = b.lamp(kit.plate, p, on.turn, Vec3::new(0.2, 0.2, 0.05), color, if u <= at { 0.55 } else { 0.07 }, 0.0);
        lamp.act = act(Moves::Play, -u * 4.0, 2.4, ROUND);
        lamp.on(Group::Back);
    }
}

/// A fader taller than whoever dances: a slot, lines beside it, and what slides in it.
#[allow(clippy::too_many_arguments)]
fn fader(b: &mut Builder, l: &Lights, on: &Board, x: f32, y: f32, long: f32, at: f32, color: [f32; 3]) {
    let kit = *b.kit;
    b.lamp(kit.cube, on.on(x, y + long * 0.5, 0.03), on.turn, Vec3::new(0.12, long, 0.04), color, 0.5, 0.2).on(Group::Sides);
    for k in 0..7 {
        let h = y + long * k as f32 / 6.0;
        b.lamp(kit.cube, on.on(x, h, 0.0), on.turn, Vec3::new(if k % 3 == 0 { 1.7 } else { 1.1 }, 0.05, 0.03), l.cool, 0.4, 0.0).on(Group::Sides);
    }
    let p = on.on(x, y + long * lerp(0.2, 0.8, at), 0.5);
    let slide = act(Moves::Float, at * TAU, long * 0.13, TAU / (b.film.music.beat_len() * 8.0));
    b.solid(kit.block, How::SET, p, on.turn, Vec3::new(1.5, 0.95, 0.9), l.grip(), mul(l.grip(), 0.8), Stuff::Gloss, 0.8).act = slide;
    b.lamp(kit.cube, p + on.turn * Vec3::Z * 0.46, on.turn, Vec3::new(1.4, 0.12, 0.03), mix(color, [1.0; 3], 0.2), 1.4, 0.3).on(Group::Sides).act = slide;
}

/// Meters side by side, each from the deep colour at its foot to the spark on top, low in the
/// middle and high at both ends.
fn meters(b: &mut Builder, l: &Lights, on: &Board, wide: f32, foot: f32, high: f32, n: usize) {
    let kit = *b.kit;
    let step = wide / n as f32;
    let [first, _, third] = l.all;
    for k in 0..n {
        let x = (k as f32 + 0.5) * step - wide * 0.5;
        let u = (x / (wide * 0.5)).abs();
        let high = high * lerp(0.42, 1.0, u * u * (3.0 - 2.0 * u));
        // The same on both sides of the middle.
        let id = (k as i32 * 2 - n as i32 + 1).abs();
        for (z, share, color, glow) in [(0.06, 1.0, third, 1.0), (0.12, 0.8, first, 0.95), (0.18, 0.5, l.cool, 0.95)] {
            let tall = high * share;
            // Drawn as light, so that it is as bright all along whatever stands before it.
            let body = b.air(Air::Sheet, kit.cube, How { clear: true, casts: false, mirrored: true }, on.on(x, foot + tall * 0.5, z), on.turn, Vec3::new(step * 0.72, tall, 0.01), color, glow, 0.0);
            body.fx[1] = 0.3;
            body.act = act(Moves::Bar, id as f32, 0.75, 0.0);
            body.on(Group::Back);
        }
    }
    // Cut into lamps by what lies across them.
    let rows = (high * 1.3 / 0.42) as i32;
    for k in 0..rows {
        b.solid(kit.cube, PLAIN, on.on(0.0, foot + 0.42 * (k as f32 + 1.0), 0.24), on.turn, Vec3::new(wide, 0.08, 0.03), [0.002; 3], [0.002; 3], Stuff::Matte, -1.0);
    }
}
