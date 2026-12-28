//! How deep somebody's arms are in the rest of them: what tells whether one dance can go over
//! into another without a hand passing through a leg on the way.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use glam::Vec3;

use super::{
    bones::{finger, Skeleton, Whole, ARM, CHEST, CORE, FOOT, FORE, HAND, HEAD, HIPS, SHIN, SPINE, THIGH},
    dance::{Dancer, Over},
    moves::OVER,
};
use crate::kinetic::show::motion::smooth;

/// A part of the trunk as a column: the bone it goes with, from where to where it reaches up
/// from there, how wide it is to the side and to the front, and how far before the bone its
/// middle is, all in metres.
struct Column {
    bone: u8,
    up: [f32; 2],
    half: [f32; 2],
    fore: f32,
}

const TRUNK: [Column; 3] = [
    Column { bone: HIPS, up: [-0.1, 0.07], half: [0.138, 0.095], fore: -0.004 },
    Column { bone: SPINE, up: [0.0, 0.14], half: [0.093, 0.082], fore: 0.012 },
    Column { bone: CHEST, up: [0.0, 0.16], half: [0.096, 0.088], fore: 0.018 },
];

/// The head, from its joint: where its middle is, and how big it is.
const SKULL: (Vec3, f32) = (Vec3::new(0.0, 0.11, 0.0), 0.118);
/// How thick the legs are from the hip to the knee and from there to the foot, and the arms.
const LEGS: [[f32; 2]; 2] = [[0.082, 0.056], [0.056, 0.04]];
const ARMS: [f32; 2] = [0.034, 0.026];
/// How deep an arm may seem to be in something, with all of these as rough as they are, and how
/// near to the middle of a strand of hair.
const DEEP: f32 = 0.012;
const NEAR: f32 = 0.02;
/// How near one leg may be to the other, both from the middle, and how fast anything may go, in
/// metres a second: no faster than in the dances themselves.
const APART: f32 = 0.085;
const FAST: f32 = 7.0;

/// How deep a ball of `r` round `p` is in a limb from `a` to `b` that is so thick at both ends.
fn limb(p: Vec3, r: f32, a: Vec3, b: Vec3, thick: [f32; 2]) -> f32 {
    let d = b - a;
    let k = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
    thick[0] + (thick[1] - thick[0]) * k + r - p.distance(a + d * k)
}

/// The two forearms with their hands, as balls: where, and how big.
fn hands(whole: &Whole, side: usize) -> [(Vec3, f32); 7] {
    let at = |bone: u8| whole.at[bone as usize];
    let (elbow, wrist) = (at(FORE + side as u8), at(HAND + side as u8));
    let [knuckle, tip] = [0, 2].map(|joint| at(finger(side, 2, joint)));
    [
        (elbow.lerp(wrist, 0.3), 0.027),
        (elbow.lerp(wrist, 0.55), 0.025),
        (elbow.lerp(wrist, 0.78), 0.023),
        (wrist, 0.021),
        (wrist.lerp(knuckle, 0.5), 0.018),
        (knuckle, 0.016),
        (tip, 0.01),
    ]
}

/// How deep they are in the trunk, the head, the legs and each other.
fn sunk(whole: &Whole) -> [f32; 4] {
    let at = |bone: u8| whole.at[bone as usize];
    let mut deep = [f32::MIN; 4];
    for side in 0..2 {
        let other = 1 - side as u8;
        for (p, r) in hands(whole, side) {
            for c in &TRUNK {
                let q = whole.turn[c.bone as usize].inverse() * (p - at(c.bone)) - Vec3::Z * c.fore;
                let over = (c.up[0] - q.y).max(q.y - c.up[1]).max(0.0);
                let away = q.x.hypot(q.z);
                let wide = away / (q.x / c.half[0]).hypot(q.z / c.half[1]).max(1e-4);
                deep[0] = deep[0].max(r - (away - wide).max(0.0).hypot(over) + (wide - away).max(0.0) * f32::from(over == 0.0));
            }
            let skull = at(HEAD) + whole.turn[HEAD as usize] * SKULL.0;
            deep[1] = deep[1].max(SKULL.1 + r - p.distance(skull));
            for leg in 0..2 {
                deep[2] = deep[2].max(limb(p, r, at(THIGH + leg), at(SHIN + leg), LEGS[0])).max(limb(p, r, at(SHIN + leg), at(FOOT + leg), LEGS[1]));
            }
            deep[3] = deep[3].max(limb(p, r, at(ARM + other), at(FORE + other), [ARMS[0]; 2])).max(limb(p, r, at(FORE + other), at(HAND + other), [ARMS[1]; 2]));
        }
    }
    deep
}

/// How near the arms are to the middle of a strand of hair that hangs down past them.
fn hair(bones: &Skeleton, whole: &Whole) -> f32 {
    let at = |bone: u8| whole.at[bone as usize];
    let mut near = f32::MAX;
    for bone in CORE..bones.joint.len() {
        let parent = bones.parent[bone];
        if parent < CORE || !falls(bones, bone) {
            continue;
        }
        let (a, b) = (whole.at[parent], whole.at[bone]);
        for side in 0..2 {
            for (c, d) in [(at(ARM + side), at(FORE + side)), (at(FORE + side), at(HAND + side)), (at(HAND + side), at(finger(side as usize, 2, 0)))] {
                near = near.min(gap([a, b], [c, d]));
            }
        }
    }
    near
}

/// Whether a bone is one of hair that hangs down from the head.
fn falls(bones: &Skeleton, bone: usize) -> bool {
    let mut top = bone;
    while top >= CORE {
        top = bones.parent[top];
    }
    top == HEAD as usize && bones.joint[bone].y < bones.at(HEAD).y
}

/// How far two straight pieces are from each other.
fn gap([a, b]: [Vec3; 2], [c, d]: [Vec3; 2]) -> f32 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv, uw, vw) = (u.length_squared().max(1e-9), u.dot(v), v.length_squared().max(1e-9), u.dot(w), v.dot(w));
    let det = uu * vv - uv * uv;
    let s = if det > 1e-9 { ((uv * vw - vv * uw) / det).clamp(0.0, 1.0) } else { 0.0 };
    let t = ((uv * s + vw) / vv).clamp(0.0, 1.0);
    let s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    (a + u * s).distance(c + v * t)
}

/// How near the legs are to each other, but for the thighs at the top.
fn legs(whole: &Whole) -> f32 {
    let part = |a: u8, b: u8| [whole.at[a as usize], whole.at[b as usize]];
    let (one, other) = (part(SHIN, FOOT), part(SHIN + 1, FOOT + 1));
    gap(one, other).min(gap(part(THIGH, SHIN), other)).min(gap(one, part(THIGH + 1, SHIN + 1)))
}

/// What [`passes`] said of a way over, by the two dances and the twentieths of a beat they are
/// at: the same few are asked for again whenever the beat of a song becomes known better.
#[derive(Debug, Default)]
pub struct Ways(Mutex<HashMap<[i32; 4], bool>>);

impl Ways {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<[i32; 4], bool>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn of(from: (usize, f32), to: (usize, f32)) -> [i32; 4] {
        let beat = |beat: f32| (beat * 20.0).round() as i32;
        [from.0 as i32, beat(from.1), to.0 as i32, beat(to.1)]
    }

    /// What is known of a way over already.
    pub fn known(&self, from: (usize, f32), to: (usize, f32)) -> Option<bool> {
        self.all().get(&Ways::of(from, to)).copied()
    }
}

/// Whether somebody goes over from one dance to another, each where it is when that begins,
/// without an arm in a part of the body or in the hair, one leg in the other, or anything
/// thrown about.
pub fn passes(dancer: &Dancer, from: (usize, f32), to: (usize, f32)) -> bool {
    dancer.ways.known(from, to).unwrap_or_else(|| {
        let does = tried(dancer, from, to);
        dancer.ways.all().insert(Ways::of(from, to), does);
        does
    })
}

/// The same found out by going there.
fn tried(dancer: &Dancer, from: (usize, f32), to: (usize, f32)) -> bool {
    let step = 0.05 * OVER;
    let there = |i: i32| {
        let since = i as f32 * step;
        let last = Over { from: (from.0, from.1 + since), left: left(since), half: OVER * 0.5 - since };
        ((to.0, to.1 + since), Some(last))
    };
    // At first and at last it is as good as one of the two, and those do. What goes wrong mostly
    // does halfway, and all that hangs on her is more work than she is.
    let mut moments: Vec<i32> = (3..=17).collect();
    moments.sort_by_key(|i| (i % 2, (i - 10).abs()));
    let mut poses = Vec::with_capacity(moments.len());
    for &i in &moments {
        let (at, last) = there(i);
        let body = dancer.moves.body(&dancer.bones, at, last, |head| head);
        if legs(&body) < APART || sunk(&body).iter().any(|deep| *deep > DEEP) {
            return false;
        }
        poses.push((i, body));
    }
    poses.sort_by_key(|(i, _)| *i);
    let pace = dancer.moves.pieces[to.0].bpm.min(dancer.moves.pieces[from.0].bpm).max(96.0) / 60.0;
    let far = |a: &Whole, b: &Whole| a.at.iter().zip(&b.at).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
    if poses.windows(2).any(|p| far(&p[0].1, &p[1].1) * pace / step > FAST) {
        return false;
    }
    moments.iter().filter(|i| *i % 2 == 0).all(|&i| {
        let (at, last) = there(i);
        hair(&dancer.bones, &dancer.moves.whole(&dancer.bones, at, last, |head| head)) > NEAR
    })
}

/// How much of the dance before is left `since` beats into the way over.
pub fn left(since: f32) -> f32 {
    1.0 - smooth(since / OVER)
}

#[cfg(test)]
mod tests {
    use super::{super::bones::TOE, *};
    use crate::kinetic::show::singers::Who;

    fn dancers() -> impl Iterator<Item = (Who, &'static Dancer)> {
        Who::ALL.into_iter().map(|who| (who, who.dancer().expect("somebody who can dance")))
    }

    /// Everything of somebody `since` beats into the way over between two dances.
    fn on_the_way(dancer: &Dancer, from: (usize, f32), to: usize, since: f32) -> Whole {
        let last = Over { from: (from.0, from.1 + since), left: left(since), half: OVER * 0.5 - since };
        dancer.moves.whole(&dancer.bones, (to, since), Some(last), |head| head)
    }

    #[test]
    fn arms_stay_out_of_everything_while_they_dance() {
        for (who, dancer) in dancers() {
            for (k, piece) in dancer.moves.pieces.iter().enumerate() {
                for i in 0..(piece.beats * 10.0) as usize {
                    let whole = dancer.moves.whole(&dancer.bones, (k, i as f32 * 0.1), None, |head| head);
                    let deep = sunk(&whole);
                    assert!(deep.iter().all(|d| *d < 0.02), "{who:?} {} at beat {:.1}: {deep:.3?}", piece.name, i as f32 * 0.1);
                }
            }
        }
    }

    #[test]
    fn there_is_a_way_on_from_every_dance() {
        for (who, dancer) in dancers() {
            let pieces = &dancer.moves.pieces;
            for (k, piece) in pieces.iter().enumerate() {
                let ways = (0..pieces.len()).filter(|&to| to != k && passes(dancer, (k, piece.beats - 4.0), (to, 0.0))).count();
                assert!(ways >= 5, "{who:?} has {ways} ways on from {}", piece.name);
            }
        }
    }

    /// How far feet go that are down on the floor all the while, from one of `poses` to the next.
    fn slid(dancer: &Dancer, poses: &[Whole]) -> f32 {
        let down = |w: &Whole, s: u8| [FOOT + s, TOE + s].iter().all(|b| w.at[*b as usize].y - dancer.bones.at(*b).y < 0.02);
        let far = |pair: &[Whole], s: u8| (pair[1].at[(TOE + s) as usize] - pair[0].at[(TOE + s) as usize]).with_y(0.0).length();
        let worst = |pair: &[Whole]| (0..2).filter(|s| down(&pair[0], *s) && down(&pair[1], *s)).map(|s| far(pair, s)).fold(0.0, f32::max);
        poses.windows(2).map(worst).sum()
    }

    /// Half of them are below the first and nine in ten below the second.
    fn spread(mut all: Vec<f32>) -> [f32; 2] {
        all.sort_by(f32::total_cmp);
        [all[all.len() / 2], all[all.len() * 9 / 10]]
    }

    #[test]
    fn feet_step_over_from_dance_to_dance() {
        const STEPS: usize = (OVER * 20.0) as usize;
        for (who, dancer) in dancers() {
            let pieces = &dancer.moves.pieces;
            let mut over = Vec::new();
            for k in 0..pieces.len() {
                for to in (0..pieces.len()).filter(|&to| (k + to) % 4 == 1 && to != k) {
                    let from = (k, pieces[k].beats - 4.0);
                    if !passes(dancer, from, (to, 0.0)) {
                        continue;
                    }
                    let poses: Vec<Whole> = (0..=STEPS).map(|i| on_the_way(dancer, from, to, i as f32 * 0.05)).collect();
                    for (i, pose) in poses.iter().enumerate() {
                        let low = [FOOT, FOOT + 1, TOE, TOE + 1].iter().map(|b| pose.at[*b as usize].y - dancer.bones.at(*b).y).fold(f32::MAX, f32::min);
                        assert!((-0.03..0.3).contains(&low), "{who:?} {} to {}: feet {low:.3} m up after {:.2} beats", pieces[k].name, pieces[to].name, i as f32 * 0.05);
                    }
                    over.push(slid(dancer, &poses));
                }
            }
            // No more than in as many beats of the dances themselves.
            let own = (0..pieces.len()).flat_map(|k| (0..6).map(move |i| (k, i as f32 * 2.2)));
            let own = own.map(|(k, from)| slid(dancer, &(0..=STEPS).map(|i| dancer.moves.whole(&dancer.bones, (k, from + i as f32 * 0.05), None, |head| head)).collect::<Vec<_>>()));
            let (own, ways) = (spread(own.collect()), over.len());
            let over = spread(over);
            assert!(ways > 100 && over[0] < own[0] + 0.03 && over[1] < own[1] + 0.03, "{who:?}: feet slide {over:.2?} m in {ways} ways over, {own:.2?} m in a dance");
        }
    }
}
