//! The skeleton a singer hangs on: where its joints are when nothing is asked of it, and where
//! the turns of a dance put every bone. Lengths are in metres, the figure faces +z and its left
//! hand is toward +x.

use glam::{Mat3, Quat, Vec3};

/// The bones every one of them has. What hangs comes after them.
pub const CORE: usize = 57;

pub const HIPS: u8 = 0;
pub const SPINE: u8 = 1;
pub const CHEST: u8 = 2;
pub const NECK: u8 = 3;
pub const HEAD: u8 = 4;
// One for the left of each of these, and the next for the right.
pub const CLAV: u8 = 5;
pub const ARM: u8 = 7;
pub const FORE: u8 = 9;
pub const TWIST: u8 = 11;
pub const HAND: u8 = 13;
pub const THIGH: u8 = 15;
pub const SHIN: u8 = 17;
pub const FOOT: u8 = 19;
#[cfg(test)]
pub const TOE: u8 = 21;
/// Five fingers of three bones for the left hand, thumb first, then those of the right.
pub const FINGER: u8 = 23;
/// The lower half of the upper arm, which turns about itself with the elbow.
pub const ROLL: u8 = 53;
pub const EYE: u8 = 55;

pub fn finger(side: usize, which: usize, joint: usize) -> u8 {
    FINGER + (side * 15 + which * 3 + joint) as u8
}

/// +1 for the left, −1 for the right.
pub fn sign(side: usize) -> f32 {
    if side == 0 {
        1.0
    } else {
        -1.0
    }
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    /// Where every joint is at rest, those of what hangs too.
    pub joint: Vec<Vec3>,
    /// Which joint each hangs on.
    pub parent: Vec<usize>,
    /// On either side, the last joint of the hair that comes down farthest.
    pub ends: [u8; 2],
    /// Which way each hand goes at rest and which way its palm looks.
    hand: [[Vec3; 2]; 2],
}

impl Skeleton {
    pub fn new(joint: Vec<Vec3>, parent: Vec<usize>) -> Self {
        let at = |bone: u8| joint[bone as usize];
        let hand = [0, 1].map(|side| {
            let along = (at(finger(side, 2, 0)) - at(HAND + side as u8)).normalize_or(Vec3::NEG_Y);
            [along, (along.cross(Vec3::Z) * sign(side)).normalize_or(Vec3::NEG_Y)]
        });
        let ends = [1.0, -1.0].map(|side| {
            let low = |b: usize| joint[b].distance(at(HEAD));
            (CORE..joint.len()).filter(|&b| joint[b].x * side > 0.0 && hangs(&parent, b) == HEAD as usize).max_by(|&a, &b| low(a).total_cmp(&low(b))).unwrap_or(HEAD as usize) as u8
        });
        Self { joint, parent, ends, hand }
    }

    pub fn at(&self, bone: u8) -> Vec3 {
        self.joint[bone as usize]
    }
}

/// Which bone of the body a joint of something loose hangs from in the end.
pub fn hangs(parent: &[usize], mut joint: usize) -> usize {
    while joint >= CORE {
        joint = parent[joint];
    }
    joint
}

/// How far each finger is bent, thumb first: 0 straight, 1 closed.
pub type Grip = [f32; 5];

/// The bones whose turns a dance has, in its order: each against the one it hangs on.
pub const FLESH: [u8; 21] = [HIPS, SPINE, CHEST, NECK, HEAD, 5, 6, 7, 8, 9, 10, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22];

/// Where every bone is and how it is turned.
#[derive(Clone, Debug)]
pub struct Posed {
    pub at: [Vec3; CORE],
    pub turn: [Quat; CORE],
}

impl Posed {
    /// The figure as it was modelled.
    pub fn rest(bones: &Skeleton) -> Self {
        Self { at: std::array::from_fn(|i| bones.joint[i]), turn: [Quat::IDENTITY; CORE] }
    }

    fn set(&mut self, bone: u8, at: Vec3, turn: Quat) {
        self.at[bone as usize] = at;
        self.turn[bone as usize] = turn;
    }

    /// Where something is that goes with `bone` and was at `rest`.
    pub fn carry(&self, bones: &Skeleton, bone: u8, rest: Vec3) -> Vec3 {
        let i = bone as usize;
        self.at[i] + self.turn[i] * (rest - bones.joint[i])
    }

    /// Hangs `child` on `parent`, turned by `turn` more.
    fn hang(&mut self, bones: &Skeleton, parent: u8, child: u8, turn: Quat) {
        let at = self.carry(bones, parent, bones.at(child));
        let own = self.turn[parent as usize] * turn;
        self.set(child, at, own);
    }

    /// Every bone but what hangs loose, for hips at `root` and what [`FLESH`] says.
    pub fn of(bones: &Skeleton, root: Vec3, turns: &[Quat; FLESH.len()], grips: &[Grip; 2]) -> Self {
        let mut p = Self::rest(bones);
        for (&bone, &turn) in FLESH.iter().zip(turns) {
            if bone == HIPS {
                p.set(HIPS, root, turn);
            } else {
                p.hang(bones, bones.parent[bone as usize] as u8, bone, turn);
            }
        }
        p.hang(bones, HEAD, EYE, Quat::IDENTITY);
        p.hang(bones, HEAD, EYE + 1, Quat::IDENTITY);
        for (side, grip) in grips.iter().enumerate() {
            p.arm(bones, side, grip);
        }
        p
    }

    /// What of an arm turns about itself, shared out along it, and the fingers.
    fn arm(&mut self, bones: &Skeleton, side: usize, grip: &Grip) {
        let i = side as u8;
        let [along0, palm0] = bones.hand[side];
        let (shoulder0, elbow0) = (bones.at(ARM + i), bones.at(FORE + i));
        let (shoulder, full) = (self.at[(ARM + i) as usize], self.turn[(ARM + i) as usize]);
        // The shoulder takes little of what the arm turns about itself, the elbow all of it.
        let held = self.turn[(CLAV + i) as usize];
        let along = (elbow0 - shoulder0).normalize();
        let swung = Quat::from_rotation_arc((held * along).normalize(), (full * along).normalize()) * held;
        self.turn[(ARM + i) as usize] = swung.slerp(full, 0.25);
        self.set(ROLL + i, shoulder + full * (bones.at(ROLL + i) - shoulder0), full);
        // What the hand turns about the arm, the lower half of the arm takes most of.
        let (fore, hand) = (self.turn[(FORE + i) as usize], self.turn[(HAND + i) as usize]);
        let own = fore.inverse() * hand;
        let part = Vec3::new(own.x, own.y, own.z).dot(along0);
        let roll = Quat::from_xyzw(along0.x * part, along0.y * part, along0.z * part, own.w);
        let roll = if roll.length_squared() > 1e-6 { roll.normalize() } else { Quat::IDENTITY };
        self.set(TWIST + i, self.carry(bones, FORE + i, bones.at(TWIST + i)), fore * Quat::IDENTITY.slerp(roll, 0.62));
        let axis = along0.cross(palm0);
        for (which, &curl) in grip.iter().enumerate() {
            let [near, far, tip] = [0, 1, 2].map(|joint| finger(side, which, joint));
            let turns = if which == 0 {
                let thumb = (bones.at(tip) - bones.at(near)).normalize();
                let shut = (along0 * 0.62 + palm0 * 0.62 - Vec3::Z * 0.3).normalize();
                let turn = Quat::from_rotation_arc(thumb, shut);
                [0.3, 0.6, 0.6].map(|k| Quat::IDENTITY.slerp(turn, curl * k))
            } else {
                [1.35, 1.6, 0.95].map(|k| Quat::from_axis_angle(axis, curl * k))
            };
            for ((parent, child), turn) in [(HAND + i, near), (near, far), (far, tip)].into_iter().zip(turns) {
                self.hang(bones, parent, child, turn);
            }
        }
    }
}

/// Every bone, what hangs too.
#[derive(Clone, Debug)]
pub struct Whole {
    pub at: Vec<Vec3>,
    pub turn: Vec<Quat>,
}

impl Whole {
    /// As the figure was modelled.
    pub fn rest(bones: &Skeleton) -> Self {
        Self { at: bones.joint.clone(), turn: vec![Quat::IDENTITY; bones.joint.len()] }
    }
}

/// Where a bone takes a corner of the figure that is at `rest` with it: the rows of its matrix.
pub fn rows(at: Vec3, turn: Quat, rest: Vec3) -> [[f32; 4]; 3] {
    let m = Mat3::from_quat(turn).transpose();
    let off = at - turn * rest;
    [m.x_axis.extend(off.x).to_array(), m.y_axis.extend(off.y).to_array(), m.z_axis.extend(off.z).to_array()]
}
