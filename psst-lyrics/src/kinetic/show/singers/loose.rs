//! What hangs loose on a singer: hair, a skirt, a tie, straps. Each joint of it is where the
//! body would have had it a little earlier, the later the farther down it is, kept as long as
//! it is and out of the body. So it swings after her and can still be worked out for any
//! moment by itself.

use glam::{Quat, Vec3};

use super::{
    bones::{self, between, frame, Posed, Skeleton, CHEST, HEAD, HIPS, SHIN, THIGH},
    model::Hangs,
};
use crate::{
    kinetic::show::motion::{lerp, sat, smooth},
    space::BONES,
};

/// The most joints of one chain, and its end.
const LINKS: usize = 9;
/// Seconds from one look back to the next.
const STEP: f32 = 0.045;

/// How something hangs.
#[derive(Clone, Copy, Debug)]
struct Way {
    /// The bone it goes with in the end.
    anchor: u8,
    /// Seconds each joint is behind the one before it.
    late: f32,
    /// How much of the anchor's lean it takes on, at its first joint and at its last. The rest
    /// hangs straight down.
    stiff: [f32; 2],
    /// How far it may be left behind, for its length, and how far round, in radians.
    trails: f32,
    round: f32,
    /// How far turning flings it out, and coming down.
    flung: [f32; 2],
    /// How much the air moves it.
    air: f32,
}

fn way(kind: &str) -> Way {
    match kind {
        "tail" => Way { anchor: HEAD, late: 0.05, stiff: [0.7, 0.0], trails: 0.62, round: 1.5, flung: [0.55, 0.3], air: 0.012 },
        "skirt" => Way { anchor: HIPS, late: 0.032, stiff: [0.75, 0.4], trails: 0.25, round: 0.3, flung: [0.26, 0.16], air: 0.0 },
        "strap" => Way { anchor: HIPS, late: 0.045, stiff: [0.3, 0.0], trails: 0.5, round: 0.5, flung: [0.4, 0.4], air: 0.004 },
        "tie" => Way { anchor: CHEST, late: 0.05, stiff: [0.7, 0.15], trails: 0.35, round: 0.4, flung: [0.15, 0.3], air: 0.003 },
        "lock" => Way { anchor: HEAD, late: 0.03, stiff: [0.95, 0.45], trails: 0.35, round: 0.4, flung: [0.3, 0.3], air: 0.002 },
        "drill" => Way { anchor: HEAD, late: 0.026, stiff: [0.95, 0.6], trails: 0.4, round: 0.4, flung: [0.35, 0.35], air: 0.0 },
        _ => Way { anchor: HEAD, late: 0.02, stiff: [1.0, 0.85], trails: 0.25, round: 0.2, flung: [0.12, 0.2], air: 0.0 },
    }
}

#[derive(Clone, Debug)]
pub struct Chain {
    way: Way,
    skirt: bool,
    parent: usize,
    first: usize,
    /// Where its joints are at rest, and its end.
    points: Vec<Vec3>,
    /// Which way is out from what it hangs on.
    out: Vec3,
}

impl Chain {
    pub fn new(of: &Hangs, joint: &[Vec3]) -> Self {
        let mut points: Vec<Vec3> = joint[of.first..of.first + of.count.min(LINKS - 1)].to_vec();
        points.push(Vec3::from(of.tip));
        let way = way(&of.kind);
        let from = joint[way.anchor as usize];
        let flat = Vec3::new(1.0, 0.0, 1.0);
        let out = ((points[0] - from) * flat).normalize_or(Vec3::Z);
        Self { way, skirt: of.kind == "skirt", parent: of.parent, first: of.first, points, out }
    }

    fn latest(&self) -> f32 {
        self.way.late * (self.points.len() - 1) as f32
    }
}

/// Where the head, the chest and the hips were at a moment.
#[derive(Clone, Copy, Debug)]
struct Then {
    at: [Vec3; 3],
    /// Which way each looked, counted on from now without starting again at a whole turn, and
    /// how it leaned.
    round: [f32; 3],
    lean: [Quat; 3],
}

const KEPT: [u8; 3] = [HEAD, CHEST, HIPS];

fn slot(bone: u8) -> usize {
    KEPT.iter().position(|b| *b == bone).unwrap_or(2)
}

/// The last moments, the newest first.
struct Past(Vec<Then>);

impl Past {
    fn of(now: &Posed, long: f32, was: &dyn Fn(f32) -> Posed) -> Self {
        let mut all: Vec<Then> = Vec::with_capacity(12);
        for k in 0..=(long / STEP).ceil() as usize + 1 {
            let earlier;
            let p = if k == 0 {
                now
            } else {
                earlier = was(k as f32 * STEP);
                &earlier
            };
            let mut then = Then { at: [Vec3::ZERO; 3], round: [0.0; 3], lean: [Quat::IDENTITY; 3] };
            for (i, bone) in KEPT.into_iter().enumerate() {
                let turn = p.turn[bone as usize];
                let f = turn * Vec3::Z;
                let mut round = f.x.atan2(f.z);
                if let Some(last) = all.last() {
                    let off = round - last.round[i];
                    round -= (off / std::f32::consts::TAU).round() * std::f32::consts::TAU;
                }
                then.at[i] = p.at[bone as usize];
                then.round[i] = round;
                then.lean[i] = Quat::from_rotation_y(-round) * turn;
            }
            all.push(then);
        }
        Self(all)
    }

    /// One of them `ago` seconds earlier: where it was, which way it looked, how it leaned and
    /// how fast it turned.
    fn at(&self, i: usize, ago: f32) -> (Vec3, f32, Quat, f32) {
        let x = (ago / STEP).clamp(0.0, (self.0.len() - 1) as f32 - 1e-3);
        let (a, b, k) = (&self.0[x as usize], &self.0[x as usize + 1], x.fract());
        (a.at[i].lerp(b.at[i], k), lerp(a.round[i], b.round[i], k), a.lean[i].slerp(b.lean[i], k), (a.round[i] - b.round[i]) / STEP)
    }
}

/// `x`, but never quite as much as `most`.
fn held(x: f32, most: f32) -> f32 {
    x / (1.0 + (x / most) * (x / most)).sqrt()
}

/// Every bone of a singer, what hangs loose too.
#[derive(Clone, Debug)]
pub struct Whole {
    pub at: [Vec3; BONES],
    pub turn: [Quat; BONES],
}

impl Whole {
    /// As she was modelled.
    pub fn rest(bones: &Skeleton) -> Self {
        Self { at: std::array::from_fn(|i| bones.joint.get(i).copied().unwrap_or(Vec3::ZERO)), turn: [Quat::IDENTITY; BONES] }
    }

    /// The body as it is now and what hangs on it: `was(s)` is the trunk `s` seconds earlier,
    /// `t` a clock for the air.
    pub fn of(bones: &Skeleton, now: &Posed, t: f32, was: &dyn Fn(f32) -> Posed) -> Self {
        let mut out = Self::rest(bones);
        out.at[..bones::CORE].copy_from_slice(&now.at);
        out.turn[..bones::CORE].copy_from_slice(&now.turn);
        let long = bones.chains.iter().map(Chain::latest).fold(0.0, f32::max);
        let past = Past::of(now, long, was);
        for (k, chain) in bones.chains.iter().enumerate() {
            out.hang(bones, now, chain, &past, t + k as f32 * 1.7);
        }
        out
    }

    fn hang(&mut self, bones: &Skeleton, now: &Posed, c: &Chain, past: &Past, t: f32) {
        let w = &c.way;
        let i = slot(w.anchor);
        let n = c.points.len() - 1;
        let rest = bones.at(w.anchor);
        let from = |at: Vec3, round: f32, lean: Quat| at + Quat::from_rotation_y(round) * (lean * (c.points[0] - rest));
        let root = self.at[c.parent] + self.turn[c.parent] * (c.points[0] - bones.joint[c.parent]);
        let (at0, round0, lean0, _) = past.at(i, 0.0);
        let anchored = from(at0, round0, lean0);
        let mut line = [root; LINKS];
        let mut ways = [Quat::IDENTITY; LINKS];
        let mut far = 0.0;
        for j in 0..=n {
            let (at, round, lean, fast) = past.at(i, j as f32 * w.late);
            let k = if n > 1 { j.saturating_sub(1) as f32 / (n - 1) as f32 } else { 0.0 };
            let turned = round0 + held(round - round0, w.round);
            let stiff = lerp(w.stiff[0], w.stiff[1], k.sqrt());
            let own = Quat::from_rotation_y(turned) * Quat::IDENTITY.slerp(lean, stiff);
            ways[j] = own;
            if j == 0 {
                continue;
            }
            let long = c.points[j].distance(c.points[j - 1]);
            far += long;
            let mut behind = from(at, turned, lean) - anchored;
            let most = far * w.trails;
            let mut off = own * (c.points[j] - c.points[0]);
            // Turning flings it out. Coming down does too, or it would fold up.
            let falls = smooth(behind.y / 0.16);
            behind.y = 0.0;
            let down = (-off.y).max(0.0);
            let away = Quat::from_rotation_y(turned) * c.out;
            let out = w.flung[0] * sat(fast.abs() / 9.0) + w.flung[1] * falls;
            off += (away + Vec3::Y * 0.42 * out) * (down * out);
            let sways = (t * 2.1 - j as f32 * 0.8).sin() * w.air * j as f32;
            let mut to = root + behind * (held(behind.length(), most) / behind.length().max(1e-5)) + off;
            to += Quat::from_rotation_y(turned) * Vec3::new(sways, 0.0, sways * 0.7);
            let last = line[j - 1];
            let along = |to: Vec3| last + (to - last).normalize_or(Vec3::NEG_Y) * long;
            if c.skirt {
                // As long as it is and over the legs: the one asks for the other again.
                for _ in 0..3 {
                    to = over_legs(bones, now, along(to), away);
                }
            } else if w.anchor != HEAD || w.trails > 0.6 {
                to = beside(bones, now, to);
            }
            to.y = to.y.max(0.035);
            line[j] = along(to);
        }
        for j in 0..n {
            let was = frame(c.points[j + 1] - c.points[j], c.out);
            let is = frame(line[j + 1] - line[j], ways[j + 1] * c.out);
            self.at[c.first + j] = line[j];
            self.turn[c.first + j] = between(was, is);
        }
    }
}

/// `p` out of the body and what it wears.
fn beside(bones: &Skeleton, now: &Posed, p: Vec3) -> Vec3 {
    let out_of = |bone: u8| {
        let i = bone as usize;
        let own = now.turn[i].inverse() * (p - now.at[i]) + bones.joint[i];
        now.at[i] + now.turn[i] * (bones.clear(own, 0.02) - bones.joint[i])
    };
    let (low, high) = (now.at[HIPS as usize].y, now.at[CHEST as usize].y);
    let k = smooth((p.y - low) / (high - low).max(0.05));
    match k {
        k if k <= 0.0 => out_of(HIPS),
        k if k >= 1.0 => out_of(CHEST),
        k => out_of(HIPS).lerp(out_of(CHEST), k),
    }
}

/// A corner of the skirt as far out as the thighs push it. `away` is out from the hips.
fn over_legs(bones: &Skeleton, now: &Posed, p: Vec3, away: Vec3) -> Vec3 {
    let hips = HIPS as usize;
    let back = now.turn[hips].inverse();
    let (own, way) = (back * (p - now.at[hips]), back * away);
    let mut need = 0.0f32;
    // The cloth from here to its neighbours is straight: it has to be clear there too.
    for aside in [-0.24, 0.0, 0.24] {
        let turned = Quat::from_rotation_y(aside);
        let (own, way) = (turned * own, turned * way);
        for side in 0..2 {
            let (top, knee) = (THIGH as usize + side, SHIN as usize + side);
            let from = back * (now.at[top] - now.at[hips]);
            let leg = back * (now.at[knee] - now.at[top]);
            let long = leg.length().max(0.05);
            let leg = leg / long;
            // Where the way out leaves the thigh, as if that went on for ever.
            let off = own - from;
            let k = off.dot(leg) / long;
            let r = bones.thigh(k) + 0.012;
            let (off, way) = (off - leg * off.dot(leg), way - leg * way.dot(leg));
            let (a, b) = (way.length_squared().max(0.1), off.dot(way));
            let hit = b * b - a * (off.length_squared() - r * r);
            if hit > 0.0 {
                need = need.max((hit.sqrt() - b) / a);
            }
        }
    }
    p + away * need.min(0.2)
}
