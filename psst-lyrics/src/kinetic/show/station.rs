//! What stands in the world for one line of the song: its words as solid pieces, the props
//! that belong to them, and how the camera looks at it all over the time it is sung.

use std::{
    f32::consts::{PI, TAU},
    ops::Range,
    sync::Arc,
};

use glam::{Mat4, Quat, Vec3};

use super::{
    camera::{frame, Angle, Pose},
    letters::{Make, Word},
    motion::smoother,
    staging::Staging,
    world::Tones,
};
use crate::{
    kinetic::{film::Fx, lexicon::Life},
    space::{Body, How, MeshId, Stuff},
};

/// What a piece is made of. Colours are linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    pub face: [f32; 3],
    pub side: [f32; 3],
    pub stuff: Stuff,
    pub gloss: f32,
    /// How much its face keeps its own colour whatever the light does: 1 is flat print.
    pub keep: f32,
    pub glow: f32,
    pub make: Make,
}

impl Finish {
    pub fn body(&self, place: Mat4) -> Body {
        let mut b = Body::new(place);
        b.color = [self.face[0], self.face[1], self.face[2], 1.0];
        b.side = [self.side[0], self.side[1], self.side[2], 0.0];
        b.mat = [self.stuff as u32 as f32, self.gloss, self.keep, self.glow];
        b
    }

    /// The same colour on every side, for what is read all round.
    pub fn all_round(&self) -> Body {
        let mut b = self.body(Mat4::IDENTITY);
        b.side = [self.face[0], self.face[1], self.face[2], 0.0];
        b.mat[2] = 1.0 + self.keep.max(0.01);
        b
    }
}

/// How a piece arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Come {
    /// Out of the lens, onto its place, hard.
    Slam,
    /// From above, bouncing.
    Drop,
    /// Up out of the ground, letter by letter.
    Rise,
    /// Folds up from lying flat.
    Flip,
    /// Swings round like a door.
    Swing,
    /// Pushes out of the plane it stands on.
    Grow,
    /// In from the side, turning.
    Fly,
    /// Its letters fly together from all over.
    Gather,
    /// A letter at a time.
    Type,
    /// Sputters on like a tube.
    Flicker,
    /// Turns into place from edge-on.
    Turn,
    /// Pops up from nothing.
    Pop,
    /// Comes up softly.
    Fade,
}

impl Come {
    /// How long before its word is sung a piece of so many letters sets off, for most of it to
    /// be there with the voice.
    pub fn lead(self, letters: usize) -> f32 {
        // Letters that come one after the other: how long the last waits for the first.
        let late = |step: f32| (letters.min(9) as f32 - 1.0).max(0.0) * step * 0.6;
        match self {
            Come::Slam => 0.13,
            Come::Drop => 0.13 + late(0.022),
            Come::Rise => 0.13 + late(0.032),
            Come::Flip => 0.09 + late(0.03),
            Come::Turn => 0.13 + late(0.045),
            Come::Pop => 0.08 + late(0.022),
            Come::Gather => 0.3,
            Come::Fade => 0.28,
            Come::Fly => 0.17,
            Come::Swing | Come::Grow => 0.11,
            Come::Type => 0.06,
            Come::Flicker => 0.04,
        }
    }
}

/// How a piece leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Go {
    #[default]
    Stay,
    /// Drops through the floor.
    Drop,
    /// Comes apart, grain by grain.
    Dust,
    /// Its letters are blown away.
    Blast,
    /// Gone on the cut.
    Cut,
    /// Folds flat.
    Fold,
    /// Opens like a gate for the camera to go through.
    Part,
}

/// A word or a pictogram in the world.
#[derive(Clone, Debug)]
pub struct Piece {
    pub word: Arc<Word>,
    /// Which of the shot's words it is; none of them for a pictogram or a label.
    pub of: usize,
    /// From the middle of the word (x along it, y up, z out of its face) to the world.
    pub place: Mat4,
    /// Units to the em, and how deep its body goes.
    pub size: f32,
    pub deep: f32,
    pub finish: Finish,
    /// When it is sung; when it sets off to be there by then; how long it is held; when it goes.
    pub sung: f32,
    pub on: f32,
    pub hold: f32,
    pub off: f32,
    pub come: Come,
    pub go: Go,
    pub fx: Fx,
    pub life: Option<Life>,
    /// The word the line is built on.
    pub strong: bool,
    /// How much of it shows before it is sung.
    pub ghost: f32,
    /// Bent round an upright axis behind it: 1 over the radius.
    pub bend: f32,
    /// Copies trailing behind it: how many, and the step from one to the next.
    pub trail: (u8, Vec3),
    /// Where it stands in its phrase, for the way it parts.
    pub away: Vec3,
    pub seed: u32,
}

impl Piece {
    /// Its corners in the world.
    pub fn corners(&self) -> [Vec3; 4] {
        let (w, h) = (self.word.width() * self.size * 0.5, self.word.height() * self.size * 0.5);
        [[-w, -h], [w, -h], [w, h], [-w, h]].map(|[x, y]| self.place.transform_point3(Vec3::new(x, y, 0.0)))
    }

    pub fn middle(&self) -> Vec3 {
        self.place.w_axis.truncate()
    }

    pub fn radius(&self) -> f32 {
        (self.word.width().hypot(self.word.height()) * self.size + self.deep) * 0.5
    }
}

/// A body that belongs to a line: a block it stands on, a photograph, a lamp.
#[derive(Clone, Copy, Debug)]
pub struct Prop {
    pub mesh: MeshId,
    pub how: How,
    pub body: Body,
    pub place: Mat4,
    pub on: f32,
    pub off: f32,
    pub come: Come,
    pub go: Go,
    pub seed: u32,
}

/// From `at` (taking `dur` seconds over it) the camera frames some of the line's points.
#[derive(Clone, Debug)]
pub struct Look {
    pub at: f32,
    pub dur: f32,
    pub points: Range<usize>,
    /// Closer than the frame asks (above 1), or farther.
    pub zoom: f32,
    /// Turned left of the line's own angle by this much, and tilted up.
    pub turn: [f32; 2],
}

/// How the camera gets to a line from the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Travel {
    Cut,
    /// Flies there, setting off at `from` and taking `dur`, pulling back by `hump` on the way.
    Fly { from: f32, dur: f32, hump: f32 },
}

impl Travel {
    /// When the camera has come over from the line before to one that starts at `start`.
    pub fn there(self, start: f32) -> f32 {
        match self {
            Travel::Cut => start,
            Travel::Fly { from, dur, .. } => from + dur,
        }
    }

    /// When it leaves the line before.
    pub fn sets_off(self, start: f32) -> f32 {
        match self {
            Travel::Cut => start,
            Travel::Fly { from, .. } => from,
        }
    }
}

/// Something lands: when, where, how hard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knock {
    pub at: f32,
    pub place: Vec3,
    pub force: f32,
}

#[derive(Clone, Debug)]
pub struct Station {
    pub shot: usize,
    /// How it is set.
    pub staging: Staging,
    pub start: f32,
    pub end: f32,
    pub pieces: Vec<Piece>,
    pub props: Vec<Prop>,
    /// Where the line stands.
    pub base: Vec3,
    pub yaw: f32,
    /// What the looks frame.
    pub points: Vec<Vec3>,
    pub looks: Vec<Look>,
    /// The camera's angle as the line starts and as it ends.
    pub angle: [Angle; 2],
    /// Where in the picture the words go: left, bottom, right, top, each -1..1.
    pub safe: [f32; 4],
    pub travel: Travel,
    pub knocks: Vec<Knock>,
    /// How shallow the focus is, 0..1.
    pub soft: f32,
    /// How much closer the camera creeps from start to end.
    pub push: f32,
    /// It turns before the camera, as on a table, where the camera would go round it.
    pub table: bool,
    /// The ground the camera stays above.
    pub ground: f32,
    /// Its colours, and how far the lights go down for it.
    pub tones: Tones,
    pub dark: f32,
}

impl Piece {
    /// Its box in the picture `camera` takes, when all of it is in front of the lens.
    pub fn seen(&self, camera: &crate::space::Camera, aspect: f32) -> Option<[f32; 4]> {
        boxed(self.corners(), camera, aspect)
    }
}

/// The box a flat thing with these corners takes in the picture, when all of it is in front of
/// the lens.
pub fn boxed(corners: [Vec3; 4], camera: &crate::space::Camera, aspect: f32) -> Option<[f32; 4]> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for c in corners {
        let (x, y, z) = camera.project(c, aspect);
        if z <= 0.2 {
            return None;
        }
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    Some(b)
}

impl Prop {
    /// Its box in the picture.
    pub fn seen(&self, camera: &crate::space::Camera, aspect: f32) -> Option<[f32; 4]> {
        boxed([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]].map(|[x, y]| self.place.transform_point3(Vec3::new(x, y, 0.0))), camera, aspect)
    }

    pub fn middle(&self) -> Vec3 {
        self.place.w_axis.truncate()
    }
}

impl Station {
    /// The camera at song time `t`, on this line alone.
    pub fn pose(&self, t: f32, aspect: f32) -> Pose {
        let (mut pose, round) = self.posed(t, aspect);
        if self.table {
            // It stays in front, and the line comes round to it.
            pose.focus = self.base + Quat::from_rotation_y(-round) * (pose.focus - self.base);
            pose.angle.yaw -= round;
        }
        pose
    }

    /// How a line on a table has turned at `t`.
    pub fn spin(&self, t: f32, aspect: f32) -> Option<Mat4> {
        if !self.table {
            return None;
        }
        let (_, round) = self.posed(t, aspect);
        Some(Mat4::from_translation(self.base) * Mat4::from_rotation_y(-round) * Mat4::from_translation(-self.base))
    }

    /// The camera as it goes round the line, and how far round it has gone.
    fn posed(&self, t: f32, aspect: f32) -> (Pose, f32) {
        let p = (t - self.start) / (self.end - self.start).max(0.3);
        // On past the end at the pace it had, for as long as the camera takes to leave.
        let k = if p < 1.0 { p.max(-0.4) } else { 1.0 + (p - 1.0).min(0.6) * 0.7 };
        let angle = self.angle[0].mix(self.angle[1], k);
        let k_push = k.clamp(-0.4, 1.4) - 0.5;
        let mut pose: Option<Pose> = None;
        let mut round = 0.0;
        for look in &self.looks {
            let k = match pose {
                None => 1.0,
                Some(_) if t <= look.at => break,
                Some(_) => smoother((t - look.at) / look.dur.max(0.01)),
            };
            let mut angle = angle;
            angle.yaw += look.turn[0];
            angle.pitch += look.turn[1];
            let points = &self.points[look.points.clone()];
            let mut next = frame(points, angle, aspect, self.safe);
            // Never from under the ground.
            let low = ((next.focus.y - self.ground - 0.35) / next.dist).clamp(-0.9, 0.9).asin();
            if angle.pitch > low {
                angle.pitch = low;
                next = frame(points, angle, aspect, self.safe);
            }
            next.dist = (next.dist / look.zoom * (1.0 - self.push * k_push)).max(1.0);
            pose = Some(match pose {
                Some(p) if k < 1.0 => p.mix(&next, k),
                _ => next,
            });
            round += ((look.turn[0] - round + PI).rem_euclid(TAU) - PI) * k.min(1.0);
        }
        let pose = pose.unwrap_or(Pose {
            focus: self.base,
            dist: 10.0,
            angle,
        });
        (pose, round)
    }

    /// Moves everything from the line's own frame to where it stands in the world.
    pub fn stand(&mut self, base: Vec3, yaw: f32) {
        let m = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), base);
        for p in &mut self.pieces {
            p.place = m * p.place;
        }
        for p in &mut self.props {
            p.place = m * p.place;
        }
        for p in &mut self.points {
            *p = m.transform_point3(*p);
        }
        for k in &mut self.knocks {
            k.place = m.transform_point3(k.place);
        }
        for a in &mut self.angle {
            a.yaw += yaw;
        }
        self.base = m.transform_point3(self.base);
        self.yaw += yaw;
    }

    /// Its words, without pictograms, labels and ad-libs.
    pub fn words(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|p| p.of != usize::MAX && p.life.is_none())
    }

    /// When its first word is sung.
    pub fn first(&self) -> f32 {
        let first = self.words().map(|p| p.sung).fold(f32::MAX, f32::min);
        if first == f32::MAX {
            self.start
        } else {
            first
        }
    }

    /// When all of its words have been sung and read.
    pub fn read(&self) -> f32 {
        self.words().map(|p| p.sung + p.hold.clamp(0.2, 0.42)).fold(self.start, f32::max)
    }

}

/// The camera between two lines: on `from` until the way to `to` begins, then over to it.
pub fn between(from: &Pose, to: &Pose, k: f32, hump: f32) -> Pose {
    let e = smoother(k);
    let mut pose = from.mix(to, e);
    let arc = (e * (1.0 - e) * 4.0).max(0.0);
    let far = from.focus.distance(to.focus);
    pose.dist += arc * hump * far;
    // It leans into the turn and sees wider while it is quick.
    pose.angle.spread *= 1.0 + 0.22 * arc;
    let turn = to.angle.yaw - from.angle.yaw;
    pose.angle.roll += arc * (turn * 0.16).clamp(-0.12, 0.12);
    pose
}

/// How far a flight that sets off at `from` and takes `dur` has come at `t`.
pub fn flown(t: f32, from: f32, dur: f32) -> f32 {
    ((t - from) / dur.max(0.01)).clamp(0.0, 1.0)
}
