//! A street at night after rain, for those who sing: they dance where people cross it, another
//! street comes in behind them with its traffic, and on the houses at the corners hang walls of
//! lamps with the song on them.

use std::f32::consts::{FRAC_1_SQRT_2, TAU};

use glam::{Mat4, Quat, Vec3};

use super::{
    desk::{Group, Worked},
    letters::Make,
    motion::{lerp, rand},
    singers,
    staging::Staging,
    world::{four, luma, mix, mul, rx, ry, rz, Builder, Rig},
};
use crate::{
    kinetic::{
        director::hash,
        film::{Face, Mood},
    },
    space::{Act as Moves, Air, Body, How, Stuff},
};

/// Names over shops. They are nobody's.
const NAMES: [&str; 12] = ["MOKULETT", "ZIROPPO", "KASSOPI", "NORIBAX", "PIKORELL", "VUNDERA", "YUNOBEL", "FELUKKO", "TOMIVERA", "GELUMO", "RUVANTI", "OSHIBEL"];
/// What the walls of lamps can show, as the shader counts it: nothing but their frame, for letters
/// to stand on, the song's cover, the voice, rings and arrows.
const BARE: u32 = 0;
const COVER: u32 = 1;
const VOICE: u32 = 2;
const RINGS: u32 = 3;
const ARROWS: u32 = 4;

/// The street, before anything stands in it.
struct Street {
    /// What a metre is to whoever dances here: all of it is built to their measure.
    m: f32,
    /// The middle of the road, and how far the houses are from it.
    mid: f32,
    room: f32,
    /// Where it begins, before whoever watches, and where it ends.
    from: f32,
    to: f32,
    /// The middles of where people cross, the nearest first, and how long the stripes are.
    crossings: Vec<f32>,
    long: f32,
    /// Where another street comes in: from where to where.
    gaps: Vec<(f32, f32)>,
    /// The song's lights, the most of it first, and the deep one that the air is full of.
    lights: [[f32; 3]; 3],
    deep: [f32; 3],
    wall: [f32; 3],
    seed: u32,
}

impl Street {
    fn of(b: &Builder) -> Self {
        let mut sizes: Vec<f32> = b.stations.iter().flat_map(|s| &s.places).map(|p| p.spot.size).collect();
        sizes.sort_by(f32::total_cmp);
        let m = (sizes.get(sizes.len() / 2).copied().unwrap_or(2.2) * 0.84).clamp(1.8, 3.4);
        let (lo, hi) = b.extent();
        let room = ((hi.x - lo.x) * 0.5 + 1.6 * m).max(4.8 * m);
        let long = 4.2 * m;

        // Everybody dances where people cross.
        let mut feet: Vec<f32> = b.stations.iter().flat_map(|s| if s.places.is_empty() { vec![s.base.z] } else { s.places.iter().map(|p| p.spot.foot.z).collect() }).collect();
        feet.sort_by(|a, b| b.total_cmp(a));
        let mut runs: Vec<(f32, f32)> = Vec::new();
        for z in feet {
            match runs.last_mut() {
                Some(run) if run.1 - z < long * 1.15 => run.1 = z,
                _ => runs.push((z, z)),
            }
        }
        let mut crossings: Vec<f32> = Vec::new();
        for (a, z) in runs {
            let n = ((a - z + 1.2 * m) / (long * 1.3)).ceil().max(1.0);
            crossings.extend((0..n as usize).map(|k| lerp(a, z, (k as f32 + 0.5) / n)));
        }
        // Behind each of them another street comes in, where the next is far enough.
        let wide = 5.0 * m;
        let mut gaps = Vec::new();
        for (k, z) in crossings.iter().enumerate() {
            let a = z - long * 0.5;
            if crossings.get(k + 1).is_none_or(|next| next + long * 0.5 < a - wide - 3.0 * m) {
                gaps.push((a, a - wide));
            }
        }
        let end = gaps.last().map_or(lo.z, |g| g.1);
        let lights = singers::lights(b.film, b.stations.first().map_or(0.0, |s| s.start) + 0.01).unwrap_or([b.tones.pop, b.tones.pop2, b.tones.air]);
        let deep = b.tones.air;
        Self {
            m,
            mid: (lo.x + hi.x) * 0.5,
            room,
            from: hi.z + 6.0 * m,
            to: end - 26.0 * m,
            crossings,
            long,
            gaps,
            lights,
            deep,
            wall: mix([0.008, 0.008, 0.011], mul(deep, 0.055), 0.65),
            seed: hash(&b.film.track_id) as u32,
        }
    }

    fn rand(&self, i: u32) -> f32 {
        rand(self.seed, i)
    }
}

/// Everything put into the list since it had `from` bodies goes to `group`.
fn work(b: &mut Builder, from: usize, group: Group) {
    for (_, _, body) in b.list.bodies_mut().skip(from) {
        body.on(group);
    }
}

/// The street of a song of theirs.
pub fn crossing(b: &mut Builder) -> Rig {
    let st = Street::of(b);
    let rig = lit(b, &st);
    ground(b, &st);
    houses(b, &st);
    traffic(b, &st);
    lamps(b, &st);
    rig
}

/// Its light: the deep one of the song's colours in the air, the brightest where the street ends.
fn lit(b: &mut Builder, st: &Street) -> Rig {
    let mut rig = Rig::new();
    let [first, second, _] = st.lights;
    let bleak = matches!(b.film.mood, Mood::Bleak | Mood::Grim);
    let g = &mut rig.globals;
    g.light = four(Vec3::new(-0.4, 0.82, 0.6).normalize().to_array(), 0.85);
    g.key = four(mix([0.66, 0.65, 0.7], mul(st.deep, 1.4), 0.18), 0.008);
    g.high = four(mix(mul(st.deep, 0.16), [0.045; 3], 0.4), 0.0);
    g.low = four(mix(mul(second, 0.07), [0.02; 3], 0.4), 0.0);
    g.rim = four(mix(first, [1.0; 3], 0.2), 1.1);
    g.sky_high = four(mul(st.deep, 0.012), 4.0);
    g.sky_low = four(mul(st.deep, if bleak { 0.2 } else { 0.27 }), 2.2);
    g.sun_col = four(mul(st.deep, 0.1), 30.0);
    g.fog = [0.075 / st.m, 5.5 * st.m, 0.94, 0.0];
    g.ground = [0.0, 0.92, 3.0, 1e3];
    g.ground_a = four(mix([0.014, 0.014, 0.018], mul(st.deep, 0.03), 0.5), 0.32);
    g.ground_b = four(mix([0.014, 0.014, 0.018], mul(st.deep, 0.03), 0.5), 0.0);
    g.pool = [0.0, 0.0, 3.0 * st.m, 1.1];
    g.dust = [6.0, 0.16, 1.0, 26.0];
    g.dust_col = four(first, 0.05);
    rig.dust = 60;
    rig.post.bloom = [0.88, 0.95, 0.3, 0.0];
    rig.post.grade = [1.1, 1.06, 1.1, 0.5];
    rig
}

/// What is painted on the road, and the kerbs along it.
fn ground(b: &mut Builder, st: &Street) {
    let kit = *b.kit;
    let m = st.m;
    let paint = mix([0.62, 0.62, 0.66], mul(st.deep, 1.3), 0.14);
    let edge = st.room - 1.3 * m;
    // Where words lie on the ground nothing is painted under them.
    let lying: Vec<(Vec3, Vec3)> = b
        .stations
        .iter()
        .filter(|s| s.staging == Staging::Floor)
        .map(|s| s.points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, z), p| (a.min(*p), z.max(*p))))
        .collect();
    let mut mark = |b: &mut Builder, at: Vec3, wide: f32, long: f32, alpha: f32| {
        let on = |(a, z): &(Vec3, Vec3)| at.x + wide * 0.5 > a.x - 0.6 && at.x - wide * 0.5 < z.x + 0.6 && at.z + long * 0.5 > a.z - 0.6 && at.z - long * 0.5 < z.z + 0.6;
        if !lying.iter().any(on) {
            b.air(Air::Paint, kit.quad, How::CLEAR, at + Vec3::Y * 0.02, rx(-90.0), Vec3::new(wide, long, 1.0), paint, alpha, 0.0);
        }
    };
    let wide = 0.52 * m;
    for z in &st.crossings {
        let n = (edge / wide).floor() as i32;
        for k in (-n..=n).filter(|k| k.rem_euclid(2) == 0) {
            mark(b, Vec3::new(st.mid + k as f32 * wide, 0.0, *z), wide * 0.98, st.long, 0.92);
        }
        // Where the traffic waits.
        mark(b, Vec3::new(st.mid, 0.0, z + st.long * 0.5 + 0.9 * m), edge * 2.0, 0.28 * m, 0.8);
    }
    let open = |z: f32| st.gaps.iter().any(|g| z < g.0 + 0.4 * m && z > g.1 - 0.4 * m);
    let near = |z: f32| st.crossings.iter().any(|c| (z - c).abs() < st.long * 0.5 + 1.6 * m);
    let mut z = st.from;
    while z > st.to {
        if !open(z) && !near(z) {
            mark(b, Vec3::new(st.mid, 0.0, z), 0.12 * m, 1.5 * m, 0.7);
        }
        z -= 3.0 * m;
    }
    // The kerbs, broken where the other street comes in.
    for side in [-1.0f32, 1.0] {
        let mut a = st.from;
        for (top, foot) in st.gaps.iter().copied().chain([(st.to, st.to)]) {
            let (long, mid) = (a - top, (a + top) * 0.5);
            if long > 0.5 {
                let stone = mul(st.wall, 2.2);
                b.solid(kit.cube, How::SET, Vec3::new(st.mid + side * edge, 0.05 * m, mid), Quat::IDENTITY, Vec3::new(0.16 * m, 0.12 * m, long), stone, stone, Stuff::Gloss, 0.5);
            }
            a = foot;
        }
    }
}

/// One house: where the middle of its front stands, which way that looks, and how large it is.
struct House {
    foot: Vec3,
    turn: Quat,
    wide: f32,
    deep: f32,
    high: f32,
    light: [f32; 3],
    lit: f32,
    /// How near to it anybody ever comes: a far one is only its walls.
    near: bool,
    seed: u32,
}

/// How high the shops are, in metres of theirs.
const SHOP: f32 = 3.5;
/// How wide a window is with the wall beside it.
const BAY: f32 = 2.5;

fn house(b: &mut Builder, st: &Street, h: &House) {
    let kit = *b.kit;
    let m = st.m;
    let shop = SHOP * m;
    let r = |i: u32| rand(h.seed, i);
    let at = |x: f32, y: f32, z: f32| h.foot + h.turn * Vec3::new(x, y, z);
    let body = b.solid(kit.cube, How::SET, at(0.0, h.high * 0.5, -h.deep * 0.5), h.turn, Vec3::new(h.wide, h.high, h.deep), h.light, st.wall, Stuff::Front, shop);
    body.color[3] = h.lit;
    body.side[3] = r(1);
    body.mat[2] = BAY * m * lerp(0.85, 1.25, r(2));
    body.mat[3] = 1.0;
    body.on(Group::Floor);
    let stone = mul(st.wall, 1.9);
    // Its edge against the sky.
    b.solid(kit.cube, How::SET, at(0.0, h.high, 0.0), h.turn, Vec3::new(h.wide + 0.3 * m, 0.35 * m, 0.7 * m), stone, stone, Stuff::Matte, 0.0);
    if !h.near {
        return;
    }
    // A ledge over the shops, and one lower down for their names.
    b.solid(kit.cube, How::SET, at(0.0, shop, 0.12 * m), h.turn, Vec3::new(h.wide + 0.1 * m, 0.16 * m, 0.4 * m), stone, stone, Stuff::Gloss, 0.4);
    b.solid(kit.cube, How::SET, at(0.0, h.high - 0.9 * m, 0.06 * m), h.turn, Vec3::new(h.wide + 0.1 * m, 0.12 * m, 0.3 * m), stone, stone, Stuff::Matte, 0.0);
}

/// Both sides of the street, corner by corner.
fn houses(b: &mut Builder, st: &Street) {
    let m = st.m;
    let mut id = 0u32;
    for (s, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let turn = ry(-side * 90.0);
        let mut top = st.from;
        let ends: Vec<(f32, f32)> = st.gaps.iter().copied().chain([(st.to, st.to)]).collect();
        for (k, (foot, next)) in ends.into_iter().enumerate() {
            let mut z = top;
            // The first house past another street stands at its corner, and is the best of them.
            if k > 0 {
                let along = (5.2 * m).min(z - foot);
                corner(b, st, side, z, along, s as u32 * 40 + k as u32);
                z -= along;
            }
            while z - foot > 1.5 * m {
                id += 1;
                let r = |i: u32| st.rand(1000 + id * 16 + i);
                let mut along = lerp(4.6, 7.0, r(0)) * m;
                if z - along - foot < 3.4 * m {
                    along = z - foot;
                }
                let far = z < st.gaps.last().map_or(st.to, |g| g.1) - 8.0 * m;
                let high = (SHOP + 2.4 * (1.0 + (r(1) * if far { 7.0 } else { 4.0 }).floor())) * m;
                let light = st.lights[if r(2) < 0.5 { 0 } else if r(2) < 0.85 { 1 } else { 2 }];
                house(
                    b,
                    st,
                    &House {
                        foot: Vec3::new(st.mid + side * (st.room + 0.25 * m * r(3)), 0.0, z - along * 0.5),
                        turn,
                        wide: along - 0.04 * m,
                        deep: lerp(6.0, 9.0, r(4)) * m,
                        high,
                        light,
                        lit: lerp(0.16, 0.34, r(5)),
                        near: !far,
                        seed: st.seed ^ (id * 977),
                    },
                );
                z -= along;
            }
            top = next;
        }
    }
}

/// The house at a corner past another street, its edge cut off to make a front that looks at
/// where people cross, with a wall of lamps on that.
fn corner(b: &mut Builder, st: &Street, side: f32, z: f32, along: f32, k: u32) {
    let m = st.m;
    let r = |i: u32| st.rand(3000 + k * 16 + i);
    let cut = 2.9 * m;
    let deep = 8.0 * m;
    let high = (SHOP + 2.4 * lerp(3.0, 5.0, r(0)).round()) * m;
    let x = |d: f32| st.mid + side * (st.room + d);
    let light = st.lights[(r(1) * 2.0) as usize % 2];
    let of = |foot: Vec3, turn: Quat, wide: f32, deep: f32, high: f32, seed: u32| House { foot, turn, wide, deep, high, light, lit: 0.24, near: true, seed: st.seed ^ seed };
    let turn = ry(-side * 90.0);
    // Along the street, along the other one, and the cut between them.
    house(b, st, &of(Vec3::new(x(0.0), 0.0, z - cut - (along - cut) * 0.5), turn, along - cut, deep, high, 71 + k));
    house(b, st, &of(Vec3::new(x(cut + (deep - cut) * 0.5), 0.0, z), Quat::IDENTITY, deep - cut, cut, high, 72 + k));
    let out = Vec3::new(-side * FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2);
    let front = Vec3::new(x(cut * 0.5), 0.0, z - cut * 0.5);
    let face = ry(-side * 45.0);
    let wide = cut / FRAC_1_SQRT_2;
    house(b, st, &of(front, face, wide, cut * FRAC_1_SQRT_2, high + 0.8 * m, 73 + k));
    // The wall of lamps.
    let tall = (r(2) > 0.4) != (side > 0.0);
    let (w, h) = if tall { (wide * 0.9, wide * 1.3) } else { (wide * 1.02, wide * 0.68) };
    let up = SHOP * m + 0.5 * m + h * 0.5;
    let place = Mat4::from_rotation_translation(face, front + out * 0.42 * m + Vec3::Y * up);
    let shows = [[BARE, COVER], [COVER, VOICE], [RINGS, COVER], [VOICE, ARROWS]][((r(3) * 2.0) as usize + usize::from(side > 0.0) * (1 + (k as usize & 1))) % 4];
    let colors = if side < 0.0 { [st.lights[0], st.lights[1]] } else { [st.lights[1], st.lights[0]] };
    screen(b, st, place, w, h, shows, colors);
}

/// A wall of lamps `wide` across and `high`, the middle of its face at `at`: one thing in one bar
/// and another in the next. On a bare one stands the song's name.
fn screen(b: &mut Builder, st: &Street, at: Mat4, wide: f32, high: f32, shows: [u32; 2], colors: [[f32; 3]; 2]) {
    let kit = *b.kit;
    let m = st.m;
    let pitch = 0.072 * m;
    let put = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Body::new(at * Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_scale(Vec3::new(sx, sy, sz)));
    let case = b.list.add(kit.cube, How::SOLID, put(0.0, 0.0, -0.2 * m, wide + 0.22 * m, high + 0.22 * m, 0.36 * m));
    case.color = [0.008, 0.008, 0.01, 1.0];
    case.side = case.color;
    case.mat = [Stuff::Gloss as u32 as f32, 0.6, 0.0, 0.0];
    let shown = b.shown(0, wide / high);
    let face = b.list.add(kit.quad, How::SET, put(0.0, 0.0, 0.0, wide, high, 1.0));
    face.color = four(colors[0], 1.0);
    face.side = four(colors[1], (shows[0] + 8 * shows[1]) as f32);
    face.mat = [Stuff::Lamps as u32 as f32, 0.0, (high / pitch).round(), 1.0];
    face.fx = [0.0, 0.25, 0.0, (wide / pitch).round()];
    face.act = shown;
    face.on(Group::Back);
    if !shows.contains(&BARE) {
        return;
    }
    let from = b.list.len();
    let title = b.title();
    let rows = rows(&title, wide / high);
    let step = high * 0.8 / rows.len().max(1) as f32;
    let big = b.film.typo.big;
    let mut size = 0.0f32;
    for (k, row) in rows.iter().enumerate() {
        let y = ((rows.len() - 1) as f32 * 0.5 - k as f32) * step;
        let (_, cap) = b.sign(row, big, Make::Flat, at * Mat4::from_translation(Vec3::new(0.0, y, 0.03 * m)), wide * 0.84, step * 0.74, mix(colors[0], [1.0; 3], 0.2), 1.0, 0.25);
        size = size.max(cap);
    }
    let up = if shows[0] == BARE { 1.0 } else { 8.0 };
    for (_, _, body) in b.list.bodies_mut().skip(from) {
        // As many lamps to an em as the wall behind has to that.
        let em = Vec3::new(body.rows[0][0], body.rows[1][0], body.rows[2][0]).length();
        body.mat = [Stuff::Lamps as u32 as f32, 0.0, 0.0, 1.25];
        body.side[3] = up;
        body.fx[3] = em / pitch;
        body.on(Group::Back);
    }
}

/// A name broken into rows for a wall `shape` times as wide as it is high.
fn rows(name: &str, shape: f32) -> Vec<String> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let total: usize = words.iter().map(|w| w.chars().count() + 1).sum();
    // Letters are about as wide as two thirds of a row is high.
    let want = ((total as f32 * 0.66 / shape).sqrt().round() as usize).clamp(1, 4).min(words.len().max(1));
    let most = total as f32 / want as f32;
    let mut out: Vec<String> = Vec::new();
    for w in words {
        match out.last_mut() {
            Some(row) if (row.chars().count() + 1 + w.chars().count()) as f32 <= most * 1.15 => {
                row.push(' ');
                row.push_str(w);
            }
            _ => out.push(w.to_string()),
        }
    }
    out
}

/// What went by in the other streets, drawn out into lines of light.
fn traffic(b: &mut Builder, st: &Street) {
    let kit = *b.kit;
    let m = st.m;
    let long = (st.room + 9.0 * m) * 2.0;
    for (g, (a, z)) in st.gaps.iter().enumerate() {
        for k in 0..7u32 {
            let r = |i: u32| st.rand(5000 + g as u32 * 64 + k * 8 + i);
            let to_right = k % 2 == 0;
            let at = Vec3::new(st.mid, lerp(0.32, 0.95, r(0)) * m, lerp(*a - 0.8 * m, *z + 0.8 * m, (k as f32 + 0.5) / 7.0));
            let color = if to_right { mix(st.lights[0], [1.0; 3], 0.35) } else { st.lights[2] };
            let turn = if to_right { Quat::IDENTITY } else { ry(180.0) };
            for flat in [false, true] {
                let body = b.air(Air::Trail, kit.quad, How::LIGHT, at, if flat { turn * rx(90.0) } else { turn }, Vec3::new(long, 0.13 * m, 1.0), color, 0.8, 1.0);
                body.mat[3] = 0.6;
                body.fx = [0.0, 0.0, 2.0 + r(1), r(2)];
                body.on(Group::Beams);
            }
        }
    }
}

/// Lamps over the road where people cross, the light at the end of it, and what goes up into the
/// sky when the song is loud.
fn lamps(b: &mut Builder, st: &Street) {
    let kit = *b.kit;
    let m = st.m;
    b.air(Air::Glow, kit.quad, How::LIGHT, Vec3::new(st.mid, 3.0 * m, st.to - 2.0 * m), Quat::IDENTITY, Vec3::new(st.room * 5.0, 22.0 * m, 1.0), st.deep, 0.5, 1.0).on(Group::Floor);
    for k in 0..6 {
        let x = lerp(-1.0, 1.0, k as f32 / 5.0);
        let foot = Vec3::new(st.mid + x * st.room * 1.3, 5.0 * m, st.to + 2.0 * m);
        let act = [Moves::Sweep as u32 as f32, k as f32 * 1.1, 0.13, 0.5 + 0.4 * b.energy];
        b.air(Air::Beam, kit.ray, How::LIGHT, foot, rz(180.0 - x * 22.0), Vec3::new(3.0 * m, 34.0 * m, 1.0), st.lights[k % 2], 0.3, 1.0).on(Group::High).act = act;
    }
    let _ = (TAU, luma(st.deep), Face::Emoji, NAMES);
}
