//! The skeleton our singers hang on: where its joints are when nothing is asked of it, what a
//! stance asks, and where that puts every bone. Lengths are in metres, the figure faces +z and
//! its left hand is toward +x.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Quat, Vec3};

use super::sculpt::v;
use crate::kinetic::show::motion::{sat, smooth};

pub const BONES: usize = 64;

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
/// Five fingers of two bones for the left hand, thumb first, then those of the right.
pub const FINGER: u8 = 23;
/// Two lengths of cloth that hang from somewhere, of [`LINKS`] bones each.
pub const TRAIL: u8 = 43;
pub const LINKS: usize = 6;
/// Hair on the left, on the right, over the brow and at the back.
pub const LOCK: u8 = 55;
/// What floats behind the head.
pub const HALO: u8 = 59;

/// How long the arm and the leg are, joint to joint.
pub const ARM_LONG: [f32; 2] = [0.262, 0.238];
/// How far down the arms hang at rest: half way.
const SLOPE: f32 = std::f32::consts::FRAC_1_SQRT_2;

pub fn finger(side: usize, which: usize, joint: usize) -> u8 {
    FINGER + (side * 10 + which * 2 + joint) as u8
}

pub fn trail(which: usize, link: usize) -> u8 {
    TRAIL + (which * LINKS + link) as u8
}

/// +1 for the left, −1 for the right.
pub fn sign(side: usize) -> f32 {
    if side == 0 {
        1.0
    } else {
        -1.0
    }
}

/// Which way an arm goes at rest, which way its palm looks and where its thumb is.
pub fn arm_axes(side: usize) -> [Vec3; 3] {
    let s = sign(side);
    [v(SLOPE * s, -SLOPE, 0.0), v(-SLOPE * s, -SLOPE, 0.0), Vec3::Z]
}

/// A length of cloth: the bone it is sewn to, and where it runs at rest.
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    pub from: u8,
    pub points: [Vec3; LINKS + 1],
    /// Which way its face looks at rest.
    pub face: Vec3,
    /// How far each link is behind the one before it, in seconds.
    pub late: f32,
}

#[derive(Clone, Debug)]
pub struct Skeleton {
    pub joint: [Vec3; BONES],
    pub trails: [Trail; 2],
}

impl Skeleton {
    pub fn new(trails: [Trail; 2]) -> Self {
        let mut joint = [Vec3::ZERO; BONES];
        let mut put = |bone: u8, at: Vec3| joint[bone as usize] = at;
        put(HIPS, v(0.0, 0.95, 0.0));
        put(SPINE, v(0.0, 1.04, 0.0));
        put(CHEST, v(0.0, 1.17, -0.005));
        put(NECK, v(0.0, 1.395, -0.012));
        put(HEAD, v(0.0, 1.475, -0.008));
        for side in 0..2 {
            let s = sign(side);
            let i = side as u8;
            let [along, palm, thumb] = arm_axes(side);
            put(CLAV + i, v(0.025 * s, 1.365, 0.0));
            let shoulder = v(0.15 * s, 1.352, -0.008);
            let elbow = shoulder + along * ARM_LONG[0];
            let wrist = elbow + along * ARM_LONG[1];
            put(ARM + i, shoulder);
            put(FORE + i, elbow);
            put(TWIST + i, elbow + along * 0.12);
            put(HAND + i, wrist);
            put(THIGH + i, v(0.088 * s, 0.905, 0.0));
            put(SHIN + i, v(0.094 * s, 0.495, 0.012));
            put(FOOT + i, v(0.098 * s, 0.1, -0.012));
            put(TOE + i, v(0.104 * s, 0.032, 0.105));
            // Knuckles, and the joint after them.
            let base = wrist + along * 0.026 + thumb * 0.02 + palm * 0.006;
            put(finger(side, 0, 0), base);
            put(finger(side, 0, 1), base + (along * 0.74 + thumb * 0.67) * 0.034);
            for (k, (across, out, long)) in [(0.0235, 0.084, 0.034), (0.0075, 0.088, 0.037), (-0.0085, 0.085, 0.035), (-0.0235, 0.077, 0.028)].into_iter().enumerate() {
                let knuckle = wrist + along * out + thumb * across;
                put(finger(side, k + 1, 0), knuckle);
                put(finger(side, k + 1, 1), knuckle + along * long + thumb * across * 0.12);
            }
        }
        for (k, t) in trails.iter().enumerate() {
            for link in 0..LINKS {
                put(trail(k, link), t.points[link]);
            }
        }
        put(LOCK, v(0.066, 1.59, 0.0));
        put(LOCK + 1, v(-0.066, 1.59, 0.0));
        put(LOCK + 2, v(0.0, 1.645, 0.05));
        put(LOCK + 3, v(0.0, 1.6, -0.075));
        put(HALO, v(0.0, 1.6, -0.15));
        Self { joint, trails }
    }

    fn at(&self, bone: u8) -> Vec3 {
        self.joint[bone as usize]
    }
}

/// How far each finger is bent, thumb first: 0 straight, 1 closed.
pub type Grip = [f32; 5];
pub const OPEN: Grip = [0.1, 0.04, 0.05, 0.08, 0.12];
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
    /// Where the wrists are, from the middle of the chest at the height of the shoulders.
    pub hands: [[f32; 3]; 2],
    /// Once `settled`: how far round its shoulder each is, and how far off.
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
            let reach = Vec3::from(self.hands[side]) - v(bones.at(ARM).x, 0.0, 0.0);
            out.hands[side] = about(reach);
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
            let [along, palm0, _] = arm_axes(side);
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
    pub at: [Vec3; BONES],
    pub turn: [Quat; BONES],
}

/// Two directions as a frame: along the first, and the second as far as it is square to that.
fn frame(along: Vec3, toward: Vec3) -> Mat3 {
    let x = along.normalize_or(Vec3::Y);
    let y = (toward - x * toward.dot(x)).normalize_or(x.any_orthonormal_vector());
    Mat3::from_cols(x, y, x.cross(y))
}

/// The turn that takes one frame to another.
fn between(from: Mat3, to: Mat3) -> Quat {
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
        Self { at: bones.joint, turn: [Quat::IDENTITY; BONES] }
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
        for bone in LOCK..=HALO {
            p.hang(bones, HEAD, bone, Quat::IDENTITY);
        }
        for (k, t) in bones.trails.iter().enumerate() {
            for link in 0..LINKS {
                p.hang(bones, t.from, trail(k, link), Quat::IDENTITY);
            }
        }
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
        let [along0, palm0, _] = arm_axes(side);
        let shoulder0 = bones.at(ARM + i);
        let to = out((reached(s.hands[side]) + v(shoulder0.x * k, 0.0, 0.0)).to_array());
        // The shoulder goes up with an arm that does, and ahead with one that reaches there.
        let reach = to - v(shoulder0.x, 0.0, 0.0);
        let way = reach.normalize_or(Vec3::NEG_Y);
        let up = 26.0 * smooth((way.y + 0.15) / 1.15) + s.shrug[side] * 22.0;
        let ahead = 14.0 * smooth(way.z) - 8.0 * smooth(-way.z) + 16.0 * sat(-way.x * k);
        let clav = Quat::from_rotation_z((up * k).to_radians()) * Quat::from_rotation_y((-ahead * k).to_radians());
        self.hang(bones, CHEST, CLAV + i, clav);
        let shoulder = self.carry(bones, CLAV + i, shoulder0);
        let chest = self.turn[CHEST as usize];
        let middle = v(0.0, shoulder0.y, shoulder0.z);
        let target = self.carry(bones, CHEST, middle + to);
        let mut way = chest.inverse() * (target - shoulder);
        way.x *= k;
        let [down, round] = hangs(way.normalize_or(Vec3::NEG_Y));
        let pole = chest * out((down * s.elbows[side][0] + round * s.elbows[side][1]).to_array());
        let (elbow, wrist) = bend(shoulder, target, ARM_LONG, pole);
        let hinge = (wrist - shoulder).cross(pole);
        let hinge0 = along0.cross(Vec3::NEG_Z);
        let rest = frame(along0, hinge0);
        self.set(ARM + i, shoulder, between(rest, frame(elbow - shoulder, hinge)));
        let fore = between(rest, frame(wrist - elbow, hinge));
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
            let (near, far) = (finger(side, which, 0), finger(side, which, 1));
            let [a, b] = if which == 0 {
                let thumb = (bones.at(far) - bones.at(near)).normalize();
                let shut = (along0 * 0.62 + palm0 * 0.62 - Vec3::Z * 0.3).normalize();
                let turn = Quat::from_rotation_arc(thumb, shut);
                [Quat::IDENTITY.slerp(turn, curl * 0.8), Quat::IDENTITY.slerp(turn, curl * 0.7)]
            } else {
                [Quat::from_axis_angle(axis, curl * 1.45), Quat::from_axis_angle(axis, curl * 1.75)]
            };
            self.hang(bones, HAND + i, near, a);
            self.hang(bones, near, far, b);
        }
    }

    /// Where bone `i` takes a corner of the figure: the rows of its matrix.
    pub fn rows(&self, bones: &Skeleton, i: usize) -> [[f32; 4]; 3] {
        let m = Mat3::from_quat(self.turn[i]).transpose();
        let off = self.at[i] - self.turn[i] * bones.joint[i];
        [m.x_axis.extend(off.x).to_array(), m.y_axis.extend(off.y).to_array(), m.z_axis.extend(off.z).to_array()]
    }
}

/// Where the two lengths of cloth are, from where the figure was a little earlier: `was(s)`
/// is its trunk `s` seconds ago, and `now` a clock for the air that moves them.
pub fn drag(p: &mut Posed, bones: &Skeleton, clear: f32, now: f32, was: &dyn Fn(f32) -> Posed) {
    let past: Vec<Posed> = (0..=LINKS).map(|j| was(j as f32 * bones.trails[0].late)).collect();
    let facing = |p: &Posed, bone: u8| {
        let f = p.turn[bone as usize] * Vec3::Z;
        Quat::from_rotation_y(f.x.atan2(f.z))
    };
    for (k, t) in bones.trails.iter().enumerate() {
        let mut line = [Vec3::ZERO; LINKS + 1];
        line[0] = p.carry(bones, t.from, t.points[0]);
        for j in 1..=LINKS {
            let then = &past[j];
            let yaw = facing(then, t.from);
            let from = then.carry(bones, t.from, t.points[0]);
            // Turning flings it out.
            let before = facing(&past[j - 1], t.from);
            let fast = (yaw.angle_between(before) / t.late / 9.0).min(1.0);
            let mut off = yaw * (t.points[j] - t.points[0]);
            let down = off.y;
            let away = (off * v(1.0, 0.0, 1.0)).normalize_or(yaw * Vec3::NEG_Z);
            off += (away * -down * 0.75 + Vec3::Y * -down * 0.42) * fast;
            let wave = (now * 2.1 - j as f32 * 0.8 + k as f32 * 1.9).sin() * 0.011 * j as f32;
            let mut to = from + off + yaw * v(wave, 0.0, wave * 0.8);
            // Off the back, the hips and the legs.
            let (hips, chest) = (p.at[HIPS as usize], p.at[CHEST as usize]);
            let axis = if to.y > hips.y { hips.lerp(chest, sat((to.y - hips.y) / (chest.y - hips.y).max(0.05)) * 1.2) } else { hips };
            let from_axis = (to - axis) * v(1.0, 0.0, 1.0);
            if from_axis.length() < clear {
                to += (from_axis.normalize_or(facing(p, HIPS) * Vec3::NEG_Z)) * (clear - from_axis.length());
            }
            to.y = to.y.max(0.03);
            let long = t.points[j].distance(t.points[j - 1]);
            line[j] = line[j - 1] + (to - line[j - 1]).normalize_or(Vec3::NEG_Y) * long;
        }
        for j in 0..LINKS {
            let rest = frame(t.points[j + 1] - t.points[j], t.face);
            let yaw = facing(&past[j], t.from);
            p.set(trail(k, j), line[j], between(rest, frame(line[j + 1] - line[j], yaw * t.face)));
        }
    }
}

/// Hair and what floats behind the head come after the head does.
pub fn lag(p: &mut Posed, bones: &Skeleton, was: &dyn Fn(f32) -> Posed) {
    let head = p.turn[HEAD as usize];
    let near = was(0.07);
    let far = was(0.16);
    let behind = |then: &Posed, turned: f32, moved: f32| {
        let turn = Quat::IDENTITY.slerp(head.inverse() * then.turn[HEAD as usize], turned);
        // What moves one way leaves its hair on the other.
        let off = head.inverse() * (then.at[HEAD as usize] - p.at[HEAD as usize]) * moved;
        turn * Quat::from_rotation_z(off.x.clamp(-0.4, 0.4)) * Quat::from_rotation_x((-off.z).clamp(-0.4, 0.4))
    };
    let (side, back) = (behind(&near, 0.55, 2.4), behind(&near, 0.4, 1.8));
    let halo = behind(&far, 0.8, 0.8);
    for (bone, turn) in [(LOCK, side), (LOCK + 1, side), (LOCK + 2, back), (LOCK + 3, back), (HALO, halo)] {
        p.hang(bones, HEAD, bone, turn);
    }
    // It floats after the head, not on a stick.
    let slow = far.carry(bones, HEAD, bones.at(HALO));
    let i = HALO as usize;
    p.at[i] = p.at[i].lerp(slow, 0.35);
}
