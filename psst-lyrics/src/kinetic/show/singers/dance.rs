//! One who dances: what she stands on, the dances she has, and her face while she does.

use glam::{Quat, Vec3};

use super::{
    bones::{self, Skeleton, Whole},
    clear::Ways,
    model::SHAPES,
    moves::Moves,
    shape, Face,
};
use crate::kinetic::show::motion::{lerp, rand, smooth};

/// How far each eye turns for a look all the way to one side, and up, in radians.
const EYES: [f32; 2] = [0.2, 0.13];
/// How far the head turns after whoever watches, on top of what the dance does with it.
const TURNS: [f32; 2] = [0.24, 0.12];

/// Where a dance has got to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// Which dance, and how many of its beats are gone.
    pub at: (usize, f32),
    /// While she goes over from another one.
    pub last: Option<Over>,
}

/// On the way over from one dance to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Over {
    /// Which dance she comes from, and how many of its beats are gone.
    pub from: (usize, f32),
    /// How much of it is left, 1 at first.
    pub left: f32,
    /// How many beats it is until she is half over, less than nothing once she is past that.
    pub half: f32,
}

#[derive(Debug)]
pub struct Dancer {
    pub bones: Skeleton,
    /// Which row of her faces each of [`SHAPES`] is.
    pub shapes: [Option<u8>; SHAPES.len()],
    pub moves: Moves,
    /// How much farther open her eyes are than they were modelled, and how much of a grin she
    /// has when she is glad.
    pub wakes: f32,
    pub grins: f32,
    /// From which dance she can go over into which.
    pub ways: Ways,
}

impl Dancer {
    /// Everything of her `t` seconds in, with `watcher` to her left and up from her eyes, in
    /// radians.
    pub fn at(&self, step: &Step, t: f32, watcher: [f32; 2]) -> (Whole, Face) {
        let way = |q: Quat| {
            let to = q * Vec3::Z;
            [to.x.atan2(to.z), to.y.clamp(-1.0, 1.0).asin()]
        };
        // Someone behind her is nobody to look at.
        let sees = 1.0 - smooth((watcher[0].abs() - 1.2) / 0.8);
        let looks = |head: Quat| {
            let to = way(head);
            let [yaw, up] = [0, 1].map(|k| ((watcher[k] - to[k]) * 0.4).clamp(-TURNS[k], TURNS[k]) * sees);
            let side = head * Vec3::X;
            Quat::from_rotation_y(yaw) * Quat::from_axis_angle(side, -up) * head
        };
        let mut whole = self.moves.whole(&self.bones, step.at, step.last, looks);
        // The eyes make up for what the head does not.
        let head = whole.turn[bones::HEAD as usize];
        let to = way(head);
        let gaze = [((watcher[0] - to[0]) * 2.6).clamp(-0.85, 0.85) * sees, ((watcher[1] - to[1]) * 2.6).clamp(-0.7, 0.7) * sees];
        for eye in [bones::EYE as usize, bones::EYE as usize + 1] {
            whole.turn[eye] = head * Quat::from_rotation_y(gaze[0] * EYES[0]) * Quat::from_rotation_x(-gaze[1] * EYES[1]);
        }
        let mut face = Face { gaze, ..Face::CALM };
        // How glad she is comes and goes, and now and then there is a wink in it.
        let (slot, since) = ((t / 4.0).floor(), t.rem_euclid(4.0));
        let glad = |slot: f32| 0.35 + 0.6 * rand(23, slot as i32 as u32);
        let joy = lerp(glad(slot - 1.0), glad(slot), smooth(since / 0.8));
        let winks = rand(29, slot as i32 as u32) > 0.8;
        let wink = if winks { smooth((since - 1.6) / 0.09) * (1.0 - smooth((since - 2.0) / 0.12)) } else { 0.0 };
        let eye = usize::from(rand(31, slot as i32 as u32) > 0.5);
        // Both eyes shut when she blinks, one when she winks, and a little smaller for a smile.
        let s = &mut face.shapes;
        let smaller = if self.wakes > 0.0 { 0.0 } else { 0.1 * joy };
        s[shape::BLINK] = lerp(-self.wakes, 1.0, blink(t, 7).max(smaller) * (1.0 - wink));
        s[shape::WINK + eye] = wink * (1.0 + self.wakes);
        s[shape::GRIN] = self.grins * (0.55 + 0.45 * joy);
        s[shape::SMILE] = (0.35 + 0.5 * joy) * (1.0 - s[shape::GRIN]);
        s[shape::BROWS_GLAD] = 0.55 * joy;
        // On the pose a dance is remembered by there is more of it: a laugh, a wink or a grin.
        if let Some(piece) = self.moves.pieces.get(step.at.0) {
            let since = (step.at.1 - piece.pose) * 60.0 / piece.bpm.max(1.0);
            let much = |from: f32, to: f32| smooth((since - from) / 0.12) * (1.0 - smooth((since - to) / 0.22)) * sees;
            let on = much(-0.22, 0.75);
            if on > 0.0 {
                let which = rand(37, step.at.0 as u32);
                let (laugh, wink) = if which < 0.4 { (much(-0.1, 0.6), 0.0) } else if which < 0.75 { (0.0, much(-0.05, 0.4)) } else { (0.0, 0.0) };
                s[shape::GRIN] = lerp(s[shape::GRIN], 0.85, on);
                s[shape::SMILE] *= 1.0 - 0.85 * on;
                s[shape::LAUGH] = laugh;
                s[shape::WINK + eye] = s[shape::WINK + eye].max(wink * (1.0 + self.wakes));
                s[shape::BLINK] *= 1.0 - if self.wakes > 0.0 { laugh } else { laugh.max(wink) };
                s[shape::BROWS_UP] = 0.5 * on * (1.0 - laugh);
                s[shape::SPARKLE] = on * (1.0 - laugh);
            }
        }
        (whole, face)
    }

    /// Dance `number` over and over, for a look at it; past the last one, all of them in turn.
    pub fn show(&self, number: usize, beat: f32) -> (Whole, Face) {
        let pieces = &self.moves.pieces;
        let mut at = (number, beat);
        if number >= pieces.len() {
            let all: f32 = pieces.iter().map(|p| p.beats).sum();
            at = (0, beat.rem_euclid(all));
            while at.1 >= pieces[at.0].beats {
                at = (at.0 + 1, at.1 - pieces[at.0].beats);
            }
        }
        let piece = &pieces[at.0];
        let t = beat * 60.0 / piece.bpm;
        let (whole, mut face) = self.at(&Step { at: (at.0, at.1.rem_euclid(piece.beats)), last: None }, t, [0.0, 0.0]);
        // Some singing, to see the mouth.
        let step = (beat * 1.5).floor();
        let f = beat * 1.5 - step;
        let says = rand(5, step as u32) > 0.3;
        let open = if says { smooth(f / 0.2) * (1.0 - smooth((f - 0.55) / 0.4)) } else { 0.0 };
        let vowel = [shape::A, shape::A, shape::I, shape::U, shape::E, shape::O][(rand(9, step as u32) * 6.0) as usize % 6];
        face.shapes[vowel] = open * (0.6 + 0.4 * rand(11, step as u32));
        face.shapes[shape::SMILE] *= 1.0 - open * 0.6;
        (whole, face)
    }
}

/// How far shut the eyes are for a blink, `t` seconds in.
fn blink(t: f32, seed: u32) -> f32 {
    let every = 2.9;
    let slot = (t / every).floor();
    let from = slot * every + 0.3 + rand(seed, slot as i32 as u32) * 2.2;
    let one = |at: f32| smooth((t - at) / 0.055) * (1.0 - smooth((t - at - 0.075) / 0.1));
    let twice = rand(seed, slot as i32 as u32 ^ 0x5bd1) > 0.78;
    one(from).max(if twice { one(from + 0.27) } else { 0.0 })
}
