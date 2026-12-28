//! Two places for those who sing by themselves: a hall with thousands of sticks of light swung
//! in time, and a world made of a song's notes, each lit as it is played.

use std::f32::consts::{PI, TAU};

use glam::{Mat3, Mat4, Quat, Vec3};

use super::{
    desk::{Group, Worked},
    folk,
    kit::Kit,
    motion::{lerp, rand, sat, smooth},
    singers,
    world::{four, luma, mix, mul, rx, ry, rz, Builder, Rig},
};
use crate::{
    kinetic::{director::hash, film::{Role, Scene}},
    space::{Act as Moves, Air, Body, How, List, MeshId, Shows, Stuff},
};

/// How far the beat runs over the floor of [`roll`] each time, and after how many of them it is
/// back. The shader has the same.
const STEP: f32 = 4.0;
const ROUND: f32 = 8.0;
/// How wide one of its lanes is.
const LANE: f32 = 1.1;

fn lit(b: &Builder) -> [[f32; 3]; 3] {
    singers::lights(b.film, b.stations.first().map_or(0.0, |s| s.start) + 0.01).unwrap_or([b.tones.pop, b.tones.pop2, b.tones.air])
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

/// What a stage is built round: another one from song to song.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Heart {
    /// A round wall of light with the sound standing off it.
    Sun,
    /// Bars of light hanging in a half circle, rising and falling like a wave.
    Curtain,
    /// Gates of light one behind the other, the beat running through them.
    Gates,
}

/// How far the show has come: 0 at first, 1 from the second chorus on, 2 with the last.
fn grown(b: &Builder) -> usize {
    come_to(&b.film.scenes, b.film.scene_at(b.stations.first().map_or(0.0, |s| s.start) + 0.01))
}

fn come_to(scenes: &[Scene], on: usize) -> usize {
    let last = scenes.iter().rposition(|s| s.role == Role::Chorus).filter(|k| scenes[*k].repeat > 0);
    if last.is_some_and(|k| on >= k) {
        return 2;
    }
    usize::from(scenes.iter().take(on + 1).filter(|s| s.role == Role::Chorus).count() > 1)
}

/// The lights of a stage: three colours, the most of it first, the darkest of them, and what
/// those before it hold up.
#[derive(Clone, Copy)]
struct Lights {
    first: [f32; 3],
    second: [f32; 3],
    third: [f32; 3],
    deep: [f32; 3],
    own: [[f32; 3]; 2],
    two: bool,
}

/// Where a stage is: its middle, its back, its front edge, how far it reaches to either side and
/// how high up its lamps hang.
#[derive(Clone, Copy)]
struct Boards {
    x0: f32,
    back: f32,
    edge: f32,
    half: f32,
    top: f32,
    /// How far the show has come, and a number of the song's own.
    grown: usize,
    seed: u32,
}

impl Boards {
    fn rand(&self, k: u32) -> f32 {
        rand(self.seed, 4000 + k)
    }

    fn one_of<T: Copy>(&self, k: u32, all: &[T]) -> T {
        all[(self.rand(k) * all.len() as f32) as usize % all.len()]
    }
}

/// Dark paint and dark metal.
const BLACK: [f32; 3] = [0.012, 0.012, 0.015];

/// A truss from one point to another, `thick` each way.
fn truss(b: &mut Builder, from: Vec3, to: Vec3, thick: f32, mirrored: bool) {
    let how = How { clear: false, casts: false, mirrored };
    let turn = Quat::from_rotation_arc(Vec3::X, (to - from).normalize());
    b.solid(b.kit.cube, how, (from + to) * 0.5, turn, Vec3::new(from.distance(to), thick, thick), [0.05, 0.05, 0.056], [0.05, 0.05, 0.056], Stuff::Truss, 0.4);
}

/// Something made of little lamps, drawn to its own size.
#[allow(clippy::too_many_arguments)]
fn lamps<'a>(b: &'a mut Builder, mesh: MeshId, at: Vec3, turn: Quat, size: Vec3, colors: [[f32; 3]; 2], shows: Shows, own: f32, glow: f32) -> &'a mut Body {
    let body = b.put(mesh, How::SET, at, turn, size);
    body.color = four(colors[0], 1.0);
    body.side = four(colors[1], 0.0);
    body.mat = [Stuff::Lamps as u32 as f32, 0.0, shows as u32 as f32, glow];
    body.fx = [0.0, 0.3, 0.0, own];
    body
}

/// A full hall round a stage: what the stage is built round is another one from song to song, and
/// it grows from one chorus to the next.
pub fn arena(b: &mut Builder) -> Rig {
    let [first, second, third] = lit(b);
    let l = Lights { first, second, third, deep: deep([first, second, third]), own: theirs(b), two: b.film.voices.len() > 1 };
    let (lo, hi) = b.extent();
    let (deepest, nearest) = b.depths();
    let x0 = b.stations.iter().map(|s| s.base.x).sum::<f32>() / b.stations.len().max(1) as f32;
    let s = Boards {
        x0,
        back: deepest - 5.0,
        edge: nearest + 1.6,
        half: ((hi.x - lo.x) * 0.5 + 3.0).max(14.0),
        top: (hi.y + 3.0).max(12.5),
        grown: grown(b),
        seed: hash(&b.film.track_id) as u32,
    };
    let mut rig = Rig::new();
    let dark = mix([0.0025; 3], mul(l.deep, 0.016), 0.8);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.35, 0.85, 0.65).normalize().to_array(), 0.8);
        g.key = [0.74, 0.72, 0.76, 0.007];
        g.high = four(mix(mul(l.deep, 0.2), [0.05; 3], 0.45), 0.0);
        g.low = four(mix(mul(first, 0.09), [0.03; 3], 0.5), 0.0);
        g.rim = four(mix(first, [1.0; 3], 0.25), 1.2);
        // The haze: dark under the roof, with the light of the stage in it farther down.
        g.sky_high = four(mul(dark, 0.4), 0.0);
        g.sky_low = four(mix(dark, mul(l.deep, 0.11), 0.75), 3.4);
        g.fog = [0.011, 16.0, 0.6, 0.0];
        g.ground = [0.0, 0.78, 10.0, 0.8];
        g.ground_a = four(mix([0.012; 3], dark, 0.5), 0.02);
        g.ground_b = four(second, f32::from(u8::from(s.grown > 0)));
        g.dust = [1.0, 0.03, 0.8, 11.0];
        g.dust_col = four(mix(first, [1.0; 3], 0.4), 0.35);
        g.low[3] = s.edge;
        rig.dust = 200;
        if s.grown == 2 {
            // Paper, in two of the colours and white.
            g.dust = [5.0, 0.075, 0.9, 10.0];
            g.dust_col = four(first, 1.0);
            rig.dust = 260;
        }
    }
    rig.post.bloom = [0.85, 1.0, 0.25, 0.0];
    rig.post.grade = [1.08, 1.06, 1.1, 0.5];
    rig.lit = true;
    rig.follow = Some([Vec3::new(x0 - 7.5, s.top - 0.6, s.back + 3.4), Vec3::new(x0, s.top - 0.6, s.back + 2.6), Vec3::new(x0 + 7.5, s.top - 0.6, s.back + 3.4)]);

    hall(b, &s, &l);
    match s.one_of(0, &[Heart::Sun, Heart::Curtain, Heart::Gates]) {
        Heart::Sun => sun(b, &s, &l),
        Heart::Curtain => curtain(b, &s, &l),
        Heart::Gates => gates(b, &s, &l),
    }
    wings(b, &s, &l);
    overhead(b, &s, &l);
    if s.grown > 0 {
        fans(b, &s, &l);
    }
    // The edge of the stage, and those before it.
    let wide = s.half * 2.0 + 60.0;
    b.solid(b.kit.cube, How::SET, Vec3::new(x0, -1.5, s.edge - 0.2), Quat::IDENTITY, Vec3::new(wide, 3.0, 0.4), [0.01; 3], [0.01; 3], Stuff::Gloss, 0.3);
    b.lamp(b.kit.cube, Vec3::new(x0, -0.1, s.edge + 0.01), Quat::IDENTITY, Vec3::new(wide, 0.06, 0.05), l.own[0], 1.9, 0.6).on(Group::Floor);
    folk::crowd(b, Some((x0, s.half, s.edge)));
    if s.grown == 2 {
        // What has come down by now.
        for _ in 0..170 {
            let at = Vec3::new(x0 + b.rng.range(-1.0, 1.0) * s.half, 0.012, b.rng.range(s.back + 1.0, s.edge - 0.3));
            let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU)) * rx(-90.0);
            let c = mul([l.first, l.second, [0.9; 3]][b.rng.below(3)], 0.8);
            let long = b.rng.range(0.12, 0.26);
            b.solid(b.kit.quad, How { clear: false, casts: false, mirrored: false }, at, turn, Vec3::new(0.05, long, 1.0), c, c, Stuff::Matte, 0.0);
        }
    }
    rig
}

/// The beams that follow one of those who sing to `at`, from the `lamps` of a stage; `there` is
/// how much of her is. They end on the floor under her.
pub fn follow(list: &mut List, kit: &Kit, lamps: &[Vec3; 3], place: &singers::Place, at: Vec3, eye: Vec3, there: f32) {
    let own = place.who.colors()[0];
    for (k, lamp) in lamps.iter().enumerate() {
        let way = at - *lamp;
        let long = way.length().max(0.1);
        // Flat toward whoever looks.
        let across = way.cross(eye - *lamp).normalize_or(Vec3::X);
        let turn = Quat::from_mat3(&Mat3::from_cols(across, -way / long, across.cross(-way / long)));
        // It goes on past her, or it would be gone where she is.
        let mut body = Body::new(Mat4::from_scale_rotation_translation(Vec3::new(1.9, long * 1.45, 1.0), turn, *lamp));
        let c = if k == 1 { own } else { mix(own, [1.0; 3], 0.6) };
        body.color = four(c, 0.2 * there);
        body.side = four(c, 0.0);
        body.mat = [Air::Beam as u32 as f32, 1.0, 0.0, 0.0];
        body.on(Group::Floor);
        list.add(kit.ray, How::CLEAR, body);
    }
}

/// Everybody sits round it in two tiers, one block beside the other, with a line of light along
/// the front of each, under a roof on trusses.
fn hall(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    const BLOCKS: usize = 22;
    /// How far round they sit, in radians.
    const ROUND: f32 = 3.9;
    let mid = Vec3::new(s.x0, 0.0, s.back + 9.0);
    let near = s.half + 16.0;
    let pace = folk::swings(b.film.music.tempo);
    let answers = folk::answers(b);
    let half = ROUND / BLOCKS as f32 * 0.5;
    //   how far behind the front row, its foot, how deep and how high it is, its rows
    for (tier, (behind, foot, deep, high, rows)) in [(0.0f32, 2.3f32, 9.6f32, 6.0f32, 9.0f32), (11.6, 11.0, 10.4, 8.6, 10.0)].into_iter().enumerate() {
        let slope = f32::atan2(high, deep);
        let r = near + behind;
        for k in 0..BLOCKS {
            let u = (k as f32 + 0.5) / BLOCKS as f32 - 0.5;
            let a = u * ROUND;
            let out = Vec3::new(a.sin(), 0.0, -a.cos());
            let wide = (r + deep * 0.5) * half.tan() * 2.0;
            let turn = Quat::from_rotation_y(-a) * Quat::from_rotation_x(slope - PI * 0.5);
            let body = b.put(kit.quad, How { clear: false, casts: false, mirrored: true }, mid + out * (r + deep * 0.5) + Vec3::Y * (foot + high * 0.5), turn, Vec3::new(wide, deep.hypot(high), 1.0));
            body.color = four(l.own[0], 1.0);
            body.side = four(l.own[1], k as f32 / 31.0 + tier as f32 * 0.4);
            // The left half is one's and the right half the other's.
            let share = smooth(sat(u * 2.6 + 0.5));
            body.mat = [Stuff::Stands as u32 as f32, share, 0.0, 1.5];
            body.fx = [0.0, 0.35, (wide / 0.62).round(), rows];
            let late = 0.5 - a.abs() * 0.05 + if answers && k % 2 == 0 { 1.0 } else { 0.0 };
            body.on(Group::Crowd).act = [0.0, late, 0.62, pace];
            // The wall they look over, and the light along it: it runs round with the beat.
            let front = mid + out * (r - 0.1);
            let chord = r * half.tan() * 2.0 + 0.1;
            let turn = Quat::from_rotation_y(-a);
            b.solid(kit.cube, How::SET, front + Vec3::Y * (foot - 0.9), turn, Vec3::new(chord, 2.0, 0.2), mul(BLACK, 0.8), BLACK, Stuff::Matte, 0.0);
            let c = mix(l.own[0], l.own[1], share);
            let band = b.lamp(kit.cube, front + Vec3::Y * (foot - 0.35) - out * 0.16, turn, Vec3::new(chord, 0.16, 0.06), c, 0.55, 0.0);
            band.on(if tier == 0 { Group::Floor } else { Group::High }).act = [Moves::Play as u32 as f32, -(k as f32) * 0.36, 2.2, 8.0];
        }
    }
    // The roof: trusses from over the stage out to the walls, a small lamp here and there.
    let (inner, outer) = (Vec3::new(9.0, s.top + 4.0, 0.0), Vec3::new(near + 23.0, 21.6, 0.0));
    for k in 0..13 {
        let a = (k as f32 / 12.0 - 0.5) * ROUND;
        let turn = Quat::from_rotation_y(PI * 0.5 - a);
        let (from, to) = (mid + turn * inner, mid + turn * outer);
        truss(b, from, to, 0.8, false);
        if k > 0 {
            // They all end at one that goes round.
            let before = Quat::from_rotation_y(PI * 0.5 - ((k - 1) as f32 / 12.0 - 0.5) * ROUND);
            truss(b, mid + before * inner, from, 0.8, false);
            // Where they come down on the wall behind the last row, dark, with a line of light.
            let was = mid + before * outer;
            let along = Quat::from_rotation_arc(Vec3::X, (to - was).normalize());
            let size = Vec3::new(was.distance(to), 3.0, 0.4);
            b.solid(kit.cube, How { clear: false, casts: false, mirrored: false }, (was + to) * 0.5 - Vec3::Y * 1.3, along, size, mul(BLACK, 0.7), BLACK, Stuff::Matte, 0.0);
            b.lamp(kit.cube, (was + to) * 0.5 - Vec3::Y * 1.2, along, Vec3::new(size.x, 0.14, 0.6), l.second, 0.8, 0.0).on(Group::High).act = [Moves::Play as u32 as f32, k as f32 * 0.5, 1.6, 6.0];
        }
        for i in 0..3 {
            let at = from.lerp(to, (i as f32 + 0.6) / 3.2) - Vec3::Y * 0.65;
            b.lamp(kit.cube, at, Quat::IDENTITY, Vec3::new(0.34, 0.12, 0.34), mix(l.second, [1.0; 3], 0.5), 1.5, 0.0).on(if (i + k) % 2 == 0 { Group::Sides } else { Group::High });
        }
    }
}

/// A round wall of light, a ring about it and the sound standing off that all the way round. For
/// the last chorus the ring opens into three that turn against each other.
fn sun(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    let r = lerp(4.5, 5.3, s.rand(1));
    let mid = Vec3::new(s.x0, r + 0.3, s.back);
    let round = |r: f32, deep: f32| Vec3::new(r * 2.0, r * 2.0, deep);
    lamps(b, kit.plate, mid - Vec3::Z * 0.3, Quat::IDENTITY, round(r - 0.25, 0.3), [mix(l.first, l.deep, 0.35), l.second], Shows::Rings, 0.0, 0.8).on(Group::Back);
    b.lamp(kit.hoop, mid, Quat::IDENTITY, round(r, r), l.first, 1.7, 0.7).on(Group::Back);
    b.lamp(kit.hoop, mid + Vec3::Z * 0.5, Quat::IDENTITY, round(r * 0.72, r), l.second, 0.9, 0.5).on(Group::Back);
    let n = s.one_of(2, &[60, 72, 84]);
    let len = lerp(2.2, 3.2, s.rand(3));
    for k in 0..n {
        let a = (k as f32 + 0.5) / n as f32 * TAU;
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        let root = mid + out * (r + 0.45);
        if (root + out * len).y < 0.3 || root.y < 0.3 {
            continue;
        }
        let c = if k % 2 == 0 { l.second } else { l.first };
        // The same on both sides.
        let id = i32::abs(k * 2 - n + 1);
        // Every other one waits for the chorus.
        let group = if k % 2 == 0 { Group::High } else { Group::Beams };
        b.lamp(kit.cube, root + out * len * 0.5, Quat::from_rotation_z(-a), Vec3::new(0.18, len, 0.12), c, 1.3, 0.5).on(group).act = [Moves::Bar as u32 as f32, id as f32, 0.8, 0.0];
    }
    if s.grown == 2 {
        for (k, (more, c, tilt)) in [(1.28f32, l.first, 16.0f32), (1.43, l.second, -14.0), (1.58, mix(l.third, [1.0; 3], 0.5), 9.0)].into_iter().enumerate() {
            // Never so far that they come down on whoever stands before them.
            b.lamp(kit.hoop, mid + Vec3::new(0.0, 0.6, -0.4), ry(tilt) * rx(tilt * 0.6), Vec3::splat(r * 2.0 * more), c, 1.7, 0.6).on(Group::Last).act = [Moves::Sweep as u32 as f32, k as f32 * 2.1, 0.42, 0.9 + 0.2 * k as f32];
        }
    }
}

/// Bars of light hanging in a half circle, one a little later than the other, so that a wave goes
/// through them; for two singers one half in the light of each.
fn curtain(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    let beat = b.film.music.beat_len().clamp(0.3, 0.8);
    let (wide, deep) = (lerp(10.5, 12.5, s.rand(1)), lerp(6.0, 8.0, s.rand(2)));
    let long = lerp(6.6, 8.2, s.rand(3));
    let rows = 1 + usize::from(s.grown > 0);
    for row in 0..rows {
        let (wide, deep, foot, long) = if row == 0 { (wide, deep, 2.5, long) } else { (wide + 2.2, deep + 2.0, 4.2, long + 1.6) };
        let n = s.one_of(4, &[30, 36, 40]) + row as i32 * 4;
        for k in 0..n {
            let u = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let a = u * 1.75;
            let at = Vec3::new(s.x0 + a.sin() * wide, foot + long * 0.5, s.back + deep - a.cos() * deep - row as f32 * 0.6);
            if !b.free(at - Vec3::Y * long * 0.4, 0.4) || !b.free(at, 0.4) {
                continue;
            }
            let (c, group) = match (l.two, row) {
                (true, 0) => (l.own[usize::from(u > 0.0)], if u > 0.0 { Group::Second } else { Group::First }),
                // A few of them for a verse, all of them for a chorus.
                (_, 0) => (if u.abs() < 0.5 { l.first } else { l.second }, if k.min(n - 1 - k) % 4 == 2 { Group::Back } else { Group::High }),
                _ => (l.second, Group::High),
            };
            // There and back in eight beats, the wave as long as the half circle.
            let act = [Moves::Float as u32 as f32, u.abs() * 4.6 + row as f32 * 1.5, 1.15, TAU / (beat * 8.0)];
            let glow = if group == Group::Back { 2.1 } else { 1.35 };
            let bar = lamps(b, kit.cube, at, Quat::from_rotation_y(-a), Vec3::new(0.22, long, 0.14), [c, c], Shows::Drop, u.abs() * 0.5, glow);
            // Those behind it come down for the loud parts.
            bar.on(group).act = if row == 0 { act } else { [Moves::Lower as u32 as f32, 2.0, long + 2.0, 0.0] };
        }
        // What they hang from.
        for k in 0..12 {
            let [a, z] = [k, k + 1].map(|k| (k as f32 / 12.0 * 2.0 - 1.0) * 1.8).map(|a| Vec3::new(s.x0 + a.sin() * wide, foot + long + 1.5, s.back + deep - a.cos() * deep - row as f32 * 0.6));
            truss(b, a, z, 0.5, true);
        }
    }
    if s.grown == 2 {
        // From the floor up to them, as loud as it is.
        for k in 0..34 {
            let u = (k as f32 + 0.5) / 34.0 * 2.0 - 1.0;
            let a = u * 1.6;
            let high = 2.6;
            let at = Vec3::new(s.x0 + a.sin() * (wide - 0.8), high * 0.5, s.back + deep - a.cos() * (deep - 0.6));
            if b.free(at, 0.5) {
                lamps(b, kit.cube, at, Quat::from_rotation_y(-a), Vec3::new(0.5, high, 0.16), [l.first, l.second], Shows::Level, (u.abs() * 17.0).floor(), 1.1).on(Group::Last);
            }
        }
    }
}

/// Gates of light one behind the other, all about the height of a head, so that they close in on
/// whoever stands before them; the beat runs through them toward the front.
fn gates(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    let r = lerp(5.6, 6.8, s.rand(1));
    let n = 4 + s.grown as i32;
    let sides = s.one_of(2, &[0usize, 6, 8]);
    for k in (0..n).rev() {
        let mid = Vec3::new(s.x0, 2.3, s.back + 1.0 - k as f32 * 4.2);
        // Of one colour, or they are a rainbow.
        let c = if k % 3 == 1 { l.second } else { l.first };
        let act = [Moves::Play as u32 as f32, k as f32 * 0.5, 1.5, 4.0];
        // Two of them for a verse, all of them for a chorus.
        let group = if k % 3 == 1 { Group::Back } else { Group::High };
        let much = if k % 3 == 1 { 1.6 } else { 1.0 };
        // For the last chorus they stand askew, one to this side and the next to that.
        let turn = if s.grown == 2 { ry(if k % 2 == 0 { 15.0 } else { -15.0 }) } else { Quat::IDENTITY };
        if sides == 0 {
            b.lamp(kit.hoop, mid, turn, Vec3::new(r * 2.0, r * 2.0, r * 0.8), c, 1.1 * much, 0.0).on(group).act = act;
            b.lamp(kit.hoop, mid + Vec3::Z * 0.4, turn, Vec3::new(r * 2.12, r * 2.12, r * 0.6), mul(c, 0.8), 0.35 * much, 0.0).on(group).act = act;
            continue;
        }
        for i in 0..sides {
            let a = (i as f32 + if sides == 6 { 0.5 } else { 0.0 }) / sides as f32 * TAU;
            let out = Vec3::new(a.sin(), a.cos(), 0.0);
            let at = out * r * (PI / sides as f32).cos();
            if mid.y + at.y < -0.6 {
                continue;
            }
            let long = 2.0 * r * (PI / sides as f32).sin();
            b.lamp(kit.cube, mid + turn * at, turn * Quat::from_rotation_z(-a), Vec3::new(long, 0.2, 0.3), c, 1.1 * much, 0.0).on(group).act = act;
        }
    }
}

/// What stands to either side: towers that show how loud it is, lower the farther out, and a tall
/// screen turned toward the middle.
fn wings(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    let from = lerp(9.8, 11.4, s.rand(10));
    let shape = s.one_of(11, &[0, 1, 2]);
    let n = 6;
    for side in [-1.0f32, 1.0] {
        for k in 0..n {
            let u = k as f32 / (n - 1) as f32;
            let high = match shape {
                0 => lerp(9.6, 3.6, u),
                1 => lerp(4.4, 9.4, u),
                _ => 4.2 + 5.2 * (u * PI).sin(),
            };
            let at = Vec3::new(s.x0 + side * (from + k as f32 * 1.12), high * 0.5, s.back + 0.4 + u * u * 3.2);
            if !b.free(at, 0.6) {
                continue;
            }
            let c = if k % 3 == 1 { [l.third, l.second] } else { [l.second, l.first] };
            let group = if l.two { Group::Sides } else { [Group::Even, Group::Odd][k % 2] };
            lamps(b, kit.cube, at, ry(-side * 24.0 * u), Vec3::new(0.78, high, 0.3), c, Shows::Level, k as f32, 0.95).on(group);
        }
        // The screen.
        let (wide, high) = (4.6, 9.2);
        let at = Vec3::new(s.x0 + side * (from + 9.6), high * 0.5 + 1.5, s.back + 5.2);
        let turn = ry(-side * 46.0);
        if !b.free(at, 2.0) {
            continue;
        }
        let moving = s.one_of(12, &[Shows::Arrows, Shows::Dots]);
        let shows = if s.grown == 0 || (s.grown == 2 && side < 0.0) { moving } else { Shows::Picture };
        lamps(b, kit.cube, at, turn, Vec3::new(wide, high, 0.3), [l.first, l.second], shows, 0.0, 0.85).on(if s.grown == 0 { Group::Sides } else { Group::High });
        for x in [-1.0f32, 1.0] {
            b.solid(kit.cube, How::SET, at + turn * Vec3::new(x * wide * 0.36, 0.0, -0.3) - Vec3::Y * 0.9, turn, Vec3::new(0.2, high + 1.6, 0.2), BLACK, BLACK, Stuff::Gloss, 0.4);
        }
    }
}

/// The lamps over the stage, on trusses that go across it or round it.
fn overhead(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    let mid = Vec3::new(s.x0, s.top, s.back + 6.0);
    let ring = s.rand(20) < 0.4;
    let mut heads: Vec<Vec3> = Vec::new();
    if ring {
        let at = |k: i32| {
            let a = k as f32 / 20.0 * TAU;
            mid + Vec3::new(a.sin() * 11.5, 0.0, -a.cos() * 5.5)
        };
        for k in 0..20 {
            truss(b, at(k), at(k + 1), 0.6, true);
        }
        heads.extend((-4..=4).map(|k| at(k * 5 / 4)));
    } else {
        for (row, n) in [(0.0f32, 5), (4.4, 4)] {
            let z = s.back + 2.6 + row;
            let half = 11.0;
            truss(b, Vec3::new(s.x0 - half, s.top - row * 0.1, z), Vec3::new(s.x0 + half, s.top - row * 0.1, z), 0.6, true);
            heads.extend((0..n).map(|k| Vec3::new(s.x0 + ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * (half - 1.0), s.top - row * 0.1, z)));
        }
    }
    let n = heads.len();
    for (k, head) in heads.into_iter().enumerate() {
        let head = head - Vec3::Y * 0.5;
        // The same on both sides, swung as in a mirror.
        let u = (head.x - s.x0) / 11.0;
        let c = [l.first, mix(l.first, [1.0; 3], 0.6), l.second][(k.min(n - 1 - k)) % 3];
        let act = [Moves::Sweep as u32 as f32, u.abs() * 1.7 + if u > 0.0 { PI } else { 0.0 }, 0.3, 0.6 + 0.4 * b.energy];
        let group = if k % 3 == 1 { Group::Beams } else { Group::High };
        b.solid(kit.drum, How::SET, head, Quat::IDENTITY, Vec3::new(0.5, 0.6, 0.5), BLACK, BLACK, Stuff::Gloss, 0.5);
        b.air(Air::Glow, kit.quad, How::LIGHT, head - Vec3::Y * 0.35, Quat::IDENTITY, Vec3::splat(1.7), c, 0.9, 1.0).on(group);
        b.air(Air::Beam, kit.ray, How::LIGHT, head, rz(-u * 14.0), Vec3::new(2.6, s.top + 4.0, 2.4), c, 0.3, 1.0).on(group).act = act;
        // One that blinds for a moment at a blow.
        if k % 2 == 0 {
            b.air(Air::Glow, kit.quad, How::LIGHT, head + Vec3::new(0.9, 0.1, 0.3), Quat::IDENTITY, Vec3::splat(3.4), mix(l.first, [1.0; 3], 0.8), 0.9, 1.0).on(Group::Blow);
        }
    }
}

/// Thin beams that stand up from the floor in a fan on either side.
fn fans(b: &mut Builder, s: &Boards, l: &Lights) {
    let kit = *b.kit;
    for side in [-1.0f32, 1.0] {
        for k in 0..5 {
            let foot = Vec3::new(s.x0 + side * (8.4 + k as f32 * 0.55), 0.2, s.back + 2.4);
            let lean = side * (-36.0 + 16.0 * k as f32);
            let c = [l.first, l.second, l.first, l.third, l.second][k];
            let act = [Moves::Sweep as u32 as f32, k as f32 * 0.55 + if side > 0.0 { PI } else { 0.0 }, 0.16, 0.8 + 0.4 * b.energy];
            b.air(Air::Beam, kit.ray, How::LIGHT, foot, rz(180.0 + lean), Vec3::new(0.8, 22.0, 0.8), c, 0.34, 1.0).on(Group::High).act = act;
            b.solid(kit.drum, How::SET, foot - Vec3::Y * 0.1, Quat::IDENTITY, Vec3::new(0.4, 0.24, 0.4), BLACK, BLACK, Stuff::Gloss, 0.5);
        }
    }
}

/// What the notes of a song are, but for those on the floor: another thing from song to song.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Score {
    /// Written on staves along both sides.
    Walls,
    /// Written on staves that rise from the floor and go over everybody's head.
    Arches,
    /// The keys they are played on, taller than a house, down both sides and across the end.
    Keys,
    /// Lanterns hung over the way, each as high as it sounds.
    Lanterns,
}

/// Where the notes lie: the middle of it, how far it is to either side, and where it begins and
/// ends.
#[derive(Clone, Copy)]
struct Sheet {
    mid: f32,
    half: f32,
    from: f32,
    to: f32,
    seed: u32,
}

impl Sheet {
    fn rand(&self, own: u32, k: u32) -> f32 {
        rand(self.seed ^ own.wrapping_mul(7919), k)
    }

    /// Lit as the beat gets there.
    fn play(z: f32, much: f32) -> [f32; 4] {
        [Moves::Play as u32 as f32, z / STEP, much, ROUND]
    }
}

/// A world made of a song's notes: lanes run away under the feet, twelve to an octave, with those
/// of a tune lying on them, and the beat goes over them and lights each as it is played. What
/// stands round that is another thing from song to song.
pub fn roll(b: &mut Builder) -> Rig {
    let [first, second, third] = lit(b);
    let l = Lights { first, second, third, deep: deep([first, second, third]), own: theirs(b), two: b.film.voices.len() > 1 };
    let grown = grown(b);
    let mut rig = Rig::new();
    let dark = mix([0.004; 3], mul(l.deep, 0.03), 0.8);
    let haze = mix(mul(l.deep, 0.16), mul(first, 0.07), 0.4);
    {
        let g = &mut rig.globals;
        g.light = four(Vec3::new(-0.45, 0.8, 0.6).normalize().to_array(), 0.85);
        g.key = [0.72, 0.7, 0.76, 0.006];
        g.high = four(mix(mul(l.deep, 0.32), [0.08; 3], 0.4), 0.0);
        g.low = four(mix(mul(first, 0.12), [0.05; 3], 0.4), 0.0);
        g.rim = four(mix(first, [1.0; 3], 0.3), 0.9);
        // Five lines wave across the sky as well.
        g.sky_high = four(mul(dark, 0.7), 7.0);
        g.sky_low = four(mix(dark, haze, 0.85), 3.2);
        g.sun_col = four(second, 0.0);
        g.fog = [0.015, 22.0, 0.92, 0.0];
        g.ground = [0.0, 0.5, 9.0, LANE];
        g.ground_a = four(mix([0.03; 3], mul(l.deep, 0.07), 0.6), 0.0);
        g.ground_b = four(first, 0.6);
        g.dust = [1.0, 0.025, 0.5, 13.0];
        g.dust_col = four(mix(first, [1.0; 3], 0.3), 0.5);
        rig.dust = 180;
        if grown == 2 {
            g.dust = [5.0, 0.07, 0.8, 12.0];
            g.dust_col = four(first, 1.0);
            rig.dust = 220;
        }
    }
    rig.post.bloom = [0.88, 0.9, 0.16, 0.0];
    rig.post.grade = [1.06, 1.05, 1.1, 0.45];
    rig.lit = true;
    let (lo, hi) = b.extent();
    let s = Sheet {
        mid: (lo.x + hi.x) * 0.5,
        half: ((hi.x - lo.x) * 0.5 + 3.4).max(9.5),
        from: hi.z + 12.0,
        to: lo.z - 58.0,
        seed: hash(&b.film.track_id) as u32,
    };
    tune(b, &s, &l);
    match [Score::Walls, Score::Arches, Score::Keys, Score::Lanterns][(s.rand(1, 5) * 4.0) as usize % 4] {
        Score::Walls => staves(b, &s, &l),
        Score::Arches => arches(b, &s, &l),
        Score::Keys => keys(b, &s, &l),
        Score::Lanterns => lanterns(b, &s, &l),
    }
    // Light that stands up from behind the end of it all.
    if grown > 0 {
        let kit = *b.kit;
        let n = 12;
        for k in 0..n {
            let u = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let foot = Vec3::new(s.mid + u * 26.0, -1.0, s.to - 8.0);
            let act = [Moves::Sweep as u32 as f32, u.abs() * 2.6 + if u > 0.0 { PI } else { 0.0 }, 0.12, 0.8];
            let c = if k.min(n - 1 - k) % 2 == 0 { first } else { second };
            let group = if k.min(n - 1 - k) % 2 == 0 { Group::High } else { Group::Last };
            b.air(Air::Beam, kit.ray, How::LIGHT, foot, rz(180.0 - u * 42.0), Vec3::new(3.6, 78.0, 1.0), c, 0.5, 1.0).on(group).act = act;
        }
    }
    rig
}

/// The tune on the floor: a voice that wanders up and down, and chords below it.
fn tune(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    let lanes = ((s.half + 16.0) / LANE) as i32;
    let mut at = 0i32;
    let mut z = s.from;
    let mut k = 0;
    while z > s.to {
        let beats = [0.5, 1.0, 1.0, 2.0, 1.5][(rand(s.seed, 3 * k) * 5.0) as usize % 5];
        let long = beats * STEP;
        at = (at + (rand(s.seed, 3 * k + 1) * 9.0) as i32 - 4).clamp(-lanes, lanes);
        let voices: &[(i32, usize)] = if rand(s.seed, 3 * k + 2) < 0.4 { &[(0, 0), (-7, 1), (-12, 1), (12, 2)] } else { &[(0, 0), (-12, 1)] };
        for (off, which) in voices {
            // Far lanes have notes of their own.
            for far in [0, 19, -19] {
                let lane = at + off + far;
                if lane.abs() > lanes {
                    continue;
                }
                let x = s.mid + (lane as f32 + 0.5) * LANE;
                let p = Vec3::new(x, 0.07, z - long * 0.5);
                if !(0..3).all(|i| b.free(p + Vec3::Z * long * 0.45 * (i as f32 - 1.0), 0.25)) {
                    continue;
                }
                let c = [l.first, l.second, l.third][*which];
                let body = b.lamp(kit.block, p, Quat::IDENTITY, Vec3::new(LANE * 0.8, 0.16, long - 0.3), mix(c, [1.0; 3], 0.06), 0.42, 0.0);
                body.on(if far == 0 { Group::Floor } else { Group::Sides }).act = Sheet::play(z, 3.0);
            }
        }
        z -= long;
        k += 1;
    }
}

/// A note with its head at `at`, its stem up or down, `size` times as large as on the staves.
#[allow(clippy::too_many_arguments)]
fn note(b: &mut Builder, at: Vec3, turn: Quat, up: f32, flag: bool, size: f32, c: [f32; 3], glow: f32, act: [f32; 4], group: Group) {
    let kit = *b.kit;
    b.lamp(kit.ball, at, turn * rz(20.0), Vec3::new(0.98, 0.72, 0.34) * size, c, glow, 0.0).on(group).act = act;
    b.lamp(kit.cube, at + turn * Vec3::new(up * 0.42, up * 1.35, 0.0) * size, turn, Vec3::new(0.09, 2.7, 0.09) * size, c, glow, 0.0).on(group).act = act;
    if flag {
        b.lamp(kit.cube, at + turn * Vec3::new(up * 0.42 + 0.42, up * 2.45, 0.0) * size, turn * rz(up * -38.0), Vec3::new(1.05, 0.2, 0.09) * size, c, glow, 0.0).on(group).act = act;
    }
}

/// The voice, as it looks, across the end of the world: louder and softer, the same up as down.
fn voice(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    let n = 110;
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let x = s.mid + u * (s.half + 34.0);
        let wave = (u * 9.0 + 0.6).sin() * 0.5 + (u * 23.0).sin() * 0.3 + (u * 61.0 + 1.3).sin() * 0.2;
        let high = (0.6 + 12.0 * wave.abs() * (1.0 - u * u).max(0.0).sqrt() + 1.4 * rand(s.seed, 400 + k)).min(11.0);
        // One colour or the other: what lies between two lights is mud.
        let c = if u.abs() < 0.4 { l.first } else { l.second };
        for up in [1.0f32, -1.0] {
            let turn = if up > 0.0 { Quat::IDENTITY } else { rz(180.0) };
            let body = b.lamp(kit.cube, Vec3::new(x, 11.5 + up * high * 0.5, s.to - 6.0), turn, Vec3::new(0.62, high, 0.2), c, 1.5, 0.4);
            body.on(Group::Back).act = [Moves::Bar as u32 as f32, (k % 24) as f32, 0.55, 0.0];
        }
    }
}

/// Five lines along either side, notes on them, and five more above those for the loud parts.
fn staves(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    let line = mix(l.second, [1.0; 3], 0.35);
    voice(b, s, l);
    for side in [-1.0f32, 1.0] {
        for floor in 0..2 {
            let group = [Group::Floor, Group::High][floor as usize];
            let foot = 2.6 + floor as f32 * 7.4;
            let x = s.mid + side * (s.half + 2.0 + floor as f32 * 1.6);
            for i in 0..5 {
                let y = foot + i as f32 * 0.95;
                b.lamp(kit.cube, Vec3::new(x, y, (s.from + s.to) * 0.5), Quat::IDENTITY, Vec3::new(0.05, 0.05, s.from - s.to), line, 0.5, 0.25).on(group);
            }
            // Bars across them, every four beats.
            let mut z = (s.from / (STEP * 4.0)).floor() * STEP * 4.0;
            while z > s.to {
                b.lamp(kit.cube, Vec3::new(x, foot + 1.9, z), Quat::IDENTITY, Vec3::new(0.05, 3.85, 0.05), line, 0.5, 0.25).on(group).act = Sheet::play(z, 1.4);
                z -= STEP * 4.0;
            }
            let own = floor * 2 + u32::from(side > 0.0);
            let mut z = s.from - 1.0;
            let mut k = 0;
            while z > s.to {
                let step = (s.rand(own, 2 * k) * 9.0) as i32;
                let c = if s.rand(own, 2 * k + 1) < 0.7 { l.first } else { l.third };
                let up = if step < 4 { 1.0 } else { -1.0 };
                note(b, Vec3::new(x - side * 0.12, foot + step as f32 * 0.475, z), ry(90.0), up, s.rand(own, 2 * k + 1) > 0.45, 1.0, c, 0.62, Sheet::play(z, 2.4), group);
                z -= STEP * [0.5, 1.0, 1.0, 1.5][(s.rand(own, 900 + k) * 4.0) as usize % 4];
                k += 1;
            }
        }
    }
}

/// Five lines that rise from the floor on one side and come down on the other, one such arch
/// behind the next, with a tune on each; it is played from one foot over the top to the other.
fn arches(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    let line = mix(l.second, [1.0; 3], 0.3);
    voice(b, s, l);
    const PARTS: i32 = 22;
    let gap = lerp(13.0, 16.0, s.rand(2, 1));
    let mut z = s.from - 14.0;
    let mut own = 0;
    while z > s.to + 6.0 {
        let r = s.half + 0.6;
        // Every other one waits for the chorus.
        let group = if own % 2 == 0 { Group::Floor } else { Group::High };
        let lit = |a: f32, much: f32| [Moves::Play as u32 as f32, -a / PI * 3.0 + own as f32, much, 4.0];
        for i in 0..5 {
            let r = r + i as f32 * 0.75;
            for k in 0..PARTS {
                let a = (k as f32 + 0.5) / PARTS as f32 * PI;
                let at = Vec3::new(s.mid - a.cos() * r, a.sin() * r, z);
                if b.free(at, 0.3) {
                    b.lamp(kit.cube, at, Quat::from_rotation_z(PI * 0.5 - a), Vec3::new(PI * r / PARTS as f32 * 1.02, 0.07, 0.07), line, 0.95, 0.0).on(group).act = lit(a, 1.4);
                }
            }
        }
        for k in 0..10 {
            let a = (k as f32 + 0.75 + 0.5 * s.rand(own, k)) / 11.0 * PI;
            let step = (s.rand(own, 40 + k) * 7.0).floor() * 0.375 + 0.4;
            let at = Vec3::new(s.mid - a.cos() * (r + step), a.sin() * (r + step), z + 0.2);
            if b.free(at, 1.5) {
                let c = if s.rand(own, 80 + k) < 0.7 { l.first } else { l.third };
                let up = if step < 1.6 { 1.0 } else { -1.0 };
                note(b, at, Quat::from_rotation_z(PI * 0.5 - a), up, s.rand(own, 120 + k) > 0.5, 0.9, c, 0.8, lit(a, 2.6), group);
            }
        }
        z -= gap;
        own += 1;
    }
}

/// Keys as tall as houses down both sides and across the end, each lit as it is played.
fn keys(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    let high = lerp(8.5, 11.0, s.rand(3, 1));
    let row = |b: &mut Builder, at: Vec3, along: Vec3, turn: Quat, wide: f32, high: f32, k: i32, own: u32| {
        let z = at.z;
        // A few of them sound at a time, now these and now those.
        let sounds = s.rand(own, k as u32) < 0.4;
        let c = if s.rand(own, 300 + k as u32) < 0.65 { l.first } else { l.second };
        let act = Sheet::play(z + 6.0 * s.rand(own, 600 + k as u32), if sounds { 5.0 } else { 0.8 });
        let white = mix(l.second, [1.0; 3], 0.5);
        lamps(b, kit.cube, at + Vec3::Y * high * 0.5, turn, Vec3::new(wide * 0.95, high, 0.8), [if sounds { c } else { white }, c], Shows::Drop, s.rand(own, 900 + k as u32), if sounds { 0.9 } else { 0.5 }).on(if sounds { Group::Back } else { Group::Floor }).act = act;
        if matches!(k.rem_euclid(7), 0 | 1 | 3 | 4 | 5) {
            b.solid(kit.cube, How::SET, at + along * wide * 0.5 + Vec3::Y * high * 0.71 + turn * Vec3::Z * 0.6, turn, Vec3::new(wide * 0.56, high * 0.6, 0.9), BLACK, BLACK, Stuff::Gloss, 0.8);
        }
    };
    let wide = 2.3;
    for side in [-1.0f32, 1.0] {
        let n = ((s.from - s.to) / wide) as i32;
        for k in 0..n {
            let at = Vec3::new(s.mid + side * (s.half + 3.0), 0.0, s.from - (k as f32 + 0.5) * wide);
            row(b, at, Vec3::NEG_Z, ry(-side * 90.0), wide, high, k, u32::from(side > 0.0));
        }
    }
    let wide = 4.0;
    let n = ((s.half + 3.0) * 2.0 / wide).ceil() as i32 + 1;
    for k in 0..n {
        let at = Vec3::new(s.mid + (k as f32 + 0.5 - n as f32 * 0.5) * wide, 0.0, s.to - 4.0);
        row(b, at, Vec3::X, Quat::IDENTITY, wide, high * 1.7, k, 7);
    }
}

/// Notes hung over the way as lanterns are, each on its own wire, two tunes that rise and fall
/// from the front to far behind; whoever walks there walks between them.
fn lanterns(b: &mut Builder, s: &Sheet, l: &Lights) {
    let kit = *b.kit;
    voice(b, s, l);
    let (long, much) = (lerp(0.1, 0.16, s.rand(4, 1)), lerp(2.0, 3.0, s.rand(4, 2)));
    for side in [-1.0f32, 1.0] {
        let own = 5 + u32::from(side > 0.0);
        for row in 0..2 {
            let mut z = s.from - 3.0 - row as f32 * 2.0;
            let mut k = row * 200;
            while z > s.to {
                let x = s.mid + side * (s.half * 0.62 + row as f32 * 6.0 + 1.6 * s.rand(own, k));
                let y = 5.4 + row as f32 * 3.4 + much * (z * long + side * 0.8 + row as f32 * 1.7).sin();
                let at = Vec3::new(x, y, z);
                let size = lerp(1.1, 1.6, s.rand(own, 400 + k)) + row as f32 * 0.3;
                k += 1;
                z -= STEP * [1.0, 1.0, 1.5][(s.rand(own, 700 + k) * 3.0) as usize % 3];
                if !b.free(at, 1.6 * size) {
                    continue;
                }
                let c = [l.first, l.first, l.second, l.third][(s.rand(own, 1000 + k) * 4.0) as usize % 4];
                let act = Sheet::play(at.z, 1.8);
                let group = if row == 0 { Group::Floor } else { Group::High };
                note(b, at, ry(-side * 20.0), 1.0, s.rand(own, 1300 + k) > 0.4, size, c, 0.95, act, group);
                b.air(Air::Glow, kit.quad, How::LIGHT, at, Quat::IDENTITY, Vec3::splat(3.6 * size), c, 0.34, 1.0).on(group).act = act;
                let top = at + ry(-side * 20.0) * Vec3::new(0.42, 2.7, 0.0) * size;
                b.solid(kit.cube, How { clear: false, casts: false, mirrored: false }, top + Vec3::Y * 9.0, Quat::IDENTITY, Vec3::new(0.025, 18.0, 0.025), [0.12; 3], [0.12; 3], Stuff::Matte, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::show::tests::{film_of, LINES};

    #[test]
    fn the_show_grows_from_one_chorus_to_the_next() {
        let film = film_of(&LINES, "Somebody, Hatsune Miku");
        let part = |role, repeat| Scene { role, repeat, ..film.scenes[0].clone() };
        let song = [part(Role::Verse, 0), part(Role::Chorus, 0), part(Role::Verse, 1), part(Role::Chorus, 1), part(Role::Break, 0), part(Role::Chorus, 2), part(Role::Outro, 0)];
        assert_eq!((0..song.len()).map(|k| come_to(&song, k)).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 2, 2]);
        // One that comes only once is not the end of anything.
        assert_eq!(come_to(&song[..3], 1), 0);
    }
}
