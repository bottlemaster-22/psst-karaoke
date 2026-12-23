//! The night shift: a pizzeria long after closing, for songs about robots that walk at night.
//! Its party hall, its show stage, the corridor at the back and the room with the monitors.
//! The house, its name, what hangs on its walls and its band are made up for this app.

use glam::{Mat4, Quat, Vec3};

use super::{
    crew::Who,
    gear::{self, Coat},
    letters::Make,
    motion::rand,
    watch::dawn,
    world::{four, lettering, luma, mix, mul, near, poster, rx, ry, rz, Builder, Rig, Tones},
};
use crate::{
    kinetic::{film::Face, genre::Thing},
    space::{Act as Moves, Air, How, Stuff},
};

/// What the house is called.
pub const HOUSE: &str = "HORNSWORTH'S";

/// The gloss of what is too large and flat for light to run along its edges.
const DULL: f32 = -1.0;

/// How long the shift is, in hours, however long the song.
const HOURS: f32 = 6.0;

/// The colours of the house: its own, worn, and leaning to the song's.
struct House {
    /// The walls, high and low.
    upper: [f32; 3],
    lower: [f32; 3],
    /// Light and dark tiles.
    tile: [f32; 3],
    soot: [f32; 3],
    curtain: [f32; 3],
    cloth: [f32; 3],
    gold: [f32; 3],
    bone: [f32; 3],
    steel: [f32; 3],
    /// What the lamps burn in.
    lamp: [f32; 3],
    /// What burns in the dark.
    eyes: [f32; 3],
}

fn toned(c: [f32; 3], l: f32) -> [f32; 3] {
    mul(c, l / luma(c).max(0.02))
}

/// As bright as a colour gets.
fn full(c: [f32; 3]) -> [f32; 3] {
    mul(c, 1.0 / c[0].max(c[1]).max(c[2]).max(0.05))
}

impl House {
    fn new(t: &Tones) -> Self {
        let upper = mix(toned(mix(t.pop2, t.air, 0.4), 0.05), [0.062, 0.05, 0.034], 0.45);
        Self {
            upper,
            lower: mul(mix(upper, [0.03, 0.045, 0.045], 0.5), 0.6),
            tile: [0.3, 0.28, 0.23],
            soot: [0.012, 0.012, 0.014],
            curtain: mix([0.2, 0.012, 0.014], toned(t.pop, 0.045), 0.35),
            cloth: mix([0.32, 0.03, 0.028], toned(t.pop, 0.1), 0.4),
            gold: [0.6, 0.38, 0.11],
            bone: [0.5, 0.46, 0.37],
            steel: [0.3, 0.3, 0.31],
            lamp: mix([1.0, 0.7, 0.4], full(t.pop), 0.18),
            eyes: mix(full(t.pop), [1.0, 0.86, 0.6], 0.25),
        }
    }

    /// The light of the house at night: next to none, from above, and an edge of the song's.
    fn night(&self, t: &Tones) -> Rig {
        let mut rig = Rig::new();
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.38, 0.85, 0.48).normalize().to_array(), 1.0);
        g.key = [self.lamp[0] * 1.35, self.lamp[1] * 1.35, self.lamp[2] * 1.35, 0.006];
        g.high = four(mix([0.05, 0.055, 0.06], mul(t.air, 0.3), 0.55), 0.0);
        g.low = four(mix([0.035, 0.03, 0.026], mul(t.pop2, 0.08), 0.5), 0.0);
        g.rim = four(mix(t.pop2, t.air, 0.35), 0.85);
        g.sky_high = four([0.002; 3], 0.0);
        g.sky_low = four(mul(self.upper, 0.12), 2.0);
        g.fog = [0.022, 9.0, 0.85, 0.0];
        g.ground = [0.0, 0.34, 2.0, 1.15];
        g.ground_a = four(self.soot, 0.04);
        g.ground_b = four(mul(self.tile, 0.62), 0.0);
        g.dust = [1.0, 0.016, 0.45, 8.0];
        g.dust_col = four(self.lamp, 0.35);
        rig.dust = 150;
        // Lamps hang where they like: pools of light on the floor.
        g.pool = [0.0, 0.0, 9.0, 0.5];
        // An old tape of it.
        rig.post.stock = [0.022, 0.0, 0.42, -0.12];
        rig.post.broken[0] = 0.0016;
        rig.post.bloom = [0.86, 0.78, 0.22, 0.0];
        rig.post.grade = [1.12, 1.08, 1.0, 0.68];
        rig.post.shade[3] = 0.075;
        rig.post.lens[3] = 0.5;
        rig
    }
}

/// The walls of a room from corner `a` to corner `c`: where the middle of each foot is, how it is
/// turned, and how wide it is. The one behind the reader comes last.
fn sides(a: Vec3, c: Vec3) -> [(Vec3, f32, f32); 4] {
    let (mid, size) = ((a + c) * 0.5, c - a);
    [
        (Vec3::new(mid.x, 0.0, a.z), 0.0, size.x),
        (Vec3::new(a.x, 0.0, mid.z), 90.0, size.z),
        (Vec3::new(c.x, 0.0, mid.z), -90.0, size.z),
        (Vec3::new(mid.x, 0.0, c.z), 180.0, size.x),
    ]
}

/// How high the tiles along the walls go.
const BAND: f32 = 1.7;

/// One wall: painted boards below, a strip of tiles, stained paint above.
fn wall(b: &mut Builder, h: &House, foot: Vec3, turn: Quat, wide: f32, high: f32, seed: f32) {
    let kit = *b.kit;
    let on = |x: f32, y: f32, z: f32| foot + turn * Vec3::new(x, y, z);
    b.solid(kit.cube, How::SET, on(0.0, BAND * 0.5, -0.1), turn, Vec3::new(wide, BAND, 0.2), h.lower, h.lower, Stuff::Stone, DULL).fx[3] = seed;
    // Two rows of tiles, light and dark, between two rails.
    let cell = 0.2;
    let strip = b.solid(kit.cube, How::SET, on(0.0, BAND + cell, -0.06), turn, Vec3::new(wide, cell * 2.0, 0.16), mul(h.tile, 0.75), h.soot, Stuff::Checks, 0.35);
    strip.fx[2] = (wide / cell).round();
    strip.fx[3] = 2.0;
    for y in [BAND - 0.03, BAND + cell * 2.0 + 0.03] {
        b.solid(kit.cube, How::SET, on(0.0, y, 0.02), turn, Vec3::new(wide, 0.07, 0.1), mul(h.gold, 0.35), mul(h.gold, 0.3), Stuff::Gloss, 0.4);
    }
    b.solid(kit.cube, How::SET, on(0.0, 0.1, 0.02), turn, Vec3::new(wide, 0.2, 0.08), h.soot, h.soot, Stuff::Gloss, 0.4);
    let from = BAND + cell * 2.0;
    b.solid(kit.cube, How::SET, on(0.0, from + (high - from) * 0.5, -0.12), turn, Vec3::new(wide, high - from, 0.2), h.upper, mul(h.upper, 0.7), Stuff::Stone, DULL).fx[3] = seed + 0.31;
}

/// A ceiling of panels in a grid, some of them stained and one or two gone.
fn ceiling(b: &mut Builder, h: &House, a: Vec3, c: Vec3, seed: u32) {
    let kit = *b.kit;
    let (mid, size) = ((a + c) * 0.5, c - a);
    let dark = mul(mix(h.upper, h.soot, 0.4), 0.42);
    let cell = 1.6;
    let (nx, nz) = ((size.x / cell).round().max(1.0), (size.z / cell).round().max(1.0));
    let panels = b.solid(kit.cube, How::SET, Vec3::new(mid.x, c.y + 0.1, mid.z), Quat::IDENTITY, Vec3::new(size.x, 0.2, size.z), dark, mul(dark, 0.72), Stuff::Checks, DULL);
    panels.fx[2] = nx;
    panels.fx[3] = nz;
    let bar = mul(h.bone, 0.09);
    for i in 1..nx as i32 {
        b.solid(kit.cube, How::SET, Vec3::new(a.x + size.x * i as f32 / nx, c.y - 0.012, mid.z), Quat::IDENTITY, Vec3::new(0.05, 0.03, size.z), bar, bar, Stuff::Gloss, 0.2);
    }
    for i in 1..nz as i32 {
        b.solid(kit.cube, How::SET, Vec3::new(mid.x, c.y - 0.012, a.z + size.z * i as f32 / nz), Quat::IDENTITY, Vec3::new(size.x, 0.03, 0.05), bar, bar, Stuff::Gloss, 0.2);
    }
    for k in 0..(nx * nz / 14.0) as u32 {
        let at = |s: u32, n: f32| (rand(seed + s, k) * n).floor() + 0.5;
        let p = Vec3::new(a.x + at(61, nx) * size.x / nx, c.y - 0.004, a.z + at(62, nz) * size.z / nz);
        b.solid(kit.cube, How::SET, p, Quat::IDENTITY, Vec3::new(size.x / nx, 0.012, size.z / nz), [0.0012; 3], [0.0012; 3], Stuff::Matte, DULL);
    }
}

/// A lamp on its wire over whatever is below it, its light in the air and on the ground.
fn lamp(b: &mut Builder, h: &House, at: Vec3, drop: f32, wide: f32, lit: bool, phase: f32) {
    let kit = *b.kit;
    let Some(crew) = kit.crew else { return };
    let body = b.put(crew.lamp, How::SOLID, at, Quat::IDENTITY, Vec3::splat(drop));
    // Its inside is what glows, its outside is painted.
    body.color = four(mul(h.lamp, if lit { 2.2 } else { 0.05 }), 1.0);
    body.side = four(mul(h.cloth, 0.7), 0.0);
    body.mat = [Stuff::Gloss as u32 as f32, 0.5, 1.0, 0.0];
    body.act = [Moves::Swing as u32 as f32, phase, 0.045, 0.9];
    if !lit {
        return;
    }
    let foot = at - Vec3::Y * drop;
    b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::Z * 0.1, Quat::IDENTITY, Vec3::splat(wide * 0.62), h.lamp, 0.5, 1.0);
    b.air(Air::Beam, kit.ray, How::LIGHT, foot + Vec3::Y * 0.1, Quat::IDENTITY, Vec3::new(wide, foot.y + 0.4, wide), h.lamp, 0.17, 1.0);
    b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(foot.x, 0.03, foot.z), rx(-90.0), Vec3::new(wide * 1.25, wide * 1.25, 1.0), h.lamp, 0.2, 1.0);
}

/// A string of flags from `a` to `c`, sagging.
fn flags(b: &mut Builder, h: &House, t: &Tones, a: Vec3, c: Vec3, sag: f32, seed: u32) {
    let kit = *b.kit;
    let Some(crew) = kit.crew else { return };
    let n = (a.distance(c) / 0.44) as usize;
    let way = (c - a).normalize_or(Vec3::X);
    let turn = Quat::from_rotation_y((-way.z).atan2(way.x));
    let colours = [h.cloth, mul(h.bone, 0.8), mul(t.pop2, 0.35 / luma(t.pop2).max(0.35)), mul(h.gold, 0.8)];
    for i in 0..n {
        // One here and there has come off.
        if rand(seed, i as u32) < 0.12 {
            continue;
        }
        let k = (i as f32 + 0.5) / n as f32;
        let at = a.lerp(c, k) - Vec3::Y * sag * 4.0 * k * (1.0 - k);
        let col = colours[(i + seed as usize) % 4];
        let flag = b.solid(crew.flag, How::SET, at, turn * rz(8.0 * (rand(seed, 50 + i as u32) - 0.5)), Vec3::splat(0.4), col, mul(col, 0.6), Stuff::Matte, 0.0);
        flag.act = [Moves::Swing as u32 as f32, i as f32 * 0.7, 0.05, 1.1];
    }
}

/// Two lights close together, low in the dark.
fn eyes(b: &mut Builder, h: &House, at: Vec3, turn: Quat, apart: f32, r: f32) {
    let kit = *b.kit;
    for s in [-0.5, 0.5] {
        let p = at + turn * Vec3::X * apart * s;
        b.lamp(kit.ball, p, turn, Vec3::splat(r), h.eyes, 3.0, 0.4);
        b.air(Air::Glow, kit.quad, How::LIGHT, p + turn * Vec3::Z * r, turn, Vec3::splat(r * 6.0), h.eyes, 0.4, 1.0);
    }
}

/// A grille in a wall, and now and then something behind it.
fn grille(b: &mut Builder, h: &House, at: Vec3, turn: Quat, somebody: bool) {
    let kit = *b.kit;
    let steel = mul(h.steel, 0.35);
    b.solid(kit.quad, How::SET, at + turn * Vec3::Z * 0.01, turn, Vec3::new(1.5, 0.9, 1.0), [0.002; 3], [0.002; 3], Stuff::Matte, 0.0);
    if somebody {
        eyes(b, h, at + turn * Vec3::new(0.12, 0.04, 0.03), turn, 0.24, 0.07);
    }
    for i in 0..7 {
        b.solid(kit.cube, How::SET, at + turn * Vec3::new(0.0, -0.39 + 0.13 * i as f32, 0.06), turn * rx(28.0), Vec3::new(1.5, 0.05, 0.05), steel, steel, Stuff::Gloss, 0.6);
    }
    for s in [-1.0, 1.0] {
        b.solid(kit.cube, How::SET, at + turn * Vec3::new(s * 0.78, 0.0, 0.05), turn, Vec3::new(0.1, 1.02, 0.1), steel, steel, Stuff::Gloss, 0.6);
        b.solid(kit.cube, How::SET, at + turn * Vec3::new(0.0, s * 0.48, 0.05), turn, Vec3::new(1.66, 0.1, 0.1), steel, steel, Stuff::Gloss, 0.6);
    }
}

/// The clock on the wall: midnight as the song begins, six when it is over.
pub fn clock(b: &mut Builder, at: Vec3, turn: Quat, r: f32) {
    let t = b.tones;
    let h = House::new(&t);
    let kit = *b.kit;
    let Some(crew) = kit.crew else { return };
    let on = |x: f32, y: f32, z: f32| at + turn * Vec3::new(x, y, z);
    b.solid(kit.drum, How::SET, on(0.0, 0.0, 0.03), turn * rx(90.0), Vec3::new(r * 2.0, 0.06, r * 2.0), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5);
    let face = b.lamp(kit.plate, on(0.0, 0.0, 0.05), turn, Vec3::new(r * 1.86, r * 1.86, 0.04), mix(h.bone, h.lamp, 0.4), 0.55, 0.0);
    face.fx[1] = 0.0;
    b.solid(kit.donut, How::SET, on(0.0, 0.0, 0.07), turn, Vec3::new(r * 1.98, r * 1.98, r * 0.5), mul(h.cloth, 0.8), mul(h.cloth, 0.6), Stuff::Gloss, 0.6);
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::TAU / 12.0;
        let long = if i % 3 == 0 { 0.2 } else { 0.1 };
        let k = r * (0.84 - long * 0.5);
        b.solid(kit.cube, How::SET, on(a.sin() * k, a.cos() * k, 0.075), turn * Quat::from_rotation_z(-a), Vec3::new(r * if i % 3 == 0 { 0.07 } else { 0.035 }, r * long, 0.01), [0.01; 3], [0.01; 3], Stuff::Matte, 0.0);
    }
    let long = dawn(b.film);
    let pi = std::f32::consts::PI;
    for (hand, size, speed, z) in [(crew.hands[0], 0.56, HOURS / 12.0 * pi * 2.0 / long, 0.1), (crew.hands[1], 0.8, HOURS * pi * 2.0 / long, 0.12)] {
        let body = b.solid(hand, How::SET, on(0.0, 0.0, z), turn, Vec3::new(r * size, r * size, 0.02), [0.01; 3], [0.01; 3], Stuff::Gloss, 0.3);
        body.act = [Moves::Hand as u32 as f32, 0.0, 0.0, speed];
    }
    b.solid(kit.drum, How::SET, on(0.0, 0.0, 0.13), turn * rx(90.0), Vec3::new(r * 0.12, 0.03, r * 0.12), mul(h.gold, 0.8), mul(h.gold, 0.8), Stuff::Gloss, 0.7);
}

/// A drawing of one of the band as a child would cut it out of paper, for the bills.
fn portrait(b: &mut Builder, who: Who, m: Mat4, k: f32, ink: [f32; 3], pale: [f32; 3], loud: [f32; 3]) {
    let kit = *b.kit;
    let mut layer = 0;
    let mut put = |b: &mut Builder, mesh, x: f32, y: f32, w: f32, h: f32, turn: f32, c: [f32; 3]| {
        layer += 1;
        let at = m * Mat4::from_translation(Vec3::new(x * k, y * k, 0.0022 * layer as f32)) * Mat4::from_rotation_z(turn.to_radians());
        let (_, q, p) = at.to_scale_rotation_translation();
        b.solid(mesh, How::SET, p, q, Vec3::new(w * k, h * k, 0.002), c, c, Stuff::Paper, 0.0);
    };
    let both = [-1.0f32, 1.0];
    match who {
        Who::Ram => {
            for s in both {
                put(b, kit.plate, 0.5 * s, 0.2, 0.62, 0.62, 0.0, pale);
                put(b, kit.plate, 0.52 * s, 0.17, 0.3, 0.3, 0.0, ink);
                put(b, kit.plate, 0.5 * s, 0.1, 0.17, 0.17, 0.0, pale);
            }
            put(b, kit.plate, 0.0, 0.0, 0.86, 0.95, 0.0, loud);
            put(b, kit.plate, 0.0, -0.22, 0.52, 0.42, 0.0, pale);
            put(b, kit.plate, 0.0, -0.1, 0.2, 0.12, 0.0, ink);
            put(b, kit.quad, 0.0, -0.31, 0.3, 0.035, 0.0, ink);
            put(b, kit.quad, 0.0, 0.52, 0.36, 0.22, 0.0, pale);
            put(b, kit.plate, 0.0, 0.68, 0.5, 0.26, 0.0, pale);
        }
        Who::Owl => {
            for s in both {
                put(b, kit.quad, 0.32 * s, 0.5, 0.2, 0.42, -34.0 * s, loud);
            }
            put(b, kit.plate, 0.0, 0.0, 1.0, 1.02, 0.0, loud);
            for s in both {
                put(b, kit.plate, 0.23 * s, 0.1, 0.5, 0.5, 0.0, pale);
            }
            put(b, kit.quad, 0.0, -0.12, 0.17, 0.17, 45.0, ink);
        }
        Who::Goose => {
            put(b, kit.quad, 0.0, -0.45, 0.27, 0.7, 0.0, pale);
            put(b, kit.quad, 0.0, -0.34, 0.4, 0.13, 0.0, loud);
            put(b, kit.plate, 0.0, 0.22, 0.62, 0.62, 0.0, pale);
            put(b, kit.plate, 0.0, 0.06, 0.46, 0.22, 0.0, loud);
            put(b, kit.quad, 0.0, 0.06, 0.36, 0.025, 0.0, ink);
        }
        Who::Walrus => {
            put(b, kit.star, -0.08, 0.6, 0.3, 0.3, 12.0, pale);
            put(b, kit.plate, 0.0, 0.05, 0.98, 0.9, 0.0, loud);
            for s in both {
                put(b, kit.quad, 0.14 * s, -0.42, 0.09, 0.44, 4.0 * s, pale);
            }
            for s in both {
                put(b, kit.plate, 0.17 * s, -0.16, 0.4, 0.32, 0.0, pale);
            }
            put(b, kit.plate, 0.0, 0.0, 0.2, 0.13, 0.0, ink);
        }
    }
    for s in both {
        let (x, y, r) = match who {
            Who::Ram => (0.19, 0.17, 0.17),
            Who::Owl => (0.23, 0.1, 0.27),
            Who::Goose => (0.14, 0.3, 0.13),
            Who::Walrus => (0.2, 0.17, 0.13),
        };
        put(b, kit.plate, x * s, y, r, r, 0.0, ink);
        put(b, kit.plate, x * s + r * 0.14, y + r * 0.16, r * 0.3, r * 0.3, 0.0, pale);
    }
}

/// The bills on the walls of the house: its band, its rules, and a job nobody keeps.
fn bill(b: &mut Builder, h: &House, at: Vec3, turn: Quat, w: f32, k: usize) {
    let kit = *b.kit;
    let t = b.tones;
    let high = w * 1.36;
    let tilt = turn * rz((rand(k as u32, 3) - 0.5) * 6.0);
    let m = Mat4::from_rotation_translation(tilt, at);
    let ink = [0.014, 0.012, 0.014];
    let pale = mul(h.bone, 0.85);
    let loud = [h.cloth, mul(t.pop2, 0.22 / luma(t.pop2).max(0.22)), mul(h.gold, 0.7)][k % 3];
    let on = |x: f32, y: f32| m * Mat4::from_translation(Vec3::new(x * w, y * high, 0.012));
    let sheet = |b: &mut Builder, c: [f32; 3]| {
        b.solid(kit.sheets[k % 3], How::SET, at, tilt, Vec3::new(w, high, 1.0), c, c, Stuff::Paper, 0.0).fx[3] = k as f32 * 2.3;
    };
    let kind = k % 7;
    if kind < 4 {
        let who = Who::ALL[kind];
        let ground = if near(loud, pale) { mul(h.gold, 0.7) } else { mul(loud, 0.45) };
        sheet(b, ground);
        portrait(b, who, on(0.0, 0.1), w * 0.72, ink, pale, loud);
        lettering(b, who.called(), Face::Shrikhand, on(0.0, -0.36), w * 0.84, high * 0.105, pale);
        return;
    }
    sheet(b, pale);
    let rows: &[(&str, Face, f32, f32)] = match kind {
        4 => &[("HELP WANTED", Face::Anton, 0.33, 0.17), ("NIGHT GUARD", Face::Anton, 0.12, 0.17), ("12 AM TO 6 AM", Face::SpecialElite, -0.09, 0.08), ("NO QUESTIONS", Face::SpecialElite, -0.24, 0.07), ("ASK AT THE COUNTER", Face::SpecialElite, -0.36, 0.05)],
        5 => &[("PARTY", Face::Shrikhand, 0.27, 0.2), ("ROOM 2", Face::Shrikhand, 0.03, 0.2), ("CLOSED", Face::Anton, -0.27, 0.16)],
        _ => &[("PIZZA", Face::Shrikhand, 0.3, 0.2), ("ALL NIGHT", Face::Anton, 0.07, 0.16), ("LIVE BAND", Face::SpecialElite, -0.16, 0.09), (HOUSE, Face::Shrikhand, -0.34, 0.09)],
    };
    for (i, (words, face, y, high_)) in rows.iter().enumerate() {
        lettering(b, words, *face, on(0.0, *y), w * 0.84, high * high_, if i == 0 { mul(loud, 0.8) } else { ink });
    }
}

/// A long table laid for a party: cloth, hats, plates, cups, a pizza, chairs along it.
fn table(b: &mut Builder, h: &House, t: &Tones, at: Vec3, yaw: f32, long: f32, seed: u32) {
    let kit = *b.kit;
    let Some(crew) = kit.crew else { return };
    let turn = ry(yaw);
    let on = |x: f32, y: f32, z: f32| at + turn * Vec3::new(x, y, z);
    let top = 0.98;
    let wide = 1.35;
    // The cloth hangs down over its edges in squares.
    let cloth = b.solid(kit.cube, How::SOLID, on(0.0, top - 0.17, 0.0), turn, Vec3::new(long, 0.34, wide), h.cloth, mul(h.bone, 0.7), Stuff::Checks, 0.1);
    cloth.fx[2] = (long / 0.3).round();
    cloth.fx[3] = 1.0;
    let cover = b.solid(kit.cube, How::SOLID, on(0.0, top, 0.0), turn, Vec3::new(long + 0.02, 0.03, wide + 0.02), h.cloth, mul(h.bone, 0.7), Stuff::Checks, 0.1);
    cover.fx[2] = (long / 0.3).round();
    cover.fx[3] = (wide / 0.3).round();
    for x in [-0.42, 0.42] {
        b.solid(kit.cube, How::SOLID, on(long * x, 0.4, 0.0), turn, Vec3::new(0.12, 0.8, 0.9), h.soot, h.soot, Stuff::Gloss, 0.4);
    }
    let n = (long / 0.78) as usize;
    let hats = [h.cloth, mul(t.pop2, 0.3 / luma(t.pop2).max(0.3)), mul(h.gold, 0.9), mul(h.bone, 0.8)];
    for i in 0..n {
        let x = (i as f32 + 0.5 - n as f32 * 0.5) * 0.78;
        for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let k = (i * 2 + j) as u32 + seed * 31;
            let r = |c: u32| rand(k, c);
            // Hats in a row, some of them knocked over.
            let c = hats[k as usize % 4];
            let down = r(1) < 0.14;
            let lie = if down { rz(100.0 * (r(2) - 0.5).signum()) * ry(80.0 * r(3)) } else { rz(8.0 * (r(2) - 0.5)) };
            let hat = b.solid(crew.hat, How::SET, on(x + 0.1 * (r(4) - 0.5), top + if down { 0.13 } else { 0.015 }, s * 0.32), turn * lie, Vec3::splat(0.34), mul(h.bone, 0.9), c, Stuff::Gloss, 0.2);
            hat.fx[3] = r(5);
            if r(6) < 0.8 {
                b.solid(kit.drum, How::SET, on(x + 0.3, top + 0.02, s * 0.45), turn, Vec3::new(0.3, 0.015, 0.3), mul(h.bone, 0.9), mul(h.bone, 0.9), Stuff::Gloss, 0.3);
            }
            if r(7) < 0.6 {
                b.solid(kit.drum, How::SET, on(x + 0.24, top + 0.1, s * 0.16), turn, Vec3::new(0.11, 0.17, 0.11), c, mul(c, 0.7), Stuff::Gloss, 0.4);
            }
            // Chairs, one of them pushed back.
            let back = 0.5 + if r(8) < 0.2 { 0.4 } else { 0.0 };
            let z = s * (wide * 0.5 + back - 0.2);
            let seat = mul(c, 0.4);
            b.solid(kit.block, How::SOLID, on(x, 0.56, z), turn, Vec3::new(0.52, 0.09, 0.5), seat, seat, Stuff::Gloss, 0.4);
            b.solid(kit.block, How::SOLID, on(x, 0.96, z + s * 0.25), turn * rx(s * 8.0), Vec3::new(0.52, 0.5, 0.06), seat, seat, Stuff::Gloss, 0.4);
            b.solid(kit.drum, How::SET, on(x, 0.27, z), turn, Vec3::new(0.08, 0.54, 0.08), mul(h.steel, 0.5), mul(h.steel, 0.5), Stuff::Gloss, 0.6);
        }
    }
    // A pizza nobody finished.
    let p = (rand(seed, 91) - 0.5) * (long - 1.4);
    for (w, y, c) in [(0.74, 0.03, mul(h.steel, 0.7)), (0.66, 0.05, [0.36, 0.17, 0.05]), (0.58, 0.062, [0.55, 0.3, 0.06])] {
        b.solid(kit.drum, How::SET, on(p, top + y, 0.0), turn, Vec3::new(w, 0.03, w), c, c, Stuff::Gloss, 0.25);
    }
    for i in 0..7 {
        let a = i as f32 * 2.4;
        let r = 0.07 + 0.16 * rand(seed, 100 + i);
        b.solid(kit.drum, How::SET, on(p + a.cos() * r, top + 0.08, a.sin() * r), turn, Vec3::new(0.1, 0.012, 0.1), [0.3, 0.03, 0.02], [0.3, 0.03, 0.02], Stuff::Gloss, 0.3);
    }
}

/// A few balloons on their strings, tied to `foot`.
fn balloons(b: &mut Builder, h: &House, t: &Tones, foot: Vec3, high: f32, seed: u32) {
    let kit = *b.kit;
    let colours = [h.cloth, mul(t.pop2, 0.32 / luma(t.pop2).max(0.32)), mul(h.gold, 0.9)];
    for i in 0..3u32 {
        let a = i as f32 * 2.1 + rand(seed, i) * 0.8;
        let at = foot + Vec3::new(a.cos() * 0.34, high - 0.32 * i as f32, a.sin() * 0.3);
        let c = colours[(i + seed) as usize % 3];
        let act = [Moves::Float as u32 as f32, i as f32 * 2.0 + seed as f32, 0.06, 0.8];
        b.solid(kit.ball, How::SOLID, at, rz(6.0 * (i as f32 - 1.0)), Vec3::new(0.52, 0.64, 0.52), c, mul(c, 0.7), Stuff::Gloss, 0.8).act = act;
        let down = at - Vec3::Y * 0.32 - foot;
        let line = Quat::from_rotation_arc(Vec3::Y, down.normalize_or(Vec3::Y));
        b.solid(kit.cube, How::SET, foot + down * 0.5, line, Vec3::new(0.012, down.length(), 0.012), mul(h.bone, 0.6), mul(h.bone, 0.6), Stuff::Matte, 0.0);
    }
}

/// A sign of light in a frame of bulbs that run round it.
fn bulbs(b: &mut Builder, h: &House, words: &str, m: Mat4, width: f32, high: f32) {
    let kit = *b.kit;
    let t = b.tones;
    let (w, _) = b.sign(words, Face::Shrikhand, Make::Solid, m, width, high, mix(h.lamp, full(t.pop), 0.35), 2.0, 0.2);
    let (w, high) = (w + 0.9, high + 0.75);
    let (_, turn, at) = m.to_scale_rotation_translation();
    b.solid(kit.block, How::SET, at - turn * Vec3::Z * 0.16, turn, Vec3::new(w + 0.3, high + 0.3, 0.2), mul(h.curtain, 0.3), mul(h.curtain, 0.3), Stuff::Matte, DULL);
    let step = 0.34;
    let round = 2.0 * (w + high);
    let n = (round / step) as usize;
    for i in 0..n {
        let s = i as f32 / n as f32 * round;
        let p = if s < w {
            Vec3::new(s - w * 0.5, high * 0.5, 0.0)
        } else if s < w + high {
            Vec3::new(w * 0.5, high * 0.5 - (s - w), 0.0)
        } else if s < 2.0 * w + high {
            Vec3::new(w * 0.5 - (s - w - high), -high * 0.5, 0.0)
        } else {
            Vec3::new(-w * 0.5, s - 2.0 * w - high - high * 0.5, 0.0)
        };
        // Every so often one is dead.
        let dead = rand(77, i as u32) < 0.13;
        b.lamp(kit.ball, m.transform_point3(p), turn, Vec3::splat(0.12), h.lamp, if dead { 0.05 } else { 2.6 }, if i % 3 == 0 { 0.9 } else { 0.2 });
    }
}

/// Curtains from `x0` to `x1`, their folds `deep`, at `z`, hung from `top`.
#[allow(clippy::too_many_arguments)]
fn curtain(b: &mut Builder, h: &House, x0: f32, x1: f32, z: f32, top: f32, foot: f32, part: Option<f32>) {
    let kit = *b.kit;
    let Some(crew) = kit.crew else { return };
    let c = h.curtain;
    let wide = 2.6;
    let n = ((x1 - x0) / wide).ceil() as i32;
    for i in 0..n {
        let x = x0 + (i as f32 + 0.5) * wide;
        // Drawn a little apart in one place.
        if part.is_some_and(|p| (x - p).abs() < wide * 0.55) {
            continue;
        }
        let body = b.solid(crew.drape, How::SET, Vec3::new(x, (top + foot) * 0.5, z), Quat::IDENTITY, Vec3::new(wide * 1.02, top - foot, 0.42), mul(c, 1.25), mul(c, 0.16), Stuff::Gloss, 0.12);
        body.act = [Moves::Swell as u32 as f32, i as f32 * 0.4, 0.008, 0.0];
    }
    // A short length of it gathered along the top, a fringe of gold under that.
    let n = ((x1 - x0) / 1.5).ceil() as i32;
    for i in 0..n {
        let wide = (x1 - x0) / n as f32;
        let x = x0 + (i as f32 + 0.5) * wide;
        let y = top + 0.12;
        b.solid(crew.drape, How::SET, Vec3::new(x, y, z + 0.34), Quat::IDENTITY, Vec3::new(wide * 1.01, 1.25, 0.24), mul(c, 1.5), mul(c, 0.25), Stuff::Gloss, 0.15);
        b.solid(crew.drape, How::SET, Vec3::new(x, y - 0.68, z + 0.36), Quat::IDENTITY, Vec3::new(wide * 1.01, 0.16, 0.22), mul(h.gold, 0.8), mul(h.gold, 0.2), Stuff::Gloss, 0.3);
    }
    b.solid(kit.cube, How::SET, Vec3::new((x0 + x1) * 0.5, top + 0.86, z + 0.35), Quat::IDENTITY, Vec3::new(x1 - x0, 0.3, 0.7), mul(h.gold, 0.32), mul(h.gold, 0.28), Stuff::Gloss, 0.45);
}

/// The hall where the parties are: tables laid, chairs pushed back, the stage behind its
/// curtain, one lamp in three still on.
pub fn parlour(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let h = House::new(&t);
    let mut rig = h.night(&t);
    // The street's lamp through the blinds of the front.
    rig.globals.gobo = [1.0, 0.8, 0.5, 0.0];
    let (lo, hi) = b.extent();
    let pad = 2.4;
    let a = Vec3::new(lo.x - pad, 0.0, lo.z - pad - 0.8);
    let c = Vec3::new(hi.x + pad, (hi.y + 1.7).max(6.6), hi.z + pad);
    let (mid, size) = ((a + c) * 0.5, c - a);
    let seed = b.rng.below(1000) as u32;
    for (k, (foot, turn, wide)) in sides(a, c).into_iter().enumerate() {
        wall(b, &h, foot, ry(turn), wide, c.y, k as f32 * 0.23);
    }
    // The ceiling, and the fat duct that runs along under it.
    ceiling(b, &h, a, c, seed);
    let steel = mul(h.steel, 0.5);
    for (z, r) in [(a.z + size.z * 0.3, 0.8), (a.z + size.z * 0.74, 0.55)] {
        b.solid(kit.drum, How::SET, Vec3::new(mid.x, c.y - 0.55, z), rz(90.0), Vec3::new(r, size.x, r), steel, steel, Stuff::Metal, 0.7);
        let mut x = a.x + 1.0;
        while x < c.x {
            b.solid(kit.drum, How::SET, Vec3::new(x, c.y - 0.55, z), rz(90.0), Vec3::new(r + 0.07, 0.07, r + 0.07), steel, steel, Stuff::Metal, 0.7);
            x += 1.9;
        }
    }
    // The stage at the end of the hall, shut for the night. Somebody looks out.
    let wide = (size.x - 2.0).min(11.0);
    let stage = Vec3::new(mid.x, 0.0, a.z);
    let gap = mid.x + wide * 0.2 * if rand(seed, 1) < 0.5 { -1.0 } else { 1.0 };
    b.solid(kit.cube, How::SET, stage + Vec3::new(0.0, 0.35, 0.55), Quat::IDENTITY, Vec3::new(wide, 0.7, 1.1), mul(h.curtain, 0.4), mul(h.curtain, 0.3), Stuff::Gloss, 0.3);
    let edge = b.solid(kit.cube, How::SET, stage + Vec3::new(0.0, 0.7, 1.08), Quat::IDENTITY, Vec3::new(wide, 0.2, 0.06), mul(h.tile, 0.8), h.soot, Stuff::Checks, 0.3);
    edge.fx[2] = (wide / 0.2).round();
    edge.fx[3] = 1.0;
    let top = (c.y - 1.5).min(5.6);
    b.solid(kit.quad, How::SET, stage + Vec3::new(0.0, 0.7 + (top - 0.7) * 0.5, 0.1), Quat::IDENTITY, Vec3::new(wide, top - 0.7, 1.0), [0.002; 3], [0.002; 3], Stuff::Matte, 0.0);
    curtain(b, &h, mid.x - wide * 0.5, mid.x + wide * 0.5, a.z + 0.45, top, 0.7, Some(gap));
    eyes(b, &h, Vec3::new(gap, 0.7 + 2.6, a.z + 0.3), Quat::IDENTITY, 0.42, 0.13);
    if b.crossed(Vec3::new(mid.x, top + 0.8, a.z + 1.0), Vec3::X * 2.4, 0.5) < 0.5 {
        bulbs(b, &h, HOUSE, Mat4::from_translation(Vec3::new(mid.x, top + 0.75, a.z + 1.0)), wide * 0.55, 0.62);
    }
    // Lamps over the tables: rows of them, one in three out.
    let step = 4.6;
    let (nx, nz) = (((size.x - 1.0) / step).round().max(2.0), ((size.z - 1.0) / step).round().max(2.0));
    let low = hi.y.max(3.9) + 0.5;
    let drop = (c.y - low.min(c.y - 0.9)).clamp(0.9, 2.4);
    for i in 0..nx as i32 {
        for j in 0..nz as i32 {
            let at = Vec3::new(a.x + (i as f32 + 0.5) * size.x / nx, c.y, a.z + (j as f32 + 0.5) * size.z / nz);
            let k = (i * 7 + j) as u32;
            if b.free(at - Vec3::Y * drop, 0.7) {
                lamp(b, &h, at, drop, 4.4, rand(seed, 10 + k) < 0.66, k as f32 * 1.3);
            }
        }
    }
    // Flags from wall to wall.
    let n = (size.z / 3.4) as i32;
    for i in 0..n {
        let z = a.z + (i as f32 + 0.6) * size.z / n as f32;
        let y = c.y - 0.75;
        let m = mid.x + (rand(seed, 40 + i as u32) - 0.5) * 3.0;
        flags(b, &h, &t, Vec3::new(a.x + 0.1, y, z), Vec3::new(m, y + 0.2, z + 0.6), 0.75, seed + i as u32);
        flags(b, &h, &t, Vec3::new(m, y + 0.2, z + 0.6), Vec3::new(c.x - 0.1, y, z - 0.2), 0.75, seed + 50 + i as u32);
    }
    // Tables wherever nobody sings and no camera goes.
    let mut made = 0;
    let mut laid: Vec<Vec3> = Vec::new();
    for i in 0..220u32 {
        if made >= 9 {
            break;
        }
        let long = 3.9;
        let yaw = if rand(seed, 200 + i * 3) < 0.6 { 90.0 } else { 0.0 } + 8.0 * (rand(seed, 201 + i * 3) - 0.5);
        let at = Vec3::new(b.rng.range(a.x + 1.6, c.x - 1.6), 0.0, b.rng.range(a.z + 2.6, c.z - 1.4));
        let turn = ry(yaw);
        let clear = [-0.42f32, -0.14, 0.14, 0.42].into_iter().all(|k| b.free(at + turn * Vec3::X * long * k + Vec3::Y * 0.7, 0.98));
        let ends = [-0.5f32, 0.5].map(|k| at + turn * Vec3::X * long * k);
        let inside = ends.iter().all(|p| p.x > a.x + 0.9 && p.x < c.x - 0.9 && p.z > a.z + 1.6 && p.z < c.z - 0.6);
        if !clear || !inside || laid.iter().any(|p| p.distance(at) < 3.3) {
            continue;
        }
        table(b, &h, &t, at, yaw, long, seed + i);
        if made % 2 == 0 {
            balloons(b, &h, &t, ends[made / 2 % 2] + Vec3::Y * 0.98, 1.9, seed + i);
        }
        laid.push(at);
        made += 1;
    }
    walls(b, &h, a, c, seed);
    rig
}

/// What hangs on the walls of a room and stands along them: bills, the clock, grilles, machines.
fn walls(b: &mut Builder, h: &House, a: Vec3, c: Vec3, seed: u32) {
    let t = b.tones;
    let mut k = seed as usize;
    let mut clocks = 0;
    let pictures = b.pictures();
    let (title, artist, big) = (b.title(), b.film.player().to_string(), b.film.typo.big);
    for (w, (foot, turn, wide)) in sides(a, c).into_iter().take(3).enumerate() {
        let turn = ry(turn);
        // The back wall has the stage in its middle.
        let from = if w == 0 { 5.6f32.min(wide * 0.5 - 0.6) } else { 0.0 };
        let mut x = -wide * 0.5 + 1.0;
        while x < wide * 0.5 - 1.0 {
            let on = |dx: f32, y: f32, z: f32| foot + turn * Vec3::new(x + dx, y, z);
            if x.abs() < from {
                x += 0.6;
                continue;
            }
            k += 1;
            let r = rand(seed + 7, k as u32);
            let clear = |b: &Builder, p: Vec3, w: f32, h: f32| b.crossed(p, turn * Vec3::X * w, h) <= 0.25;
            if clocks == 0 && w > 0 && x > -wide * 0.2 || clocks == 1 && w == 2 && x > 0.0 {
                let p = on(0.6, 4.3, 0.06);
                if clear(b, p, 0.8, 0.8) {
                    clock(b, p, turn, 0.78);
                    clocks += 1;
                    x += 2.4;
                    continue;
                }
            }
            if r < 0.5 {
                let size = 1.25 + 0.4 * rand(seed + 8, k as u32);
                let p = on(size * 0.5, 3.25 + 0.3 * rand(seed + 9, k as u32), 0.03);
                if clear(b, p, size * 0.4, size * 0.5) {
                    bill(b, h, p, turn, size, k);
                }
                x += size + 0.55;
            } else if r < 0.68 {
                // The song's own bill among those of the house.
                let p = on(0.8, 3.35, 0.03);
                if clear(b, p, 0.7, 0.9) {
                    poster(b, p, turn * rz(5.0 * (r - 0.6)), 1.5, 2.05, mul(h.bone, 0.8), [0.02; 3], if pictures > 1 { [0, 3, 5][k % 3] } else { 2 }, &title, &artist, big, pictures);
                }
                x += 2.2;
            } else if r < 0.8 {
                let p = on(0.9, 0.95, 0.02);
                if b.free(p, 0.7) {
                    grille(b, h, p, turn, k.is_multiple_of(2));
                }
                x += 2.3;
            } else {
                // A machine against the wall.
                let foot = on(1.1, 0.0, 0.8);
                if b.free(foot + Vec3::Y * 1.7, 1.7) {
                    let coat = Coat {
                        shell: mul(h.curtain, 0.6),
                        dark: [0.008; 3],
                        trim: mul(h.bone, 0.7),
                        lit: t.pop,
                        lit2: t.pop2,
                        glow: 1.5,
                        flat: false,
                    };
                    let yaw = (turn * Vec3::Z).x.atan2((turn * Vec3::Z).z);
                    gear::stand(b, if k.is_multiple_of(3) { Thing::Vending } else { Thing::Arcade }, foot, yaw, 1.9, coat);
                }
                x += 2.5;
            }
        }
    }
}

/// The show: the curtain is open, the lamps are on the band, and nobody has turned them on.
/// They stand twice as high as they are elsewhere, for their heads to be over the words.
pub fn showtime(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let h = House::new(&t);
    let mut rig = h.night(&t);
    {
        let g = &mut rig.globals;
        g.key = [h.lamp[0] * 1.6, h.lamp[1] * 1.6, h.lamp[2] * 1.6, 0.006];
        g.light = four(Vec3::new(-0.3, 0.62, 0.72).normalize().to_array(), 0.95);
        g.rim = four(t.pop2, 1.5);
        g.fog = [0.014, 14.0, 0.8, 0.0];
        g.ground[1] = 0.42;
        g.dust_col = four(mix(h.lamp, full(t.pop), 0.4), 0.5);
        rig.dust = 220;
    }
    rig.post.bloom = [0.84, 0.9, 0.2, 0.0];
    let (lo, hi) = b.extent();
    let deep = b.stations.iter().flat_map(|s| s.pieces.iter()).flat_map(|p| p.corners()).map(|p| p.z).fold(f32::MAX, f32::min);
    let back = deep.clamp(-4.0, 0.0) - 1.5;
    let rise = 0.8;
    let top = 11.2;
    // The hall round it.
    let half = 14.5;
    let a = Vec3::new(lo.x.min(-half) - 3.0, 0.0, back - 7.2);
    let c = Vec3::new(hi.x.max(half) + 3.0, (hi.y + 2.0).max(top + 3.4), hi.z + 3.5);
    for (k, (foot, turn, wide)) in sides(a, c).into_iter().enumerate() {
        wall(b, &h, foot, ry(turn), wide, c.y, 0.37 + k as f32 * 0.23);
    }
    ceiling(b, &h, a, c, 3);
    // The stage, bulbs along its edge.
    let front = back + 0.1;
    b.solid(kit.cube, How::SOLID, Vec3::new(0.0, rise * 0.5, front - 3.4), Quat::IDENTITY, Vec3::new(half * 2.0, rise, 6.8), [0.07, 0.036, 0.02], [0.04, 0.02, 0.012], Stuff::Matte, DULL);
    let edge = b.solid(kit.cube, How::SET, Vec3::new(0.0, rise - 0.12, front + 0.03), Quat::IDENTITY, Vec3::new(half * 2.0, 0.24, 0.05), mul(h.tile, 0.8), h.soot, Stuff::Checks, 0.3);
    edge.fx[2] = (half * 2.0 / 0.24).round();
    edge.fx[3] = 1.0;
    let n = (half * 2.0 / 0.7) as i32;
    for i in 0..n {
        let x = (i as f32 + 0.5 - n as f32 * 0.5) * 0.7;
        let dead = rand(5, i as u32) < 0.1;
        let on = i % 2 == 0;
        b.lamp(kit.ball, Vec3::new(x, rise - 0.42, front + 0.08), Quat::IDENTITY, Vec3::splat(0.17), h.lamp, if dead { 0.05 } else { 2.4 }, if on { 0.95 } else { 0.1 });
    }
    // The band.
    let paint = super::crew::Paint { keep: 0.22, glow: 3.6, ..super::crew::Paint::new(&t) };
    if let Some(crew) = kit.crew {
        for (i, who) in [Who::Goose, Who::Ram, Who::Owl, Who::Walrus].into_iter().enumerate() {
            let x = band(i);
            let size = [2.0, 2.3, 2.14, 2.06][i];
            let z = back - if i == 1 || i == 2 { 2.5 } else { 2.0 };
            crew.stand(&mut b.list, who, Vec3::new(x, rise, z), -x * 0.035, size, &paint, 0.17 + 0.23 * i as f32);
            // The lamp on each of them.
            let c = if i % 2 == 0 { mix(h.lamp, full(t.pop2), 0.45) } else { mix(h.lamp, full(t.pop), 0.45) };
            b.air(Air::Beam, kit.ray, How::LIGHT, Vec3::new(x * 1.12, top + 1.2, z - 1.4), rz(-x * 0.5), Vec3::new(6.0, top + 0.8, 6.0), c, 0.34, 1.0);
            b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(x, rise + 0.03, z), rx(-90.0), Vec3::new(5.4, 4.4, 1.0), c, 0.55, 1.0);
            b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(x, rise + 5.0, z - 1.6), Quat::IDENTITY, Vec3::new(7.0, 9.0, 1.0), c, 0.16, 1.0);
        }
    }
    // Behind them the curtain, at both sides more of it, over them the name of the house.
    curtain(b, &h, -half, half, back - 6.4, top + 0.6, rise, None);
    for s in [-1.0f32, 1.0] {
        for k in 0..2 {
            let body = b.kit.crew.map(|c| c.drape);
            if let Some(drape) = body {
                b.solid(drape, How::SET, Vec3::new(s * (half - 0.9 - 1.7 * k as f32), (top + rise) * 0.5, back - 0.6 - 0.9 * k as f32), ry(-s * 14.0), Vec3::new(2.4, top - rise, 0.55), mul(h.curtain, 1.3), mul(h.curtain, 0.14), Stuff::Gloss, 0.12);
            }
        }
        b.solid(kit.cube, How::SOLID, Vec3::new(s * (half + 0.5), top * 0.5 + 0.4, back - 0.3), Quat::IDENTITY, Vec3::new(1.1, top + 0.8, 1.1), mul(h.gold, 0.26), mul(h.gold, 0.2), Stuff::Gloss, 0.45);
    }
    let over = Vec3::new(0.0, top + 1.0, back - 0.5);
    b.solid(kit.cube, How::SET, over + Vec3::new(0.0, 0.3, -0.3), Quat::IDENTITY, Vec3::new(half * 2.0 + 2.2, 1.5, 0.7), mul(h.curtain, 0.6), mul(h.curtain, 0.4), Stuff::Gloss, 0.3);
    bulbs(b, &h, HOUSE, Mat4::from_translation(over + Vec3::new(0.0, 0.2, 0.45)), 9.5, 1.15);
    // Stars of card on strings.
    for i in 0..8u32 {
        let x = [-11.8f32, -9.6, -4.9, -0.1, 0.4, 4.7, 9.7, 11.9][i as usize] + 0.6 * (rand(3, i) - 0.5);
        let y = top - 0.9 - 1.6 * rand(4, i);
        let star = b.solid(kit.star, How::SET, Vec3::new(x, y, back - 5.0), Quat::IDENTITY, Vec3::new(1.2, 1.2, 0.05), mul(h.gold, 0.9), mul(h.gold, 0.5), Stuff::Gloss, 0.6);
        star.act = [Moves::Swing as u32 as f32, i as f32, 0.12, 0.7];
        b.solid(kit.cube, How::SET, Vec3::new(x, (y + top + 1.0) * 0.5, back - 5.0), Quat::IDENTITY, Vec3::new(0.015, top + 1.0 - y, 0.015), h.steel, h.steel, Stuff::Matte, 0.0);
    }
    // Lamps on a bar, sweeping over the hall.
    for i in 0..6 {
        let x = (i as f32 - 2.5) * half * 0.36;
        let head = Vec3::new(x, top + 2.3, back + 2.4);
        let c = if i % 2 == 0 { t.pop } else { t.pop2 };
        let act = [Moves::Sweep as u32 as f32, i as f32 * 1.1, 0.34, 0.8 + 0.5 * b.energy];
        b.solid(kit.block, How::SET, head, Quat::IDENTITY, Vec3::new(0.5, 0.6, 0.5), [0.02; 3], [0.02; 3], Stuff::Gloss, 0.5).act = act;
        b.air(Air::Glow, kit.quad, How::LIGHT, head - Vec3::Y * 0.36, Quat::IDENTITY, Vec3::splat(1.6), c, 0.8, 1.0);
        b.air(Air::Beam, kit.ray, How::LIGHT, head, Quat::IDENTITY, Vec3::new(2.6, top + 3.0, 2.6), c, 0.2, 1.0).act = act;
    }
    b.solid(kit.drum, How::SET, Vec3::new(0.0, top + 2.7, back + 2.4), rz(90.0), Vec3::new(0.12, half * 2.0, 0.12), mul(h.steel, 0.4), mul(h.steel, 0.4), Stuff::Metal, 0.8);
    walls(b, &h, a, c, 41);
    rig
}

/// Where across the stage each of the band stands.
pub fn band(k: usize) -> f32 {
    [-7.5, -2.5, 2.5, 7.5][k % 4]
}

/// What stands over the doors down the corridor.
const DOORS: [&str; 6] = ["KITCHEN", "PARTY ROOM 2", "PARTS", "STAFF ONLY", "PARTY ROOM 4", "STORAGE"];

/// The corridor at the back: tubes that flicker, doors open on the dark, somebody in most of
/// them, and somebody at the end who is a little nearer with every line.
pub fn corridor(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let h = House::new(&t);
    let mut rig = h.night(&t);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(0.2, 0.92, 0.34).normalize().to_array(), 1.0);
        let cold = mix([0.75, 0.95, 1.0], full(t.pop2), 0.25);
        g.key = [cold[0] * 0.95, cold[1] * 0.95, cold[2] * 0.95, 0.007];
        g.fog = [0.045, 9.0, 0.95, 0.0];
        g.ground[1] = 0.55;
        g.ground[3] = 0.8;
        g.gobo = [0.0, 1.0, 0.0, 0.0];
        g.dust_col = four(cold, 0.3);
    }
    let cold = mix([0.75, 0.95, 1.0], full(t.pop2), 0.3);
    let (lo, hi) = b.extent();
    let mid = (lo.x + hi.x) * 0.5;
    let half = ((hi.x - lo.x) * 0.5 + 1.3).clamp(4.1, 18.0);
    let top = (hi.y + 1.4).max(5.6);
    let (from, to) = (hi.z + 9.0, lo.z - 17.0);
    let zm = (from + to) * 0.5;
    let long = from - to;
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        wall(b, &h, Vec3::new(mid + s * half, 0.0, zm), ry(-s * 90.0), long, top, k as f32 * 0.4);
    }
    wall(b, &h, Vec3::new(mid, 0.0, to), Quat::IDENTITY, half * 2.0, top, 0.9);
    ceiling(b, &h, Vec3::new(mid - half, 0.0, to), Vec3::new(mid + half, top, from), 5);
    // Pipes along the ceiling.
    let steel = mul(h.steel, 0.45);
    for (x, r) in [(-0.8, 0.5), (0.74, 0.22), (0.86, 0.16)] {
        b.solid(kit.drum, How::SET, Vec3::new(mid + x * half, top - 0.35, zm), rx(90.0), Vec3::new(r, long, r), steel, steel, Stuff::Metal, 0.7);
    }
    let step = 6.2;
    let n = (long / step) as i32;
    let paint = super::crew::Paint::new(&t);
    let seed = b.rng.below(1000) as u32;
    for k in 0..n {
        let z = from - (k as f32 + 0.5) * step;
        // Tubes: one steady, one that flickers, one dead.
        let kind = (k as u32 + seed) % 3;
        for y in [0.0, 0.5] {
            b.solid(kit.cube, How::SET, Vec3::new(mid, top - 0.06, z - 1.0 + y), Quat::IDENTITY, Vec3::new(2.6, 0.1, 0.3), [0.03; 3], [0.03; 3], Stuff::Gloss, 0.3);
            let tube = b.lamp(kit.cube, Vec3::new(mid, top - 0.14, z - 1.0 + y), Quat::IDENTITY, Vec3::new(2.4, 0.09, 0.09), cold, [2.8, 2.6, 0.08][kind as usize], 0.0);
            if kind == 1 {
                // Below −1 it goes off and on by itself.
                tube.fx[1] = -2.0 - rand(seed, k as u32);
            }
        }
        if kind != 2 {
            b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(mid, top - 0.3, z - 0.75), Quat::IDENTITY, Vec3::new(7.0, 2.6, 1.0), cold, 0.32, 1.0);
            b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(mid, 0.03, z - 0.75), rx(-90.0), Vec3::new(6.4, 5.0, 1.0), cold, 0.16, 1.0);
        }
        for (j, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let z = z - if s > 0.0 { step * 0.5 } else { 0.0 };
            let turn = ry(-s * 90.0);
            let face = Vec3::new(mid + s * (half - 0.02), 0.0, z);
            let on = |x: f32, y: f32, d: f32| face + turn * Vec3::new(x, y, d);
            let which = k as usize * 2 + j + seed as usize;
            // A door that stands open, dark behind it.
            let (w, high) = (2.5, 3.9);
            b.solid(kit.cube, How::SET, on(0.0, high * 0.5, 0.0), turn, Vec3::new(w, high, 0.05), [0.0015; 3], [0.0015; 3], Stuff::Matte, 0.0);
            let trim = mul(h.gold, 0.22);
            for q in [-1.0f32, 1.0] {
                b.solid(kit.cube, How::SET, on(q * (w * 0.5 + 0.09), high * 0.5, 0.06), turn, Vec3::new(0.2, high + 0.2, 0.2), trim, trim, Stuff::Gloss, 0.35);
            }
            b.solid(kit.cube, How::SET, on(0.0, high + 0.1, 0.06), turn, Vec3::new(w + 0.36, 0.2, 0.2), trim, trim, Stuff::Gloss, 0.35);
            // The leaf of it, swung out against the wall.
            let leaf = mul(h.lower, 1.2);
            let hinge = on(-w * 0.5 - 0.1, 0.0, 0.15);
            let swung = turn * ry(-158.0);
            b.solid(kit.block, How::SET, hinge + swung * Vec3::new(w * 0.5, high * 0.5, 0.0), swung, Vec3::new(w, high, 0.1), leaf, leaf, Stuff::Gloss, 0.25);
            // What it says over it.
            let m = Mat4::from_rotation_translation(turn, on(0.0, high + 0.62, 0.08));
            let plate = on(0.0, high + 0.62, 0.04);
            b.solid(kit.block, How::SET, plate, turn, Vec3::new(2.3, 0.52, 0.06), h.soot, h.soot, Stuff::Gloss, 0.3);
            let exit = which.is_multiple_of(5);
            let c = if exit { [1.0, 0.1, 0.06] } else { mul(h.bone, 1.2) };
            b.sign(if exit { "EXIT" } else { DOORS[which % 6] }, if exit { Face::Anton } else { Face::SpecialElite }, Make::Flat, m, 2.0, if exit { 0.36 } else { 0.2 }, c, if exit { 2.2 } else { 0.5 }, 0.0);
            // Whoever is behind it, one step out of the dark, or only the eyes.
            let foot = on(0.0, 0.0, 0.15);
            match which % 3 {
                0 | 1 if kit.crew.is_some() && b.free(foot + Vec3::Y * 1.8 + turn * Vec3::Z * 0.4, 1.25) => {
                    let who = Who::ALL[which % 4];
                    let yaw = (turn * Vec3::Z).x.atan2((turn * Vec3::Z).z) + s * 0.35;
                    if let Some(crew) = kit.crew {
                        crew.stand(&mut b.list, who, foot, yaw, 1.08, &paint, rand(seed, 300 + which as u32));
                    }
                }
                _ => eyes(b, &h, on(0.25, 2.75, 0.06), turn, 0.36, 0.12),
            }
            // Bills between the doors.
            let p = on(step * 0.5, 3.0, 0.05);
            if b.crossed(p, turn * Vec3::X * 0.6, 0.8) <= 0.3 {
                bill(b, &h, p, turn, 1.4, which * 3 + 1);
            }
        }
    }
    // The end of it.
    if let Some(crew) = kit.crew {
        let who = Who::ALL[seed as usize % 4];
        let foot = Vec3::new(mid, 0.0, to + 2.2);
        crew.stand(&mut b.list, who, foot, 0.0, 1.35, &paint, 0.61);
        b.air(Air::Beam, kit.ray, How::LIGHT, foot + Vec3::Y * top, Quat::IDENTITY, Vec3::new(5.0, top + 1.0, 5.0), h.lamp, 0.5, 1.0);
        b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::Y * 0.04, rx(-90.0), Vec3::splat(6.5), h.lamp, 0.6, 1.0);
    }
    clock(b, Vec3::new(mid, top - 0.95, to + 0.08), Quat::IDENTITY, 0.7);
    rig
}

/// The room of the one who watches: monitors on every corner of the house, a fan, two doors.
pub fn office(b: &mut Builder) -> Rig {
    let t = b.tones;
    let kit = *b.kit;
    let h = House::new(&t);
    let mut rig = h.night(&t);
    let blue = mix([0.5, 0.9, 0.85], full(t.pop2), 0.35);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.3, 0.75, 0.6).normalize().to_array(), 0.95);
        g.key = [h.lamp[0] * 1.0, h.lamp[1] * 1.0, h.lamp[2] * 1.0, 0.007];
        g.rim = four(blue, 0.8);
        g.fog = [0.02, 11.0, 0.8, 0.0];
        g.dust_col = four(blue, 0.3);
    }
    let (lo, hi) = b.extent();
    let points = b.stations.iter().flat_map(|s| s.pieces.iter()).flat_map(|p| p.corners()).map(|p| p.z).fold(f32::MAX, f32::min).min(0.0);
    let back = points - 3.4;
    let a = Vec3::new(lo.x - 4.6, 0.0, back - 1.7);
    let c = Vec3::new(hi.x + 4.6, (hi.y + 1.8).max(7.2), hi.z + 3.0);
    let (mid, size) = ((a + c) * 0.5, c - a);
    for (k, (foot, turn, wide)) in sides(a, c).into_iter().enumerate() {
        wall(b, &h, foot, ry(turn), wide, c.y, 0.5 + k as f32 * 0.19);
    }
    ceiling(b, &h, a, c, 9);
    // The desk along the wall and the monitors on it, three high.
    let seed = b.rng.below(1000) as u32;
    let desk = [0.05, 0.032, 0.022];
    b.solid(kit.cube, How::SOLID, Vec3::new(mid.x, 0.86, back + 0.1), Quat::IDENTITY, Vec3::new(size.x - 1.0, 0.12, 2.5), desk, desk, Stuff::Gloss, 0.3);
    b.solid(kit.cube, How::SET, Vec3::new(mid.x, 0.4, back + 1.0), Quat::IDENTITY, Vec3::new(size.x - 1.0, 0.8, 0.1), mul(desk, 0.6), mul(desk, 0.6), Stuff::Gloss, 0.2);
    let paint = super::crew::Paint { glow: 4.0, keep: 0.3, ..super::crew::Paint::new(&t) };
    let step = 2.7;
    let n = ((size.x - 1.6) / step) as i32;
    let mut cam = 0;
    for col in 0..n {
        let x = mid.x + (col as f32 + 0.5 - n as f32 * 0.5) * step;
        let mut y = 0.92;
        for row in 0..3u32 {
            let k = col as u32 * 3 + row + seed;
            let (w, high) = (2.45, 1.85 + 0.2 * rand(k, 1));
            if y + high > c.y - 0.6 {
                break;
            }
            let turn = ry(9.0 * (rand(k, 2) - 0.5));
            let at = Vec3::new(x + 0.1 * (rand(k, 3) - 0.5), y + high * 0.5, back - 0.35 + 0.2 * rand(k, 4));
            cam += 1;
            if k.is_multiple_of(4) {
                // One of the band, right before the lens.
                feed(b, &h, blue, at, turn, w, high, Who::ALL[k as usize / 4 % 4], &paint, k);
            } else {
                b.television(at, turn, w, high);
            }
            let m = Mat4::from_rotation_translation(turn, at + turn * Vec3::new(-w * 0.27, high * 0.31, 0.9));
            b.sign(&format!("CAM {cam:02}"), Face::Vt323, Make::Flat, m, w * 0.4, 0.17, mix([0.8, 1.0, 0.85], blue, 0.4), 1.3, 0.0);
            y += high + 0.02;
        }
    }
    // A fan that turns whatever happens, papers, a lamp, what is left of dinner.
    let stop = |b: &Builder, x: f32| b.free(Vec3::new(x, 1.4, back + 0.9), 0.6);
    let near_ = |k: f32| mid.x + size.x * k;
    for (i, x) in [near_(-0.18), near_(0.27)].into_iter().enumerate() {
        if !stop(b, x) {
            continue;
        }
        let foot = Vec3::new(x, 0.92, back + 0.95);
        if i == 0 {
            fan(b, &h, foot);
        } else {
            b.solid(kit.drum, How::SOLID, foot + Vec3::Y * 0.25, Quat::IDENTITY, Vec3::new(0.1, 0.5, 0.1), mul(h.steel, 0.5), mul(h.steel, 0.5), Stuff::Metal, 0.7);
            b.lamp(kit.cone, foot + Vec3::Y * 0.62, Quat::IDENTITY, Vec3::new(0.66, 0.42, 0.66), h.lamp, 1.7, 0.0);
            b.air(Air::Glow, kit.quad, How::LIGHT, foot + Vec3::new(0.0, 0.55, 0.3), Quat::IDENTITY, Vec3::splat(4.2), h.lamp, 0.45, 1.0);
        }
    }
    for i in 0..14u32 {
        let x = mid.x + size.x * 0.9 * (rand(seed, 60 + i) - 0.5);
        let c = if i % 5 == 0 { mul(h.cloth, 0.8) } else { mul(h.bone, 0.6 + 0.3 * rand(seed, 61 + i)) };
        b.solid(kit.cube, How::SET, Vec3::new(x, 0.925 + 0.003 * i as f32, back + 0.95 + 0.3 * (rand(seed, 80 + i) - 0.5)), ry(70.0 * rand(seed, 90 + i)), Vec3::new(0.42, 0.006, 0.56), c, c, Stuff::Paper, 0.0);
    }
    walls(b, &h, a, c, seed);
    // Two doors that do not shut any more.
    for s in [-1.0f32, 1.0] {
        let turn = ry(-s * 90.0);
        let face = Vec3::new(if s < 0.0 { a.x } else { c.x }, 0.0, back + 3.2);
        let on = |x: f32, y: f32, d: f32| face + turn * Vec3::new(x, y, d);
        b.solid(kit.cube, How::SET, on(0.0, 2.1, 0.02), turn, Vec3::new(2.8, 4.2, 0.05), [0.0015; 3], [0.0015; 3], Stuff::Matte, 0.0);
        let bars = b.solid(kit.cube, How::SET, on(0.0, 4.3, 0.1), turn, Vec3::new(3.2, 0.5, 0.2), mul([0.9, 0.55, 0.05], 0.3), [0.01; 3], Stuff::Stripes, 0.2);
        bars.fx[2] = 9.0;
        for q in [-1.0f32, 1.0] {
            b.solid(kit.cube, How::SET, on(q * 1.5, 2.1, 0.1), turn, Vec3::new(0.2, 4.2, 0.22), mul(h.steel, 0.3), mul(h.steel, 0.3), Stuff::Gloss, 0.5);
        }
        let foot = on(0.0, 0.0, 0.2);
        if let Some(crew) = kit.crew.filter(|_| b.free(foot + Vec3::Y * 1.8, 1.2)) {
            let who = Who::ALL[(seed as usize + if s < 0.0 { 0 } else { 2 }) % 4];
            crew.stand(&mut b.list, who, foot, (turn * Vec3::Z).x.atan2((turn * Vec3::Z).z), 1.12, &super::crew::Paint::new(&t), rand(seed, 5));
        } else {
            eyes(b, &h, on(0.0, 2.8, 0.1), turn, 0.4, 0.13);
        }
    }
    rig
}

/// A small fan on a desk.
fn fan(b: &mut Builder, h: &House, foot: Vec3) {
    let kit = *b.kit;
    let steel = mul(h.steel, 0.8);
    b.solid(kit.drum, How::SOLID, foot + Vec3::Y * 0.04, Quat::IDENTITY, Vec3::new(0.46, 0.08, 0.46), h.soot, h.soot, Stuff::Gloss, 0.5);
    b.solid(kit.drum, How::SOLID, foot + Vec3::Y * 0.25, Quat::IDENTITY, Vec3::new(0.07, 0.42, 0.07), steel, steel, Stuff::Metal, 0.8);
    let hub = foot + Vec3::Y * 0.72;
    for (z, r) in [(-0.09, 0.8), (0.0, 0.92), (0.09, 0.8)] {
        b.solid(kit.hoop, How::SET, hub + Vec3::Z * z, Quat::IDENTITY, Vec3::new(r, r, 0.6), steel, steel, Stuff::Metal, 0.9);
    }
    b.solid(kit.drum, How::SOLID, hub - Vec3::Z * 0.12, rx(90.0), Vec3::new(0.2, 0.22, 0.2), h.soot, h.soot, Stuff::Gloss, 0.5);
    let blades = b.solid(kit.star, How::SET, hub, Quat::IDENTITY, Vec3::new(0.76, 0.76, 0.03), mul(h.steel, 0.5), mul(h.steel, 0.4), Stuff::Gloss, 0.6);
    blades.act = [Moves::Roll as u32 as f32, 0.0, 0.0, 9.0];
}

/// A monitor that shows one of the band, close to the camera it is on.
#[allow(clippy::too_many_arguments)]
fn feed(b: &mut Builder, h: &House, tint: [f32; 3], at: Vec3, turn: Quat, w: f32, high: f32, who: Who, paint: &super::crew::Paint, k: u32) {
    let kit = *b.kit;
    let shell = [0.03, 0.03, 0.034];
    let deep = 1.1;
    // The case: four sides and a back, open to the front.
    let put = |b: &mut Builder, x: f32, y: f32, z: f32, size: Vec3, c: [f32; 3]| {
        b.solid(kit.cube, How::SOLID, at + turn * Vec3::new(x, y, z), turn, size, c, c, Stuff::Gloss, 0.35);
    };
    let rim = 0.17;
    for s in [-1.0f32, 1.0] {
        put(b, s * (w - rim) * 0.5, 0.0, 0.3, Vec3::new(rim, high, deep), shell);
        put(b, 0.0, s * (high - rim) * 0.5, 0.3, Vec3::new(w, rim, deep), shell);
    }
    let back = b.lamp(kit.cube, at + turn * Vec3::new(0.0, 0.0, -0.2), turn, Vec3::new(w, high, 0.06), tint, 0.1, 0.0);
    back.fx[1] = 0.0;
    if let Some(crew) = kit.crew {
        let size = 0.66;
        // Its head in the middle of the picture.
        let foot = at + turn * Vec3::new(0.1 * (rand(k, 9) - 0.5), -2.55 * size + high * 0.02 - if who == Who::Goose { 0.3 } else { 0.0 }, 0.12);
        crew.bust(&mut b.list, who, foot, turn, size, paint, rand(k, 8));
    }
    // The glass: its lines and its light.
    let glass = b.air(Air::Sheet, kit.quad, How::CLEAR, at + turn * Vec3::Z * 0.86, turn, Vec3::new(w - rim * 2.0, high - rim * 2.0, 1.0), mul(tint, 0.07), 0.3, 0.0);
    glass.mat[3] = 0.0;
    b.air(Air::Glow, kit.quad, How::LIGHT, at + turn * Vec3::Z * 0.95, turn, Vec3::new(w * 1.5, high * 1.5, 1.0), tint, 0.16, 1.0);
    let _ = h;
}
