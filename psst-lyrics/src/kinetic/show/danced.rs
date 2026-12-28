//! What there is to see of whoever sings while nobody does: how a song of theirs opens with its
//! name, where it catches its breath, the dances between the words, and how it ends.

use glam::{Mat4, Quat, Vec3};

use super::{
    motion::{lerp, rand},
    printed::Shown,
    staging::{title_words, Stager},
    station::{Come, Station},
    sung::{Crop, Kind, Plan, Take, Timed, Way, BOTH, SIZE},
};
use crate::{
    kinetic::film::{Shot, Word},
    tongue,
};

/// Where in a song its name comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Opens,
    Rests,
    Ends,
}

impl Way {
    /// For how long a take like this holds the eye, before the pace of the song counts.
    pub fn lasts(self, crop: Crop) -> f32 {
        match (self, crop) {
            (Way::Drift, Crop::Face) => 1.3,
            (Way::Drift, Crop::Waist) => 1.7,
            (Way::Drift, _) => 2.3,
            (Way::Whip, _) => 2.2,
            (Way::Far, _) => 2.6,
            _ => 2.7,
        }
    }
}

impl Stager<'_> {
    /// Only them, cut from one take to the next on the beat.
    pub(super) fn danced(&mut self) -> Station {
        let mut st = self.ready();
        let every = self.every();
        let mut plan = self.plan.unwrap_or(Plan::empty(false));
        if plan.n == 0 || self.calm {
            let way = if self.calm { Way::Drift } else { Way::Round };
            let take = Take { first: 0, again: false, kind: Kind::Bare, crop: Crop::Whole, side: if self.r(741) < 0.5 { -1 } else { 1 }, who: every, seed: self.seed, way };
            plan = Plan { all: [take; Plan::MOST], n: 1, ..plan };
        }
        let (start, end) = (self.shot.start, self.shot.end);
        let own: Vec<f32> = plan.takes().iter().map(|t| t.way.lasts(t.crop)).collect();
        let k = (end - start) / own.iter().sum::<f32>().max(0.1);
        let mut from = start;
        let mut shown = Vec::new();
        for (i, take) in plan.takes().iter().enumerate() {
            let last = i + 1 == plan.takes().len();
            let until = if last { end } else { self.next_beat(from + own[i] * k - 0.15, 0.6).min(end - 0.6) };
            shown.push(self.shoot(&mut st, &Timed { take: *take, words: Vec::new(), from, until, k: i, last }, plan.swapped));
            from = until;
        }
        self.printed(&mut st, &shown);
        if self.calm {
            self.stilled(&mut st);
        }
        st
    }

    /// The song's name with them, all of it in the picture whenever any of it is. Nothing for a
    /// song of nobody's.
    pub(super) fn named(&mut self, card: Card) -> Option<Station> {
        let film = self.film;
        if film.voices.is_empty() || film.theme.is_some() {
            return None;
        }
        let name = title_words(&film.title);
        let tongue = film.tongue;
        let words: Vec<Word> = name.split_whitespace().flat_map(|w| tongue.split(w)).map(|(w, tie)| Word::plain(w, tie, tongue.small(w), 0.0, 1.0)).collect();
        if words.is_empty() {
            return Some(self.danced());
        }
        let mut st = self.ready();
        let every = self.every();
        let both = every.count_ones() > 1 && self.aspect >= BOTH;
        let plan = self.plan.unwrap_or(Plan::empty(false));
        let swapped = plan.swapped != self.leftward();
        let (start, end) = (self.shot.start, self.shot.end);
        // Each picture: whether it has the name in it, and from when to when it is on.
        let mut all: Vec<(bool, f32, f32)> = Vec::new();
        let mut at = start;
        let long = end - start;
        if self.calm {
            all.push((true, start, end));
            at = end;
        } else if card == Card::Opens && long > 2.8 {
            // Somebody in the dark, until the music hits.
            at = self.strikes(start + 0.55, start + 2.3);
            all.push((false, start, at));
            st.gloom = Some([start - 1.0, at]);
        } else if card == Card::Ends && long > 4.4 {
            let till = end - (long * 0.5).clamp(2.8, 5.0);
            while till - at > 1.0 {
                let next = self.next_beat(at + 1.9, 0.6).min(till);
                let next = if till - next < 1.0 { till } else { next };
                all.push((false, at, next));
                at = next;
            }
        }
        let mut named = true;
        while end - at > 0.05 {
            let own = if named { 3.0 } else { 1.8 };
            let mut next = if card == Card::Ends { end } else { self.next_beat(at + own, 0.6) };
            if end - next < if named { 1.3 } else { 2.2 } {
                next = end;
            }
            all.push((named, at, next));
            named = !named;
            at = next;
        }
        let letters: usize = words.iter().map(|w| tongue::length(&w.text)).sum();
        let longest = words.iter().map(|w| tongue::length(&w.text)).max().unwrap_or(1);
        let key = words.iter().enumerate().max_by_key(|(_, w)| tongue::length(&w.text)).map_or(0, |w| w.0);
        let mut was: Option<Kind> = None;
        let mut side: i8 = if self.r(741) < 0.5 { -1 } else { 1 };
        let mut shown = Vec::new();
        for (k, &(card_on, from, until)) in all.iter().enumerate() {
            let r = |i: u32| rand(self.seed ^ 0xCA2D, 16 * k as u32 + i);
            let signed = card_on && card != Card::Rests && !all[..k].iter().any(|a| a.0);
            let mut take = Take { first: 0, again: false, kind: Kind::Bare, crop: Crop::Waist, side, who: every, seed: self.seed ^ (k as u32 + 1).wrapping_mul(0x9E37_79B9), way: Way::Drift };
            if card_on {
                let fit: Vec<(Kind, Crop, f32)> = [
                    (Kind::Side, Crop::Whole, if both { 0.0 } else { 1.0 }),
                    (Kind::Side, Crop::Knees, if both || letters > 26 { 0.0 } else { 0.8 }),
                    (Kind::Above, Crop::Whole, if letters <= 18 { if both { 1.2 } else { 0.7 } } else { 0.0 }),
                    (Kind::Between, Crop::Whole, if both && words.len() <= 4 && longest <= 9 { 0.9 } else { 0.0 }),
                    (Kind::Plinth, Crop::Whole, if letters <= 14 && words.len() <= 3 && !signed && !self.groundless() { 0.9 } else { 0.0 }),
                    (Kind::Mast, Crop::Waist, if letters <= 9 && words.len() == 1 && !signed { 0.9 } else { 0.0 }),
                ]
                .into_iter()
                .filter(|f| f.2 > 0.0 && Some(f.0) != was)
                .collect();
                let all: f32 = fit.iter().map(|f| f.2).sum();
                let mut pick = r(1) * all;
                let one = fit.iter().find(|f| {
                    pick -= f.2;
                    pick <= 0.0
                });
                (take.kind, take.crop) = match one.or(fit.last()) {
                    Some(f) if !self.calm => (f.0, f.1),
                    _ => (if both { Kind::Between } else { Kind::Side }, Crop::Whole),
                };
                was = Some(take.kind);
            } else {
                take.crop = if both || k == 0 && r(2) < 0.5 { Crop::Whole } else if r(2) < 0.75 { Crop::Waist } else { Crop::Face };
                take.way = if k == 0 { Way::Drift } else { *[Way::Drift, Way::Round, Way::Into].get((r(3) * 3.0) as usize).unwrap_or(&Way::Drift) };
            }
            side = -side;
            let on = if self.calm { start - 1.0 } else { from + 0.05 };
            let shot = Shot {
                words: words.iter().enumerate().map(|(i, w)| Word { at: on + 0.06 * i as f32, ..w.clone() }).collect(),
                breaks: Vec::new(),
                adlibs: Vec::new(),
                heavy: false,
                ..self.shot.clone()
            };
            let a = st.pieces.len();
            let mut inner = Stager {
                film,
                shot: &shot,
                text: self.text,
                letters: self.letters,
                kit: self.kit,
                style: self.style,
                aspect: self.aspect,
                seed: self.seed,
                tones: self.tones,
                apart: self.apart,
                covered: false,
                steady: self.steady,
                calm: self.calm,
                world: self.world,
                share: None,
                plan: Some(Plan { signed, ..plan }),
                key,
            };
            let order: Vec<usize> = if card_on { (0..shot.words.len()).collect() } else { Vec::new() };
            // What stands behind it is not one of the line's own words.
            shown.push(Shown { word: None, ..inner.shoot(&mut st, &Timed { take, words: order, from, until, k, last: k + 1 == all.len() }, swapped) });
            for p in &mut st.pieces[a..] {
                p.of = usize::MAX;
            }
            if signed && st.pieces.len() > a {
                self.sign(&mut st, a, take.kind == Kind::Above, on + if self.calm { 0.0 } else { 0.6 });
            }
        }
        self.printed(&mut st, &shown);
        if self.calm {
            self.stilled(&mut st);
        }
        Some(st)
    }

    /// Whether letters have nothing to stand on here.
    fn groundless(&self) -> bool {
        self.apart.is_some() || matches!(self.world, super::cast::World::Sky | super::cast::World::Wall)
    }

    /// When the music hits between these two times: on the first bar's beat, or any.
    fn strikes(&self, from: f32, to: f32) -> f32 {
        let music = &self.film.music;
        let within = |b: &f32| *b >= from && *b <= to;
        let bar = music.downbeats.iter().filter_map(|&i| music.beats.get(i as usize).copied()).find(within);
        bar.or_else(|| music.beats.iter().copied().find(within)).unwrap_or(lerp(from, to, 0.3))
    }

    /// Whose song it is, in one row under the letters from number `a` on, or `over` them.
    fn sign(&mut self, st: &mut Station, a: usize, over: bool, on: f32) {
        let film = self.film;
        let names = film.artist.split(", ").filter(|n| !n.trim().is_empty()).take(3).collect::<Vec<_>>().join(" & ");
        let artist: Vec<&str> = names.split_whitespace().collect();
        if artist.is_empty() {
            return;
        }
        let own = &st.pieces[a..];
        let (off, go) = (own[0].off, own[0].go);
        // The way all of it faces.
        let out = own.iter().map(|p| p.place.z_axis.truncate().normalize_or(Vec3::Z)).sum::<Vec3>();
        let turn = Quat::from_rotation_y(out.x.atan2(out.z));
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for c in own.iter().flat_map(|p| p.corners()) {
            let c = turn.inverse() * c;
            (lo, hi) = (lo.min(c), hi.max(c));
        }
        let wide = (0.94 * (hi.x - lo.x)).min(0.1 * SIZE * names.chars().count() as f32);
        let tall = {
            let mut draft = self.blank();
            self.plaque(&mut draft, &artist, Mat4::IDENTITY, wide, 60.0, on, 0.06, false)
        };
        let gap = 0.075 * SIZE;
        let y = if over { hi.y + gap } else { (lo.y - gap - tall).max(0.03 * SIZE) };
        let b = st.pieces.len();
        self.plaque(st, &artist, Mat4::from_rotation_translation(turn, turn * Vec3::new((lo.x + hi.x) * 0.5, y, hi.z)), wide, 60.0, on, 0.06, false);
        for p in &mut st.pieces[b..] {
            p.of = usize::MAX;
            p.finish = self.style.minor;
            (p.come, p.off, p.go) = (Come::Fade, off, go);
        }
    }
}
