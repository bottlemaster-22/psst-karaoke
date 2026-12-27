//! The skeleton a singer hangs on: where its joints are when nothing is asked of it, what a
//! stance asks, and where that puts every bone. Lengths are in metres, the figure faces +z and
//! its left hand is toward +x.
//!
//! Stances are told for a figure of one size and fitted to whoever takes them.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Quat, Vec3};

use super::{loose::Chain, model::Hangs};
use crate::kinetic::show::motion::{sat, smooth};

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
pub const TOE: u8 = 21;
/// Five fingers of three bones for the left hand, thumb first, then those of the right.
pub const FINGER: u8 = 23;
/// The lower half of the upper arm, which turns about itself with the elbow.
pub const ROLL: u8 = 53;
pub const EYE: u8 = 55;

/// How far out the shoulders are and how long the arm is of the figure stances are told for.
const SHOULDER: f32 = 0.15;
const REACH: f32 = 0.5;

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

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    /// Where every joint is at rest, those of what hangs too.
    pub joint: Vec<Vec3>,
    pub chains: Vec<Chain>,
    /// At some heights: how far the body and what it wears reach to the side, ahead and back.
    girth: Vec<[f32; 4]>,
    /// How long the upper arm is, and the lower.
    arm: [f32; 2],
    /// Which way each hand goes at rest and which way its palm looks.
    hand: [[Vec3; 2]; 2],
    /// How thick her thighs are: at the top, at each third and at the knee.
    thigh: [f32; 4],
}

impl Skeleton {
    pub fn new(joint: Vec<Vec3>, hangs: &[Hangs], girth: Vec<[f32; 4]>, thigh: [f32; 4]) -> Self {
        let at = |bone: u8| joint[bone as usize];
        let hand = [0, 1].map(|side| {
            let along = (at(finger(side, 2, 0)) - at(HAND + side as u8)).normalize_or(Vec3::NEG_Y);
            [along, (along.cross(Vec3::Z) * sign(side)).normalize_or(Vec3::NEG_Y)]
        });
        let arm = [at(ARM).distance(at(FORE)), at(FORE).distance(at(HAND))];
        let chains = hangs.iter().map(|h| Chain::new(h, &joint)).collect();
        Self { joint, chains, girth, arm, hand, thigh }
    }

    pub fn at(&self, bone: u8) -> Vec3 {
        self.joint[bone as usize]
    }

    /// How far its arms reach, against those of the figure stances are told for.
    fn scale(&self) -> f32 {
        (self.arm[0] + self.arm[1]) / REACH
    }

    /// How thick a thigh is `k` of the way to the knee.
    pub fn thigh(&self, k: f32) -> f32 {
        let x = sat(k) * 3.0;
        let i = (x as usize).min(2);
        self.thigh[i] + (self.thigh[i + 1] - self.thigh[i]) * (x - i as f32)
    }

    /// How far out something `high` up at rest has to be to be clear of the body: to the side,
    /// and between where ahead and back.
    fn girth(&self, high: f32) -> [f32; 3] {
        let g = &self.girth;
        let i = g.partition_point(|r| r[0] < high).clamp(1, g.len().max(2) - 1);
        let (Some(a), Some(b)) = (g.get(i - 1), g.get(i)) else { return [0.0; 3] };
        let k = sat((high - a[0]) / (b[0] - a[0]).max(1e-3));
        [1, 2, 3].map(|n| a[n] + (b[n] - a[n]) * k)
    }

    /// `p`, told as at rest, as far out as it has to be to have `room` there.
    pub fn clear(&self, p: Vec3, room: f32) -> Vec3 {
        // The hand hangs lower than the wrist.
        let [a, b] = [self.girth(p.y), self.girth(p.y - 0.07)];
        let [side, ahead, back] = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2])];
        let (middle, deep) = ((ahead + back) / 2.0, (ahead - back) / 2.0 + room);
        let flat = glam::Vec2::new(p.x / (side + room), (p.z - middle) / deep);
        let far = flat.length();
        // Over the shoulders there is nothing in the way.
        let low = 1.0 - smooth((p.y - self.at(ARM).y + 0.02) / 0.1);
        let need = (1.0 - far).max(0.0) * low;
        if need <= 0.0 {
            return p;
        }
        let out = flat.normalize_or(glam::Vec2::Y) * (far + need);
        v(out.x * (side + room), p.y, middle + out.y * deep)
    }
}

/// How far each finger is bent, thumb first: 0 straight, 1 closed.
pub type Grip = [f32; 5];
pub const OPEN: Grip = [-0.12, 0.04, 0.05, 0.08, 0.12];
pub const EASY: Grip = [0.25, 0.22, 0.3, 0.36, 0.42];
pub const FIST: Grip = [1.0; 5];
pub const POINT: Grip = [0.8, 0.0, 1.0, 1.0, 1.0];
pub const VEE: Grip = [0.9, 0.0, 0.0, 1.0, 1.0];

/// What a moment of a dance asks for. Angles are in degrees: turned to the left, bowed, leaning
/// to the left. What there are two of comes for the left and then the right, and is told
/// outward from the middle.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Stance {
    /// How far the hips are from where they are when it stands straight.
    pub hips: [f32; 3],
    pub turn: [f32; 3],
    pub waist: [f32; 3],
    pub chest: [f32; 3],
    /// The head, against the whole figure: it stays where it looks whatever the rest does.
    pub head: [f32; 3],
    /// Where the wrists are, from the middle of the chest at the height of the shoulders; once
    /// `settled`, how far round its shoulder each is, and how far off.
    pub hands: [[f32; 3]; 2],
    /// Which way the elbows point; once `settled`, how far round the arm they are from where
    /// they hang by themselves.
    pub elbows: [[f32; 3]; 2],
    /// Which way the fingers point and the palms look, or nothing at all for hands that go on
    /// as the arm does; once `settled`, how the hand is turned against its arm, all of it in
    /// the first.
    pub fingers: [[f32; 3]; 2],
    pub palms: [[f32; 3]; 2],
    pub grips: [Grip; 2],
    /// The balls of the feet: outward, ahead and up from where they stand; toes turned out,
    /// heel up.
    pub feet: [[f32; 5]; 2],
    pub shrug: [f32; 2],
    /// The whole figure turned about, in turns, and off the floor.
    pub spin: f32,
    pub leap: f32,
}

const NUMBERS: usize = std::mem::size_of::<Stance>() / 4;

impl Stance {
    /// Standing, arms down.
    pub const REST: Stance = Stance {
        hips: [0.0, -0.012, 0.0],
        turn: [0.0; 3],
        waist: [0.0; 3],
        chest: [0.0; 3],
        head: [0.0; 3],
        hands: [[0.215, -0.485, 0.045]; 2],
        elbows: [[0.35, 0.0, -1.0]; 2],
        fingers: [[0.0; 3]; 2],
        palms: [[0.0; 3]; 2],
        grips: [EASY; 2],
        feet: [[0.0, 0.0, 0.0, 8.0, 0.0]; 2],
        shrug: [0.0; 2],
        spin: 0.0,
        leap: 0.0,
    };

    /// Says where the arms are in a way that can be gone over from pose to pose. A hand on the
    /// straight line from a hip to the roof would go through the shoulder, and an elbow or a
    /// palm told as a direction in the room flips when the arm swings through it: so a hand
    /// goes round its shoulder, an elbow round its arm, and a palm with it.
    pub fn settled(self, bones: &Skeleton) -> Self {
        let mut out = self;
        out.fingers = [[0.0; 3]; 2];
        out.palms = [[0.0; 3]; 2];
        for side in 0..2 {
            let reach = Vec3::from(self.hands[side]) - v(SHOULDER, 0.0, 0.0);
            out.hands[side] = about(reach * bones.scale());
            let [down, round] = hangs(reach.normalize_or(Vec3::NEG_Y));
            let to = Vec3::from(self.elbows[side]);
            let flat = glam::Vec2::new(to.dot(down), to.dot(round)).normalize_or(glam::Vec2::X);
            out.elbows[side] = [flat.x, flat.y, 0.0];
        }
        for side in 0..2 {
            let (i, k) = (side as u8, sign(side));
            let outward = |a: [f32; 3]| v(a[0] * k, a[1], a[2]);
            let (fingers, palm) = (outward(self.fingers[side]), outward(self.palms[side]));
            if fingers.length() < 0.5 || palm.length() < 0.5 {
                continue;
            }
            let mut p = Posed::rest(bones);
            p.arm(bones, &out, side);
            let [along, palm0] = bones.hand[side];
            let fore = p.turn[(FORE + i) as usize];
            let mut hand = between(frame(along, palm0), frame(fingers, palm));
            // No wrist bends farther than this.
            let bent = (hand * along).angle_between(fore * along);
            let most = 1.3;
            if bent > most {
                let back = Quat::from_rotation_arc((hand * along).normalize(), (fore * along).normalize());
                hand = Quat::IDENTITY.slerp(back, (bent - most) / bent) * hand;
            }
            let turn = fore.inverse() * hand;
            let turn = if turn.w < 0.0 { -turn } else { turn }.normalize().to_scaled_axis();
            out.fingers[side] = [turn.x, turn.y * k, turn.z * k];
        }
        out
    }

    pub fn numbers(&self) -> &[f32; NUMBERS] {
        bytemuck::cast_ref(self)
    }

    fn numbers_mut(&mut self) -> &mut [f32; NUMBERS] {
        bytemuck::cast_mut(self)
    }

    /// Part of the way to another.
    pub fn toward(&self, to: &Stance, k: f32) -> Stance {
        let mut out = *self;
        for (a, b) in out.numbers_mut().iter_mut().zip(to.numbers()) {
            *a += (b - *a) * k;
        }
        out
    }

    /// The same the other way about.
    pub fn mirrored(&self) -> Stance {
        let mut m = *self;
        m.hips[0] = -m.hips[0];
        for a in [&mut m.turn, &mut m.waist, &mut m.chest, &mut m.head] {
            a[0] = -a[0];
            a[2] = -a[2];
        }
        m.hands.swap(0, 1);
        m.elbows.swap(0, 1);
        m.fingers.swap(0, 1);
        m.palms.swap(0, 1);
        m.grips.swap(0, 1);
        m.feet.swap(0, 1);
        m.shrug.swap(0, 1);
        m.spin = -m.spin;
        m
    }
}

/// Turned to the left, bowed, leaning to the left.
pub fn angles(a: [f32; 3]) -> Quat {
    let [yaw, bow, lean] = a.map(f32::to_radians);
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(bow) * Quat::from_rotation_z(-lean)
}

/// Where every bone is and how it is turned.
#[derive(Clone, Debug)]
pub struct Posed {
    pub at: [Vec3; CORE],
    pub turn: [Quat; CORE],
}

/// Two directions as a frame: along the first, and the second as far as it is square to that.
pub fn frame(along: Vec3, toward: Vec3) -> Mat3 {
    let x = along.normalize_or(Vec3::Y);
    let y = (toward - x * toward.dot(x)).normalize_or(x.any_orthonormal_vector());
    Mat3::from_cols(x, y, x.cross(y))
}

/// The turn that takes one frame to another.
pub fn between(from: Mat3, to: Mat3) -> Quat {
    Quat::from_mat3(&(to * from.transpose())).normalize()
}

/// Which way an elbow hangs of an arm that reaches `way`, told outward, and what is square to
/// both: it goes round with the arm, the shortest way from where that reaches ahead and out.
fn hangs(way: Vec3) -> [Vec3; 2] {
    let down = Quat::from_rotation_arc(AHEAD, way) * Vec3::NEG_Y;
    [down, way.cross(down)]
}

/// Where an arm reaches most easily, ahead and out, and square to that out to the back.
const AHEAD: Vec3 = Vec3::new(std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2);
const ASIDE: Vec3 = Vec3::new(std::f32::consts::FRAC_1_SQRT_2, 0.0, -std::f32::consts::FRAC_1_SQRT_2);

/// Where a hand is round its shoulder: how far up and how far out to the back of `AHEAD`, in
/// radians, and how far off.
fn about(reach: Vec3) -> [f32; 3] {
    let way = reach.normalize_or(AHEAD);
    let angle = way.dot(AHEAD).clamp(-1.0, 1.0).acos();
    let flat = glam::Vec2::new(way.y, way.dot(ASIDE)).normalize_or_zero() * angle;
    [flat.x, flat.y, reach.length()]
}

/// And back again.
fn reached(at: [f32; 3]) -> Vec3 {
    let angle = at[0].hypot(at[1]);
    let flat = if angle > 1e-4 { angle.sin() / angle } else { 1.0 };
    (AHEAD * angle.cos() + (Vec3::Y * at[0] + ASIDE * at[1]) * flat) * at[2]
}

/// Where the middle joint of a limb goes that reaches from `from` toward `to` and bends toward
/// `pole`, and where its end comes to be.
fn bend(from: Vec3, to: Vec3, long: [f32; 2], pole: Vec3) -> (Vec3, Vec3) {
    let [a, b] = long;
    let far = to - from;
    let way = far.normalize_or(Vec3::NEG_Y);
    let d = far.length().clamp((a - b).abs() + 0.02, (a + b) * 0.9995);
    let along = (a * a - b * b + d * d) / (2.0 * d);
    let out = (a * a - along * along).max(0.0).sqrt();
    let side = (pole - way * pole.dot(way)).normalize_or(way.any_orthonormal_vector());
    (from + way * along + side * out, from + way * d)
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

    /// The feet and what is above them down to the head, without the arms: all that whatever
    /// hangs on the figure has to know about it.
    pub fn trunk(bones: &Skeleton, s: &Stance) -> Self {
        let mut p = Self::rest(bones);
        let base = Quat::from_rotation_y(s.spin * std::f32::consts::TAU);
        let up = Vec3::Y * s.leap;
        for side in 0..2 {
            let i = side as u8;
            let k = sign(side);
            let [out, ahead, lift, yaw, heel] = s.feet[side];
            let (ankle, ball) = (bones.at(FOOT + i), bones.at(TOE + i));
            let turned = Quat::from_rotation_y((yaw * k).to_radians());
            let tilt = turned * Quat::from_rotation_x(heel.to_radians());
            let foot = v(ball.x + out * k, ball.y + lift, ball.z + ahead);
            // On its toes it turns about the ball of the foot, on its heel about that.
            let (ankle_at, ball_at) = if heel >= 0.0 {
                (foot + tilt * (ankle - ball), foot)
            } else {
                let back = v(ankle.x, 0.0, ankle.z - 0.05);
                let on = foot + turned * (back - ball);
                (on + tilt * (ankle - back), on + tilt * (ball - back))
            };
            p.set(FOOT + i, up + base * ankle_at, base * tilt);
            p.set(TOE + i, up + base * ball_at, base * if heel > 0.0 { turned } else { tilt });
        }
        let turn = base * angles(s.turn);
        let mut at = up + base * (bones.at(HIPS) + Vec3::from(s.hips));
        // The hips come down as far as the legs need to reach the floor.
        let long = bones.at(THIGH).distance(bones.at(SHIN)) + bones.at(SHIN).distance(bones.at(FOOT));
        for side in 0..2 {
            let i = side as u8;
            let hip = at + turn * (bones.at(THIGH + i) - bones.at(HIPS));
            let foot = p.at[(FOOT + i) as usize];
            let across = (hip - foot) * v(1.0, 0.0, 1.0);
            let most = ((long * 0.996).powi(2) - across.length_squared()).max(0.0).sqrt();
            let over = hip.y - foot.y - most;
            // A foot in the air can wait.
            at.y -= over.max(0.0) * (1.0 - smooth((s.feet[side][2] - 0.02) / 0.1));
        }
        p.set(HIPS, at, turn);
        p.hang(bones, HIPS, SPINE, angles(s.waist));
        p.hang(bones, SPINE, CHEST, angles(s.chest));
        // It looks where it is told to as far as a neck allows.
        let chest = p.turn[CHEST as usize];
        let mut head = base * angles(s.head);
        let much = chest.angle_between(head);
        let most = 1.25;
        if much > most {
            head = chest.slerp(head, most / much);
        }
        let neck = chest.slerp(head, 0.5);
        p.set(NECK, p.carry(bones, CHEST, bones.at(NECK)), neck);
        p.set(HEAD, p.carry(bones, NECK, bones.at(HEAD)), head);
        p
    }

    /// Every bone but what hangs loose.
    pub fn of(bones: &Skeleton, s: &Stance) -> Self {
        let mut p = Self::trunk(bones, s);
        let base = Quat::from_rotation_y(s.spin * std::f32::consts::TAU);
        for side in 0..2 {
            p.leg(bones, s, side, base);
            p.arm(bones, s, side);
        }
        p.hang(bones, HEAD, EYE, Quat::IDENTITY);
        p.hang(bones, HEAD, EYE + 1, Quat::IDENTITY);
        p
    }

    fn leg(&mut self, bones: &Skeleton, s: &Stance, side: usize, base: Quat) {
        let i = side as u8;
        let k = sign(side);
        let (hip0, knee0, foot0) = (bones.at(THIGH + i), bones.at(SHIN + i), bones.at(FOOT + i));
        let hip = self.carry(bones, HIPS, hip0);
        let foot = self.at[(FOOT + i) as usize];
        let long = [hip0.distance(knee0), knee0.distance(foot0)];
        // Knees go where the toes go, and a little apart.
        let yaw = (s.feet[side][3] * k * 0.8 + s.turn[0] * 0.35).to_radians();
        let pole = base * Quat::from_rotation_y(yaw) * v(0.1 * k, 0.0, 1.0);
        let (knee, end) = bend(hip, foot, long, pole);
        let hinge = (end - hip).cross(pole);
        let hinge0 = (foot0 - hip0).cross(Vec3::Z);
        self.set(THIGH + i, hip, between(frame(knee0 - hip0, hinge0), frame(knee - hip, hinge)));
        self.set(SHIN + i, knee, between(frame(foot0 - knee0, hinge0), frame(end - knee, hinge)));
        if end.distance(foot) > 1e-4 {
            // Too far for the leg: the foot comes along.
            let off = end - foot;
            self.at[(FOOT + i) as usize] += off;
            self.at[(TOE + i) as usize] += off;
        }
    }

    fn arm(&mut self, bones: &Skeleton, s: &Stance, side: usize) {
        let i = side as u8;
        let k = sign(side);
        let out = |a: [f32; 3]| v(a[0] * k, a[1], a[2]);
        let [along0, palm0] = bones.hand[side];
        let (shoulder0, elbow0, wrist0) = (bones.at(ARM + i), bones.at(FORE + i), bones.at(HAND + i));
        let middle = v(0.0, shoulder0.y, shoulder0.z);
        let to = bones.clear(middle + out((reached(s.hands[side]) + v(shoulder0.x * k, 0.0, 0.0)).to_array()), 0.035) - middle;
        // The shoulder goes up with an arm that does, and ahead with one that reaches there.
        let reach = to - v(shoulder0.x, 0.0, 0.0);
        let way = reach.normalize_or(Vec3::NEG_Y);
        let up = 26.0 * smooth((way.y + 0.15) / 1.15) + s.shrug[side] * 22.0;
        let ahead = 14.0 * smooth(way.z) - 8.0 * smooth(-way.z) + 16.0 * sat(-way.x * k);
        let clav = Quat::from_rotation_z((up * k).to_radians()) * Quat::from_rotation_y((-ahead * k).to_radians());
        self.hang(bones, CHEST, CLAV + i, clav);
        let shoulder = self.carry(bones, CLAV + i, shoulder0);
        let chest = self.turn[CHEST as usize];
        let target = self.carry(bones, CHEST, middle + to);
        let mut way = chest.inverse() * (target - shoulder);
        way.x *= k;
        let [down, round] = hangs(way.normalize_or(Vec3::NEG_Y));
        let pole = chest * out((down * s.elbows[side][0] + round * s.elbows[side][1]).to_array());
        let (elbow, wrist) = bend(shoulder, target, bones.arm, pole);
        let hinge = (wrist - shoulder).cross(pole);
        let hinge0 = (wrist0 - shoulder0).cross(Vec3::NEG_Z);
        // The shoulder takes little of what the arm turns about itself, the elbow all of it.
        let held = self.turn[(CLAV + i) as usize];
        let swung = Quat::from_rotation_arc((held * (elbow0 - shoulder0)).normalize(), (elbow - shoulder).normalize()) * held;
        let full = between(frame(elbow0 - shoulder0, hinge0), frame(elbow - shoulder, hinge));
        self.set(ARM + i, shoulder, swung.slerp(full, 0.25));
        let down = bones.at(ROLL + i) - shoulder0;
        self.set(ROLL + i, shoulder + full * down, full);
        let fore = between(frame(wrist0 - elbow0, hinge0), frame(wrist - elbow, hinge));
        self.set(FORE + i, elbow, fore);
        // The hand goes on where the arm ends unless told otherwise.
        let turned = s.fingers[side];
        let hand = fore * Quat::from_scaled_axis(v(turned[0], turned[1] * k, turned[2] * k));
        // What the hand turns about the arm, the lower half of the arm takes most of.
        let own = fore.inverse() * hand;
        let part = v(own.x, own.y, own.z).dot(along0);
        let roll = Quat::from_xyzw(along0.x * part, along0.y * part, along0.z * part, own.w);
        let roll = if roll.length_squared() > 1e-6 { roll.normalize() } else { Quat::IDENTITY };
        let twist = fore * Quat::IDENTITY.slerp(roll, 0.62);
        self.set(TWIST + i, self.carry(bones, FORE + i, bones.at(TWIST + i)), twist);
        self.set(HAND + i, wrist, hand);
        let axis = along0.cross(palm0);
        for which in 0..5 {
            let curl = s.grips[side][which];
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

/// Where a bone takes a corner of the figure that is at `rest` with it: the rows of its matrix.
pub fn rows(at: Vec3, turn: Quat, rest: Vec3) -> [[f32; 4]; 3] {
    let m = Mat3::from_quat(turn).transpose();
    let off = at - turn * rest;
    [m.x_axis.extend(off.x).to_array(), m.y_axis.extend(off.y).to_array(), m.z_axis.extend(off.z).to_array()]
}
