//! What stands in the world for one line of the song: its words as solid pieces, the props
//! that belong to them, and how the camera looks at it all over the time it is sung.

use std::{
    f32::consts::{PI, TAU},
    ops::Range,
    sync::Arc,
};

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    camera::{frame, Angle, Pose},
    crew::Who,
    letters::{Make, Word},
    motion::{lerp, sat, smooth, smoother},
    singers::{Place, Share},
    staging::Staging,
    world::{luma, mix, Rig, Tones},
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

    /// A lit face for letters with narrow gaps, whose glow would close them: the front stays flat
    /// and nearly white with a third of the light, and the colour burns along the sides.
    pub fn along_the_rim(self) -> Self {
        if self.stuff != Stuff::Glow || self.make == Make::Tube || self.rimmed() {
            return self;
        }
        const FRONT: f32 = 0.7;
        // Yellow and the like are as light as the front itself: less of those.
        let burn = (0.42 / luma(self.face).max(0.05)).min(self.glow.max(1.0) / self.face.into_iter().fold(0.05, f32::max));
        Self {
            face: mix(self.face, [1.0, 0.97, 0.92], 0.8),
            side: self.face.map(|c| c * burn / FRONT),
            glow: FRONT,
            keep: 0.0,
            ..self
        }
    }

    /// Whether the light is along its sides: no other lit face goes without any white in the
    /// middle of its strokes.
    pub fn rimmed(&self) -> bool {
        self.stuff == Stuff::Glow && self.keep == 0.0
    }

    /// The same colour on every side, for what is read all round.
    pub fn all_round(&self) -> Body {
        let mut b = self.body(Mat4::IDENTITY);
        if self.stuff == Stuff::Lamps {
            // A screen is one on every side as it is.
            return b;
        }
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
    /// There at once, too large, and down to its size: for the first frame after a cut.
    Hit,
    /// Comes up softly.
    Fade,
    /// Over from the top of the die it is on, as that rolls by a quarter.
    Roll,
    /// There from the start, unlit, and lights up where it stands.
    Light,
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
            Come::Hit => 0.05,
            Come::Roll => 0.17,
            Come::Type => 0.06,
            Come::Flicker => 0.04,
            Come::Light => super::still::EARLY,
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
    /// Under the die it is on, as that rolls by a quarter.
    Roll,
    /// A side of a column that turns to its next one.
    Turn,
    /// Knocked away with what it is on, both in one piece.
    Tumble,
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
    /// Bent round an upright axis behind it: 1 over the radius.
    pub bend: f32,
    /// Copies trailing behind it: how many, and the step from one to the next.
    pub trail: (u8, Vec3),
    /// Where it stands in its phrase, for the way it parts; for one on a die, where the middle
    /// of that is from it.
    pub away: Vec3,
    /// How it slides along all the while, in units a second.
    pub drift: Vec3,
    /// Which level of a dive it belongs to.
    pub level: u8,
    /// Above 0 it is not the word but the glass it will stand in, there before it is sung.
    pub ghost: f32,
    /// The strip of card it is printed on, for what is thrown in round a line.
    pub plate: Option<Plate>,
    pub seed: u32,
}

/// A strip of card behind a word: how far it reaches, from the middle of the word, how thick
/// it is and its colour.
#[derive(Clone, Copy, Debug)]
pub struct Plate {
    pub low: Vec2,
    pub high: Vec2,
    pub deep: f32,
    pub color: [f32; 3],
}

impl Piece {
    /// Its corners in the world, with those of what it is printed on.
    pub fn corners(&self) -> [Vec3; 4] {
        let half = Vec2::new(self.word.width(), self.word.height()) * self.size * 0.5;
        let (a, b) = self.plate.map_or((-half, half), |p| (p.low, p.high));
        [[a.x, a.y], [b.x, a.y], [b.x, b.y], [a.x, b.y]].map(|[x, y]| self.place.transform_point3(Vec3::new(x, y, 0.0)))
    }

    /// Its corners at the largest it gets while it is sung, which the picture has to hold.
    pub fn reach(&self) -> [Vec3; 4] {
        let (grow, out) = match self.fx {
            Fx::Stretch => (Vec2::new(1.27, 1.0), self.deep * 1.5),
            Fx::Big => (Vec2::splat(1.24), 0.0),
            _ => return self.corners(),
        };
        let half = Vec2::new(self.word.width(), self.word.height()) * self.size * 0.5 * grow;
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| self.place.transform_point3(Vec3::new(x * half.x, y * half.y, out)))
    }

    pub fn middle(&self) -> Vec3 {
        self.place.w_axis.truncate()
    }

    pub fn radius(&self) -> f32 {
        (self.word.width().hypot(self.word.height()) * self.size + self.deep) * 0.5 * self.place.x_axis.truncate().length()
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
    /// For one that flies on: where from, off its place.
    pub from: Vec3,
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
    /// Rolled further by this much, and the lens this much wider.
    pub roll: f32,
    pub lens: f32,
    /// The camera is there at once.
    pub cut: bool,
    /// So close that what stands beside is meant to be cut off.
    pub tight: bool,
    /// Goes along with whoever dances there: with where they are at 0, with their head at 1.
    pub near: Option<f32>,
    /// With whom of them, a bit for each there is (`Who::ALL`); with all of them for none.
    pub whom: u8,
}

impl Look {
    /// Moves there to frame `points`.
    pub fn new(at: f32, dur: f32, points: Range<usize>) -> Self {
        Self {
            at,
            dur,
            points,
            zoom: 1.0,
            turn: [0.0; 2],
            roll: 0.0,
            lens: 1.0,
            cut: false,
            tight: false,
            near: None,
            whom: 0,
        }
    }
}

/// One level of a dive: its frame in the frame of the level before it.
#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub place: Mat4,
    pub scale: f32,
    pub turn: f32,
}

/// What a line that moves before the camera does to its pieces.
#[derive(Clone, Copy, Debug)]
pub enum Carry {
    /// It stands still.
    Still,
    /// All of it is turned.
    Turned(Mat4),
    /// The level the camera is on, with the ones before and after it.
    Dive { level: usize, by: [Mat4; 3] },
}

impl Carry {
    /// Where a piece of `level` is taken, or `None` when it is not there at all.
    pub fn of(&self, level: u8) -> Option<Mat4> {
        match self {
            Carry::Still => Some(Mat4::IDENTITY),
            Carry::Turned(m) => Some(*m),
            Carry::Dive { level: on, by } => {
                let k = level as i32 - *on as i32 + 1;
                (0..3).contains(&k).then(|| by[k as usize])
            }
        }
    }

    pub fn still(&self) -> bool {
        matches!(self, Carry::Still)
    }
}

/// How the camera gets to a line from the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Travel {
    Cut,
    /// Flies there, setting off at `from` and taking `dur`, pulling back by `hump` on the way
    /// and rolling over `rolls` times.
    Fly { from: f32, dur: f32, hump: f32, rolls: f32 },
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
    /// How far the camera goes meanwhile, and what it looks at with it.
    pub slide: Vec3,
    /// It turns before the camera, as on a table, where the camera would go round it.
    pub table: bool,
    /// The levels of a dive, one look to each; none for a line that is not one.
    pub levels: Vec<Level>,
    /// The light of a line that has cut away from its world to a ground of its own.
    pub apart: Option<Rig>,
    /// The ground the camera stays above.
    pub ground: f32,
    /// Its colours, and how far the lights go down for it.
    pub tones: Tones,
    pub dark: f32,
    /// Who comes at the camera as it ends.
    pub pounce: Option<Who>,
    /// How it shares the picture with whoever sings it, and where they stand.
    pub share: Option<Share>,
    pub places: Vec<Place>,
    /// The line is arranged round whoever sings it, each of its pictures for itself.
    pub home: bool,
    /// From when to when it is dark, all but their outlines.
    pub gloom: Option<[f32; 2]>,
    /// The wall behind a line on a ground of its own: nobody stands beyond it.
    pub wall: Option<f32>,
    /// On a printed page, the colour of what is printed on it.
    pub print: Option<[f32; 3]>,
}

impl Piece {
    /// How its letters are made: one that is going to run needs more corners than others.
    pub fn make(&self) -> Make {
        if self.fx == Fx::Melt && self.finish.make != Make::Tube {
            Make::Soft
        } else {
            self.finish.make
        }
    }

    /// Its box in the picture `camera` takes, when all of it is in front of the lens.
    pub fn seen(&self, camera: &crate::space::Camera, aspect: f32) -> Option<[f32; 4]> {
        boxed(self.corners(), camera, aspect)
    }
}

/// How much of the box `a` the box `b` lies over.
pub fn overlaid(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let over = (b[2].min(a[2]) - b[0].max(a[0])).max(0.0) * (b[3].min(a[3]) - b[1].max(a[1])).max(0.0);
    over / ((a[2] - a[0]) * (a[3] - a[1])).max(1e-4)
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
    /// The line set the other way round, for scripts that run from right to left: where things
    /// stand is mirrored, the things are not.
    pub fn mirror(&mut self) {
        let flip = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        for p in &mut self.pieces {
            p.place = flip * p.place * flip;
            p.trail.1.x = -p.trail.1.x;
            p.away.x = -p.away.x;
            p.drift.x = -p.drift.x;
        }
        for p in &mut self.props {
            p.place = flip * p.place * flip;
            p.from.x = -p.from.x;
        }
        for p in self.points.iter_mut().chain(self.knocks.iter_mut().map(|k| &mut k.place)).chain([&mut self.slide]) {
            p.x = -p.x;
        }
        for l in &mut self.looks {
            l.turn[0] = -l.turn[0];
            l.roll = -l.roll;
        }
        for a in &mut self.angle {
            a.yaw = -a.yaw;
            a.roll = -a.roll;
        }
        for l in &mut self.levels {
            l.place = flip * l.place * flip;
            l.turn = -l.turn;
        }
        self.safe = [-self.safe[2], self.safe[1], -self.safe[0], self.safe[3]];
        self.share = self.share.map(|s| s.mirrored());
        for p in &mut self.places {
            p.spot.foot.x = -p.spot.foot.x;
            p.spot.yaw = -p.spot.yaw;
        }
    }

    /// The camera at song time `t`, on this line alone.
    pub fn pose(&self, t: f32, aspect: f32) -> Pose {
        if !self.levels.is_empty() {
            return self.dive(t, aspect).0;
        }
        let (mut pose, round) = self.posed(t, aspect);
        if self.table {
            // It stays in front, and the line comes round to it.
            pose.focus = self.base + Quat::from_rotation_y(-round) * (pose.focus - self.base);
            pose.angle.yaw -= round;
        }
        pose
    }

    /// Where the line itself has gone at `t`, for one that moves before the camera.
    pub fn carry(&self, t: f32, aspect: f32) -> Carry {
        if !self.levels.is_empty() {
            return self.dive(t, aspect).1;
        }
        if !self.table {
            return Carry::Still;
        }
        let (_, round) = self.posed(t, aspect);
        Carry::Turned(Mat4::from_translation(self.base) * Mat4::from_rotation_y(-round) * Mat4::from_translation(-self.base))
    }

    /// How much larger a dive has made things at `t` than they were at `t0`.
    pub fn grown(&self, t0: f32, t: f32, aspect: f32) -> f32 {
        if self.levels.is_empty() {
            return 1.0;
        }
        (self.dive(t, aspect).2 - self.dive(t0, aspect).2).exp()
    }

    /// Until when a piece is there to be read: cut away, or gone past on the way into the next
    /// phrase of a dive.
    pub fn until(&self, p: &Piece) -> f32 {
        match self.levels.is_empty() {
            true => p.off,
            false => p.off.min(self.looks.get(p.level as usize + 1).map_or(f32::MAX, |l| l.at + 0.06)),
        }
    }

    /// With whom the camera goes along at `t`, where that is not everybody.
    pub fn whom(&self, t: f32) -> u8 {
        self.looks.iter().take_while(|l| l.at <= t).last().map_or(0, |l| l.whom)
    }

    /// How the camera goes along with whoever dances here at `t`.
    pub fn follows(&self, t: f32) -> (f32, f32) {
        let mut now: Option<(f32, f32)> = None;
        for look in &self.looks {
            // The same way the looks themselves follow each other.
            let k = match now {
                None => 1.0,
                Some(_) if t < look.at || (t == look.at && !look.cut) => break,
                Some(_) if look.cut => 1.0,
                Some(_) => smoother((t - look.at) / look.dur.max(0.01)),
            };
            let own = look.near.map_or((0.0, 0.0), |near| (1.0, near));
            now = Some(now.map_or(own, |was| (lerp(was.0, own.0, k), lerp(was.1, own.1, k))));
        }
        now.unwrap_or_default()
    }

    /// When what is seen at `t` without a cut begins and ends.
    pub fn take(&self, t: f32) -> [f32; 2] {
        let cuts = || self.looks.iter().skip(1).filter(|l| l.cut).map(|l| l.at);
        [cuts().filter(|c| *c <= t).fold(self.start, f32::max), cuts().filter(|c| *c > t).fold(self.end, f32::min)]
    }

    /// Whether the camera has cut within the line between `t0` and `t`.
    pub fn cuts(&self, t0: f32, t: f32) -> bool {
        self.looks.iter().skip(1).any(|l| l.cut && l.at > t0 && l.at <= t)
    }

    /// Down through the letters of a line, each phrase on the face of a letter of the one
    /// before: the camera stands still and the levels grow past it, so that it can go on
    /// for ever without running out of numbers. The camera, where each level is, and the
    /// logarithm of how much has been gone through.
    fn dive(&self, t: f32, aspect: f32) -> (Pose, Carry, f32) {
        let n = self.levels.len();
        let (mut on, mut e) = (0, 0.0);
        for k in 1..n {
            let l = &self.looks[k];
            if t <= l.at {
                break;
            }
            let p = sat((t - l.at) / l.dur.max(0.01));
            if p < 1.0 {
                // Off at once and into it: half the way is gone before it is noticed.
                e = smooth(p.powf(0.8));
                break;
            }
            on = k;
        }
        let k = sat((t - self.start) / (self.end - self.start).max(0.3));
        let angle = self.angle[0].mix(self.angle[1], k);
        // Creeps closer while a level is on.
        let own = |k: usize| {
            let l = &self.looks[k];
            let mut pose = frame(&self.points[l.points.clone()], angle, aspect, self.safe);
            let since = (t - l.at - if k == 0 { 0.0 } else { l.dur }).max(0.0);
            pose.dist = (pose.dist / l.zoom * (1.0 - 0.07 * (since / 1.2).min(2.0))).max(0.5);
            pose
        };
        let here = own(on);
        let (focus, dist, turn, stand) = if e > 0.0 {
            let next = own(on + 1);
            let l = &self.levels[on + 1];
            let (to, d1, d0) = (l.place.transform_point3(next.focus), next.dist * l.scale, here.dist);
            let d = (d0.ln() * (1.0 - e) + d1.ln() * e).exp();
            // What it goes into stays where it is in the picture, only nearer the middle.
            let w = (d - d1) / (d0 - d1).max(1e-6);
            (to + (here.focus - to) * w, d, l.turn * e, here.dist * (1.0 - e) + next.dist * e)
        } else {
            (here.focus, here.dist, 0.0, here.dist)
        };
        let grow = stand / dist;
        let m = Mat4::from_translation(self.base) * Mat4::from_rotation_z(-turn) * Mat4::from_scale(Vec3::splat(grow)) * Mat4::from_translation(-focus);
        let before = if on > 0 { m * self.levels[on].place.inverse() } else { m };
        let after = self.levels.get(on + 1).map_or(m, |l| m * l.place);
        let pose = Pose { focus: self.base, dist: stand, angle };
        let gone: f32 = self.levels[1..=on].iter().map(|l| -l.scale.ln()).sum();
        (pose, Carry::Dive { level: on, by: [before, m, after] }, gone + grow.ln())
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
                Some(_) if t < look.at || (t == look.at && !look.cut) => break,
                Some(_) if look.cut => 1.0,
                Some(_) => smoother((t - look.at) / look.dur.max(0.01)),
            };
            let mut angle = angle;
            angle.yaw += look.turn[0];
            angle.pitch += look.turn[1];
            angle.roll += look.roll;
            angle.spread = (angle.spread * look.lens).clamp(0.16, 0.95);
            let points = &self.points[look.points.clone()];
            let mut next = frame(points, angle, aspect, self.safe);
            let off = (1.0 - self.push * k_push) / look.zoom;
            // Never from under the ground, however far off that is.
            let low = lowest(self.ground, next.focus, (next.dist * off).max(1.0));
            if angle.pitch > low {
                angle.pitch = low;
                next = frame(points, angle, aspect, self.safe);
            }
            next.dist = (next.dist * off).max(1.0);
            pose = Some(match pose {
                Some(p) if k < 1.0 => p.mix(&next, k),
                _ => next,
            });
            round += ((look.turn[0] - round + PI).rem_euclid(TAU) - PI) * k.min(1.0);
        }
        let mut pose = pose.unwrap_or(Pose {
            focus: self.base,
            dist: 10.0,
            angle,
        });
        if self.slide != Vec3::ZERO {
            // Off fast, and slower toward the end of it.
            let gone = if (0.0..1.0).contains(&k) { lerp(k, 1.0 - (1.0 - k).powi(2), 0.45) } else if k < 0.0 { k * 1.45 } else { 1.0 + (k - 1.0) * 0.55 };
            pose.focus += self.slide * (gone - 0.5);
        }
        (pose, round)
    }

    /// Moves everything from the line's own frame to where it stands in the world.
    pub fn stand(&mut self, base: Vec3, yaw: f32) {
        let m = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), base);
        if !self.levels.is_empty() {
            // Its levels have frames of their own.
            self.base = m.transform_point3(self.base);
            return;
        }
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
        for p in &mut self.places {
            p.spot.foot = m.transform_point3(p.spot.foot);
            p.spot.yaw += yaw;
        }
        for a in &mut self.angle {
            a.yaw += yaw;
        }
        self.slide = m.transform_vector3(self.slide);
        self.base = m.transform_point3(self.base);
        self.yaw += yaw;
    }

    /// Its words, without pictograms, labels and ad-libs.
    pub fn words(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter().filter(|p| p.of != usize::MAX && p.life.is_none())
    }

    /// The moments from its first word to its end at which to look at what is in the picture. A
    /// dance is filmed from more sides than a line.
    pub fn moments(&self) -> &'static [f32] {
        if self.looks.len() > 3 {
            &[0.08, 0.55, 0.92, 0.24, 0.4, 0.72, 0.84]
        } else {
            &[0.2, 0.55, 0.9]
        }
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

/// The steepest a camera may look up at `focus` from `dist` away and still be above the ground.
fn lowest(ground: f32, focus: Vec3, dist: f32) -> f32 {
    ((focus.y - ground - 0.35) / dist.max(0.01)).clamp(-0.9, 0.9).asin()
}

/// Keeps a camera above the ground, wherever it has been moved.
pub fn above(ground: f32, pose: &mut Pose) {
    pose.angle.pitch = pose.angle.pitch.min(lowest(ground, pose.focus, pose.dist));
}

/// The camera between two lines: on `from` until the way to `to` begins, then over to it.
pub fn between(from: &Pose, to: &Pose, k: f32, hump: f32, rolls: f32) -> Pose {
    let e = smoother(k);
    let mut pose = from.mix(to, e);
    let arc = (e * (1.0 - e) * 4.0).max(0.0);
    let far = from.focus.distance(to.focus);
    pose.dist += arc * hump * far;
    // It leans into the turn and sees wider while it is quick.
    pose.angle.spread *= 1.0 + 0.22 * arc;
    let turn = to.angle.yaw - from.angle.yaw;
    pose.angle.roll += arc * (turn * 0.16).clamp(-0.12, 0.12) + rolls * TAU * e;
    pose
}

/// How far a flight that sets off at `from` and takes `dur` has come at `t`.
pub fn flown(t: f32, from: f32, dur: f32) -> f32 {
    ((t - from) / dur.max(0.01)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters with narrow gaps are lit along their sides: their front is paler and far less
    /// bright, and what is not lit stays as it is.
    #[test]
    fn dense_letters_are_lit_along_the_rim() {
        let lit = Finish { face: [0.9, 0.05, 0.1], side: [0.3, 0.02, 0.03], stuff: Stuff::Glow, gloss: 0.0, keep: 0.012, glow: 1.5, make: Make::Solid };
        let rim = lit.along_the_rim();
        assert!(!lit.rimmed() && rim.rimmed() && rim.along_the_rim() == rim);
        assert!(rim.glow < 0.8 && rim.side[0] * rim.glow > 1.2);
        // Whatever the colour, the front is lighter than the rim.
        for face in [[0.9, 0.05, 0.1], [0.95, 0.8, 0.05], [0.05, 0.85, 0.8], [0.1, 0.2, 0.95], [0.9; 3]] {
            let rim = Finish { face, ..lit }.along_the_rim();
            assert!(luma(rim.face) > luma(rim.side) * 1.4, "{face:?}");
        }
        let print = Finish { stuff: Stuff::Matte, glow: 0.0, ..lit };
        assert_eq!(print.along_the_rim(), print);
    }
}
