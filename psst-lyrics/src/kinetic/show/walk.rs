//! Where the lines of an act stand in its world, and the way the camera takes from one to the
//! next: along, up, down, through, round. Never the same way twice running.

use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

use glam::{Mat4, Quat, Vec3};

use super::{
    cast::{Part, World},
    motion::lerp,
    staging::Staging,
    station::{between, flown, Go, Station, Travel},
};
use crate::kinetic::director::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Right,
    Left,
    Up,
    Down,
    /// Past the old line to one standing beyond it.
    Through,
    /// The camera turns where it is.
    TurnLeft,
    TurnRight,
    /// The new line takes the old one's place.
    Here,
}

/// Room that has to stay clear: from a point and its reach to another and its reach.
pub type Keep = (Vec3, f32, Vec3, f32);

/// A line's size in its own frame, and what the camera does there.
struct Extent {
    lo: Vec3,
    hi: Vec3,
    /// The camera and what it looks at, now and then over the line.
    seen: Vec<(Vec3, Vec3)>,
}

impl Extent {
    fn of(st: &Station, aspect: f32) -> Self {
        let mut lo = Vec3::MAX;
        let mut hi = Vec3::MIN;
        for p in st.points.iter().copied().chain(st.pieces.iter().flat_map(|p| p.corners())) {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        if lo.x > hi.x {
            (lo, hi) = (Vec3::ZERO, Vec3::ONE);
        }
        // Whoever sings it stands beside it.
        if let Some(share) = st.share.filter(|s| !s.behind) {
            let [l, _, r, _] = share.words;
            let whole = (hi.x - lo.x) / (r - l).max(0.2);
            lo.x -= (l + 0.98) * whole;
            hi.x += (0.98 - r) * whole;
        }
        let len = (st.end - st.start).max(0.3);
        let mut times: Vec<f32> = (0..=4).map(|k| st.start + len * k as f32 / 4.0).collect();
        times.extend(st.looks.iter().map(|l| l.at + l.dur));
        times.push(st.end + 0.35);
        times.sort_by(f32::total_cmp);
        let seen = times
            .iter()
            .map(|&t| {
                let pose = st.pose(t, aspect);
                (pose.camera().eye, pose.focus)
            })
            .collect();
        Self { lo, hi, seen }
    }
}

/// The ways a world has room for.
fn moves(world: World) -> &'static [(Move, f32)] {
    use Move::*;
    match world {
        World::Studio | World::Water => &[
            (Right, 1.0),
            (Left, 1.0),
            (Up, 0.7),
            (Down, 0.9),
            (Through, 1.3),
            (TurnLeft, 1.0),
            (TurnRight, 1.0),
            (Here, 0.7),
        ],
        World::Sky => &[
            (Right, 0.8),
            (Left, 0.8),
            (Up, 1.2),
            (Down, 1.2),
            (Through, 1.5),
            (TurnLeft, 0.8),
            (TurnRight, 0.8),
            (Here, 0.5),
        ],
        World::Blocks => &[
            (Right, 1.0),
            (Left, 1.0),
            (Up, 0.5),
            (Down, 0.6),
            (Through, 1.2),
            (TurnLeft, 1.0),
            (TurnRight, 1.0),
            (Here, 0.7),
        ],
        World::City => &[(Through, 3.0), (Up, 0.9), (Down, 1.4), (Here, 1.0)],
        World::Road => &[(Through, 3.0), (Up, 0.7), (Down, 1.2), (Here, 0.9), (Right, 0.5), (Left, 0.5)],
        World::Tunnel => &[(Through, 3.0), (Here, 1.0)],
        World::Rave | World::Passage => &[(Through, 3.0), (Down, 1.0), (Here, 1.2)],
        World::Roll => &[(Through, 2.6), (Up, 0.5), (Down, 1.2), (Here, 1.0), (Right, 0.6), (Left, 0.6)],
        World::OnAir => &[(Through, 2.0), (Here, 1.4), (Down, 1.0), (Right, 0.5), (Left, 0.5)],
        World::Pads => &[(Through, 1.6), (Here, 1.0), (Down, 0.8), (Right, 1.0), (Left, 1.0)],
        World::Nave => &[(Through, 3.0), (Up, 0.6), (Down, 1.4), (Here, 0.9)],
        World::Room | World::Den | World::Parlour => &[(TurnLeft, 1.6), (TurnRight, 1.6), (Here, 0.8), (Right, 0.5), (Left, 0.5)],
        World::Stage | World::Showtime | World::Arena => &[(Here, 1.2), (Right, 1.0), (Left, 1.0), (Up, 0.3), (Down, 1.4)],
        World::Screens | World::Office => &[(Right, 1.2), (Left, 1.2), (Here, 1.2), (Up, 0.6), (Down, 1.4)],
        World::Wall => &[(Right, 1.0), (Left, 1.0), (Up, 1.0), (Down, 1.0)],
    }
}

/// How far from its middle a world lets lines stand: across, up, and along.
fn bounds(world: World) -> (f32, f32, f32) {
    match world {
        World::Studio | World::Water => (60.0, 8.0, 90.0),
        World::Sky => (60.0, 40.0, 120.0),
        World::Blocks => (50.0, 7.0, 60.0),
        World::City => (4.5, 8.0, f32::MAX),
        World::Tunnel => (3.0, 1.5, f32::MAX),
        World::Rave => (3.5, 3.0, f32::MAX),
        World::Road => (5.0, 5.0, f32::MAX),
        World::Nave => (3.0, 4.5, f32::MAX),
        World::Room | World::Den => (11.0, 1.5, 11.0),
        World::Parlour => (8.0, 1.5, 8.0),
        // On its boards and near the front, with the crowd before them.
        World::Stage => (13.0, 0.7, 0.5),
        // What the stage is built round stays behind whoever sings.
        World::Arena => (4.5, 0.7, 0.5),
        World::Roll => (6.0, 4.0, f32::MAX),
        World::OnAir => (4.0, 2.0, f32::MAX),
        World::Pads => (12.0, 3.0, f32::MAX),
        World::Screens => (40.0, 3.0, 3.0),
        // Never far from the band.
        World::Showtime => (5.5, 0.9, 0.5),
        World::Passage => (2.4, 2.4, f32::MAX),
        World::Office => (9.0, 2.0, 2.0),
        World::Wall => (80.0, 40.0, 0.1),
    }
}

/// Puts every line of an act in its place and says which room has to stay clear for them and
/// for the camera.
pub fn walk(world: World, stations: &mut [Station], parts: &[Part], aspect: f32, energy: f32, rng: &mut Rng) -> Vec<Keep> {
    let extents: Vec<Extent> = stations.iter().map(|s| Extent::of(s, aspect)).collect();
    let (wide, high, long) = bounds(world);
    let level = match world {
        World::Tunnel => 1.2,
        World::Blocks => 0.6,
        World::Stage | World::Showtime => 0.3,
        // On the notes, on the pads.
        World::Roll | World::Pads => 0.16,
        World::Sky | World::Wall => 0.0,
        _ => 0.02,
    };
    // What floats has no ground to keep to.
    let floats = matches!(world, World::Sky | World::Wall);
    let straight = matches!(world, World::Wall | World::Stage | World::Screens | World::Tunnel | World::Nave | World::City | World::Rave | World::Road | World::Showtime | World::Passage | World::Office | World::Arena | World::Roll | World::OnAir | World::Pads);
    let mut out: Vec<Keep> = Vec::new();
    let mut placed: Vec<(Vec3, f32)> = Vec::new();
    // Where whoever sings has stood already.
    let mut homes: HashMap<u16, (Vec3, f32)> = HashMap::new();
    let mut last: [Option<Move>; 2] = [None; 2];
    for i in 0..stations.len() {
        let next = &extents[i];
        // Long lines run down a street rather than across it.
        let along = matches!(world, World::City) && next.hi.x - next.lo.x > 15.0;
        let own_turn = if along { std::f32::consts::FRAC_PI_2 } else { 0.0 };
        let home = parts[i].home;
        let known = homes.get(&home).copied().filter(|_| home != 0);
        let (base, yaw, way) = if let Some((at, turn)) = known {
            (at, turn, Move::Here)
        } else if i == 0 {
            (Vec3::Y * level, own_turn, Move::Here)
        } else {
            let (from, turn) = placed[i - 1];
            // A street line is left the way it faces before it was turned.
            let turn = if straight { 0.0 } else { turn };
            let old = &extents[i - 1];
            let was_along = matches!(world, World::City) && old.hi.x - old.lo.x > 15.0;
            let (old_lo, old_hi) = if was_along {
                (Vec3::new(old.lo.z, old.lo.y, -old.hi.x), Vec3::new(old.hi.z, old.hi.y, -old.lo.x))
            } else {
                (old.lo, old.hi)
            };
            let (new_lo, new_hi) = if along {
                (Vec3::new(next.lo.z, next.lo.y, -next.hi.x), Vec3::new(next.hi.z, next.hi.y, -next.lo.x))
            } else {
                (next.lo, next.hi)
            };
            let facing = Quat::from_rotation_y(turn);
            // How far in front of the new line its camera stands, at most.
            let own = Quat::from_rotation_y(own_turn);
            let back = next.seen.iter().map(|(eye, _)| (own * *eye).z).fold(0.0f32, f32::max);
            let left_eye = {
                let m = Mat4::from_rotation_translation(Quat::from_rotation_y(placed[i - 1].1), from);
                m.transform_point3(old.seen.last().map_or(Vec3::Z * 8.0, |s| s.0))
            };
            let mut best: Option<(f32, Vec3, f32, Move)> = None;
            for _ in 0..28 {
                let weights: Vec<(Move, f32)> = moves(world)
                    .iter()
                    .map(|&(m, w)| {
                        // Whoever sings stands on the ground, and not where they stood before.
                        let w = if home != 0 && !matches!(m, Move::Right | Move::Left | Move::Through) { 0.0 } else { w };
                        let w = if last[0] == Some(m) { w * 0.12 } else if last[1] == Some(m) { w * 0.4 } else { w };
                        // On a cut anything goes, but not standing in the same place.
                        (m, if parts[i].cut && m == Move::Here { w * 0.4 } else { w })
                    })
                    .collect();
                let way = rng.weighted(&weights);
                let gap = rng.range(1.2, 3.2);
                let slant = |rng: &mut Rng, much: f32| if straight { 0.0 } else { rng.range(-much, much) };
                let (at, yaw) = match way {
                    Move::Right => (
                        from + facing * Vec3::new(old_hi.x + gap - new_lo.x, slant(rng, 1.0), slant(rng, 2.0)),
                        turn + slant(rng, 0.3),
                    ),
                    Move::Left => (
                        from + facing * Vec3::new(old_lo.x - gap - new_hi.x, slant(rng, 1.0), slant(rng, 2.0)),
                        turn + slant(rng, 0.3),
                    ),
                    Move::Up => (
                        from + facing * Vec3::new(rng.range(-1.6, 1.6), old_hi.y + gap * 0.6 - new_lo.y, slant(rng, 1.5)),
                        turn + slant(rng, 0.25),
                    ),
                    Move::Down => (
                        from + facing * Vec3::new(rng.range(-1.6, 1.6), old_lo.y - gap * 0.6 - new_hi.y, slant(rng, 1.5)),
                        turn + slant(rng, 0.25),
                    ),
                    Move::Through => {
                        let across = rng.range(-0.35, 0.35) * (new_hi.x - new_lo.x).min(9.0);
                        let turned = if straight { rng.range(-0.16, 0.16) } else { rng.range(-0.4, 0.4) };
                        (
                            from + facing * Vec3::new(across, 0.0, old_lo.z - gap - back),
                            turn + if along { 0.0 } else { turned },
                        )
                    }
                    Move::TurnLeft | Move::TurnRight => {
                        let s = if way == Move::TurnLeft { 1.0 } else { -1.0 };
                        let yaw = turn + s * rng.range(0.95, 1.9);
                        let eye = next.seen.first().map_or(Vec3::Z * 8.0, |s| s.0);
                        (left_eye - Quat::from_rotation_y(yaw) * eye, yaw)
                    }
                    Move::Here => (from, turn + slant(rng, 0.45)),
                };
                let (mut at, mut yaw) = (at, yaw);
                if world == World::Water {
                    // The sun is the one light there: nothing is played with the back to it, and
                    // the place by itself is seen against it.
                    let sun = placed[0].1;
                    let off = (yaw - sun + PI).rem_euclid(TAU) - PI;
                    yaw = sun + if stations[i].staging == Staging::Vista { off.clamp(-0.12, 0.12) } else { off.clamp(-0.85, 0.85) };
                    if matches!(way, Move::TurnLeft | Move::TurnRight) {
                        let eye = next.seen.first().map_or(Vec3::Z * 8.0, |s| s.0);
                        at = left_eye - Quat::from_rotation_y(yaw) * eye;
                    }
                }
                if !floats {
                    // Down on the ground, or somewhere above it; never in it.
                    if way == Move::Down || !matches!(way, Move::Up | Move::Here) {
                        at.y = if matches!(way, Move::Down) { at.y.max(level) } else { level + slant(rng, 0.0) };
                    }
                    at.y = at.y.max(level - new_lo.y.min(0.0));
                }
                let mut far = 0.0;
                if at.x.abs() > wide || at.y > high || at.y < -high || at.z.abs() > long {
                    if matches!(world, World::City | World::Tunnel | World::Nave | World::Stage | World::Room | World::Rave | World::Den | World::Road | World::Arena | World::Roll | World::OnAir | World::Pads) || world.haunted() {
                        at.x = at.x.clamp(-wide, wide);
                        at.y = at.y.min(high);
                        if long < f32::MAX {
                            at.z = at.z.clamp(-long, long);
                        }
                        far = 0.6;
                    } else {
                        far = 3.0;
                    }
                }
                let yaw = yaw + own_turn;
                // How much the lines before get in its way, and it in theirs.
                let m = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), at);
                let mut trouble = far;
                if way != Move::Here {
                    for (j, old) in stations[..i].iter().enumerate().skip(i.saturating_sub(3)) {
                        for p in &old.pieces {
                            // The stations before have been put in place already.
                            let ball = (p.middle(), p.radius() * 0.8);
                            for (eye, focus) in &next.seen {
                                let (a, b) = (m.transform_point3(*eye), m.transform_point3(*focus));
                                trouble += overlap(ball, a, b) * if j + 1 == i { 1.0 } else { 0.4 };
                            }
                        }
                    }
                }
                if best.as_ref().is_none_or(|(t, ..)| trouble < *t) {
                    best = Some((trouble, at, yaw, way));
                }
                if trouble < 0.05 {
                    break;
                }
            }
            let (_, at, yaw, way) = best.unwrap_or((0.0, from, turn, Move::Here));
            (at, yaw, way)
        };
        let st = &mut stations[i];
        st.ground = if floats { -1e4 } else { 0.0 };
        st.stand(base, yaw);
        placed.push((base, yaw));
        homes.insert(home, (base, yaw));
        if i > 0 {
            last = [Some(way), last[0]];
        }
        let calm = 1.0 - energy;
        // There as the first word is; not off before the last one could be read.
        let free = if i > 0 { stations[i - 1].read() } else { 0.0 };
        let st = &mut stations[i];
        st.travel = if i == 0 || parts[i].cut {
            Travel::Cut
        } else {
            let want = match way {
                Move::Here => lerp(0.34, 0.6, calm),
                Move::Through => lerp(0.55, 1.05, calm),
                Move::TurnLeft | Move::TurnRight => lerp(0.46, 0.95, calm),
                _ => lerp(0.42, 0.9, calm),
            };
            let there = (st.first() + 0.05).max(st.start);
            let from = (there - want).max(free).min(there - 0.28);
            let hump = match way {
                Move::Through | Move::Here | Move::TurnLeft | Move::TurnRight => 0.0,
                _ => rng.range(0.02, 0.22),
            };
            // Once in a while it goes over on its way.
            let over = match (world, way) {
                (World::Tunnel, Move::Through) => 0.34,
                (World::Rave, Move::Through) => 0.2,
                (World::City | World::Nave | World::Studio | World::Water | World::Sky | World::Blocks | World::Road | World::Roll | World::Pads, Move::Through) => 0.13,
                _ => 0.0,
            } * energy;
            let rolls = if there - from > 0.42 && rng.chance(over) { if rng.chance(0.5) { 1.0 } else { -1.0 } } else { 0.0 };
            Travel::Fly { from, dur: there - from, hump, rolls }
        };
        if i > 0 {
            let (before, rest) = stations.split_at_mut(i);
            let next = &rest[0];
            for (back, old) in before.iter_mut().rev().take(2).enumerate() {
                if way == Move::Here && back == 0 || in_the_way(old, next, aspect) {
                    // Out of the way of what comes: hard songs blow it apart, soft ones let
                    // it go.
                    let go = if parts[i].cut {
                        Go::Cut
                    } else if old.home {
                        // Nothing flies about between the camera and whoever sings.
                        if rng.chance(0.6) { Go::Fold } else { Go::Dust }
                    } else if energy > 0.5 {
                        rng.weighted(&[(Go::Blast, 1.0), (Go::Drop, 1.1), (Go::Fold, 0.8)])
                    } else {
                        rng.weighted(&[(Go::Dust, 1.4), (Go::Fold, 0.7), (Go::Drop, 0.4)])
                    };
                    clear_out(old, next.travel.sets_off(next.start), go);
                }
            }
        }
    }
    // The room it all takes: every look, every flight, every word.
    for (i, st) in stations.iter().enumerate() {
        let m = Mat4::from_rotation_translation(Quat::from_rotation_y(placed[i].1), placed[i].0);
        for (eye, focus) in &extents[i].seen {
            out.push((m.transform_point3(*eye), 1.3, m.transform_point3(*focus), 1.5));
        }
        for p in &st.pieces {
            let r = p.radius() * 0.75 + 0.4;
            out.push((p.middle(), r, p.middle() + p.trail.1 * p.trail.0 as f32, r));
        }
        for p in st.props.iter().filter(|p| !p.how.clear) {
            let (s, _, at) = p.place.to_scale_rotation_translation();
            let r = s.length() * 0.42;
            out.push((at, r, at, r));
        }
        if let (Travel::Fly { from, dur, hump, .. }, true) = (st.travel, i > 0) {
            let mut was: Option<Vec3> = None;
            for k in 0..=6 {
                let t = from + k as f32 / 6.0 * dur;
                let pose = between(&stations[i - 1].pose(t, aspect), &st.pose(t, aspect), flown(t, from, dur), hump, 0.0);
                let eye = pose.camera().eye;
                if let Some(was) = was {
                    out.push((was, 1.1, eye, 1.1));
                }
                was = Some(eye);
            }
        }
    }
    out
}

/// Everything of a line gone from `off` on.
fn clear_out(old: &mut Station, off: f32, go: Go) {
    // Letters on dice go with them.
    let go = if old.staging == Staging::Spell { Go::Tumble } else { go };
    for p in &mut old.pieces {
        if p.off > off {
            p.off = off.max(p.on + 0.25);
            p.go = go;
        }
    }
    for p in &mut old.props {
        if p.off > off {
            p.off = off;
            p.go = if go == Go::Blast { Go::Drop } else { go };
        }
    }
}

/// Whether what is left of `old` would stand before or behind the words of `next` in the
/// picture.
fn in_the_way(old: &Station, next: &Station, aspect: f32) -> bool {
    let len = next.end - next.start;
    let mut times: Vec<f32> = [0.2, 0.55, 0.95].iter().map(|k| next.start + len * k).collect();
    times.extend(next.looks.iter().filter(|l| l.cut).map(|l| l.at + 0.02));
    times.into_iter().any(|t| {
        let camera = next.pose(t, aspect).camera();
        let own: Vec<[f32; 4]> = next.pieces.iter().filter_map(|p| p.seen(&camera, aspect)).collect();
        let over = |b: Option<[f32; 4]>, middle: Vec3| match b {
            Some(b) => own.iter().any(|o| b[0] < o[2] + 0.06 && b[2] > o[0] - 0.06 && b[1] < o[3] + 0.08 && b[3] > o[1] - 0.08),
            // Partly behind the lens: close enough to fill the picture.
            None => camera.project(middle, aspect).2 > 0.0,
        };
        old.pieces.iter().any(|p| over(p.seen(&camera, aspect), p.middle())) || old.props.iter().filter(|p| !p.how.clear).any(|p| over(p.seen(&camera, aspect), p.middle()))
    })
}

/// How far a ball reaches into the way from the camera at `a` to what it looks at, `b`: 0 when
/// it is clear of it.
fn overlap(ball: (Vec3, f32), a: Vec3, b: Vec3) -> f32 {
    let d = b - a;
    let k = (ball.0 - a).dot(d) / d.length_squared().max(1e-4);
    if !(-0.15..=1.1).contains(&k) {
        return 0.0;
    }
    let near = a + d * k.clamp(0.0, 1.0);
    let room = 0.6 + 2.6 * k.clamp(0.0, 1.0) + ball.1;
    ((room - ball.0.distance(near)) / room).max(0.0)
}
