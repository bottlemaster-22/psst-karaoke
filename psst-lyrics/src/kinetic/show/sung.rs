//! A line with somebody singing it. Whoever sings stands in one spot, always the same size, and
//! the camera and the words are arranged round them: the words beside them, over their heads,
//! under their feet, or one huge word behind their head. A line has a few such pictures, cut
//! from one to the next where a new group of words begins; which ones they are is decided in
//! `direct`.

use glam::{Mat4, Quat, Vec3};

use super::{
    camera::Angle,
    motion::{lerp, rand},
    printed::{longest, Shown},
    singers::{Place, Spot as Foot, Who},
    staging::{angle, small_word, Block, Stager, DEG},
    station::{Come, Go, Knock, Look, Prop, Station},
    cast::World,
};
use crate::{
    kinetic::film::{Fx, Look as Style, Page, Tie},
    space::{Air, Body, Camera, How},
    tongue,
};

/// How large they are: metres to one of their own.
pub const SIZE: f32 = 2.2;
/// How far from the middle each of two stands, in their own size.
const APART: f32 = 0.95;
/// How high the highest hair is, in their own size.
const TOP: f32 = 1.72;
/// How wide the camera sees, unless a take has it otherwise.
const LENS: f32 = 0.46;
/// From how wide a window on two fit into it side by side, and words beside one of them.
pub const BOTH: f32 = 1.35;
const BESIDE: f32 = 1.15;

/// How a take shows whoever sings, and where its words go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The words to one side of them, a little behind.
    Side,
    /// Their face, and a few big words beside it.
    Near,
    /// The words to both sides of them.
    Split,
    /// From above: letters standing on the ground before them.
    Low,
    /// They stand on the words.
    Plinth,
    /// The words over their heads.
    Above,
    /// From above: letters lying on the ground before them.
    Floor,
    /// One huge word behind their head.
    Mast,
    /// Two of them, and the words between.
    Between,
    /// Only them, once all has been sung.
    Bare,
}

impl Kind {
    pub const ALL: [Kind; 10] = [Kind::Side, Kind::Near, Kind::Split, Kind::Low, Kind::Plinth, Kind::Above, Kind::Floor, Kind::Mast, Kind::Between, Kind::Bare];
}

/// How much of them is in the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Crop {
    Whole,
    Knees,
    Waist,
    /// From the chest up, with nothing beside them.
    Face,
}

impl Crop {
    pub const ALL: [Crop; 4] = [Crop::Whole, Crop::Knees, Crop::Waist, Crop::Face];
}

/// How the camera moves while a take is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// A little round them and nearer: all that words beside them bear.
    Drift,
    /// A long way round them.
    Round,
    /// Down from above.
    Crane,
    /// Up to their face, and away from it.
    Into,
    Out,
    /// Past them.
    Track,
    /// From far off, over the heads of whoever is there to see them.
    Far,
    /// Round to the other side of them at a stroke, on the beat.
    Whip,
}

/// One picture of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Take {
    /// How many of the line's words have been sung before it.
    pub first: u8,
    /// The last of those is still held: it is shown again, by itself.
    pub again: bool,
    pub kind: Kind,
    pub crop: Crop,
    /// Where in the picture they stand: left at -1, right at 1.
    pub side: i8,
    /// Who of them is in it, a bit for each.
    pub who: u8,
    pub seed: u32,
    pub way: Way,
}

/// All pictures of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub all: [Take; Plan::MOST],
    pub n: u8,
    /// The second of two stands to the left of the first.
    pub swapped: bool,
    /// There are bars above and below the picture.
    pub barred: bool,
    /// Whose song it is stands with the words.
    pub signed: bool,
}

impl Plan {
    pub const MOST: usize = 4;

    /// One picture and no more, of everybody in `who`.
    pub fn plain(who: u8, side: i8, seed: u32) -> Plan {
        let kind = if who.count_ones() > 1 { Kind::Between } else { Kind::Side };
        let take = Take { first: 0, again: false, kind, crop: Crop::Whole, side, who, seed, way: Way::Drift };
        Plan { all: [take; Plan::MOST], n: 1, swapped: false, barred: false, signed: false }
    }

    /// Only where they stand.
    pub fn empty(swapped: bool) -> Plan {
        Plan { n: 0, swapped, ..Plan::plain(1, 1, 0) }
    }

    pub fn takes(&self) -> &[Take] {
        &self.all[..self.n as usize]
    }
}

/// How the camera looks at them, measured by their size: half the picture's height where they
/// stand, the height its middle is at, where in the picture they are, how it is turned (in
/// degrees), and its lens.
#[derive(Clone, Copy, Debug)]
struct View {
    half: f32,
    mid: f32,
    at: f32,
    yaw: f32,
    pitch: f32,
    roll: f32,
    spread: f32,
}

impl View {
    /// The camera itself, for somebody standing at `foot`, and how far off that is.
    fn camera(&self, foot: Vec3, aspect: f32) -> (Camera, f32) {
        let a = self.angle();
        let cam = Camera { eye: Vec3::ZERO, yaw: a.yaw, pitch: a.pitch, roll: a.roll, spread: a.spread };
        let far = self.half * SIZE / a.spread;
        let eye = self.middle(foot, aspect) - cam.axes()[2] * far;
        (Camera { eye, ..cam }, far)
    }

    fn angle(&self) -> Angle {
        angle(self.yaw, self.pitch, self.roll, self.spread)
    }

    /// What the middle of the picture is on.
    fn middle(&self, foot: Vec3, aspect: f32) -> Vec3 {
        let a = self.angle();
        let right = Vec3::new(a.yaw.cos(), 0.0, -a.yaw.sin());
        foot + Vec3::Y * self.mid * SIZE - right * self.at * self.half * SIZE * aspect
    }

    /// Four points that fill the picture from edge to edge.
    fn edges(&self, foot: Vec3, aspect: f32) -> [Vec3; 4] {
        let (cam, _) = self.camera(foot, aspect);
        let [right, up, _] = cam.axes();
        let mid = self.middle(foot, aspect);
        let (x, y) = (right * self.half * SIZE * aspect, up * self.half * SIZE);
        [mid - x - y, mid + x - y, mid + x + y, mid - x + y]
    }
}

/// A flat upright place for words: the middle of its foot, how wide and high it is, and how far
/// to the right of that middle the middle of what it fills of the picture is.
#[derive(Clone, Copy, Debug)]
struct Pane {
    m: Mat4,
    w: f32,
    h: f32,
    off: f32,
}

/// The pane that fills the part `rect` of the picture (left, bottom, right, top, each -1..1),
/// `far` off, turned out of the picture's plane by `lean` degrees, and never under `floor`.
fn pane(cam: &Camera, aspect: f32, rect: [f32; 4], far: f32, lean: f32, floor: f32) -> Pane {
    let [right, up, fwd] = cam.axes();
    let ray = |x: f32, y: f32| fwd + right * x * cam.spread * aspect + up * y * cam.spread;
    let mid = (rect[0] + rect[2]) * 0.5;
    let on = cam.eye + ray(mid, 0.0) * far;
    let turn = cam.yaw + lean * DEG;
    let (across, out) = (Vec3::new(turn.cos(), 0.0, -turn.sin()), Vec3::new(turn.sin(), 0.0, turn.cos()));
    let hit = |x: f32, y: f32| {
        let d = ray(x, y);
        let p = cam.eye + d * ((on - cam.eye).dot(out) / d.dot(out).min(-1e-3));
        ((p - on).dot(across), p.y)
    };
    let [a, b, c, d] = [hit(rect[0], rect[1]), hit(rect[2], rect[1]), hit(rect[2], rect[3]), hit(rect[0], rect[3])];
    let (l, r) = (a.0.max(d.0), b.0.min(c.0));
    let (low, top) = (a.1.max(b.1).max(floor), c.1.min(d.1));
    let foot = on + across * (l + r) * 0.5;
    Pane { m: Mat4::from_rotation_translation(Quat::from_rotation_y(turn), Vec3::new(foot.x, low, foot.z)), w: (r - l).max(0.2), h: (top - low).max(0.2), off: -(l + r) * 0.5 }
}

/// How far off the ground is where the ray through (`x`, `y`) of the picture meets it.
fn ground(cam: &Camera, aspect: f32, x: f32, y: f32) -> Option<(f32, Vec3)> {
    let [right, up, fwd] = cam.axes();
    let d = fwd + right * x * cam.spread * aspect + up * y * cam.spread;
    (d.y < -1e-3).then(|| (-cam.eye.y / d.y, cam.eye + d * (-cam.eye.y / d.y)))
}

/// A take with its words and the time it is on for.
pub(super) struct Timed {
    pub take: Take,
    pub words: Vec<usize>,
    pub from: f32,
    pub until: f32,
    /// Its number, and whether it is the last.
    pub k: usize,
    pub last: bool,
}

impl Stager<'_> {
    pub(super) fn sung(&mut self, order: &[usize]) -> Station {
        if self.film.voices.is_empty() {
            return self.poster(order);
        }
        let mut st = self.ready();
        let every = self.every();
        let mut plan = self.plan.filter(|p| p.n > 0).unwrap_or_else(|| Plan::plain(every, if self.r(711) < 0.5 { -1 } else { 1 }, self.seed));
        if self.calm {
            // One picture that keeps still.
            plan = Plan { swapped: plan.swapped, barred: plan.barred, ..Plan::plain(plan.all[0].who, plan.all[0].side, plan.all[0].seed) };
        }
        let takes = self.timed(&plan, order);
        // What is read from the right is turned round as a whole in the end: they are not.
        let swapped = plan.swapped != self.leftward();
        let shown: Vec<Shown> = takes.iter().map(|t| self.shoot(&mut st, t, swapped)).collect();
        self.printed(&mut st, &shown);
        if self.calm {
            self.stilled(&mut st);
        }
        st
    }

    /// An empty station for takes of whoever sings.
    pub(super) fn ready(&mut self) -> Station {
        let mut st = self.blank();
        st.home = true;
        st.safe = [-1.0, -1.0, 1.0, 1.0];
        st.push = 0.0;
        st.angle = [angle(0.0, 0.0, 0.0, LENS); 2];
        st
    }

    /// Everybody who sings, a bit for each.
    pub(super) fn every(&self) -> u8 {
        (1u8 << self.film.voices.len().min(2)) - 1
    }

    /// When each take is on: it is cut to where its first word begins, on a beat between the
    /// words where there is one, and never before the word before has been read.
    fn timed(&self, plan: &Plan, order: &[usize]) -> Vec<Timed> {
        let words = &self.shot.words;
        let firsts: Vec<usize> = plan.takes().iter().map(|t| (t.first as usize).min(order.len())).collect();
        let cut = |first: usize, again: bool| -> f32 {
            let before = &words[order[first - 1]];
            if again {
                return self.next_beat(before.at + (before.hold * 0.42).clamp(0.7, 1.6), 0.6);
            }
            let read = before.at + before.hold.clamp(0.2, 0.42);
            let Some(next) = order.get(first).map(|&i| &words[i]) else {
                // Nothing more is sung: once the last word has been held.
                return self.next_beat(before.at + before.hold.clamp(0.6, 1.4), 0.6);
            };
            let latest = next.at - 0.03;
            if latest <= read {
                return latest.max(before.at + 0.14);
            }
            let beats = &self.film.music.beats;
            let on = beats[..beats.partition_point(|b| *b <= latest)].last().copied();
            on.filter(|b| *b >= read && latest - b < 0.6).unwrap_or(latest)
        };
        let starts: Vec<f32> = firsts.iter().zip(plan.takes()).enumerate().map(|(k, (&f, t))| if k == 0 { self.shot.start } else { cut(f, t.again) }).collect();
        plan.takes()
            .iter()
            .enumerate()
            .map(|(k, &take)| Timed {
                take,
                words: if take.again { vec![order[firsts[k] - 1]] } else { order[firsts[k]..firsts.get(k + 1).copied().unwrap_or(order.len())].to_vec() },
                from: starts[k],
                until: starts.get(k + 1).copied().unwrap_or(self.shot.end),
                k,
                last: k + 1 == starts.len(),
            })
            .collect()
    }

    /// Where whoever sings stands, each with which of the voices they are.
    fn feet(&self, who: u8, swapped: bool) -> Vec<(usize, Vec3)> {
        let voices = self.film.voices.len().min(2);
        if voices < 2 {
            return vec![(0, Vec3::ZERO)];
        }
        // In a narrow window only whoever is meant is there at all.
        let there = |k: usize| self.aspect >= BOTH || who & (1 << k) != 0;
        (0..2).filter(|&k| there(k)).map(|k| (k, Vec3::X * APART * SIZE * if (k == 1) == swapped { -1.0 } else { 1.0 })).collect()
    }

    /// One take: whoever sings, the words round them, and the camera on both.
    pub(super) fn shoot(&mut self, st: &mut Station, t: &Timed, swapped: bool) -> Shown {
        let mut take = t.take;
        let voices = self.film.voices.len().min(2) as u32;
        take.who &= (1 << voices) - 1;
        if take.who == 0 {
            take.who = 1;
        }
        if self.aspect < BOTH && take.who.count_ones() > 1 {
            // No room for two: one after the other.
            take.who = 1 << ((take.seed as usize + t.k) % 2);
        }
        let feet = self.feet(take.who, swapped);
        let own: Vec<Vec3> = feet.iter().filter(|(k, _)| take.who & (1 << k) != 0).map(|(_, p)| *p).collect();
        let both = own.len() > 1;
        let foot = own.iter().copied().sum::<Vec3>() / own.len().max(1) as f32;
        if voices > 1 && !both && self.aspect >= BOTH && matches!(take.kind, Kind::Side | Kind::Near) {
            // The words go on the side where nobody stands.
            take.side = if foot.x < 0.0 { 1 } else { -1 };
        }
        let r = |k: u32| rand(take.seed, 900 + k);
        let side = take.side as f32;
        let a = st.pieces.len();
        let b = st.props.len();
        // How high the ground is raised for them.
        let mut lift = 0.0;
        let tall = self.aspect < BESIDE;
        let (view, near) = match take.kind {
            _ if t.words.is_empty() => self.bare(&take, foot, both, &r),
            _ if tall && !matches!(take.kind, Kind::Above | Kind::Mast | Kind::Bare) => (self.stacked(st, &take, &t.words, foot, r(0)), 0.0),
            Kind::Side | Kind::Near => self.beside(st, &take, &t.words, foot, &r),
            Kind::Split | Kind::Between => self.split(st, &take, &t.words, foot, both, &r),
            Kind::Low => (self.low(st, &t.words, foot, both, &r), 0.0),
            Kind::Floor => (self.lying(st, &t.words, foot, both, &r), 0.0),
            Kind::Plinth => {
                let (view, high) = self.plinth(st, &t.words, foot, both, &r);
                lift = high;
                (view, 0.0)
            }
            Kind::Above => (self.above(st, &t.words, foot, both, &r), 0.0),
            Kind::Mast => self.mast(st, &t.words, foot, both, &r),
            Kind::Bare => self.bare(&take, foot, both, &r),
        };
        let lifted = foot + Vec3::Y * lift;
        self.hushed(st, a, t);
        self.on_time(st, a, b, t);
        // The camera: on its way when it is cut to, and still on it when it is cut away from.
        let loud = self.shot.energy > 0.5 && !matches!(self.film.look, Style::Dream | Style::Editorial | Style::Film);
        let arc = match take.kind {
            Kind::Near | Kind::Mast => lerp(3.0, 6.0, r(20)),
            _ => lerp(6.0, 14.0, r(20)),
        } * if r(21) < 0.5 { -1.0 } else { 1.0 };
        let push = lerp(0.012, 0.05, r(22)) * if r(23) < 0.7 { 1.0 } else { -1.0 };
        // Words that stand far before them or behind them go across the picture as the camera goes
        // round: only as far as all of them stay in it.
        let words: Vec<Vec3> = st.pieces[a..].iter().filter(|p| p.of != usize::MAX || t.words.is_empty()).flat_map(|p| p.reach()).collect();
        let all_in = |v: View| {
            let (cam, _) = v.camera(lifted, self.aspect);
            words.iter().map(|w| cam.project(*w, self.aspect)).all(|(x, y, far)| far > 0.3 && x.abs() < 0.97 && y.abs() < 0.97)
        };
        let mut view = view;
        let mut much = 1.0;
        for step in 0..9 {
            let ends = [-0.5, 0.5].map(|k| View { yaw: view.yaw + arc * k * much, half: view.half * (1.0 - push * k * much), ..view });
            if ends.into_iter().all(all_in) {
                break;
            }
            if step < 4 {
                much = [0.6, 0.35, 0.15, 0.0][step];
            } else {
                // They are too large as they are.
                view.half *= 1.04;
            }
        }
        let turned = |k: f32| View { yaw: view.yaw + arc * k * much, half: view.half * (1.0 - push * k * much), ..view };
        let voices = &self.film.voices;
        let whom = if both { 0 } else { voices.iter().enumerate().filter(|(k, _)| take.who & (1 << k) != 0).map(|(_, w)| 1u8 << *w as u8).sum() };
        let len = (t.until - t.from).max(0.3);
        let follows = t.words.is_empty();
        let mut aim = |view: View, near: f32, at: f32, dur: f32, cut: bool| {
            let first = st.points.len();
            st.points.extend(view.edges(lifted, self.aspect));
            st.looks.push(Look {
                turn: [view.yaw * DEG, view.pitch * DEG],
                roll: view.roll * DEG,
                lens: view.spread / LENS,
                cut,
                tight: true,
                near: (near > 0.0 || follows).then_some(near),
                whom,
                ..Look::new(at, dur, first..first + 4)
            });
        };
        let late = if t.last { 0.6 } else { 0.0 };
        let near_by = if both { self.gathers(View { half: view.half * 0.7, mid: 1.2, ..view }, lifted, 0.62) } else { View { half: 0.42, mid: 1.34, at: view.at * 0.6, ..view } };
        let near_near = if both { 0.0 } else { 0.8 };
        // Where a take begins and ends, with how much it goes along with their head.
        let ends = match take.way {
            Way::Drift | Way::Far => [(turned(-0.5), near), (turned(0.5), near)],
            Way::Round => [(View { yaw: side * lerp(32.0, 44.0, r(24)), ..view }, near), (View { yaw: -side * lerp(2.0, 12.0, r(25)), half: view.half * 0.96, ..view }, near)],
            Way::Crane => [(self.holds(View { half: view.half * 1.5, mid: view.mid * 1.08, pitch: -lerp(22.0, 29.0, r(24)), ..view }, lifted, &[lifted + Vec3::Y * TOP * SIZE]), near), (view, near)],
            Way::Into => [(view, 0.0), (near_by, near_near)],
            Way::Out => [(near_by, near_near), (view, 0.0)],
            Way::Track => [(View { at: -0.5 * side, yaw: 13.0 * side, ..view }, near), (View { at: 0.42 * side, yaw: -8.0 * side, ..view }, near)],
            Way::Whip => [(View { yaw: side * lerp(28.0, 40.0, r(24)), ..view }, near), (View { yaw: -side * lerp(22.0, 34.0, r(25)), half: view.half * 0.94, ..view }, near)],
        };
        let ends = if both && follows && !matches!(take.way, Way::Far) {
            // However the camera goes round two of them, both are whole in the picture.
            let near = |k: usize| matches!((take.way, k), (Way::Into, 1) | (Way::Out, 0));
            [0, 1].map(|k| if near(k) { ends[k] } else { (self.gathers(ends[k].0, lifted, 0.0), ends[k].1) })
        } else {
            ends
        };
        let [(from, near_from), (to, near_to)] = ends;
        if loud && t.k > 0 && take.way == Way::Drift {
            // It lands on the cut.
            aim(View { half: from.half * 1.07, roll: from.roll + 1.5 * side, ..from }, near_from, t.from, 0.0, true);
            aim(from, near_from, t.from - 0.16, 0.5, false);
        } else {
            aim(from, near_from, t.from, 0.0, t.k > 0);
        }
        match take.way {
            Way::Drift | Way::Far => aim(to, near_to, t.from - 0.3 * len, 1.6 * len + late, false),
            Way::Whip => {
                let at = self.next_beat(t.from + len * 0.42, 0.5).min(t.until - 0.5) - 0.16;
                aim(View { yaw: from.yaw * 0.86, ..from }, near_from, t.from, (at - t.from).max(0.2), false);
                aim(to, near_to, at, 0.34, false);
                aim(View { yaw: to.yaw * 0.8, half: to.half * 0.97, ..to }, near_to, at + 0.34, (t.until - at - 0.34 + late).max(0.2), false);
            }
            // Under way when it is cut to, and still when it is cut away from.
            _ => aim(to, near_to, t.from - 0.12 * len, 1.2 * len + late, false),
        }
        let floats = matches!(self.world, World::Sky | World::Wall) && self.apart.is_none();
        let had = st.places.len();
        // Nobody stands cut in half at the edge of a picture of somebody else.
        let ends = [from, to].map(|v| v.camera(lifted, self.aspect).0);
        let beside = |foot: Vec3| {
            ends.iter().all(|cam| {
                let right = cam.axes()[0];
                [-0.5, 0.5].iter().all(|x| {
                    let (x, _, far) = cam.project(foot + (right * *x + Vec3::Y * 1.1) * SIZE, self.aspect);
                    far > 0.5 && x.abs() < 0.98
                })
            })
        };
        for (k, foot) in feet {
            if take.who & (1 << k) == 0 && !beside(foot) {
                continue;
            }
            st.places.push(Place {
                who: self.film.voices[k],
                spot: Foot { foot: foot + Vec3::Y * lift, yaw: -foot.x / SIZE * 0.14, size: SIZE },
                from: t.from,
                to: t.until,
                fade: [0.0; 2],
                came: None,
                stay: [t.from, t.until],
                cut: true,
                floats: floats && lift == 0.0,
                stays: true,
                home: true,
                mid: Vec3::ZERO,
            });
        }
        if take.way == Way::Far && !self.calm && matches!(self.world, World::Arena | World::Stage) {
            let others: Vec<Place> = st.places.drain(..had).collect();
            self.among(st, t.k as u32, t.from, t.until);
            st.places.splice(0..0, others);
        }
        let half = |f: fn(&View) -> f32| (f(&from) + f(&to)) * 0.5;
        let middle = View { half: half(|v| v.half), mid: half(|v| v.mid), at: half(|v| v.at), yaw: half(|v| v.yaw), pitch: half(|v| v.pitch), ..from };
        Shown {
            cam: middle.camera(lifted, self.aspect).0,
            foot: lifted,
            side: if both || middle.at.abs() < 0.08 { 0.0 } else { middle.at.signum() },
            from: t.from,
            until: t.until,
            first: t.k == 0,
            last: t.last,
            seed: take.seed,
            word: longest(&t.words, |i| self.shot.words[i].text.clone()),
        }
    }

    /// Sets words as large as a pane takes them: against its left edge at -1, its right one at
    /// 1, on its foot at 0 and under its top at 1, no letter higher than `cap`.
    #[allow(clippy::too_many_arguments)]
    fn fill(&mut self, st: &mut Station, words: &[usize], pane: &Pane, rows: usize, across: f32, up: f32, cap: f32) -> [f32; 2] {
        let quiet = self.shot.page.page == Page::Quiet;
        let b: Block = if quiet {
            self.plain(words, pane.w, rows.max(2), cap.min(pane.h * 0.3))
        } else {
            self.block(words, pane.w, (pane.w / pane.h).clamp(0.5, 9.0), rows)
        };
        if b.spots.is_empty() {
            return [0.0; 2];
        }
        let letter = b.spots.iter().filter(|s| !s.small).map(|s| s.word.height() * s.size).fold(0.0, f32::max);
        let k = (pane.w / b.w.max(0.01)).min(pane.h / b.h.max(0.01)).min(cap / letter.max(0.01));
        let (w, h) = (b.w * k, b.h * k);
        // What is in the middle is in the middle of the picture, however the pane is turned.
        let room = (pane.w - w) * 0.5;
        let x = if across == 0.0 { pane.off.clamp(-room.max(0.0), room.max(0.0)) } else { room * across };
        let at = Vec3::new(x, (pane.h - h) * up, 0.0);
        self.lay(st, &b, pane.m * Mat4::from_translation(at) * Mat4::from_scale(Vec3::splat(k)), |_| Mat4::IDENTITY);
        [w, h]
    }

    /// How many rows words get in a pane of this shape.
    fn rows(&self, words: &[usize], most: usize) -> usize {
        let letters: usize = words.iter().map(|&i| tongue::length(&self.shot.words[i].text)).sum();
        (words.len().min(1 + letters / 5)).clamp(1, most)
    }

    /// The words to one side of them.
    fn beside(&mut self, st: &mut Station, take: &Take, words: &[usize], foot: Vec3, r: &impl Fn(u32) -> f32) -> (View, f32) {
        let side = take.side as f32;
        let close = take.kind == Kind::Near;
        // Half the picture's height and its middle; the room they need in it from their own
        // middle to its edge; and how far from that middle the words begin.
        let (half, mid, room, gap, low, top, spread, near) = match (close, take.crop) {
            (true, _) => (0.37, 1.39, 0.27, 0.29, -0.7, 0.76, 0.36, 1.0),
            (_, Crop::Waist | Crop::Face) => (0.47, 1.3, 0.38, 0.38, -0.7, 0.78, 0.4, 0.8),
            (_, Crop::Knees) => (0.73, 1.1, 0.5, 0.48, -0.66, 0.8, 0.44, 0.0),
            (_, Crop::Whole) => (0.98, 0.9, 0.7, 0.54, -0.6, 0.8, LENS, 0.0),
        };
        // Long hair swings out to the sides of them, and there is room for it in a wide picture.
        let hair = self.hair(take.who);
        let (room, gap) = (room + hair * 0.5, gap + hair);
        let wide = half * self.aspect;
        let at = (1.0 - room / wide).clamp(0.18, 0.62);
        let (low, top) = self.barred(low, top);
        let yaw = lerp(9.0, if close { 24.0 } else { 27.0 }, r(1)) * if close && r(2) < 0.25 { -0.6 } else { 1.0 };
        let pitch = if close { lerp(-4.0, 3.0, r(3)) } else { lerp(-6.0, 3.0, r(3)) };
        let view = View { half, mid, at: at * side, yaw: yaw * side, pitch, roll: self.tilt(r(4), side), spread: spread * lerp(0.95, 1.08, r(5)) };
        let view = if close { view } else { self.holds(view, foot, &[foot + Vec3::Y * TOP * SIZE]) };
        let (cam, far) = view.camera(foot, self.aspect);
        let edge = at - gap / wide;
        let rect = if side > 0.0 { [-0.93, low, edge, top] } else { [-edge, low, 0.93, top] };
        let floor = 0.05 * SIZE;
        // So far behind them that nobody kicks it or swings their hair through it.
        let behind = far + (lerp(0.72, 0.95, r(6)) + hair * 2.0) * SIZE;
        let lean = -side * lerp(4.0, if close { 12.0 } else { 18.0 }, r(7));
        let pane = pane(&cam, self.aspect, rect, behind, lean, floor);
        let most = if close { 3 } else { 5 };
        let rows = self.rows(words, most);
        let up = lerp(0.35, 0.72, r(8));
        let cap = SIZE * if close { 0.34 } else { 0.62 };
        self.fill(st, words, &pane, rows, side * 0.6, up, cap);
        (view, near)
    }

    /// How much room to the side the hair of whoever is in a picture needs besides.
    fn hair(&self, who: u8) -> f32 {
        let long = usize::from(who & 1 == 0).min(self.film.voices.len() - 1);
        let own = if self.film.voices[long] == Who::Miku { 0.07 } else { 0.0 };
        own + (self.aspect - 1.6).clamp(0.0, 0.8) * 0.1
    }

    /// Up to where words may go: not under bars, and what is thrown in needs its room.
    fn barred(&self, low: f32, top: f32) -> (f32, f32) {
        let (low, top) = if self.thrown_in() { (low.max(-0.66), top.min(0.7)) } else { (low, top) };
        if self.plan.is_some_and(|p| p.barred) { (low.max(-0.78), top.min(0.78)) } else { (low, top) }
    }

    /// Moves a view until whoever stands at `foot` is there in the picture from the height `feet`
    /// up to `head`.
    fn stands(&self, mut view: View, foot: Vec3, feet: f32, head: f32) -> View {
        let head = if self.plan.is_some_and(|p| p.barred) { head.min(0.8) } else { head };
        for _ in 0..8 {
            let (cam, _) = view.camera(foot, self.aspect);
            let [a, b] = [0.0, TOP].map(|up| cam.project(foot + Vec3::Y * up * SIZE, self.aspect).1);
            view.mid += ((a + b) - (feet + head)) * 0.5 * view.half;
            view.half *= ((b - a) / (head - feet)).clamp(0.5, 2.0);
        }
        view
    }

    /// Moves a view up or down, and farther off when it must be, until all of `what` is well in
    /// the picture for as long as it lasts.
    fn holds(&self, mut view: View, foot: Vec3, what: &[Vec3]) -> View {
        let (low, top) = if self.plan.is_some_and(|p| p.barred) { (-0.83, 0.83) } else { (-0.94, 0.92) };
        for _ in 0..5 {
            let (mut a, mut b) = (f32::MAX, f32::MIN);
            for turn in [-7.0, 0.0, 7.0] {
                let (cam, _) = View { yaw: view.yaw + turn, half: view.half * 0.975, ..view }.camera(foot, self.aspect);
                for y in what.iter().map(|p| cam.project(*p, self.aspect).1) {
                    (a, b) = (a.min(y), b.max(y));
                }
            }
            let over = (b - a) / (top - low);
            let off = if over > 1.0 {
                view.half *= over;
                (a + b - low - top) * 0.5
            } else if b > top {
                b - top
            } else if a < low {
                a - low
            } else {
                break;
            };
            view.mid += off * view.half;
        }
        view
    }

    /// The same for two of them, to the sides as well: from their hair to their knees or their feet.
    fn gathers(&self, mut view: View, foot: Vec3, low: f32) -> View {
        let both = [-1.0, 1.0].map(|x| foot + Vec3::X * x * APART * SIZE);
        for _ in 0..6 {
            let (cam, _) = View { half: view.half * 0.975, ..view }.camera(foot, self.aspect);
            let right = cam.axes()[0];
            let (mut a, mut b, mut l, mut r) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for p in both {
                for (x, y) in [(0.0, TOP), (-0.36, 1.2), (0.36, 1.2), (-0.2, low), (0.2, low)] {
                    let at = cam.project(p + (right * x + Vec3::Y * y) * SIZE, self.aspect);
                    (l, r) = (l.min(at.0), r.max(at.0));
                    (a, b) = (a.min(at.1), b.max(at.1));
                }
            }
            let top = if self.plan.is_some_and(|p| p.barred) { 0.82 } else { 0.92 };
            let over = ((r - l) / 1.88).max((b - a) / (top + 0.95));
            view.at -= (l + r) * 0.5;
            if over > 1.0 {
                view.half *= over;
            }
            view.mid += if b > top { b - top } else if a < -0.95 { a + 0.95 } else { 0.0 } * view.half;
        }
        view
    }

    /// Loud music leans the camera a little.
    fn tilt(&self, r: f32, side: f32) -> f32 {
        if self.shot.energy > 0.45 && r < 0.4 {
            side * lerp(1.0, 4.0, r / 0.4)
        } else {
            0.0
        }
    }

    /// They stand in the middle and the words to both sides.
    fn split(&mut self, st: &mut Station, take: &Take, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> (View, f32) {
        let (mut half, mid, near) = match take.crop {
            Crop::Waist | Crop::Face => (0.5, 1.28, 0.8),
            Crop::Knees => (0.74, 1.09, 0.0),
            Crop::Whole => (0.98, 0.9, 0.0),
        };
        let mut mid = mid;
        if both {
            half = (1.46 / self.aspect).max(0.86);
            mid = half * 0.93;
        }
        let yaw = lerp(-9.0, 9.0, r(1));
        let view = View { half, mid, at: 0.0, yaw, pitch: lerp(-5.0, 2.0, r(3)), roll: self.tilt(r(4), yaw.signum()), spread: LENS };
        let view = if both { self.gathers(view, foot, 0.0) } else { self.holds(view, foot, &[foot + Vec3::Y * TOP * SIZE]) };
        let (cam, far) = view.camera(foot, self.aspect);
        let wide = view.half * self.aspect;
        let (low, top) = self.barred(-0.64, 0.8);
        if both {
            // A little before them, or their arms and hair would swing across it.
            let [l, r] = [-1.0, 1.0].map(|x| cam.project(foot + Vec3::new(x * (APART - 0.36) * SIZE, SIZE, 0.0), self.aspect).0);
            let pane = pane(&cam, self.aspect, [l, low, r, top], far - 0.42 * SIZE, 0.0, 0.05 * SIZE);
            self.fill(st, words, &pane, words.len().clamp(1, 5), 0.0, 0.55, SIZE * 0.5);
            return (view, near);
        }
        let inner = match take.crop {
            Crop::Waist | Crop::Face => 0.33,
            _ => 0.42,
        } + self.hair(take.who);
        let inner = inner / wide;
        let (first, second) = self.halves(words);
        let behind = far + 0.8 * SIZE;
        let lean = lerp(4.0, 16.0, r(7));
        let cap = SIZE * 0.42;
        for (words, rect, lean, across) in [(first, [-0.94, low, -inner, top], lean, 0.7), (second, [inner, low, 0.94, top], -lean, -0.7)] {
            if words.is_empty() {
                continue;
            }
            let pane = pane(&cam, self.aspect, rect, behind, lean, 0.05 * SIZE);
            let rows = self.rows(&words, 4);
            self.fill(st, &words, &pane, rows, across, 0.55, cap);
        }
        (view, near)
    }

    /// Words in two groups of about the same length, never parting what belongs together.
    fn halves(&self, words: &[usize]) -> (Vec<usize>, Vec<usize>) {
        let own = &self.shot.words;
        let length = |w: &[usize]| w.iter().map(|&i| tongue::length(&own[i].text) as f32 + 0.6).sum::<f32>();
        let parts = |k: usize| own[words[k]].tie != Tie::Tail && !super::staging::leads(&own[words[k - 1]]);
        let k = (1..words.len())
            .min_by(|&a, &b| {
                let off = |k: usize| (length(&words[..k]) - length(&words[k..])).abs() + if parts(k) { 0.0 } else { 30.0 };
                off(a).total_cmp(&off(b))
            })
            .unwrap_or(words.len());
        (words[..k].to_vec(), words[k..].to_vec())
    }

    /// From above, on letters standing on the ground before them.
    fn low(&mut self, st: &mut Station, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> View {
        let yaw = lerp(-20.0, 20.0, r(1));
        let view = View { half: 1.3, mid: 0.6, at: 0.0, yaw, pitch: -lerp(17.0, 23.0, r(3)), roll: self.tilt(r(4), yaw.signum()), spread: LENS };
        let mut view = self.stands(view, foot, -0.3, 0.88);
        if both {
            view = self.gathers(View { half: view.half.max(1.5 / self.aspect), ..view }, foot, 0.0);
        }
        let (cam, _) = view.camera(foot, self.aspect);
        let (_, feet, _) = cam.project(foot, self.aspect);
        let (low, _) = self.barred(-0.86, 1.0);
        let Some((far, _)) = ground(&cam, self.aspect, 0.0, low) else { return view };
        let pane = pane(&cam, self.aspect, [-0.92, low, 0.92, feet - 0.05], far, -yaw * 0.4, 0.02);
        self.fill(st, words, &pane, 1, 0.0, 0.0, SIZE * 0.6);
        view
    }

    /// From higher up, on letters lying on the ground before them.
    fn lying(&mut self, st: &mut Station, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> View {
        let yaw = lerp(-16.0, 16.0, r(1));
        let view = View { half: 1.3, mid: 0.5, at: 0.0, yaw, pitch: -lerp(26.0, 31.0, r(3)), roll: self.tilt(r(4), yaw.signum()), spread: LENS };
        let mut view = self.stands(view, foot, -0.28, 0.88);
        if both {
            view = self.gathers(View { half: view.half.max(1.5 / self.aspect), ..view }, foot, 0.0);
        }
        let (cam, _) = view.camera(foot, self.aspect);
        let (_, feet, _) = cam.project(foot, self.aspect);
        let (low, _) = self.barred(-0.92, 1.0);
        let ends = [ground(&cam, self.aspect, 0.0, low), ground(&cam, self.aspect, 0.0, feet - 0.13), ground(&cam, self.aspect, 0.92, low), ground(&cam, self.aspect, -0.92, low)];
        let [Some((_, near)), Some((_, last)), Some((_, right)), Some((_, left))] = ends else { return view };
        let long = (last - near).length();
        let turn = Quat::from_rotation_y(cam.yaw) * Quat::from_rotation_x(-90.0 * DEG);
        let pane = Pane { m: Mat4::from_rotation_translation(turn, near + Vec3::Y * 0.03), w: (right - left).length(), h: long, off: 0.0 };
        let a = st.pieces.len();
        let rows = self.rows(words, 3);
        self.fill(st, words, &pane, rows, 0.0, 1.0, SIZE * 0.5);
        for p in &mut st.pieces[a..] {
            p.deep = p.deep.min(0.05 * SIZE);
        }
        view
    }

    /// They stand on the words.
    fn plinth(&mut self, st: &mut Station, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> (View, f32) {
        let yaw = lerp(-15.0, 15.0, r(1));
        // The letters are as high as the width lets them be, and the picture as high as both.
        let most = 0.66 * SIZE;
        let aspect = self.aspect;
        let wide = |high: f32| ((high / SIZE + TOP + 0.2) * 0.5).max(if both { 1.42 / aspect } else { 0.0 });
        let mut high = most;
        let slab = 0.07 * SIZE;
        let a = st.pieces.len();
        let mut size = [0.0; 2];
        for round in 0..2 {
            st.pieces.truncate(a);
            let pane = Pane { m: Mat4::from_translation(foot + Vec3::Z * 0.41 * SIZE), w: wide(high) * SIZE * self.aspect * 1.72, h: high, off: 0.0 };
            size = self.fill(st, words, &pane, 1, 0.0, 0.0, most);
            if size[1] >= high * 0.98 || round == 1 {
                break;
            }
            high = size[1].max(0.2 * SIZE);
        }
        let high = size[1];
        let deep = 0.68 * SIZE;
        for p in &mut st.pieces[a..] {
            p.deep = deep * 0.92;
            p.come = Come::Light;
            // What bends or flies would leave nothing to stand on.
            if !matches!(p.fx, Fx::None) {
                p.fx = Fx::None;
            }
        }
        let broad = size[0].max(if both { 2.0 * APART * SIZE + 0.7 * SIZE } else { 0.8 * SIZE }) + 0.14 * SIZE;
        let mut slabs = vec![(high + slab * 0.5, slab, broad, deep * 1.04, self.style.step)];
        slabs.push((high + slab * 0.5, slab * 0.34, broad * 1.004, deep * 1.05, self.style.edge));
        for (y, h, w, d, finish) in slabs {
            st.props.push(Prop {
                mesh: self.kit.block,
                how: How::SOLID,
                body: finish.all_round(),
                place: Mat4::from_scale_rotation_translation(Vec3::new(w, h, d), Quat::IDENTITY, foot + Vec3::Y * y),
                on: 0.0,
                off: f32::MAX,
                come: Come::Light,
                go: Go::Cut,
                from: Vec3::ZERO,
                seed: 0,
            });
        }
        let lift = high + slab;
        let half = wide(lift);
        // The middle of the picture is measured from where they stand.
        let mid = half - 0.12 - lift / SIZE;
        let pitch = lerp(-7.0, 2.0, r(3));
        // From farther off, or the corners of so wide a block come at the lens.
        let view = View { half, mid, at: 0.0, yaw, pitch, roll: self.tilt(r(4), yaw.signum()), spread: lerp(0.29, 0.35, r(5)) };
        let front = |x: f32| foot + Vec3::new(x * size[0] * 0.5, 0.0, 0.68 * SIZE);
        (self.holds(view, foot + Vec3::Y * lift, &[front(-1.0), front(1.0), foot + Vec3::Y * (lift + TOP * SIZE)]), lift)
    }

    /// The words over their heads.
    fn above(&mut self, st: &mut Station, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> View {
        let letters: usize = words.iter().map(|&i| tongue::length(&self.shot.words[i].text)).sum();
        let rows = if letters > 14 { self.rows(words, 2) } else { 1 };
        let least = if both { 1.5 / self.aspect } else { 1.2 };
        let yaw = lerp(-16.0, 16.0, r(1));
        let (pitch, roll, spread) = (lerp(-2.0, 3.0, r(3)), self.tilt(r(4), yaw.signum()), lerp(0.46, 0.54, r(5)));
        let (_, top) = self.barred(0.0, 0.88);
        let line = if self.plan.is_some_and(|p| p.signed) { 0.22 } else { 0.0 };
        // They take three fifths of the picture, or more where the words need less of it.
        let mut high = TOP * if line > 0.0 { 0.74 } else if rows > 1 { 0.62 } else { 0.46 };
        let a = st.pieces.len();
        let (mut view, mut on, mut size);
        loop {
            st.pieces.truncate(a);
            let half = ((TOP + high + 0.34 + line) * 0.5).max(least);
            view = View { half, mid: half - 0.13, at: 0.0, yaw, pitch, roll, spread };
            if self.plan.is_some_and(|p| p.barred) {
                (view.half, view.mid) = (half * 1.12, half * 1.02 - 0.13);
            }
            let (cam, far) = view.camera(foot, self.aspect);
            let head = cam.project(foot + Vec3::Y * TOP * SIZE, self.aspect).1;
            on = pane(&cam, self.aspect, [-0.9, head + 0.04, 0.9, top - line / view.half], far + 0.7 * SIZE, -yaw * 0.6, 0.0);
            size = self.fill(st, words, &on, rows, 0.0, 0.3, SIZE * 1.1);
            let took = size[1] / on.h;
            if took > 0.9 || half <= least + 1e-3 || size[1] <= 0.0 {
                break;
            }
            high *= (took + 0.03).max(0.4);
        }
        let ([w, h], pane) = (size, on);
        if w > 0.0 && self.apart.is_none() && st.pieces.len() > a {
            // They hang from something.
            for x in [-0.36, 0.36] {
                let foot = pane.m.transform_point3(Vec3::new(x * w, (pane.h - h) * 0.3 + h, -0.06 * SIZE));
                st.props.push(Prop {
                    mesh: self.kit.cube,
                    how: How::SOLID,
                    body: self.style.step.all_round(),
                    place: Mat4::from_translation(foot + Vec3::Y * 7.0) * Mat4::from_scale(Vec3::new(0.05, 14.0, 0.05)),
                    on: 0.0,
                    off: f32::MAX,
                    come: Come::Light,
                    go: Go::Cut,
                    from: Vec3::ZERO,
                    seed: 0,
                });
            }
        }
        view
    }

    /// One huge word behind their head, as the name of a magazine stands behind whoever is on
    /// its cover.
    fn mast(&mut self, st: &mut Station, words: &[usize], foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> (View, f32) {
        let tall = self.aspect < BESIDE;
        let half = if both { (1.4 / self.aspect).max(0.8) } else if tall { 0.8 } else { 0.58 };
        let mid = if both || tall { 1.72 - half * 0.42 } else { 1.42 };
        let yaw = lerp(-14.0, 14.0, r(1));
        let view = View { half, mid, at: 0.0, yaw, pitch: lerp(-3.0, 3.0, r(3)), roll: self.tilt(r(4), yaw.signum()), spread: 0.4 };
        let (cam, far) = view.camera(foot, self.aspect);
        let head = cam.project(foot + Vec3::Y * 1.62 * SIZE, self.aspect).1;
        let (_, top) = self.barred(0.0, 0.94);
        let pane = pane(&cam, self.aspect, [-0.96, head - 0.24, 0.96, top], far + 0.6 * SIZE, 0.0, 0.0);
        self.fill(st, words, &pane, 1, 0.0, 0.0, SIZE * 1.2);
        (view, if both || tall { 0.0 } else { 0.7 })
    }

    /// Only them.
    fn bare(&mut self, take: &Take, foot: Vec3, both: bool, r: &impl Fn(u32) -> f32) -> (View, f32) {
        let (half, mid, near) = match take.crop {
            _ if both => ((1.4 / self.aspect).max(0.96), 0.88, 0.0),
            Crop::Face => (0.35, 1.4, 1.0),
            Crop::Waist => (0.47, 1.3, 0.6),
            Crop::Knees => (0.73, 1.1, 0.0),
            Crop::Whole => (0.98, 0.9, 0.0),
        };
        let side = take.side as f32;
        if take.way == Way::Far {
            // Through a long lens.
            let view = View { half: half.max(1.34), mid: 1.18, at: 0.0, yaw: side * lerp(3.0, 12.0, r(1)), pitch: 3.0, roll: 0.0, spread: 0.24 };
            return (view, 0.0);
        }
        let at = if both { 0.0 } else { side * lerp(0.0, 0.24, r(2)) };
        let view = View { half, mid, at, yaw: side * lerp(6.0, 26.0, r(1)), pitch: lerp(-6.0, 3.0, r(3)), roll: self.tilt(r(4), side), spread: LENS };
        (self.holds(view, foot, &[foot + Vec3::Y * TOP * SIZE]), near)
    }

    /// In a narrow window: they in the upper part of the picture, the words below.
    fn stacked(&mut self, st: &mut Station, take: &Take, words: &[usize], foot: Vec3, r: f32) -> View {
        // From how high up they are in it, and where that is in the picture.
        let from = match (take.kind, take.crop) {
            (Kind::Near, _) | (_, Crop::Waist | Crop::Face) => 0.86,
            (_, Crop::Knees) => 0.42,
            _ => 0.0,
        };
        let line = -0.1;
        let top = 0.93;
        let half = (TOP - from) / (top - line);
        let mid = TOP - top * half;
        let yaw = lerp(-14.0, 14.0, r);
        let view = View { half, mid, at: 0.0, yaw, pitch: -lerp(2.0, 6.0, rand(take.seed, 903)), roll: 0.0, spread: LENS };
        let (cam, far) = view.camera(foot, self.aspect);
        let (low, line) = (-0.9, if from > 0.0 { line - 0.06 } else { line - 0.1 });
        // Before them, out of reach.
        let near = (far - 0.6 * SIZE).max(far * 0.4);
        let near = ground(&cam, self.aspect, 0.0, low).map_or(near, |(d, _)| (d * 0.98).min(near));
        let pane = pane(&cam, self.aspect, [-0.92, low, 0.92, line], near, 0.0, 0.0);
        let rows = self.rows(words, 4);
        self.fill(st, words, &pane, rows, 0.0, 1.0, SIZE * 0.5);
        view
    }

    /// Dark air behind the words of a take, where what is behind them is busy.
    fn hushed(&self, st: &mut Station, first: usize, t: &Timed) {
        if self.style.shade <= 0.0 || matches!(t.take.kind, Kind::Low | Kind::Plinth | Kind::Floor) || st.pieces.len() == first || self.apart.is_some() {
            return;
        }
        let mut ends = vec![first, st.pieces.len()];
        if t.take.kind == Kind::Split {
            // One behind each half.
            let turn = |k: usize| st.pieces[k].place.z_axis.x;
            if let Some(k) = (first + 1..st.pieces.len()).find(|&k| (turn(k) - turn(k - 1)).abs() > 0.02) {
                ends.insert(1, k);
            }
        }
        for g in ends.windows(2) {
            let turn = Quat::from_mat4(&st.pieces[g[0]].place);
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for c in st.pieces[g[0]..g[1]].iter().flat_map(|p| p.corners()) {
                let c = turn.inverse() * c;
                (lo, hi) = (lo.min(c), hi.max(c));
            }
            let (size, mid) = (hi - lo, (lo + hi) * 0.5);
            let mut body = Body::new(Mat4::IDENTITY);
            body.color = [0.001, 0.001, 0.0015, self.style.shade];
            body.mat = [Air::Glow as u32 as f32, 0.0, 0.0, 0.0];
            st.props.push(Prop {
                mesh: self.kit.quad,
                how: How::CLEAR,
                body,
                place: Mat4::from_rotation_translation(turn, turn * Vec3::new(mid.x, mid.y, lo.z - 0.5)) * Mat4::from_scale(Vec3::new(size.x * 1.35 + 1.4, size.y * 1.6 + 2.0, 1.0)),
                on: t.from,
                off: f32::MAX,
                come: Come::Light,
                go: Go::Cut,
                from: Vec3::ZERO,
                seed: 0,
            });
        }
    }

    /// Has everything a take brought be there with it and go with it, each word with the voice.
    fn on_time(&self, st: &mut Station, pieces: usize, props: usize, t: &Timed) {
        let after = if t.last { f32::MAX } else { t.until };
        for p in &mut st.props[props..] {
            p.on = if t.k == 0 { self.shot.start - 2.0 } else { t.from };
            p.off = after;
            p.go = if t.last { Go::Stay } else { Go::Cut };
        }
        let first = t.words.first().copied();
        let mut more = Vec::new();
        for p in &mut st.pieces[pieces..] {
            let Some(w) = self.shot.words.get(p.of) else { continue };
            p.come = match p.come {
                // Out of the lens or from all over it would come through whoever sings.
                Come::Slam | Come::Gather => Come::Hit,
                Come::Fly => Come::Pop,
                come => come,
            };
            if t.take.again {
                // It has been sung already.
                (p.come, p.on, p.fx) = (Come::Hit, t.from, Fx::None);
                if after < f32::MAX {
                    (p.off, p.go) = (after, Go::Cut);
                }
                continue;
            }
            let start = if t.k == 0 { f32::MIN } else { t.from };
            if p.come == Come::Light {
                p.on = if t.k == 0 { self.shot.start - 0.3 } else { t.from };
            } else {
                p.on = (w.at - p.come.lead(p.word.letters.len())).max(start);
                if t.k > 0 && first == Some(p.of) && w.at - t.from < 0.16 {
                    p.come = Come::Hit;
                    p.on = t.from;
                }
                // Where the words that count will stand, from the start: the picture is whole
                // before all of it has been sung.
                let seen = t.from.max(self.shot.start - 0.1);
                if !small_word(w) && w.at - seen > 0.2 && self.shot.page.page != Page::Heavy {
                    let mut g = p.clone();
                    g.of = usize::MAX;
                    g.ghost = 0.2;
                    g.on = seen;
                    g.sung = g.on;
                    g.off = w.at + 0.02;
                    g.go = Go::Stay;
                    g.come = if t.k > 0 { Come::Light } else { g.come };
                    g.trail.0 = 0;
                    g.fx = Fx::None;
                    g.strong = false;
                    more.push(g);
                }
            }
            if after < f32::MAX {
                p.off = after;
                p.go = Go::Cut;
            }
            if p.strong && self.shot.heavy {
                st.knocks.push(Knock { at: w.at + 0.03, place: Vec3::ZERO, force: 0.8 });
            }
        }
        for g in &mut more {
            g.off = g.off.min(after);
        }
        st.pieces.extend(more);
    }

    /// For whoever wants it still: one picture whose words wait in their places.
    pub(super) fn stilled(&self, st: &mut Station) {
        let there = st.start - 2.0;
        st.knocks.clear();
        st.pieces.retain(|p| p.ghost <= 0.0);
        for p in &mut st.props {
            p.on = there;
        }
        for p in &mut st.pieces {
            (p.come, p.on, p.fx, p.go, p.trail.0) = (Come::Light, there, Fx::None, Go::Stay, p.trail.0.min(7));
            p.drift = Vec3::ZERO;
        }
        st.looks.truncate(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            cast::cast,
            enter, kit,
            singers::{self, along, Dance, Steps},
            station::overlaid,
            tests::{film_of, stood, LINES},
        },
        *,
    };
    use crate::{kinetic::FONT_FILES, text::TextEngine};

    /// Whoever sings is in every picture of a sung line from its first moment to its last, whole
    /// from the top of the head to the waist at the least; each word is in it too as it is sung,
    /// not over anybody's face and not behind anybody.
    #[test]
    fn a_sung_line_has_its_singer_and_its_words_in_the_picture() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let kit = kit::tests::kit();
        let mut bad = Vec::new();
        let mut wrong = 0;
        for (artist, aspect) in ["Somebody, Hatsune Miku", "Kasane Teto", "Hatsune Miku, Kasane Teto"].into_iter().flat_map(|a| [0.6, 1.0, 1.6, 1.78, 2.4].map(|b| (a, b))) {
            let (mut all, mut off, mut words, mut out, mut over, mut behind, mut longest) = (0, 0, 0, 0, 0, 0, 0.0f32);
            for id in 0..5 {
                let mut film = film_of(&LINES, artist);
                film.track_id = format!("sung{id}");
                let steps = Steps::of(&film, &film.music, 0.0, &singers::dancers(&film));
                let dance = Dance { steps: &steps, music: &film.music, shift: 0.0 };
                let world = [World::Arena, World::Roll, World::OnAir, World::City, World::Pads][id];
                for (act, (mut stations, _)) in cast(&film).acts.iter().zip(stood(&film, world, None, false, aspect, &mut text)) {
                    enter(&film, act, &kit, aspect, &mut stations, &mut [], &mut Vec::new(), Some(&dance));
                    for (n, st) in stations.iter().enumerate().filter(|s| s.1.home) {
                        let there = st.travel.there(st.start);
                        // Until the camera sets off for the next line.
                        let leaves = stations.get(n + 1).map_or(st.end, |next| next.travel.sets_off(next.start).min(st.end));
                        let at = |t: f32| {
                            let mut camera = st.pose(t, aspect).camera();
                            camera.eye += along(st, &dance, t);
                            camera
                        };
                        let heads = |t: f32| -> Vec<([f32; 4], bool, f32)> {
                            let camera = at(t);
                            let whom = st.whom(t);
                            st.places
                                .iter()
                                .filter(|p| t >= p.from && t < p.to)
                                .map(|p| {
                                    let dancer = p.who.dancer().expect("one who dances");
                                    let (whole, _) = dancer.at(&dance.step(p, st, dancer, t, false), t, [0.0; 2]);
                                    let head = p.stands(t).over(whole.at[4] + whole.turn[4] * Vec3::Y * 0.1);
                                    let waist = p.stands(t).over(whole.at[1]);
                                    let ((x, y, far), (hips, ..)) = (camera.project(head, aspect), camera.project(waist, aspect));
                                    let r = 0.11 * p.spot.size / (far * camera.spread);
                                    let meant = whom == 0 || whom & (1 << p.who as u8) != 0;
                                    let fine = far > 0.3 && x.abs() + r / aspect < 1.0 && y.abs() + r < 1.0 && hips.abs() < 1.0;
                                    ([x - r / aspect, y - r, x + r / aspect, y + r], !meant || fine, far)
                                })
                                .collect()
                        };
                        let mut since = there;
                        for i in 0..((leaves - there - 0.03) / 0.1).max(0.0) as usize {
                            let t = there + i as f32 * 0.1 + 0.02;
                            let now = heads(t);
                            all += 1;
                            if !now.is_empty() && now.iter().all(|h| h.1) {
                                since = t;
                            } else {
                                off += 1;
                                longest = longest.max(t - since);
                                if t - since > 0.25 && bad.len() < 40 {
                                    bad.push(format!("{artist} at {aspect}, {world:?}: nobody whole at {t:.2}, {:.2} s into a {:?} of {:?}", t - there, st.take(t), now.iter().map(|h| h.0.map(|v| (v * 100.0) as i32)).collect::<Vec<_>>()));
                                }
                            }
                        }
                        for p in st.pieces.iter().filter(|p| p.of != usize::MAX && p.ghost <= 0.0 && p.life.is_none()) {
                            let t = (p.sung + 0.12).max(p.on + 0.1).min(p.off - 0.02).min(leaves - 0.02);
                            if t < there {
                                continue;
                            }
                            let mut camera = at(t);
                            // The words go along with a camera that goes along with somebody.
                            camera.eye -= along(st, &dance, t) * 0.85;
                            words += 1;
                            let Some(b) = p.seen(&camera, aspect) else {
                                out += 1;
                                continue;
                            };
                            if b[0] < -1.0 || b[2] > 1.0 || b[1] < -1.0 || b[3] > 1.0 {
                                out += 1;
                                if bad.len() < 40 {
                                    bad.push(format!("{artist} at {aspect}, {world:?}: a word is at {:?} at {t:.2}", b.map(|v| (v * 100.0) as i32)));
                                }
                            }
                            let far = (p.middle() - camera.eye).dot(camera.axes()[2]);
                            for (head, _, away) in heads(t) {
                                if far < away && overlaid(&head, &b) > 0.12 {
                                    over += 1;
                                } else if far >= away && overlaid(&b, &head) > 0.12 {
                                    behind += 1;
                                }
                            }
                        }
                    }
                }
            }
            assert!(all > 1000 && words > 200, "{artist}: {all} pictures, {words} words");
            if off * 200 > all || longest > 0.3 || out > 0 || over > 0 || behind > 4 {
                wrong += 1;
            }
            println!("{artist} at {aspect}: {off} of {all} without anybody whole ({longest:.2} s at most); of {words} words {out} out of it, {over} over a face, {behind} behind a head");
        }
        assert!(wrong == 0, "{wrong} times something is out of the picture or in the way:\n{}", bad.join("\n"));
    }

    /// Nobody dances through letters that are there to be read, or swings their hair through them.
    #[test]
    fn nobody_dances_through_the_words() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let kit = kit::tests::kit();
        let (mut all, mut bad) = (0, Vec::new());
        for artist in ["Somebody, Hatsune Miku", "Kasane Teto", "Hatsune Miku, Kasane Teto"] {
            for (id, aspect) in [1.78, 1.6, 1.0, 1.78, 2.2, 0.6].into_iter().enumerate() {
                let mut film = film_of(&LINES, artist);
                film.track_id = format!("through{id}");
                let steps = Steps::of(&film, &film.music, 0.0, &singers::dancers(&film));
                let dance = Dance { steps: &steps, music: &film.music, shift: 0.0 };
                let world = [World::Arena, World::Roll, World::City][id % 3];
                for (act, (mut stations, _)) in cast(&film).acts.iter().zip(stood(&film, world, None, false, aspect, &mut text)) {
                    enter(&film, act, &kit, aspect, &mut stations, &mut [], &mut Vec::new(), Some(&dance));
                    for (n, st) in stations.iter().enumerate().filter(|s| s.1.home) {
                        let leaves = stations.get(n + 1).map_or(st.end, |next| next.travel.sets_off(next.start).min(st.end));
                        let from = st.travel.there(st.start);
                        for i in 0..((leaves - from) / 0.12).max(0.0) as usize {
                            let t = from + i as f32 * 0.12 + 0.02;
                            let mut camera = st.pose(t, aspect).camera();
                            camera.eye += along(st, &dance, t);
                            for p in st.places.iter().filter(|p| t >= p.from && t < p.to) {
                                all += 1;
                                let dancer = p.who.dancer().expect("one who dances");
                                let (whole, face) = dancer.at(&dance.step(p, st, dancer, t, false), t, [0.0; 2]);
                                let lumps = singers::lumps(&singers::figure(p.who, dancer, &whole, &face, &p.stands(t), &p.who.light(0.0, 0.0, 0.0)));
                                let mut worst = 0.0f32;
                                for q in st.pieces.iter().filter(|q| q.ghost <= 0.0 && t >= q.sung.max(q.on) && t < q.off) {
                                    let (into, k) = (q.place.inverse(), q.place.x_axis.truncate().length());
                                    let half = Vec3::new(q.word.width() * q.size, q.word.height() * q.size, q.deep) * 0.5;
                                    for on in lumps.iter().flat_map(|(a, b, r)| (0..4).map(move |s| (a.lerp(*b, s as f32 / 3.0), *r))) {
                                        let (x, y, far) = camera.project(on.0, aspect);
                                        if far > 0.3 && x.abs() < 1.0 && y.abs() < 1.0 {
                                            let at = into.transform_point3(on.0) + Vec3::Z * half.z;
                                            worst = worst.max(on.1 - (at.abs() - half).max(Vec3::ZERO).length() * k);
                                        }
                                    }
                                }
                                if worst > 0.03 {
                                    bad.push(format!("{artist} at {aspect}: {worst:.2} deep in a word at {t:.2} of {}", film.track_id));
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("{} of {all}", bad.len());
        assert!(all > 10_000 && bad.len() * 500 < all, "{} of {all}:\n{}", bad.len(), bad.join("\n"));
    }
}
