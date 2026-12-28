//! What each of them can dance: the movement of real dancers, fitted to her body with her hair
//! and her clothes hanging through it. All of that is worked out beforehand by
//! `assets/singers/dances/`, so that playing it costs next to nothing; whose dances they are
//! says `assets/singers/README.md`.

use glam::{Quat, Vec3};
use serde::Deserialize;

use super::{
    bones::{Grip, Posed, Skeleton, Whole, CORE, FLESH, HEAD},
    dance::Step,
};

const FILES: [&[u8]; 2] = [include_bytes!("../../../../assets/singers/miku.moves"), include_bytes!("../../../../assets/singers/teto.moves")];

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
}

/// A moment of a dance.
#[derive(Clone, Debug)]
struct Picture {
    root: Vec3,
    turn: [Quat; FLESH.len()],
    grips: [Grip; 2],
    loose: Vec<Quat>,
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
        Some(Moves { rate: head.rate, turns, pieces: head.pieces, data })
    }

    fn piece(&self, which: usize) -> &Piece {
        &self.pieces[which.min(self.pieces.len() - 1)]
    }

    /// The four pictures round beat `beat` of dance `which`, and how much of each to take.
    fn rows(&self, which: usize, beat: f32) -> ([&[i16]; 4], [f32; 4]) {
        let p = self.piece(which);
        let at = (beat * 60.0 / p.bpm * self.rate).clamp(0.0, p.frames as f32 - 1.0);
        let i = (at as usize).min(p.frames.saturating_sub(2));
        let f = at - i as f32;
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
        let (rows, weights) = self.rows(which, beat);
        let turn = |n: usize| turned(&rows, weights, n);
        let root = place(&rows, weights);
        let f = weights[2..].iter().sum::<f32>().clamp(0.0, 1.0);
        let mut grips = [[0.0; 5]; 2];
        for (k, curl) in grips.as_flattened_mut().iter_mut().enumerate() {
            let one = |r: &[i16]| f32::from(r[3 + FLESH.len() * 3 + k / 2].to_le_bytes()[k % 2]) / 160.0 - 0.5;
            *curl = one(rows[1]) + (one(rows[2]) - one(rows[1])) * f;
        }
        let hangs = |(b, [one, other]): (usize, &[Vec3; 2])| {
            let [x, y] = [0, 1].map(|k| rows.iter().zip(weights).map(|(r, w)| f32::from(r[BODY + b * 2 + k]) * w).sum::<f32>() / 2048.0);
            let v = *one * x + *other * y;
            Quat::from_xyzw(v.x, v.y, v.z, (1.0 - v.length_squared()).max(0.0).sqrt()).normalize()
        };
        Picture { root, turn: std::array::from_fn(|b| turn(3 + b * 3)), grips, loose: self.turns.iter().enumerate().map(hangs).collect() }
    }

    /// Where her hips and her head are, evened out over most of a beat before and after: how
    /// somebody with a camera goes along who knows the dance.
    pub fn way(&self, bones: &Skeleton, step: &Step) -> [Vec3; 2] {
        const EVEN: [f32; 4] = [0.28, 0.22, 0.1, 0.04];
        let of = |(which, beat): (usize, f32)| {
            let mut sum = [Vec3::ZERO; 2];
            for (k, w) in EVEN.iter().enumerate() {
                for side in if k == 0 { &[1.0][..] } else { &[-1.0, 1.0] } {
                    let [root, head] = self.trunk(bones, which, beat + side * k as f32 * 0.26);
                    sum[0] += root * *w;
                    sum[1] += head * *w;
                }
            }
            sum
        };
        let now = of(step.at);
        match step.last {
            Some((from, left)) => {
                let was = of(from);
                [0, 1].map(|k| now[k].lerp(was[k], left))
            }
            None => now,
        }
    }

    fn trunk(&self, bones: &Skeleton, which: usize, beat: f32) -> [Vec3; 2] {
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

    /// Everything of her there: at beat `at.1` of dance `at.0`, or still so much of `last` on
    /// the way over from that. `looks` turns the head, and what hangs on it goes along.
    pub fn whole(&self, bones: &Skeleton, at: (usize, f32), last: Option<((usize, f32), f32)>, looks: impl Fn(Quat) -> Quat) -> Whole {
        let mut now = self.picture(at.0, at.1);
        if let Some((from, left)) = last.filter(|l| l.1 > 0.0) {
            let was = self.picture(from.0, from.1);
            now.root = now.root.lerp(was.root, left);
            for (q, before) in now.turn.iter_mut().chain(&mut now.loose).zip(was.turn.iter().chain(&was.loose)) {
                *q = q.slerp(*before, left);
            }
            for (c, before) in now.grips.as_flattened_mut().iter_mut().zip(was.grips.as_flattened()) {
                *c += (before - *c) * left;
            }
        }
        let held = FLESH[1..HEAD as usize].iter().zip(&now.turn[1..]).fold(now.turn[0], |held, (_, turn)| held * *turn);
        let head = &mut now.turn[HEAD as usize];
        *head = held.inverse() * looks(held * *head);
        let posed = Posed::of(bones, now.root, &now.turn, &now.grips);
        let mut whole = Whole { at: posed.at.to_vec(), turn: posed.turn.to_vec() };
        for (own, turn) in now.loose.iter().enumerate() {
            let parent = bones.parent[CORE + own];
            let held = whole.turn[parent];
            whole.at.push(whole.at[parent] + held * (bones.joint[CORE + own] - bones.joint[parent]));
            whole.turn.push(held * *turn);
        }
        whole
    }
}

/// Three numbers from the `n`th on, in each of four pictures.
fn three(rows: &[&[i16]; 4], n: usize) -> [Vec3; 4] {
    rows.map(|r| Vec3::new(f32::from(r[n]), f32::from(r[n + 1]), f32::from(r[n + 2])))
}

/// Where the hips are between four pictures.
fn place(rows: &[&[i16]; 4], weights: [f32; 4]) -> Vec3 {
    three(rows, 0).iter().zip(weights).map(|(v, w)| *v * w).sum::<Vec3>() / 8000.0
}

/// How the bone whose turn begins at number `n` is turned between four pictures.
fn turned(rows: &[&[i16]; 4], weights: [f32; 4], n: usize) -> Quat {
    let four = three(rows, n).map(|q| {
        let v = q / 32767.0;
        Quat::from_xyzw(v.x, v.y, v.z, (1.0 - v.length_squared()).max(0.0).sqrt())
    });
    let to = four[1];
    let sum = four.iter().zip(weights).fold(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0), |sum, (q, w)| sum + *q * if q.dot(to) < 0.0 { -w } else { w });
    sum.normalize()
}

#[cfg(test)]
mod tests {
    use super::super::{
        bones::{CHEST, FOOT, FORE, HAND, NECK, TOE},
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
