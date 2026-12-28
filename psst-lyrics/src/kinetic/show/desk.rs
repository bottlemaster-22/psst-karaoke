//! The lights of a stage, run with the song as somebody at a desk runs them: a few for a verse and
//! all of them for a chorus, a breath of dark before it comes, and one group after the other
//! down at the end. A set says which group a lamp of its is in, the shader looks up how far up
//! that is.

use super::{
    motion::{lerp, sat, smooth},
    singers,
};
use crate::kinetic::{
    film::{Film, Mood, Role, Scene},
    music::Music,
};
use crate::space::Body;

/// The lights that go up and down together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Group {
    /// On from first to last: what keeps a dark stage from being nothing at all.
    Floor = 1,
    /// What the whole stage is built round, at its back.
    Back = 2,
    /// Lamps with beams.
    Beams = 3,
    /// What stands to the sides.
    Sides = 4,
    /// There with a blow in the music, and gone again.
    Blow = 5,
    /// Where the song is at its loudest.
    High = 6,
    /// Kept for the last chorus.
    Last = 7,
    /// What everybody holds up.
    Crowd = 8,
    /// Those of whoever is the first or the second of two, up while they sing.
    First = 9,
    Second = 10,
    /// One bar these and the next bar those.
    Even = 11,
    Odd = 12,
}

pub const GROUPS: usize = 12;

/// A lamp's place at the desk.
pub trait Worked {
    fn on(&mut self, group: Group) -> &mut Self;
}

impl Worked for Body {
    /// What follows the beat goes on doing so. Below zero is a group and that together.
    fn on(&mut self, group: Group) -> &mut Self {
        self.fx[1] = -(group as u32 as f32 + self.fx[1].clamp(0.0, 1.0) * 0.99);
        self
    }
}

/// What a desk is worked by.
pub struct Now<'a> {
    pub film: &'a Film,
    pub music: &'a Music,
    /// The song's time, and that of the music.
    pub t: f32,
    pub mt: f32,
    pub heard: bool,
    /// A blow in the music.
    pub hit: f32,
    /// Lights stay as they are for a whole part, or at least don't flash.
    pub calm: bool,
    pub steady: bool,
}

/// How many beats before a loud part it goes dark.
const BREATH: f32 = 1.0;
/// How long the lights take to go down when it is over.
const DOWN: f32 = 4.2;

impl Now<'_> {
    /// How far up each group is, and how far down what hangs over the stage has come.
    pub fn levels(&self) -> ([[f32; 4]; 3], [f32; 4]) {
        let scenes = &self.film.scenes;
        let on = self.film.scene_at(self.t);
        let Some(scene) = scenes.get(on) else { return ([[1.0; 4]; 3], [1.0; 4]) };
        let mut up = self.set(on);
        let since = self.t - scene.start;
        if on > 0 && !self.calm {
            // Up at once, down in their own time.
            let was = self.set(on - 1);
            for (v, w) in up.iter_mut().zip(was) {
                *v = lerp(w, *v, smooth(sat(since / if *v > w { 0.1 } else { 0.9 })));
            }
        }
        let mut hung = self.hung(on);
        let beat = self.music.beat_len().clamp(0.3, 0.8);
        if let Some(next) = scenes.get(on + 1).filter(|_| !self.calm) {
            let left = next.start - self.t;
            // What hangs is there by the time it is needed.
            let to = self.hung(on + 1);
            for (v, w) in hung.iter_mut().zip(to) {
                *v = lerp(*v, w, smooth(1.0 - sat(left / (beat * 4.0))));
            }
            if loud(next) > loud(scene) + 0.15 {
                let dark = smooth(1.0 - sat((left - beat * 0.35) / (beat * (BREATH - 0.35))));
                for (k, v) in up.iter_mut().enumerate() {
                    *v *= 1.0 - dark * if k == 0 { 0.45 } else { 0.94 };
                }
            }
        }
        if !self.calm && on > 0 && loud(scene) > loud(&scenes[on - 1]) + 0.15 {
            // The first beat of it lands brighter than what stays.
            let more = 1.0 + if self.steady { 0.1 } else { 0.45 } * (-since * 3.2).exp();
            for v in &mut up[1..8] {
                *v *= more;
            }
        }
        // One bar this side and the next bar that.
        if let Some((bar, through)) = self.music.bar_at(self.mt).filter(|_| self.heard && !self.calm) {
            let there = smooth(sat(through * 10.0));
            let (now, was) = if bar % 2 == 0 { (10, 11) } else { (11, 10) };
            up[now] *= lerp(0.22, 1.0, there);
            up[was] *= lerp(1.0, 0.22, there);
        }
        up[4] = if self.calm || self.steady { up[4] * 0.3 } else { up[4] * self.hit };
        self.own(&mut up);
        self.ends(&mut up);
        let at = |k: usize| [up[k], up[k + 1], up[k + 2], up[k + 3]];
        ([at(0), at(4), at(8)], hung)
    }

    /// Where the sliders stand in part `i`.
    fn set(&self, i: usize) -> [f32; GROUPS] {
        let s = &self.film.scenes[i];
        // Whatever comes back comes back with more.
        let more = f32::from(s.repeat.min(2)) * 0.12;
        //                 floor back beams sides blow high last crowd
        let at: [f32; 8] = match s.role {
            Role::Intro => [0.8, 0.55, 0.35, 0.2, 0.3, 0.0, 0.0, 0.5],
            Role::Verse => [0.9, 0.55 + more, 0.3 + more, 0.3 + more, 0.4, 0.0, 0.0, 0.55],
            Role::Chorus => [1.0, 1.0, 0.8 + more, 0.85 + more, 1.0, 1.0, 0.0, 1.0],
            Role::Bridge => [0.7, 0.32, 0.55, 0.15, 0.5, 0.0, 0.0, 0.4],
            Role::Break => [1.0, 0.9, 1.0, 0.8, 1.0, 1.0, 0.0, 1.0],
            Role::Outro => [0.8, 0.5, 0.3, 0.2, 0.2, 0.0, 0.0, 0.6],
        };
        let soft = if self.film.mood == Mood::Bleak { 0.8 } else { 1.0 };
        let mut up = [1.0; GROUPS];
        for (to, v) in up.iter_mut().zip(at) {
            *to = v * soft;
        }
        up[6] = f32::from(u8::from(self.last(i)));
        up
    }

    /// How far down what hangs over the stage is: what belongs to its back and its sides, what is
    /// for the loud parts, and what is for the last chorus.
    fn hung(&self, i: usize) -> [f32; 4] {
        let role = self.film.scenes[i].role;
        let high = matches!(role, Role::Chorus | Role::Break);
        let put = |b: bool| f32::from(u8::from(b));
        [put(role != Role::Bridge), put(high || role == Role::Verse), put(high), put(self.last(i))]
    }

    fn last(&self, i: usize) -> bool {
        let scenes = &self.film.scenes;
        let last = scenes.iter().rposition(|s| s.role == Role::Chorus);
        // The only one there is is the first as well.
        last.is_some_and(|k| i >= k && scenes[k].repeat > 0) && matches!(scenes[i].role, Role::Chorus | Role::Break)
    }

    /// Whoever of two sings has their own lights up.
    fn own(&self, up: &mut [f32; GROUPS]) {
        let [a, _] = self.film.voices[..] else { return };
        let shots = &self.film.shots;
        let on = shots.partition_point(|s| s.start <= self.t).saturating_sub(1);
        let Some(shot) = shots.get(on) else { return };
        let sings = |i: usize| {
            let role = self.film.scenes.get(self.film.scene_at(shots[i].start + 0.01)).map_or(Role::Verse, |s| s.role);
            let who = singers::sung_by(self.film, i, role);
            [who.contains(&a), who.iter().any(|w| *w != a)].map(|b| if b { 1.0 } else { 0.25 })
        };
        let now = sings(on);
        let was = if on > 0 && !self.calm { sings(on - 1) } else { now };
        let k = smooth(sat((self.t - shot.start) / 0.22));
        up[8] = lerp(was[0], now[0], k);
        up[9] = lerp(was[1], now[1], k);
    }

    /// The first moments and the last.
    fn ends(&self, up: &mut [f32; GROUPS]) {
        let Some(end) = self.film.scenes.last().map(|s| s.end) else { return };
        if self.calm {
            return;
        }
        // Down one after the other, the floor last of all.
        const ORDER: [f32; GROUPS] = [6.0, 5.0, 2.0, 1.0, 0.0, 0.0, 0.0, 4.0, 4.0, 4.0, 1.0, 1.0];
        let left = end - self.t;
        if left < DOWN {
            for (v, k) in up.iter_mut().zip(ORDER) {
                *v *= 1.0 - smooth(sat((DOWN - left - k * 0.55) / 0.5));
            }
        }
        // They come on in the same way, where there is time for that before anybody sings.
        let first = self.film.shots.iter().find(|s| !s.words.is_empty()).map_or(end, |s| s.start);
        if self.t < first && first > 2.5 {
            let over = first.min(5.0);
            for (v, k) in up.iter_mut().zip(ORDER) {
                let at = (6.0 - k) / 6.0 * over * 0.6;
                *v *= smooth(sat((self.t - at) / 0.35));
            }
        }
    }
}

/// How much of the stage a part of the song asks for.
fn loud(s: &Scene) -> f32 {
    match s.role {
        Role::Chorus => 1.0,
        Role::Break => 0.95,
        Role::Verse => 0.5,
        Role::Bridge => 0.35,
        Role::Intro | Role::Outro => 0.4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::show::tests::{film_of, LINES};

    fn at(film: &Film, t: f32, calm: bool) -> ([f32; GROUPS], [f32; 4]) {
        let now = Now { film, music: &film.music, t, mt: t, heard: false, hit: 0.0, calm, steady: false };
        let (up, hung) = now.levels();
        (std::array::from_fn(|k| up[k / 4][k % 4]), hung)
    }

    #[test]
    fn a_chorus_has_more_light_than_a_verse_and_comes_out_of_the_dark() {
        let mut film = film_of(&LINES, "Somebody, Hatsune Miku");
        let end = film.scenes.last().unwrap().end;
        let scene = film.scenes[0].clone();
        let part = |role, start: f32, to: f32, repeat| Scene { role, start, end: to, repeat, ..scene.clone() };
        film.scenes = vec![
            part(Role::Verse, 0.0, end * 0.3, 0),
            part(Role::Chorus, end * 0.3, end * 0.5, 0),
            part(Role::Verse, end * 0.5, end * 0.7, 1),
            part(Role::Chorus, end * 0.7, end, 1),
        ];
        let sum = |t: f32| at(&film, t, false).0[1..8].iter().sum::<f32>();
        let verse = sum(end * 0.2);
        assert!(sum(end * 0.4) > verse * 1.6, "{} {verse}", sum(end * 0.4));
        assert!(sum(end * 0.3 - 0.1) < verse * 0.2, "no breath: {}", sum(end * 0.3 - 0.1));
        assert!(sum(end * 0.3 + 0.12) > sum(end * 0.4), "no blow at its start");
        // Something is kept for the end, and it is dark once that is over.
        assert_eq!((at(&film, end * 0.4, false).0[6], at(&film, end * 0.8, false).0[6]), (0.0, 1.0));
        assert_eq!((at(&film, end * 0.4, false).1[3], at(&film, end * 0.8, false).1[3]), (0.0, 1.0));
        assert!(at(&film, end - 0.02, false).0.iter().all(|v| *v < 0.05));
        // The floor is never quite dark before that.
        for k in 0..400 {
            let t = (end - DOWN) * k as f32 / 400.0;
            assert!(at(&film, t, false).0[0] > 0.35, "{t}");
        }
        // Where nothing may move by itself the light stays as it is all through a part.
        assert_eq!(at(&film, end * 0.31, true), at(&film, end * 0.49, true));
    }

    #[test]
    fn a_lamp_keeps_following_the_beat_in_its_group() {
        let mut b = Body::default();
        b.fx[1] = 0.6;
        b.on(Group::Sides);
        let own = -b.fx[1];
        assert_eq!(own.floor() as u32, Group::Sides as u32);
        assert!((own.fract() / 0.99 - 0.6).abs() < 1e-5);
        b.fx[1] = 1.0;
        assert_eq!((-b.on(Group::Odd).fx[1]).floor() as u32, Group::Odd as u32);
    }
}
