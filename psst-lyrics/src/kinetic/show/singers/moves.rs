//! What each of them can dance: the movement of real dancers, fitted to her body with her hair
//! and her clothes hanging through it. All of that is worked out beforehand by
//! `assets/singers/dances/`, so that playing it costs next to nothing; whose dances they are
//! says `assets/singers/README.md`.

use glam::{Quat, Vec3};
use serde::Deserialize;

use super::{
    bones::{Grip, Posed, Skeleton, Whole, CORE, FLESH, FOOT, HEAD, HIPS, SHIN, THIGH},
    dance::{Over, Step},
};
use crate::kinetic::show::motion::smooth;

const FILES: [&[u8]; 2] = [include_bytes!("../../../../assets/singers/miku.moves"), include_bytes!("../../../../assets/singers/teto.moves")];

/// How many beats going over from one dance to another takes.
pub const OVER: f32 = 2.2;
/// How much of a leg can be stretched out.
const REACH: f32 = 0.995;

/// The numbers of a picture before what hangs: where the hips are, how the bones of the body
/// are turned, and how far ten fingers are bent.
const BODY: usize = 3 + FLESH.len() * 3 + 5;

#[derive(Deserialize)]
struct Head {
    rate: f32,
    /// Which way each bone of hair and clothes goes on as it was made.
    ways: Vec<[f32; 3]>,
    pieces: Vec<Piece>,
}

/// How much there is of a dance after its last beat, in beats.
const REST: f32 = 0.3;

/// One dance: so many beats, danced at so many a minute.
#[derive(Clone, Debug, Deserialize)]
pub struct Piece {
    pub name: String,
    pub bpm: f32,
    pub beats: f32,
    first: usize,
    frames: usize,
    /// How much goes on in it, 0..1.
    pub lively: f32,
    /// The beat of the pose it is remembered by.
    pub pose: f32,
    /// How far from where it stands it goes, in metres.
    pub roams: f32,
}

#[derive(Clone, Debug)]
pub struct Moves {
    rate: f32,
    /// The two directions each bone of hair and clothes turns to: none of them twists.
    turns: Vec<[Vec3; 2]>,
    pub pieces: Vec<Piece>,
    /// Picture after picture.
    data: Vec<i16>,
    /// For each of them and each bone, a bit each, whether its turn has been said the other way
    /// round an odd number of times since the first picture: a turn has two ways to be said, and
    /// a picture has the one with no more than half a turn in it.
    flips: Vec<u32>,
}

/// A moment of a dance, without what hangs on her.
#[derive(Clone, Debug)]
struct Picture {
    root: Vec3,
    turn: [Quat; FLESH.len()],
    grips: [Grip; 2],
}

/// How somebody stands on a foot: where it is, how it is turned, and which way and how far the
/// knee is bent out as seen from the hips.
#[derive(Clone, Copy)]
struct Stand {
    at: Vec3,
    turn: Quat,
    knee: Vec3,
}

/// Where the turns of a leg are among those of [`FLESH`]: of the hip, the knee and the foot.
const LEG: [usize; 3] = [13, 15, 17];

impl Picture {
    /// Where a leg begins, bends and ends, and how its parts are turned.
    fn leg(&self, bones: &Skeleton, side: usize) -> ([Vec3; 3], [Quat; 3]) {
        let [hip, knee, foot] = [THIGH, SHIN, FOOT].map(|b| bones.at(b + side as u8));
        let thigh = self.turn[0] * self.turn[LEG[0] + side];
        let shin = thigh * self.turn[LEG[1] + side];
        let top = self.root + self.turn[0] * (hip - bones.at(HIPS));
        let bend = top + thigh * (knee - hip);
        ([top, bend, bend + shin * (foot - knee)], [thigh, shin, shin * self.turn[LEG[2] + side]])
    }

    /// How she stands on a foot.
    fn foot(&self, bones: &Skeleton, side: usize) -> Stand {
        let ([hip, knee, foot], [.., turn]) = self.leg(bones, side);
        let way = (foot - hip).normalize_or(Vec3::NEG_Y);
        let knee = (knee - hip).reject_from_normalized(way) + (self.turn[0] * Vec3::Z).reject_from_normalized(way) * 0.05;
        Stand { at: foot, turn, knee: self.turn[0].inverse() * knee }
    }

    /// Bends the knees until both feet are where they should be, and lets her down a little
    /// where a leg is too short for it.
    fn stand(&mut self, bones: &Skeleton, feet: [Stand; 2]) {
        let long = [0, 1].map(|side| {
            let [hip, knee, foot] = [THIGH, SHIN, FOOT].map(|b| bones.at(b + side as u8));
            [hip.distance(knee), knee.distance(foot)]
        });
        let down = |side: usize| {
            let (hip, reach) = (self.leg(bones, side).0[0], (long[side][0] + long[side][1]) * REACH);
            let away = feet[side].at - hip;
            -away.y - (reach * reach - away.with_y(0.0).length_squared()).max(0.0).sqrt()
        };
        self.root.y -= down(0).max(down(1)).clamp(0.0, 0.3);
        for (side, to) in feet.into_iter().enumerate() {
            let ([hip, knee, foot], [thigh, shin, _]) = self.leg(bones, side);
            let [a, b] = long[side];
            let way = (to.at - hip).normalize_or(Vec3::NEG_Y);
            let far = (to.at - hip).length().clamp((a - b).abs() + 0.02, (a + b) * REACH);
            let out = (self.turn[0] * to.knee).reject_from_normalized(way).normalize_or(self.turn[0] * Vec3::Z);
            let along = (a * a - b * b + far * far) / (2.0 * far);
            let bend = hip + way * along + out * (a * a - along * along).max(0.0).sqrt();
            let end = hip + way * far;
            let thigh = Quat::from_rotation_arc((knee - hip).normalize(), (bend - hip).normalize()) * thigh;
            let shin = Quat::from_rotation_arc((foot - knee).normalize(), (end - bend).normalize()) * shin;
            self.turn[LEG[0] + side] = self.turn[0].inverse() * thigh;
            self.turn[LEG[1] + side] = thigh.inverse() * shin;
            self.turn[LEG[2] + side] = shin.inverse() * to.turn;
        }
    }
}

impl Moves {
    pub fn read(who: usize, bones: &Skeleton) -> Option<Moves> {
        let bytes = FILES.get(who)?.strip_prefix(b"STEP")?;
        let (size, rest) = bytes.split_first_chunk::<4>()?;
        let (head, data) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
        let head: Head = serde_json::from_slice(head).inspect_err(|err| log::warn!("Dynamic Lyrics: cannot read the dances of {who}: {err}")).ok()?;
        let turns: Vec<[Vec3; 2]> = head
            .ways
            .iter()
            .map(|way| {
                let way = Vec3::from(*way).normalize();
                let one = way.cross(if way.y.abs() < 0.9 { Vec3::Y } else { Vec3::X }).normalize();
                [one, way.cross(one)]
            })
            .collect();
        let wide = BODY + turns.len() * 2;
        let frames: usize = head.pieces.iter().map(|p| p.frames).sum();
        if turns.len() != bones.joint.len() - CORE || data.len() != frames * wide * 2 || head.pieces.iter().any(|p| p.frames == 0) || frames == 0 {
            return None;
        }
        // Column after column of each dance, each number as what it differs from the one before
        // by; all the low bytes first, then the high ones.
        let (low, high) = data.split_at(frames * wide);
        let mut data = vec![0i16; frames * wide];
        let mut next = low.iter().zip(high).map(|(l, h)| i16::from_le_bytes([*l, *h]));
        let mut first = 0;
        for piece in &head.pieces {
            let rows = &mut data[first * wide..(first + piece.frames) * wide];
            for column in 0..wide {
                let mut sum = 0i16;
                for (at, step) in rows[column..].iter_mut().step_by(wide).zip(&mut next) {
                    sum = sum.wrapping_add(step);
                    *at = sum;
                }
            }
            first += piece.frames;
        }
        let said = |row: usize, bone: usize| three(&data[row * wide..], 3 + bone * 3);
        let mut flips = vec![0; frames];
        for i in head.pieces.iter().flat_map(|p| p.first + 1..p.first + p.frames) {
            let turned = (0..FLESH.len()).filter(|b| quat(said(i - 1, *b)).dot(quat(said(i, *b))) < 0.0);
            flips[i] = turned.fold(flips[i - 1], |all, b| all ^ 1 << b);
        }
        Some(Moves { rate: head.rate, turns, pieces: head.pieces, data, flips })
    }

    fn piece(&self, which: usize) -> &Piece {
        &self.pieces[which.min(self.pieces.len() - 1)]
    }

    /// Which picture of dance `which` is the last one by beat `beat`, and how far it is on the
    /// way to the next.
    fn spot(&self, which: usize, beat: f32) -> (usize, f32) {
        let p = self.piece(which);
        // One that has to last longer than it does comes to rest in its last pose.
        let over = (beat - p.beats).max(0.0);
        let beat = beat - over + REST * (1.0 - (-over / REST).exp());
        let at = (beat * 60.0 / p.bpm * self.rate).clamp(0.0, p.frames as f32 - 1.0);
        let i = (at as usize).min(p.frames.saturating_sub(2));
        (i, at - i as f32)
    }

    /// The bones whose turns are said the other way round after all that happens between two
    /// moments of a dance, a bit each.
    fn flips(&self, which: usize, one: f32, other: f32) -> u32 {
        let of = |beat: f32| self.flips[self.piece(which).first + self.spot(which, beat).0];
        of(one) ^ of(other)
    }

    /// The four pictures round beat `beat` of dance `which`, and how much of each to take.
    fn rows(&self, which: usize, beat: f32) -> ([&[i16]; 4], [f32; 4]) {
        let p = self.piece(which);
        let (i, f) = self.spot(which, beat);
        let weights = [-0.5 * f + f * f - 0.5 * f * f * f, 1.0 - 2.5 * f * f + 1.5 * f * f * f, 0.5 * f + 2.0 * f * f - 1.5 * f * f * f, -0.5 * f * f + 0.5 * f * f * f];
        let wide = BODY + self.turns.len() * 2;
        let rows = [0, 1, 2, 3].map(|k| {
            let row = p.first + (i + k).saturating_sub(1).min(p.frames - 1);
            &self.data[row * wide..(row + 1) * wide]
        });
        (rows, weights)
    }

    /// Where dance `which` is `beat` beats in: between four pictures, evenly.
    fn picture(&self, which: usize, beat: f32) -> Picture {
        self.part(which, beat, |_| true)
    }

    /// The same with only some of the bones turned.
    fn part(&self, which: usize, beat: f32, asked: impl Fn(usize) -> bool) -> Picture {
        let (rows, weights) = self.rows(which, beat);
        let root = place(&rows, weights);
        let f = weights[2..].iter().sum::<f32>().clamp(0.0, 1.0);
        let mut grips = [[0.0; 5]; 2];
        for (k, curl) in grips.as_flattened_mut().iter_mut().enumerate() {
            let one = |r: &[i16]| f32::from(r[3 + FLESH.len() * 3 + k / 2].to_le_bytes()[k % 2]) / 160.0 - 0.5;
            *curl = one(rows[1]) + (one(rows[2]) - one(rows[1])) * f;
        }
        let turn = |b: usize| if asked(b) { turned(&rows, weights, 3 + b * 3) } else { Quat::IDENTITY };
        Picture { root, turn: std::array::from_fn(turn), grips }
    }

    /// How each bone of what hangs on her is turned there.
    fn loose(&self, which: usize, beat: f32) -> impl Iterator<Item = Quat> + '_ {
        let (rows, weights) = self.rows(which, beat);
        self.turns.iter().enumerate().map(move |(b, [one, other])| {
            let [x, y] = [0, 1].map(|k| rows.iter().zip(weights).map(|(r, w)| f32::from(r[BODY + b * 2 + k]) * w).sum::<f32>() / 2048.0);
            let v = *one * x + *other * y;
            Quat::from_xyzw(v.x, v.y, v.z, (1.0 - v.length_squared()).max(0.0).sqrt()).normalize()
        })
    }

    /// Where her hips and her head are, evened out over most of a beat before and after: how
    /// somebody with a camera goes along who knows the dance.
    pub fn way(&self, bones: &Skeleton, step: &Step) -> [Vec3; 2] {
        const EVEN: [f32; 4] = [0.28, 0.22, 0.1, 0.04];
        let of = |(which, beat): (usize, f32)| {
            let mut sum = [Vec3::ZERO; 2];
            for (k, w) in EVEN.iter().enumerate() {
                for side in if k == 0 { &[1.0][..] } else { &[-1.0, 1.0] } {
                    let [root, head] = self.back(bones, (which, beat + side * k as f32 * 0.26));
                    sum[0] += root * *w;
                    sum[1] += head * *w;
                }
            }
            sum
        };
        let now = of(step.at);
        match step.last {
            Some(over) => {
                let was = of(over.from);
                [0, 1].map(|k| now[k].lerp(was[k], over.left))
            }
            None => now,
        }
    }

    /// The same at that very moment.
    pub fn trunk(&self, bones: &Skeleton, step: &Step) -> [Vec3; 2] {
        let now = self.back(bones, step.at);
        step.last.map_or(now, |over| {
            let was = self.back(bones, over.from);
            [0, 1].map(|k| now[k].lerp(was[k], over.left))
        })
    }

    /// Where her back begins and ends.
    fn back(&self, bones: &Skeleton, (which, beat): (usize, f32)) -> [Vec3; 2] {
        let (rows, weights) = self.rows(which, beat);
        let root = place(&rows, weights);
        let (mut at, mut held) = (root, Quat::IDENTITY);
        // The hips, and up the back to the head.
        for bone in 0..=HEAD as usize {
            if bone > 0 {
                at += held * (bones.joint[bone] - bones.joint[bone - 1]);
            }
            held *= turned(&rows, weights, 3 + bone * 3);
        }
        [root, at]
    }

    /// Her body on the way over to beat `at.1` of dance `at.0`.
    fn over(&self, bones: &Skeleton, at: (usize, f32), Over { from, left, half }: Over) -> Picture {
        let mut now = self.picture(at.0, at.1);
        let was = self.picture(from.0, from.1);
        let stands = [&was, &now].map(|p| [0, 1].map(|side| p.foot(bones, side)));
        now.root = now.root.lerp(was.root, left);
        // The way that is the short one when she is half over, all along: with both dances
        // going on, the other one may become shorter meanwhile.
        let then = [at, from].map(|(which, beat)| self.rows(which, beat + half));
        let round = [at, from].map(|(which, beat)| self.flips(which, beat, beat + half));
        for (b, (q, before)) in now.turn.iter_mut().zip(&was.turn).enumerate() {
            let n = 3 + b * 3;
            let [to, of] = then.each_ref().map(|(rows, weights)| turned(rows, *weights, n));
            let other = (to.dot(of) < 0.0) != ((round[0] ^ round[1]) >> b & 1 == 1);
            *q = between(*q, if other { -*before } else { *before }, left);
        }
        for (c, before) in now.grips.as_flattened_mut().iter_mut().zip(was.grips.as_flattened()) {
            *c += (before - *c) * left;
        }
        // One foot after the other steps over from where it is in the one dance to where it is
        // in the other: first the one on the side she goes to.
        let gone = 0.5 - half / OVER;
        let feet = |when: f32| {
            [from, at].map(|(which, beat)| {
                let p = self.part(which, beat + (when - gone) * OVER, |b| b == 0 || (LEG[0]..LEG[2] + 2).contains(&b));
                ([0, 1].map(|side| p.leg(bones, side).0[2].with_y(0.0)), p.turn[0])
            })
        };
        let [(was, here), (will, there)] = feet(0.5);
        let first = usize::from((will[0] + will[1] - was[0] - was[1]).dot(here * Vec3::X + there * Vec3::X) < 0.0);
        let steps = [0, 1].map(|side| {
            let from = if side == first { 0.06 } else { 0.5 };
            let k = smooth((gone - from) / 0.44);
            let (a, b) = (stands[0][side], stands[1][side]);
            let far = (b.at - a.at).with_y(0.0).length();
            // Round the other foot if that stands in the way halfway there.
            let [(was, here), (will, there)] = feet(from + 0.22);
            let other = if side == first { was[1 - side] } else { will[1 - side] };
            let way = will[side] - was[side];
            let near = was[side] + way * ((other - was[side]).dot(way) / way.length_squared().max(1e-4)).clamp(0.0, 1.0) - other;
            let front = here * Vec3::Z + there * Vec3::Z;
            let round = (near + front * 0.015).with_y(0.0).normalize_or_zero() * (0.17 - near.length()).max(0.0);
            let off = (Vec3::Y * 0.28 * far.min(0.25) + round) * 4.0 * k * (1.0 - k);
            Stand { at: a.at.lerp(b.at, k) + off, turn: a.turn.slerp(b.turn, k), knee: a.knee.lerp(b.knee, k) }
        });
        now.stand(bones, steps);
        now
    }

    /// Everything of her there: at beat `at.1` of dance `at.0`, or on the way over to that from
    /// `last`. `looks` turns the head, and what hangs on it goes along.
    pub fn whole(&self, bones: &Skeleton, at: (usize, f32), last: Option<Over>, looks: impl Fn(Quat) -> Quat) -> Whole {
        let mut whole = self.body(bones, at, last, looks);
        let last = last.filter(|l| l.left > 0.0);
        let mut loose: Vec<Quat> = self.loose(at.0, at.1).collect();
        if let Some(Over { from, left, .. }) = last {
            for (q, before) in loose.iter_mut().zip(self.loose(from.0, from.1)) {
                *q = q.slerp(before, left);
            }
        }
        for (own, turn) in loose.iter().enumerate() {
            let parent = bones.parent[CORE + own];
            let held = whole.turn[parent];
            whole.at.push(whole.at[parent] + held * (bones.joint[CORE + own] - bones.joint[parent]));
            whole.turn.push(held * *turn);
        }
        whole
    }

    /// The same without what hangs on her.
    pub fn body(&self, bones: &Skeleton, at: (usize, f32), last: Option<Over>, looks: impl Fn(Quat) -> Quat) -> Whole {
        let mut now = last.filter(|l| l.left > 0.0).map_or_else(|| self.picture(at.0, at.1), |last| self.over(bones, at, last));
        let held = FLESH[1..HEAD as usize].iter().zip(&now.turn[1..]).fold(now.turn[0], |held, (_, turn)| held * *turn);
        let head = &mut now.turn[HEAD as usize];
        *head = held.inverse() * looks(held * *head);
        let posed = Posed::of(bones, now.root, &now.turn, &now.grips);
        let mut whole = Whole { at: Vec::with_capacity(bones.joint.len()), turn: Vec::with_capacity(bones.joint.len()) };
        whole.at.extend_from_slice(&posed.at);
        whole.turn.extend_from_slice(&posed.turn);
        whole
    }
}

/// The turn three numbers say.
fn quat(numbers: Vec3) -> Quat {
    let v = numbers / 32767.0;
    Quat::from_xyzw(v.x, v.y, v.z, (1.0 - v.length_squared()).max(0.0).sqrt())
}

/// So much of the way from `a` to `b`, the way round their signs say.
fn between(a: Quat, b: Quat, much: f32) -> Quat {
    let angle = a.dot(b).clamp(-1.0, 1.0).acos();
    let [one, other] = match angle.sin() {
        // As good as the same.
        sin if sin < 0.02 && angle < 1.0 => [1.0 - much, much],
        // A full turn apart, which is the same too.
        sin if sin < 0.02 => [1.0, 0.0],
        sin => [((1.0 - much) * angle).sin() / sin, (much * angle).sin() / sin],
    };
    (a * one + b * other).normalize()
}

/// Three numbers of a picture from the `n`th on.
fn three(row: &[i16], n: usize) -> Vec3 {
    Vec3::new(f32::from(row[n]), f32::from(row[n + 1]), f32::from(row[n + 2]))
}

/// Where the hips are between four pictures.
fn place(rows: &[&[i16]; 4], weights: [f32; 4]) -> Vec3 {
    rows.iter().zip(weights).map(|(r, w)| three(r, 0) * w).sum::<Vec3>() / 8000.0
}

/// How the bone whose turn begins at number `n` is turned between four pictures.
fn turned(rows: &[&[i16]; 4], weights: [f32; 4], n: usize) -> Quat {
    let four = rows.map(|r| quat(three(r, n)));
    let to = four[1];
    let sum = four.iter().zip(weights).fold(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), |sum, (q, w)| sum + *q * if q.dot(to) < 0.0 { -w } else { w });
    sum.normalize()
}

#[cfg(test)]
mod tests {
    use super::super::{
        bones::{CHEST, FORE, HAND, NECK, TOE},
        Dancer, Who,
    };
    use super::*;

    /// Goes through every dance of both, picture by picture.
    fn danced(mut look: impl FnMut(&str, &Dancer, &Piece, usize, &Whole)) {
        for who in Who::ALL {
            let dancer = who.dancer().expect("somebody who can dance");
            let moves = &dancer.moves;
            assert!(moves.pieces.len() >= 24, "{who:?} knows {} dances", moves.pieces.len());
            for (k, piece) in moves.pieces.iter().enumerate() {
                for i in 0..piece.frames {
                    let beat = i as f32 / moves.rate * piece.bpm / 60.0;
                    let whole = moves.whole(&dancer.bones, (k, beat), None, |q| q);
                    look(&format!("{who:?} {} at beat {beat:.2}", piece.name), dancer, piece, i, &whole);
                }
            }
        }
    }

    /// How far `p` is from the middle of a limb from `a` to `b`.
    fn off(p: Vec3, a: Vec3, b: Vec3) -> f32 {
        let d = b - a;
        p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0))
    }

    #[test]
    fn nothing_jumps_from_one_picture_to_the_next() {
        let mut last: Vec<Vec3> = Vec::new();
        danced(|which, _, _, i, whole| {
            assert!(whole.at.iter().all(|p| p.is_finite()) && whole.turn.iter().all(|q| q.is_normalized()), "{which}: broken");
            if i > 0 {
                for (bone, (p, was)) in whole.at.iter().zip(&last).enumerate() {
                    // In a thirtieth of a second. The tips of the fingers are the fastest of what
                    // is danced, what hangs may crack like a whip.
                    let most = if bone < CORE { 0.3 } else { 0.42 };
                    assert!(p.distance(*was) < most, "{which}: bone {bone} goes {:.2} m at once", p.distance(*was));
                }
            }
            last.clone_from(&whole.at);
        });
    }

    #[test]
    fn feet_stay_on_the_floor() {
        let (mut all, mut stands) = (0, 0);
        danced(|which, dancer, _, _, whole| {
            let up = |bone: u8| whole.at[bone as usize].y - dancer.bones.at(bone).y;
            let low = [0, 1].map(|s| up(FOOT + s).min(up(TOE + s)));
            assert!(low[0].min(low[1]) > -0.025, "{which}: {:.3} m under the floor", low[0].min(low[1]));
            assert!(low[0].min(low[1]) < 0.3, "{which}: in the air");
            all += 1;
            stands += usize::from(low[0].min(low[1]) < 0.03);
        });
        assert!(stands * 100 > all * 88, "somebody stands in {stands} of {all} pictures");
    }

    #[test]
    fn arms_stay_out_of_the_body() {
        danced(|which, dancer, _, _, whole| {
            let at = |bone: u8| whole.at[bone as usize];
            let head = at(HEAD) + whole.turn[HEAD as usize] * Vec3::new(0.0, 0.1, 0.02);
            let wide = dancer.bones.at(HAND).distance(dancer.bones.at(FORE));
            for s in 0..2 {
                let (elbow, hand) = (at(FORE + s), at(HAND + s));
                let tip = hand + (hand - elbow).normalize() * wide * 0.4;
                assert!(off(head, elbow, tip) > 0.085, "{which}: arm {s} is {:.3} m from the middle of the head", off(head, elbow, tip));
                for k in 0..5 {
                    let p = elbow.lerp(tip, 0.25 + k as f32 * 0.18);
                    let from = off(p, at(CHEST), at(NECK));
                    assert!(from > 0.06, "{which}: arm {s} is {from:.3} m from the spine");
                }
            }
        });
    }
}
