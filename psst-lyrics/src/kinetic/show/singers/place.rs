//! Where a singer stands while a line is on: beside its words or behind them, in the part of the
//! picture that is left for whoever sings, out there in the world with them. When the camera
//! goes on she is gone, and there again where it comes to rest.

use std::f32::consts::FRAC_PI_4;

use glam::{Quat, Vec3};

use super::{bones::HEAD, Dancer, Spot, Steps, Who};
use crate::{
    kinetic::{
        music::Music,
        show::{
            kit::Kit,
            motion::{either, rand, smooth},
            sight::{Guest, Solids},
            station::{boxed, Station, Travel},
            walk::Keep,
        },
    },
    space::Camera,
};

/// Part of the picture: its left, bottom, right and top, each −1..1.
pub type Part = [f32; 4];

/// How a line shares the picture with whoever sings it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Share {
    /// What the words have.
    pub words: Part,
    /// What each singer has.
    pub own: [Option<(Who, Part)>; 2],
    /// The words go across before them rather than stand beside them.
    pub behind: bool,
}

/// How a singer and a line stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// The words on one side and she on the other.
    Beside,
    /// The words across the lower part of the picture, she behind them.
    Behind,
}

impl Share {
    /// `side` is where a single one stands, −1 or 1.
    pub fn new(set: Set, who: &[Who], aspect: f32, side: f32) -> Option<Share> {
        let first = *who.first()?;
        let second = who.get(1).copied();
        // In a narrow window there is no beside.
        if set == Set::Behind || aspect < 1.05 {
            let words = if aspect < 1.05 { [-0.86, -0.88, 0.86, -0.12] } else { [-0.86, -0.86, 0.86, -0.16] };
            let own = match second {
                None => {
                    let half = (0.62 / aspect).min(0.95);
                    let mid = side * (0.95 - half).clamp(0.0, 0.16);
                    [Some((first, [mid - half, -0.93, mid + half, 0.95])), None]
                }
                Some(second) => {
                    let wide = (1.1 / aspect).min(0.96);
                    let (a, b) = if side < 0.0 { (first, second) } else { (second, first) };
                    [Some((a, [-wide, -0.93, 0.02, 0.93])), Some((b, [-0.02, -0.93, wide, 0.93]))]
                }
            };
            return Some(Share { words, own, behind: true });
        }
        Some(match second {
            None => {
                let wide = (1.02 / aspect).min(0.78);
                let words = [-0.9, -0.74, 0.94 - wide, 0.8];
                let own = [0.98 - wide, -0.94, 0.98, 0.94];
                let share = Share { words, own: [Some((first, own)), None], behind: false };
                if side < 0.0 {
                    share.mirrored()
                } else {
                    share
                }
            }
            Some(second) => {
                let wide = (0.8 / aspect).min(0.5);
                let (a, b) = if side < 0.0 { (first, second) } else { (second, first) };
                let at = 0.98 - wide;
                Share { words: [0.02 - at, -0.72, at - 0.02, 0.8], own: [Some((a, [-0.98, -0.92, -at, 0.9])), Some((b, [at, -0.92, 0.98, 0.9]))], behind: false }
            }
        })
    }

    /// The other way about.
    pub fn mirrored(&self) -> Share {
        let flip = |p: Part| [-p[2], p[1], -p[0], p[3]];
        Share { words: flip(self.words), own: self.own.map(|o| o.map(|(who, p)| (who, flip(p)))), behind: self.behind }
    }

    /// The same in a picture with bars above and below.
    pub fn barred(self) -> Share {
        let keep = |p: Part, most: f32| [p[0], p[1].max(-most), p[2], p[3].min(most)];
        Share { words: keep(self.words, 0.8), own: self.own.map(|o| o.map(|(who, p)| (who, keep(p, 0.87)))), ..self }
    }

    /// Where a part of the whole picture goes when the words only have theirs.
    pub fn fit(&self, safe: Part) -> Part {
        let [l, b, r, t] = self.words;
        let x = |v: f32| l + (v + 0.84) / 1.68 * (r - l);
        let y = |v: f32| b + (v + 0.7) / 1.48 * (t - b);
        [x(safe[0]).max(-0.97), y(safe[1]).max(-0.95), x(safe[2]).min(0.97), y(safe[3]).min(0.95)]
    }
}

/// One of them in one place for a while.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub who: Who,
    pub spot: Spot,
    /// When she is there, and how long she takes to come and to go: nothing on a cut.
    pub from: f32,
    pub to: f32,
    pub fade: [f32; 2],
    /// Since when she has been there without a break, through the lines before, and until when;
    /// that is not known here where she stays for the next one.
    pub stay: [f32; 2],
    /// There is no floor for her but the light she stands on.
    pub floats: bool,
    /// Whatever is danced stays about this place, for a picture that has room for it only there.
    pub stays: bool,
}

impl Place {
    /// How much of her is not there at `t`; none when she is not to be seen at all.
    pub fn gone(&self, t: f32) -> Option<f32> {
        if t < self.from - self.fade[0] || t >= self.to + self.fade[1] {
            return None;
        }
        let come = if t < self.from { 1.0 - smooth((t - self.from + self.fade[0]) / self.fade[0].max(1e-3)) } else { 0.0 };
        let gone = if t > self.to { smooth((t - self.to) / self.fade[1].max(1e-3)) } else { 0.0 };
        Some(come.max(gone))
    }

    /// Whether `t` is on her way in or out, and when the next such way begins.
    pub fn stirs(&self, t: f32) -> (bool, f32) {
        let ways = [(self.from - self.fade[0], self.from), (self.to, self.to + self.fade[1])];
        let on = ways.iter().any(|(a, b)| t >= *a && t < *b);
        (on, ways.iter().map(|w| w.0).filter(|a| *a > t).fold(f32::MAX, f32::min))
    }

    /// Where `dancer` has gone from here at `t`, `mt` of the music: how the camera of `st` goes
    /// along, with where they are for `near` 0 and with their head for 1.
    #[allow(clippy::too_many_arguments)]
    pub fn goes(&self, st: &Station, dancer: &Dancer, steps: &Steps, music: &Music, t: f32, mt: f32, near: f32) -> Vec3 {
        self.turned(self.way(st, dancer, steps, music, t, mt, near))
    }

    /// The same as the dance has it.
    #[allow(clippy::too_many_arguments)]
    fn way(&self, st: &Station, dancer: &Dancer, steps: &Steps, music: &Music, t: f32, mt: f32, near: f32) -> Vec3 {
        let step = steps.at(music, self.stay, &st.looks, t, mt, &dancer.moves.pieces, false);
        let [hips, head] = dancer.moves.way(&dancer.bones, &step);
        // Their head is over where they stand: only how it leans and sinks is to be followed.
        let low = (head.y - dancer.bones.at(HEAD).y) * near;
        (hips + (head - hips) * near) * Vec3::new(1.0, 0.0, 1.0) + Vec3::Y * low
    }

    /// What is `way` in a dance, here where it is danced.
    fn turned(&self, way: Vec3) -> Vec3 {
        Quat::from_rotation_y(self.spot.yaw) * way * self.spot.size
    }

    /// How far off its place the middle of what is seen at one go at `t` is danced, for one who
    /// is to stay there; `shift` is how far the music runs before the words.
    pub fn strays(&self, st: &Station, dancer: &Dancer, steps: &Steps, music: &Music, t: f32, shift: f32) -> Vec3 {
        if !self.stays {
            return Vec3::ZERO;
        }
        let [from, to] = st.take(t);
        self.turned(steps.held(self.who, self.from, from).unwrap_or_else(|| {
            let mid = (from.max(self.from) + to.min(self.to)) * 0.5;
            self.way(st, dancer, steps, music, mid, mid + shift, 0.0)
        }))
    }

    /// Has the `next` steps leave whoever is here at `t` or a moment later where these have them.
    #[allow(clippy::too_many_arguments)]
    pub fn settles(&self, st: &Station, dancer: &Dancer, steps: &Steps, next: &mut Steps, music: &Music, t: f32, shift: f32) {
        if !self.stays || t > self.to + self.fade[1] || t + 1.0 < self.from - self.fade[0] {
            return;
        }
        for t in [t, t + 1.0].map(|t| t.clamp(self.from, (self.to - 0.01).max(self.from))) {
            let [from, to] = st.take(t);
            let mid = (from.max(self.from) + to.min(self.to)) * 0.5;
            let off = steps.held(self.who, self.from, from).unwrap_or_else(|| self.way(st, dancer, steps, music, mid, mid + shift, 0.0));
            next.hold(self.who, self.from, from, off);
        }
    }

    /// Where on the floor the light is that goes along with them.
    pub fn lit(&self, st: &Station, dancer: &Dancer, steps: &Steps, music: &Music, t: f32, shift: f32) -> Vec3 {
        let [from, to] = st.take(t);
        let (from, to) = (from.max(self.from), to.min(self.to) - 0.03);
        // Not with every sway of the hips.
        let at = |d: f32| {
            let t = (t + d).min(to).max(from);
            self.goes(st, dancer, steps, music, t, t + shift, 0.0)
        };
        (at(-0.36) + at(-0.12) + at(0.12) + at(0.36)) * 0.25
    }

    pub fn eyes(&self) -> Vec3 {
        self.spot.foot + Vec3::Y * EYES * self.spot.size
    }

    /// Where `eye` is as she sees it: to her left and up, in radians.
    pub fn sees(&self, eye: Vec3) -> [f32; 2] {
        let to = glam::Quat::from_rotation_y(-self.spot.yaw) * (eye - self.eyes());
        [to.x.atan2(to.z), to.y.atan2(to.x.hypot(to.z).max(1e-4))]
    }

    /// The box her body takes in the picture, all but what her arms do.
    pub fn seen(&self, camera: &Camera, aspect: f32) -> Option<Part> {
        let [right, ..] = camera.axes();
        let (side, up, foot) = (right * (HALF + 0.1) * self.spot.size, Vec3::Y * TOP * self.spot.size, self.spot.foot);
        boxed([foot - side, foot + side, foot + side + up, foot - side + up], camera, aspect)
    }

    /// The room she takes: a ball round her middle.
    pub fn room(&self) -> (Vec3, f32) {
        (self.spot.foot + Vec3::Y * 0.86 * self.spot.size, 0.78 * self.spot.size)
    }
}

/// How high the top of her hair, her eyes and her waist are, for a size of 1.
const TOP: f32 = 1.68;
const EYES: f32 = 1.46;
const WAIST: f32 = 1.0;
/// Half of what she is wide without what her arms do.
const HALF: f32 = 0.25;
/// Nobody looks at her from lower down than this: above her knees.
const LOWEST: f32 = 0.5;
/// How long she takes to come and to go.
const COMES: f32 = 0.3;
const GOES: f32 = 0.26;

/// The picture at one moment of a line.
struct Moment {
    t: f32,
    camera: Camera,
    /// Each word's box in it and how far off it is.
    words: Vec<(Part, f32)>,
}

impl Moment {
    fn of(st: &Station, t: f32, aspect: f32) -> Self {
        let camera = st.pose(t, aspect).camera();
        let carry = st.carry(t, aspect);
        let mut words = Vec::with_capacity(st.pieces.len());
        for p in &st.pieces {
            let told = p.of != usize::MAX || p.life.is_some() || p.plate.is_some() || st.staging.wordless();
            // What is about to be there has its room as well.
            if !told || t < p.on - 0.4 || t >= st.until(p) {
                continue;
            }
            let Some(m) = carry.of(p.level) else { continue };
            if let Some(b) = boxed(p.corners().map(|c| m.transform_point3(c)), &camera, aspect) {
                words.push((b, (m.transform_point3(p.middle()) - camera.eye).dot(camera.axes()[2])));
            }
        }
        Self { t, camera, words }
    }
}

/// How much of `b` is in `a`.
fn within(b: &Part, a: &Part) -> f32 {
    let w = (b[2].min(a[2]) - b[0].max(a[0])).max(0.0);
    let h = (b[3].min(a[3]) - b[1].max(a[1])).max(0.0);
    w * h / ((b[2] - b[0]) * (b[3] - b[1])).max(1e-5)
}

/// What a place for somebody is looked for with.
struct Search {
    solids: Solids,
    aspect: f32,
    /// How high the floor is, when there is one.
    floor: Option<f32>,
    /// Nothing may be behind this, along the line's own depth.
    wall: Option<f32>,
    behind: bool,
    moments: Vec<Moment>,
}

impl Search {
    /// How well she is seen at `spot` all through `moments`, 0..1.
    fn worth(&self, spot: &Spot, own: &Part, close: bool) -> f32 {
        let (mut sum, mut least) = (0.0f32, 1.0f32);
        for m in &self.moments {
            let one = self.seen(m, spot, own, close);
            sum += one;
            least = least.min(one);
        }
        if self.moments.is_empty() {
            return 0.0;
        }
        0.45 * sum / self.moments.len() as f32 + 0.55 * least
    }

    fn seen(&self, m: &Moment, spot: &Spot, own: &Part, close: bool) -> f32 {
        let cam = &m.camera;
        let [right, ..] = cam.axes();
        let at = |high: f32, side: f32| spot.foot + (Vec3::Y * high + right * side) * spot.size;
        let see = |high: f32| cam.project(at(high, 0.0), self.aspect);
        let (x, eyes, far) = see(EYES);
        if far < 0.8 || x.abs() > 0.95 || eyes.abs() > 0.93 {
            return 0.0;
        }
        let (top, foot) = (see(TOP), see(0.0));
        if foot.2 < 0.3 || cam.eye.y - spot.foot.y < LOWEST * spot.size {
            return 0.0;
        }
        let high = (top.1 - foot.1).max(1e-3);
        let part = ((top.1.min(1.0) - foot.1.max(-1.0)) / high).clamp(0.0, 1.0);
        // As large as the picture lets her be, and enough of her to see her dance.
        let mut good = smooth(high * part / 1.45) * smooth((part - 0.2) / 0.3);
        // Her hair may leave the picture, her head may not.
        good *= 1.0 - smooth((top.1 - 1.02) / 0.12);
        // Near or whole, as it is wanted.
        good *= 1.0 - 0.16 * if close { smooth((part - 0.62) / 0.3) } else { 1.0 - smooth((part - 0.55) / 0.35) };
        let half = HALF * spot.size / (far * cam.spread * self.aspect);
        let out = (own[0] - (x - half * 0.8)).max(x + half * 0.8 - own[2]).max(0.0);
        good *= (1.0 - 2.2 * out).max(0.0);
        let body = [x - half, foot.1.max(-1.0), x + half, top.1.min(1.0)];
        let head = [x - half * 0.55, see(1.3).1, x + half * 0.55, top.1];
        for (word, away) in &m.words {
            if *away > far - 0.25 * spot.size {
                // She stands before it.
                good *= 1.0 - (2.4 * within(word, &body)).min(1.0);
            } else {
                good *= 1.0 - (1.6 * within(&head, word)).min(1.0);
                if !self.behind {
                    good *= 1.0 - (0.9 * within(&body, word)).min(1.0);
                }
            }
        }
        if good > 0.05 {
            // What stands before her that is no word.
            let told = [(EYES, 0.0), (1.2, 0.0), (WAIST, 0.12), (WAIST, -0.12), (0.7, 0.0), (0.35, 0.0)];
            let hidden = told.iter().filter(|(h, s)| self.solids.between(m.t, cam.eye, at(*h, *s))).count() as f32 / told.len() as f32;
            let face = self.solids.between(m.t, cam.eye, at(EYES, 0.0));
            good *= if face { 0.1 } else { 1.0 - hidden * if self.behind { 0.35 } else { 0.8 } };
        }
        good
    }

    /// Where she would stand `far` from the camera of moment `m` to fill `own`.
    fn stand(&self, m: &Moment, own: &Part, far: f32) -> Option<(Spot, bool)> {
        let cam = &m.camera;
        let [right, up, fwd] = cam.axes();
        let (tx, ty) = (cam.spread * self.aspect, cam.spread);
        let mid = (own[0] + own[2]) * 0.5;
        // The upright line whose middle is that far off in the middle of her part.
        let mut at = cam.eye + (fwd + right * mid * tx + up * (own[1] + own[3]) * 0.5 * ty) * far;
        let mut spot = Spot { foot: at, yaw: 0.0, size: 1.0 };
        let mut floats = false;
        for _ in 0..3 {
            let from = Vec3::new(at.x, 0.0, at.z) - cam.eye;
            // How high up that line the picture is at `y`.
            let high = |y: f32| (y * ty * from.dot(fwd) - from.dot(up)) / (up.y - y * ty * fwd.y);
            if (up.y - own[3] * ty * fwd.y).abs() < 0.12 || (up.y - own[1] * ty * fwd.y).abs() < 0.12 {
                return None;
            }
            let (top, foot) = (high(own[3]), high(own[1]));
            if top - foot < 0.4 {
                return None;
            }
            // On the floor unless that is far below, else on a light of her own.
            let on = self.floor.filter(|f| (top - *f) < 2.6 * (top - foot));
            floats = on.is_none();
            if on.is_some_and(|f| top - f < 0.4) {
                return None;
            }
            let base = on.unwrap_or(foot + 0.03 * (top - foot));
            let wide = (own[2] - own[0]) * tx * far / 0.86;
            let size = ((top - base) / TOP).min(wide);
            if size < 0.3 {
                return None;
            }
            // Smaller than her part is high she stands at its foot, unless there is a floor.
            spot = Spot { foot: Vec3::new(at.x, base, at.z), yaw: 0.0, size };
            // Leaning cameras have her chest beside the middle: put that right.
            let (x, _, z) = cam.project(spot.foot + Vec3::Y * WAIST * size, self.aspect);
            if z < 0.5 {
                return None;
            }
            at += right * (mid - x) * tx * z;
        }
        let to = cam.eye - spot.foot;
        // Toward whoever watches, and a little toward the words.
        let turn = if self.behind { 0.0 } else { -0.2 * mid.signum() };
        spot.yaw = to.x.atan2(to.z) + turn;
        if self.wall.is_some_and(|w| spot.foot.z - 0.42 * spot.size < w) {
            return None;
        }
        Some((spot, floats))
    }
}

/// A stretch of a line that is looked at without going far, and how it begins and ends.
struct Hold {
    from: f32,
    to: f32,
    cut: [bool; 2],
}

fn holds(st: &Station, leaves: f32, cut: bool) -> Vec<Hold> {
    let there = st.travel.there(st.start);
    let mut out = vec![Hold { from: there, to: leaves, cut: [st.travel == Travel::Cut, cut] }];
    for l in st.looks.iter().skip(1).filter(|l| l.at > there + 0.02 && l.at < leaves - 0.1) {
        let last = out.last_mut().expect("the first");
        if last.to < leaves || l.at < last.from {
            continue;
        }
        (last.to, last.cut[1]) = (l.at, l.cut);
        let from = if l.cut { l.at } else { (l.at + l.dur * 0.8).min(leaves) };
        out.push(Hold { from, to: leaves, cut: [l.cut, cut] });
    }
    out
}

/// Finds everybody who sings a line their places in it. `leaves` is when the camera sets off
/// for the next line and `cut` whether it cuts there; `was` is where the ones of the line before
/// stand, in the same world and without a cut in between.
pub fn settle(st: &mut Station, kit: &Kit, aspect: f32, seed: u32, leaves: f32, cut: bool, was: &mut [Place]) {
    let Some(share) = st.share else {
        // Whoever is there has the picture to themselves.
        let from = st.travel.there(st.start);
        let fade = [if st.travel == Travel::Cut { 0.0 } else { COMES }, if cut { 0.0 } else { GOES }];
        for p in &mut st.places {
            (p.from, p.to, p.stay, p.fade) = (from, leaves, [from, leaves], fade);
        }
        return;
    };
    st.places.clear();
    let all = holds(st, leaves, cut);
    let floor = (st.ground > -1e3).then_some(st.ground);
    let wall = st.wall;
    let mut out: Vec<Place> = Vec::new();
    for (k, (who, own)) in share.own.iter().flatten().enumerate() {
        let mut search = Search { solids: Solids::of(st, kit), aspect, floor, wall, behind: share.behind, moments: Vec::new() };
        let mut last: Option<Place> = was.iter().rev().find(|p| p.who == *who && p.to + 0.1 >= st.travel.sets_off(st.start)).copied();
        let mut i = 0;
        while i < all.len() {
            // As much of the line as one place will do for.
            let close = rand(seed, 40 + i as u32 + 7 * k as u32) < if i == 0 { 0.26 } else { 0.5 };
            let mut best: Option<(Spot, bool, usize, f32)> = None;
            for n in i..all.len().min(i + 9) {
                if n > i && all[n].cut[0] {
                    break;
                }
                search.moments = all[i..=n]
                    .iter()
                    .flat_map(|h| {
                        let steps = if h.to - h.from > 1.2 { 4 } else { 2 };
                        // Up to the last picture before the camera is somewhere else.
                        (0..=steps).map(move |s| h.from + (h.to - h.from - 0.03).max(0.0) * s as f32 / steps as f32)
                    })
                    .map(|t| Moment::of(st, t, aspect))
                    .collect();
                let found = find(&search, own, close, last.as_ref());
                let Some((spot, floats, worth)) = found else { break };
                let least = best.map_or(0.22, |b| 0.8 * b.3.min(0.75));
                if worth < least {
                    break;
                }
                best = Some((spot, floats, n, worth));
            }
            let Some((spot, floats, n, _)) = best else {
                i += 1;
                continue;
            };
            let (a, b) = (&all[i], &all[n]);
            // Too short to be anything but a flicker.
            if b.to - a.from < 0.3 {
                i = n + 1;
                continue;
            }
            let fade = [if a.cut[0] { 0.0 } else { COMES }, if b.cut[1] { 0.0 } else { GOES }];
            let place = Place { who: *who, spot, from: a.from, to: b.to, fade, stay: [a.from, b.to], floats, stays: false };
            // Where she already is she only stays.
            match (last, out.last_mut()) {
                (Some(l), Some(o)) if l.spot.foot == spot.foot && !a.cut[0] && o.who == *who => (o.to, o.stay[1], o.fade[1]) = (place.to, place.to, place.fade[1]),
                _ => out.push(place),
            }
            last = out.last().copied();
            i = n + 1;
        }
    }
    // One who stays from the line before is there without a break.
    for p in &mut out {
        if let Some(w) = was.iter_mut().find(|w| w.who == p.who && w.spot.foot == p.spot.foot && w.to + 0.1 >= st.travel.sets_off(st.start)) {
            (p.from, p.fade[0], w.fade[1]) = (w.to, 0.0, 0.0);
            if st.travel != Travel::Cut {
                (p.stay[0], w.stay[1]) = (w.stay[0], f32::MAX);
            }
        }
    }
    st.places = out;
}

/// The room that whoever sings a line needs in the world when a dance takes them as far as `goes`
/// from where they stand, and what the camera sees of them: the ways from its eye to them.
pub fn keeps(st: &Station, goes: f32, aspect: f32) -> (Vec<Keep>, Vec<Guest>) {
    let (mut clear, mut ways) = (Vec::new(), Vec::new());
    for p in &st.places {
        let (mid, r) = p.room();
        for k in 0..4 {
            let way = Quat::from_rotation_y(k as f32 * FRAC_PI_4) * Vec3::X * goes * p.spot.size;
            clear.push((mid - way, r, mid + way, r));
        }
        for k in 0..4 {
            let camera = st.pose(p.from + (p.to - p.from) * k as f32 / 3.0, aspect).camera();
            let [right, ..] = camera.axes();
            if k % 3 == 0 {
                clear.push((camera.eye, 0.2, mid, 0.55 * p.spot.size));
            }
            let at = |high: f32, side: f32| p.spot.foot + (Vec3::Y * high + right * side) * p.spot.size;
            ways.push(Guest::new(camera.eye, [(EYES, 0.0), (1.55, 0.14), (1.55, -0.14), (1.2, 0.0), (WAIST, 0.2), (WAIST, -0.2), (0.6, 0.08), (0.6, -0.08), (0.2, 0.0)].map(|(h, s)| at(h, s))));
        }
    }
    (clear, ways)
}

/// The best place for `search.moments`: where she stands already when that will do.
fn find(search: &Search, own: &Part, close: bool, last: Option<&Place>) -> Option<(Spot, bool, f32)> {
    let mid = &search.moments[search.moments.len() / 2];
    // As far off as the words next to her.
    let x = (own[0] + own[2]) * 0.5;
    let near = |b: &Part| (b[0] - x).max(x - b[2]).max(0.0);
    let words = mid.words.iter().min_by(|a, b| near(&a.0).total_cmp(&near(&b.0))).map(|w| w.1);
    let deepest = mid.words.iter().map(|w| w.1).fold(0.0, f32::max);
    let far = if search.behind { deepest.max(1.0) } else { words.unwrap_or(9.0) }.max(2.0);
    let mut best: Option<(Spot, bool, f32)> = None;
    let steps: &[f32] = if search.behind { &[1.22, 1.4, 1.6, 1.1] } else { &[1.1, 1.24, 0.97, 1.42, 0.8, 0.62, 0.46] };
    for step in steps {
        let Some((spot, floats)) = search.stand(mid, own, far * step) else { continue };
        for grow in [1.0, 0.84] {
            let spot = Spot { size: spot.size * grow, ..spot };
            let worth = search.worth(&spot, own, close);
            if best.as_ref().is_none_or(|b| worth > b.2 + 0.02) {
                best = Some((spot, floats, worth));
            }
        }
        if best.as_ref().is_some_and(|b| b.2 > 0.9) {
            break;
        }
    }
    if let Some(l) = last {
        let worth = search.worth(&l.spot, own, close);
        if worth > 0.35 && best.as_ref().is_none_or(|b| worth > 0.72 * b.2) {
            return Some((l.spot, l.floats, worth));
        }
    }
    best
}

/// Which side a single one stands on for the `k`th line, and how.
pub fn side(seed: u32, k: usize) -> f32 {
    // Two on one side at most.
    let turn = if rand(seed, 77 + k as u32 / 2) < 0.7 { k } else { k / 2 };
    either(seed, 71).signum() * if turn % 2 == 0 { 1.0 } else { -1.0 }
}
