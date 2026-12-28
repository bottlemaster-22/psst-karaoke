//! The people in front of a stage: outlines seen from behind, cut once like the rest of the kit.
//! What kind of night it is says how they stand, what they wear and what they hold up.

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    desk::{Group, Worked},
    kit::{smooth_ring, Kit},
    motion::{lerp, rand},
    station::{Come, Go, Piece, Prop},
    world::{four, mix, mul, Builder},
};
use crate::{
    kinetic::{film::Role, genre::Genre},
    space::{
        mesh::{self, Body as Solid, Mesh},
        Act as Moves, Body, Camera, Engine, How, MeshId, Stuff,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Head {
    Short,
    Long,
    Bun,
    Cap,
    Hood,
    Afro,
    Hat,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hand {
    Open,
    Fist,
    Horns,
}

/// An arm: hanging, or in the air with its upper and its lower half so many degrees outward.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Arm {
    Down,
    Up(f32, f32, Hand),
}

use Arm::{Down, Up};

/// Everybody there is: the head, the right arm and the left one.
const PEOPLE: [(Head, Arm, Arm); 15] = [
    (Head::Short, Down, Down),
    (Head::Long, Down, Down),
    (Head::Bun, Down, Down),
    (Head::Cap, Down, Down),
    (Head::Hood, Down, Down),
    (Head::Afro, Down, Down),
    (Head::Hat, Down, Down),
    // Hands in the air.
    (Head::Short, Up(16.0, -8.0, Hand::Open), Up(12.0, 5.0, Hand::Open)),
    (Head::Long, Up(8.0, 14.0, Hand::Open), Down),
    (Head::Bun, Up(24.0, -12.0, Hand::Open), Up(27.0, -4.0, Hand::Open)),
    (Head::Cap, Up(13.0, -15.0, Hand::Open), Down),
    // A fist, which can hold something.
    (Head::Short, Up(15.0, -9.0, Hand::Fist), Down),
    (Head::Long, Up(10.0, 4.0, Hand::Fist), Down),
    // Horns.
    (Head::Long, Up(12.0, 2.0, Hand::Horns), Up(20.0, -9.0, Hand::Horns)),
    (Head::Short, Up(13.0, -6.0, Hand::Horns), Down),
];
/// From the shoulders to the top of a bare head.
const HEAD: f32 = 0.67;
/// The first of those with an arm in the air, and who can do what.
const STILL: usize = 7;
const HANDS: [usize; 4] = [7, 8, 9, 10];
const FISTS: [usize; 2] = [11, 12];
const HORNS: [usize; 2] = [13, 14];

/// Everybody twice, the second time as in a mirror, and what they hold: a stick and a phone in
/// each of the fists.
#[derive(Clone, Copy, Debug)]
pub struct Folk {
    pub all: [[MeshId; 2]; PEOPLE.len()],
    sticks: [[MeshId; 2]; FISTS.len()],
    phones: [[MeshId; 2]; FISTS.len()],
}

fn way(degrees: f32) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Vec2::new(s, c)
}

/// To the right of a direction.
fn right(d: Vec2) -> Vec2 {
    Vec2::new(d.y, -d.x)
}

/// Where the hand of an arm begins, and which way it points.
fn wrist(upper: f32, lower: f32) -> (Vec2, Vec2) {
    let shoulder = Vec2::new(0.4, -0.08);
    (shoulder + way(upper) * 0.36 + way(lower) * 0.32, way(lower))
}

/// The right side of somebody, from the hip up to the neck.
fn side(arm: Arm) -> Vec<Vec2> {
    let v = Vec2::new;
    match arm {
        Down => vec![v(0.44, -2.6), v(0.47, -1.1), v(0.5, -0.55), v(0.48, -0.2), v(0.4, -0.035), v(0.26, 0.05), v(0.14, 0.1)],
        Up(upper, lower, hand) => {
            let shoulder = v(0.4, -0.08);
            let elbow = shoulder + way(upper) * 0.36;
            let (at, fore) = wrist(upper, lower);
            let bend = way((upper + lower) * 0.5);
            // From the little finger to the thumb, which is on the side of the head.
            let fingers: &[[f32; 2]] = match hand {
                Hand::Open => &[
                    [0.05, 0.03],
                    [0.062, 0.08],
                    [0.1, 0.165],
                    [0.078, 0.18],
                    [0.045, 0.11],
                    [0.056, 0.216],
                    [0.032, 0.224],
                    [0.015, 0.12],
                    [0.008, 0.242],
                    [-0.017, 0.242],
                    [-0.014, 0.12],
                    [-0.045, 0.218],
                    [-0.068, 0.207],
                    [-0.048, 0.1],
                    [-0.12, 0.112],
                    [-0.125, 0.085],
                    [-0.058, 0.03],
                ],
                Hand::Fist => &[[0.058, 0.02], [0.076, 0.07], [0.06, 0.13], [0.0, 0.145], [-0.06, 0.13], [-0.078, 0.07], [-0.06, 0.02]],
                Hand::Horns => &[
                    [0.058, 0.03],
                    [0.066, 0.1],
                    [0.084, 0.215],
                    [0.056, 0.224],
                    [0.034, 0.125],
                    [-0.028, 0.125],
                    [-0.043, 0.228],
                    [-0.07, 0.22],
                    [-0.068, 0.1],
                    [-0.06, 0.03],
                ],
            };
            let mut ring = vec![v(0.4, -2.6), v(0.36, -1.1), v(0.385, -0.6), v(0.4, -0.3)];
            ring.push(shoulder + right(way(upper)) * 0.085 + way(upper) * 0.05);
            ring.push(elbow + right(bend) * 0.062);
            ring.push(at + right(fore) * 0.042);
            ring.extend(fingers.iter().map(|p| at + right(fore) * p[0] * 1.1 + fore * p[1] * 1.1));
            ring.push(at - right(fore) * 0.042);
            ring.push(elbow - right(bend) * 0.06);
            ring.push(shoulder - right(way(upper)) * 0.07 + way(upper) * 0.12);
            ring.extend([v(0.25, 0.055), v(0.14, 0.1)]);
            ring
        }
    }
}

/// A head from the right of its neck over the top to the left.
fn head(head: Head) -> Vec<Vec2> {
    // Its right half; the left one is the same.
    let half: &[[f32; 2]] = match head {
        Head::Short => &[[0.1, 0.2], [0.152, 0.27], [0.182, 0.36], [0.186, 0.46], [0.16, 0.57], [0.09, 0.645]],
        Head::Long => &[[0.232, 0.02], [0.24, 0.16], [0.222, 0.32], [0.208, 0.46], [0.172, 0.585], [0.095, 0.66]],
        Head::Bun => &[[0.1, 0.2], [0.152, 0.27], [0.182, 0.36], [0.182, 0.46], [0.155, 0.565], [0.075, 0.632], [0.062, 0.66], [0.096, 0.72], [0.07, 0.8]],
        Head::Cap => {
            // Its peak to one side.
            let all = [
                [0.1, 0.2],
                [0.152, 0.27],
                [0.18, 0.36],
                [0.19, 0.44],
                [0.335, 0.425],
                [0.352, 0.455],
                [0.205, 0.525],
                [0.16, 0.61],
                [0.075, 0.665],
                [-0.03, 0.67],
                [-0.125, 0.625],
                [-0.18, 0.53],
                [-0.188, 0.45],
                [-0.18, 0.36],
                [-0.152, 0.27],
                [-0.1, 0.2],
            ];
            return all.map(Vec2::from).into();
        }
        Head::Hood => &[[0.215, 0.13], [0.232, 0.3], [0.222, 0.46], [0.172, 0.61], [0.078, 0.7]],
        Head::Afro => &[[0.1, 0.2], [0.185, 0.225], [0.282, 0.33], [0.305, 0.48], [0.242, 0.64], [0.11, 0.735]],
        Head::Hat => &[[0.1, 0.2], [0.152, 0.27], [0.18, 0.36], [0.186, 0.42], [0.37, 0.468], [0.385, 0.498], [0.186, 0.512], [0.152, 0.655], [0.07, 0.69]],
    };
    let top = match head {
        Head::Bun => 0.828,
        Head::Hood => 0.72,
        Head::Afro => 0.755,
        Head::Hat => 0.665,
        _ => 0.67,
    };
    let mut ring: Vec<Vec2> = half.iter().map(|p| Vec2::from(*p)).collect();
    ring.push(Vec2::new(0.0, top));
    ring.extend(half.iter().rev().map(|p| Vec2::new(-p[0], p[1])));
    ring
}

/// The outline of one of them, anticlockwise, 0 at the shoulders.
fn outline((on_top, one, other): (Head, Arm, Arm)) -> Vec<Vec2> {
    let covered = matches!(on_top, Head::Long | Head::Hood);
    let half = |arm: Arm| {
        let mut ring = side(arm);
        if covered {
            ring.pop();
        }
        ring
    };
    let mut ring = half(one);
    ring.extend(head(on_top));
    ring.extend(half(other).into_iter().rev().map(|p| Vec2::new(-p.x, p.y)));
    ring
}

fn mirrored(ring: Vec<Vec2>) -> Vec<Vec2> {
    ring.into_iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect()
}

/// Somebody cut out of a thick soft sheet, without a front: nobody on the stage looks back.
fn body(ring: &[Vec2], fine: usize) -> Mesh {
    let points: Vec<[f32; 2]> = ring.iter().map(|p| p.to_array()).collect();
    let solid = Solid { depth: 0.12, bevel: 0.034, tolerance: 0.004 };
    let mut mesh = mesh::extrude(vec![smooth_ring(&points, fine)], solid).unwrap_or_else(mesh::cube);
    let away = |t: &[u32; 3]| t.iter().map(|&i| mesh.vertices[i as usize].normal[2] as i32).sum::<i32>() < -60;
    mesh.indices = mesh.indices.as_chunks::<3>().0.iter().filter(|t| !away(t)).flatten().copied().collect();
    mesh
}

impl Folk {
    pub fn new(engine: &mut Engine) -> Self {
        let all = PEOPLE.map(|who| {
            [false, true].map(|flip| {
                let mut ring = outline(who);
                if flip {
                    ring = mirrored(ring);
                }
                // How far the coarse one is off, less than half of it counted: they are dark.
                let cuts = [(body(&ring, 2), 0.0012), (body(&ring, 1), 0.0035)];
                engine.add_cuts(&cuts.iter().map(|(m, strays)| (m, *strays)).collect::<Vec<_>>())
            })
        });
        // What is held goes with whoever holds it: it is placed from the same middle.
        let mut held = |shape: &Mesh, wide: f32, high: f32, up: f32| {
            FISTS.map(|k| {
                let Up(upper, lower, _) = PEOPLE[k].1 else { unreachable!("a fist is in the air") };
                let (at, fore) = wrist(upper, lower);
                let at = at + fore * (0.07 + up);
                [1.0f32, -1.0].map(|s| {
                    let mut mesh = Mesh { vertices: shape.vertices.clone(), indices: shape.indices.clone() };
                    let turn = Quat::from_rotation_z(-lower.to_radians() * s);
                    for v in &mut mesh.vertices {
                        let p = turn * Vec3::new(v.pos[0] * wide, v.pos[1] * high, v.pos[2] * wide) + Vec3::new(at.x * s, at.y, 0.12);
                        v.pos = p.to_array();
                    }
                    engine.add(&mesh)
                })
            })
        };
        let sticks = held(&mesh::cylinder(10), 0.05, 0.44, 0.24);
        let phones = held(&mesh::quad(), 0.17, 0.31, 0.16);
        Self { all, sticks, phones }
    }

    pub fn has(&self, id: MeshId) -> bool {
        [&self.all[..], &self.sticks[..], &self.phones[..]].iter().any(|m| m.iter().flatten().any(|m| *m == id))
    }

    /// For tests: meshes that are only numbers.
    #[cfg(test)]
    pub fn numbered(from: u32) -> Self {
        let id = |k: usize| MeshId(from + k as u32);
        Self {
            all: std::array::from_fn(|k| [id(k * 2), id(k * 2 + 1)]),
            sticks: std::array::from_fn(|k| [id(40 + k * 2), id(41 + k * 2)]),
            phones: std::array::from_fn(|k| [id(50 + k * 2), id(51 + k * 2)]),
        }
    }
}

/// What kind of night it is.
#[derive(Clone, Copy, Debug)]
pub struct Night {
    heads: &'static [usize],
    /// How many have a hand in the air, make horns, hold a stick of light or a phone.
    hands: f32,
    horns: f32,
    sticks: f32,
    phones: f32,
    /// Jumping on every beat, or swaying together.
    jumps: bool,
    /// How long they take to sway there and back, in seconds.
    sway: f32,
    /// How much of the way there and back a stick makes in a beat, where they hold them up for a
    /// voice; 0 where they don't.
    beats: f32,
    /// One lot of them goes this way while the next goes that.
    answers: bool,
}

/// How much of the way there and back a stick makes in a beat of such a tempo: from side to side
/// in one beat, or in half of one where those are slow.
pub fn swings(tempo: f32) -> f32 {
    if tempo > 40.0 && tempo < 92.0 { 1.0 } else { 0.5 }
}

/// Whether nobody sings: then one lot of people answers the other.
pub fn answers(b: &Builder) -> bool {
    let on = b.film.scene_at(b.stations.first().map_or(0.0, |s| s.start) + 0.01);
    b.film.scenes.get(on).is_some_and(|s| s.role == Role::Break)
}

impl Night {
    pub fn of(b: &Builder) -> Self {
        use Genre as G;
        let lively = b.energy > 0.42;
        let (heads, hands, horns, sticks, phones): (&[usize], f32, f32, f32, f32) = match b.film.genre {
            Some(G::Metal | G::Punk | G::Rock) => (&[0, 1, 1, 3, 4, 1], 0.1, 0.3, 0.0, 0.03),
            Some(G::Emo) => (&[0, 1, 4, 3, 1], 0.2, 0.08, 0.0, 0.1),
            Some(G::Vocaloid | G::Kpop) => (&[0, 1, 2, 1, 3], 0.06, 0.0, 0.62, 0.04),
            Some(G::Trap | G::Boombap | G::Phonk) => (&[0, 3, 4, 5, 3, 1], 0.32, 0.0, 0.0, 0.12),
            Some(G::Club | G::Bass | G::Hyperpop | G::Disco) => (&[0, 1, 2, 4, 3, 5], 0.42, 0.0, 0.05, 0.05),
            Some(G::Folk) => (&[6, 0, 1, 6, 2], 0.12, 0.0, 0.0, 0.08),
            Some(G::Jazz | G::Soul | G::Score) => (&[0, 1, 5, 2, 0], 0.07, 0.0, 0.0, 0.08),
            _ => (&[0, 1, 2, 3, 5, 4], 0.2, 0.0, 0.0, 0.14),
        };
        // Nearly everybody has one for those who are only a voice.
        let (heads, hands, horns, sticks, phones): (&[usize], f32, f32, f32, f32) = if b.film.voices.is_empty() { (heads, hands, horns, sticks, phones) } else { (&[0, 1, 2, 1, 3], 0.03, 0.0, 0.86, 0.02) };
        let more = if lively { 1.15 } else { 0.7 };
        let tempo = b.film.music.tempo;
        let beat = if tempo > 40.0 { 60.0 / tempo } else { 0.55 };
        // Two beats there and two back, no faster than anybody sways.
        let mut sway = beat * 4.0;
        while sway < 2.2 {
            sway *= 2.0;
        }
        Self {
            heads,
            hands: hands * more,
            horns: horns * more,
            sticks,
            phones: if lively { phones } else { phones * 1.7 },
            jumps: lively,
            sway,
            beats: if b.film.voices.is_empty() { 0.0 } else { swings(tempo) },
            answers: answers(b),
        }
    }
}

/// Somebody in the crowd: who, which way round, and what is in their fist.
#[derive(Clone, Copy)]
struct Fan {
    who: usize,
    flip: usize,
    held: Option<Held>,
    act: [f32; 4],
    /// From their shoulders to the top of all that belongs to them.
    tall: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Stick,
    Phone,
}

fn somebody(b: &mut Builder, night: &Night) -> Fan {
    let r = b.rng.f();
    let mut edge = 0.0;
    let mut within = |share: f32| {
        edge += share;
        r < edge
    };
    let mut held = None;
    let mut one_of = |all: &[usize]| all[b.rng.below(all.len())];
    let who = if within(night.sticks) {
        held = Some(Held::Stick);
        one_of(&FISTS)
    } else if within(night.phones) {
        held = Some(Held::Phone);
        one_of(&FISTS)
    } else if within(night.horns) {
        one_of(&HORNS)
    } else if within(night.hands) {
        // Now and then a fist.
        one_of(&[HANDS[0], HANDS[1], HANDS[2], HANDS[3], FISTS[0], FISTS[1]])
    } else {
        one_of(night.heads).min(STILL - 1)
    };
    let up = who >= STILL;
    let act = if held == Some(Held::Stick) && night.beats > 0.0 {
        // All of them together: over to one side with this beat, to the other with the next.
        [Moves::Lean as u32 as f32, 0.5 + b.rng.range(-0.05, 0.05), b.rng.range(0.2, 0.32), night.beats]
    } else if night.jumps {
        [Moves::Hop as u32 as f32, b.rng.f() * 0.12, b.rng.range(0.08, 0.2) * if up { 1.35 } else { 1.0 }, 0.0]
    } else {
        // All the same way, nearly together.
        [Moves::Swing as u32 as f32, b.rng.range(-0.35, 0.35), b.rng.range(0.03, 0.055) * if up { 1.5 } else { 1.0 }, std::f32::consts::TAU / night.sway]
    };
    let reach = outline(PEOPLE[who]).iter().map(|p| p.y).fold(0.0, f32::max);
    let tall = reach + if held.is_some() { 0.38 } else { 0.0 } + if night.jumps { act[2] * 0.8 } else { 0.0 };
    Fan { who, flip: usize::from(b.rng.chance(0.5)), held, act, tall }
}

/// The colour of a stick at `x`: white, or that of whoever they are there for. Those of one of
/// two stand on her side, and the others among them in the middle.
fn held_up(b: &mut Builder, x: f32, half: f32) -> [f32; 3] {
    let (any, side) = (b.rng.f(), b.rng.f());
    match b.film.voices[..] {
        [] if any < 0.72 => b.tones.pop,
        [] => b.tones.pop2,
        _ if any < 0.3 => [0.9; 3],
        [a, c, ..] => if side < super::motion::smooth(super::motion::sat(x / half * 0.8 + 0.5)) { c } else { a }.colors()[0],
        [a] => a.colors()[0],
    }
}

/// `fan` with their shoulders at `at`, looking the way of −z turned by `turn`; `off` is how far
/// from the middle of the stage that is, of `half` the way there is.
#[allow(clippy::too_many_arguments)]
fn stand(b: &mut Builder, fan: &Fan, at: Vec3, turn: Quat, size: f32, off: f32, half: f32) {
    let folk = b.kit.folk;
    let t = b.tones;
    let how = How { clear: false, casts: false, mirrored: false };
    let size = Vec3::new(size, size, size * 0.3);
    let worn = mul(mix([0.012, 0.011, 0.014], t.air, 0.012), b.rng.range(0.6, 1.5));
    b.solid(folk.all[fan.who][fan.flip], how, at, turn, size, worn, worn, Stuff::Matte, 0.0).act = fan.act;
    let Some(held) = fan.held else { return };
    let (mesh, c, white, glow) = match held {
        Held::Stick => (&folk.sticks, held_up(b, off, half), if b.film.voices.is_empty() { 0.55 } else { 0.3 }, 2.2),
        // Held up to film it.
        Held::Phone => (&folk.phones, mix([0.75, 0.86, 1.0], t.pop2, 0.2), 0.0, b.rng.range(0.9, 1.5)),
    };
    let lit = held == Held::Stick && !b.film.voices.is_empty();
    let body = b.put(mesh[fan.who - FISTS[0]][fan.flip], how, at, turn, size);
    body.color = four(c, 1.0);
    body.side = four(c, 0.0);
    body.mat = [Stuff::Glow as u32 as f32, 0.0, white, glow];
    body.act = fan.act;
    if lit {
        body.on(Group::Crowd);
    }
}

/// Three rows of people with sticks of light in `colors`, seen from behind along the lower edge of
/// what `camera` sees, for a take from `on` to `off`: as if it was filmed from among them. Nobody
/// has an arm up right before `keep`, across the picture.
#[allow(clippy::too_many_arguments)]
pub fn before(kit: &Kit, camera: &Camera, aspect: f32, far: f32, keep: &[f32], colors: [[f32; 3]; 2], beat: f32, on: f32, off: f32, seed: u32) -> Vec<Prop> {
    let folk = kit.folk;
    let how = How { clear: false, casts: false, mirrored: false };
    let [r, u, f] = camera.axes();
    let mut out = Vec::new();
    // Two beats there and two back, no faster than anybody sways.
    let mut sway = beat * 4.0;
    while sway < 2.2 {
        sway *= 2.0;
    }
    for (row, (near, high)) in [(0.82f32, -0.7f32), (0.71, -0.79), (0.6, -0.9)].into_iter().enumerate() {
        let k = far * near * camera.spread;
        let n = (k * aspect * 2.2 / 0.92).ceil().min(14.0) as i32;
        for j in 0..n {
            let id = (row as u32 * 40 + j as u32) * 7;
            let any = |i: u32| rand(seed, id + i);
            let x = ((j as f32 + 0.5 + (any(0) - 0.5) * 0.5) / n as f32 * 2.0 - 1.0) * 1.1;
            let size = lerp(0.92, 1.08, any(1));
            let clear = keep.iter().all(|at| (x - at).abs() > 0.62 / (k * aspect) + 0.1);
            let who = if clear && any(2) < 0.8 { FISTS[(any(3) * 2.0) as usize % 2] } else { [0, 1, 2, 1, 3][(any(3) * 5.0) as usize % 5] };
            let flip = usize::from(any(4) > 0.5);
            let at = camera.eye + f * (far * near) + r * (x * k * aspect) + u * ((high + (any(5) - 0.5) * 0.06) * k) - Vec3::Y * HEAD * size;
            let place = Mat4::from_scale_rotation_translation(Vec3::new(size, size, size * 0.3), Quat::from_rotation_y(camera.yaw + (any(6) - 0.5) * 0.3), at);
            let up = who >= STILL;
            let act = [Moves::Swing as u32 as f32, (x + any(1) * 0.4) * 0.5, if up { 0.085 } else { 0.035 }, std::f32::consts::TAU / sway];
            let mut put = |mesh, color: [f32; 3], mat| {
                let mut body = Body::new(Mat4::IDENTITY);
                body.color = four(color, 1.0);
                body.side = four(color, 0.0);
                body.mat = mat;
                body.act = act;
                out.push(Prop { mesh, how, body, place, on, off, come: Come::Light, go: Go::Cut, from: Vec3::ZERO, seed: 0 });
            };
            put(folk.all[who][flip], [0.006, 0.006, 0.009], [Stuff::Matte as u32 as f32, 0.0, 0.0, 0.0]);
            if up {
                put(folk.sticks[who - FISTS[0]][flip], colors[usize::from(any(2) > 0.62)], [Stuff::Glow as u32 as f32, 0.0, 0.5, 2.0]);
            }
        }
    }
    out
}

/// What the camera sees at one moment: where words stand in the picture and how far off each
/// is, and how far off the line is as a whole, from its nearest end to its farthest.
struct View {
    camera: Camera,
    words: Vec<([f32; 4], f32)>,
    far: [f32; 2],
}

impl View {
    /// How far up `top`, a point `wide` across, has to come down to be clear of every word.
    fn over(&self, top: Vec3, wide: f32, aspect: f32) -> Option<f32> {
        let (x, y, z) = self.camera.project(top, aspect);
        let one = 1.0 / (z.max(0.1) * self.camera.spread);
        let half = wide * 0.5 * one / aspect;
        // Not where the camera itself is.
        let from = top - self.camera.eye;
        if from.x.hypot(from.z) < 1.5 && from.y > -0.5 {
            return None;
        }
        if z < 0.4 || z > self.far[1] || x + half < -1.05 || x - half > 1.05 {
            return Some(0.0);
        }
        // Not right before the lens.
        if z < 1.6 {
            return None;
        }
        // Over the feet of large letters at most.
        let behind = self.words.iter().filter(|(w, far)| *far > z && w[0] - 0.02 < x + half && w[2] + 0.02 > x - half);
        let most = behind.map(|(w, _)| w[1] + ((w[3] - w[1]) * 0.16 - 0.03).min(0.05)).fold(-0.36, f32::min);
        Some(((y - most) / one).max(0.0) / self.camera.pitch.cos())
    }
}

/// The people before the lines: along the lower edge of the picture wherever the camera stands.
/// Before a stage that ends at `edge` they also stand in rows `half` to either side of `x0`,
/// for when it sees all of the place. Nobody hides a word.
pub fn crowd(b: &mut Builder, stage: Option<(f32, f32, f32)>) {
    let edge = stage.map_or(f32::MIN, |s| s.2);
    let (middle, half) = stage.map_or((0.0, 14.0), |s| (s.0, s.1));
    let night = Night::of(b);
    let aspect = b.aspect;
    let stations = b.stations;
    let mut views: Vec<View> = Vec::new();
    let mut middles: Vec<usize> = Vec::new();
    // A line on a ground of its own is not in this place.
    for s in stations.iter().filter(|s| s.apart.is_none()) {
        let plain = s.levels.is_empty() && !s.table;
        // Through the line, and while each of its words is sung.
        let sung = s.words().flat_map(|p| [p.sung + 0.1, p.sung + 0.3, p.sung + 0.5]);
        let mut times: Vec<f32> = (0..5).map(|i| lerp(s.start + 0.05, s.end - 0.05, i as f32 / 4.0)).chain(sung).collect();
        times.sort_by(f32::total_cmp);
        times.dedup_by(|b, a| *b - *a < 0.08);
        middles.push(views.len() + times.len() / 2);
        for t in times {
            let camera = s.pose(t, aspect).camera();
            let depths = || s.points.iter().map(|p| camera.project(*p, aspect).2);
            let far = if s.points.is_empty() { [12.0; 2] } else { [depths().fold(f32::MAX, f32::min), depths().fold(f32::MIN, f32::max)] };
            let mut words: Vec<([f32; 4], f32)> = if plain {
                let there = |p: &&Piece| p.on < t + 0.4 && s.until(p) > t - 0.3;
                s.pieces.iter().filter(there).filter_map(|p| Some((p.seen(&camera, aspect)?, camera.project(p.middle(), aspect).2))).collect()
            } else {
                vec![([-1.0, -0.7, 1.0, 1.0], f32::MAX)]
            };
            // Whoever sings is seen from the knees up.
            words.extend(s.places.iter().filter(|p| p.gone(t).is_some()).filter_map(|p| {
                let now = p.stands(t);
                let foot = now.over(p.mid);
                let (x, knee, far) = camera.project(foot + Vec3::Y * 0.42 * now.size, aspect);
                let top = camera.project(foot + Vec3::Y * 1.7 * now.size, aspect).1;
                let half = 0.3 * now.size / (far.max(0.3) * camera.spread * aspect);
                (far > 0.3).then_some(([x - half, knee, x + half, top], far))
            }));
            views.push(View { camera, words, far });
        }
    }
    let mut taken: Vec<Vec3> = Vec::new();
    // At `at`, with the top of the head as high as that, or lower where that is in the way.
    let mut enter = |b: &mut Builder, at: Vec3, yaw: f32, own: Option<&View>, night: &Night| {
        if taken.iter().any(|p| (p.x - at.x).abs() < 0.5 && (p.z - at.z).abs() < 0.55) {
            return true;
        }
        let fan = somebody(b, night);
        let size = b.rng.range(0.92, 1.1);
        let top = at + Vec3::Y * (fan.tall - HEAD) * size;
        let wide = if fan.who >= STILL { 1.25 } else { 0.5 } * size;
        let mut down = 0.0f32;
        for view in &views {
            let Some(d) = view.over(top, wide, aspect) else { return false };
            let shoulders = at - Vec3::Y * (HEAD - 0.06) * size;
            down = down.max(d).max(view.over(shoulders, 1.06 * size, aspect).unwrap_or(0.0));
        }
        // Too low to be seen.
        let shown = own.is_none_or(|v| v.camera.project(top - Vec3::Y * down, aspect).1 > -0.96);
        if down > 1.5 || !shown {
            return false;
        }
        taken.push(at);
        let turn = Quat::from_rotation_y(yaw + b.rng.range(-0.2, 0.2));
        let mut fan = fan;
        if night.answers && fan.act[0] == Moves::Lean as u32 as f32 && ((at.x - middle) / 3.4).floor() as i32 % 2 == 0 {
            fan.act[1] += 1.0;
        }
        stand(b, &fan, at - Vec3::Y * (HEAD * size + down), turn, size, at.x - middle, half);
        true
    };
    // Where there is no room for an arm in the air there may be for a head.
    let still = Night { hands: 0.0, horns: 0.0, sticks: 0.0, phones: 0.0, ..night };
    for (s, at) in stations.iter().filter(|s| s.apart.is_none()).zip(middles) {
        // Its looks have next to nothing in common.
        if !s.levels.is_empty() || s.points.is_empty() || s.staging == super::staging::Staging::Solo {
            continue;
        }
        let view = &views[at];
        let [r, u, f] = view.camera.axes();
        // The farther ones a little higher in the picture than those before them.
        for (near, high) in [(0.84, -0.71), (0.68, -0.76), (0.54, -0.82), (0.41, -0.9)] {
            let d = view.far[0] * near;
            let k = d * view.camera.spread;
            let n = (k * aspect * 2.3 / 0.84).ceil().min(24.0) as i32;
            for j in 0..n {
                let x = ((j as f32 + 0.5 + b.rng.range(-0.3, 0.3)) / n as f32 * 2.0 - 1.0) * 1.15;
                let y = high + b.rng.range(-0.05, 0.04);
                let at = view.camera.eye + f * d + r * (x * k * aspect) + u * (y * k);
                if at.z > edge + 0.4 && !enter(b, at, view.camera.yaw, Some(view), &night) {
                    enter(b, at, view.camera.yaw, Some(view), &still);
                }
            }
        }
    }
    let Some((x0, half, _)) = stage else { return };
    for row in 0..6 {
        let n = (half * 2.2 / 0.95) as i32;
        for k in 0..n {
            let x = x0 + (k as f32 + 0.5 - n as f32 * 0.5) * 0.95 + b.rng.range(-0.22, 0.22);
            let at = Vec3::new(x, 0.55 + b.rng.range(-0.2, 0.12) - row as f32 * 0.05, edge + 0.9 + row as f32 * 1.25 + b.rng.range(-0.25, 0.25));
            enter(b, at, 0.0, None, &night);
        }
    }
}
