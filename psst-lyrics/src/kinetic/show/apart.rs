//! Lines that cut away from the world they are in to a ground of flat colour: type as a
//! poster has it, hard shadows, a photograph in dots. One word to a cut, a wall of moving
//! type, a dive from one letter into the next; and, for any loud line, several cameras.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    camera::frame,
    letters::{Make, Word as Cut},
    motion::{either, rand},
    singers,
    staging::{angle, crop, leads, Block, Stager, Staging, Style, DEG},
    station::{Come, Finish, Go, Level, Look, Piece, Prop, Station},
    world::{luma, mix, mul, shaded, Rig, Tones},
};
use crate::{
    kinetic::{
        art,
        film::{Film, Fx, Mood, Tie},
        palette,
    },
    space::{Air, Body, How, Stuff},
};

/// A ground and what reads on it. Colours are linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub ground: [f32; 3],
    pub ink: [f32; 3],
    /// The word that matters.
    pub key: [f32; 3],
}

pub(super) const BONE: [f32; 3] = [0.89, 0.86, 0.8];
pub(super) const BLACK: [f32; 3] = [0.0045, 0.004, 0.005];

pub(super) fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luma(a), luma(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A shade off `ground`, for what is painted on it without being the point: darker, or on a
/// dark one a little way to `to`.
fn shade(ground: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    let l = luma(ground);
    if l >= 0.03 {
        return mul(ground, 0.8);
    }
    let to = if luma(to) < 0.12 { BONE } else { to };
    mix(ground, to, ((l + 0.05) * 0.7 / (luma(to) - l)).min(0.4))
}

fn chroma(c: [f32; 3]) -> f32 {
    let lab = palette::oklab(super::encoded(c));
    lab[1].hypot(lab[2])
}

/// `c` as it can fill a whole picture: at its richest, and not so light that it blinds in the
/// middle of a dark song.
fn whole(c: [f32; 3], mood: Mood) -> [f32; 3] {
    let lab = palette::oklab(super::encoded(c));
    let (much, hue) = (lab[1].hypot(lab[2]), lab[2].atan2(lab[1]).to_degrees());
    let most = if mood.dark() { palette::own_light(hue) - 0.03 } else { 0.8 };
    if lab[0] <= most {
        return c;
    }
    super::linear(palette::lch(most, (much * 1.25).min(0.24), hue))
}

/// What reads on `ground`: letters, and the word that matters.
fn paint(ground: [f32; 3], loud: [f32; 3], flip: bool) -> Paint {
    let (dark, light) = (contrast(BLACK, ground), contrast(BONE, ground));
    if luma(ground) < 0.03 {
        // On black the letters carry the colour.
        return if flip {
            Paint { ground, ink: loud, key: BONE }
        } else {
            Paint { ground, ink: BONE, key: loud }
        };
    }
    let black = if dark >= 4.0 && light >= 3.4 { flip } else { dark > light };
    let (ink, other) = if black { (BLACK, BONE) } else { (BONE, BLACK) };
    Paint {
        ground,
        ink,
        key: if contrast(other, ground) >= 1.9 { other } else { ink },
    }
}

/// The grounds a line of this film can stand on, the one that is most the song's first.
pub fn paints(film: &Film, at: f32, seed: u32) -> Vec<Paint> {
    let t = super::dark(film, at + 0.01);
    if !film.voices.is_empty() {
        // The song's own three, and black in their light.
        let first = (rand(seed, 502) * 3.0) as usize;
        let mut all: Vec<Paint> = (0..3).filter_map(|k| singers::day(film, (first + k) % 3)).map(|d| Paint { ground: d.ground, ink: d.ink, key: d.pop }).collect();
        all.insert(1, paint(BLACK, t.pop, rand(seed, 501) < 0.6));
        return all;
    }
    let loud = whole(t.pop, film.mood);
    let second = whole(t.pop2, film.mood);
    let flip = rand(seed, 501) < 0.6;
    let mut out = Vec::new();
    if chroma(loud) > 0.05 {
        out.push(paint(loud, loud, flip));
        out.push(paint(BLACK, t.pop, flip));
    } else {
        // A song without colour is black and white.
        out.push(paint(BLACK, BONE, false));
        out.push(paint(mul(BONE, if film.mood.dark() { 0.62 } else { 0.95 }), BLACK, true));
    }
    let far = {
        let (a, b) = (palette::oklab(super::encoded(loud)), palette::oklab(super::encoded(second)));
        (a[1] - b[1]).hypot(a[2] - b[2])
    };
    if chroma(second) > 0.06 && far > 0.09 {
        out.push(paint(second, second, !flip));
    } else if !film.mood.dark() && chroma(loud) > 0.05 {
        out.push(paint(BONE, loud, true));
    }
    out
}

/// The colours of a line on `p`, as the stagings know them.
pub fn tones(p: &Paint, other: &Paint) -> Tones {
    Tones {
        ground: p.ground,
        ink: p.ink,
        pop: p.key,
        pop2: other.ground,
        deco: if contrast(other.ground, p.ground) > 1.5 { other.ground } else { p.ink },
        air: mul(p.ground, 0.5),
    }
}

/// Solid print in `face`, with sides that show how deep it is.
pub(super) fn cut(face: [f32; 3], ground: [f32; 3]) -> Finish {
    let side = if luma(face) < 0.03 {
        // Black letters: the ground's own colour, in shade.
        if luma(ground) > 0.3 {
            shaded(ground, 0.42)
        } else {
            mix(mul(ground, 0.5), BONE, 0.12)
        }
    } else if luma(ground) < 0.03 {
        shaded(face, 0.26)
    } else {
        BLACK
    };
    Finish {
        face,
        side,
        stuff: Stuff::Matte,
        gloss: 0.0,
        keep: 0.97,
        glow: 0.0,
        make: Make::Solid,
    }
}

/// The letters of a line on `p`.
pub fn style(own: Style, p: &Paint, other: &Paint, hard: bool, seed: u32) -> Style {
    let word = cut(p.ink, p.ground);
    let key = cut(p.key, p.ground);
    let block = if contrast(other.ground, p.ground) > 1.6 { *other } else { Paint { ground: p.ink, ink: p.ground, key: p.ground } };
    let come = |k: u32, options: &[Come]| options[(rand(seed, k) * options.len() as f32) as usize % options.len()];
    Style {
        word,
        key,
        minor: word,
        block: Finish { keep: 0.9, ..cut(block.ground, p.ground) },
        on_block: Finish { side: block.key, ..cut(block.ink, block.ground) },
        step: Finish { keep: 0.6, ..cut(mul(p.ground, 0.72), p.ground) },
        edge: cut(p.ink, p.ground),
        deep: 0.75,
        shade: 0.0,
        come: if hard { come(511, &[Come::Hit, Come::Pop, Come::Drop, Come::Flip]) } else { come(511, &[Come::Rise, Come::Pop, Come::Turn]) },
        key_come: if hard { come(512, &[Come::Slam, Come::Hit, Come::Slam]) } else { Come::Pop },
        ..own
    }
}

/// The light on a ground of one colour: exactly that colour where it is lit, half of it in
/// a shadow with a hard edge.
fn rig(ground: [f32; 3], seed: u32, floor: bool) -> Rig {
    let mut rig = Rig::flat(ground, 0.5);
    let s = if rand(seed, 521) < 0.5 { -1.0 } else { 1.0 };
    let toward = if floor {
        // Low from the side: long shadows across the ground.
        Vec3::new(s * 0.9, 0.62, 0.34)
    } else {
        [Vec3::new(s * 0.75, 0.8, 0.9), Vec3::new(s * 0.45, 1.0, 0.8), Vec3::new(s * 1.0, 0.55, 0.85)][(rand(seed, 522) * 3.0) as usize % 3]
    }
    .normalize();
    let g = &mut rig.globals;
    g.light = [toward.x, toward.y, toward.z, 1.0];
    let key = 0.5 / toward.y;
    g.key = [key, key * 0.985, key * 0.95, 0.0028];
    g.high = [0.5, 0.507, 0.525, 0.0];
    g.rim = [1.0, 1.0, 1.0, 0.0];
    g.ground[1] = 0.0;
    g.fog = [0.0, 60.0, 0.0, 0.0];
    rig.floor = floor;
    rig.flat = None;
    rig.post.bloom = [1.0, 0.0, 0.0, 0.0];
    rig.post.grade = [1.0, 1.0, 1.0, 0.1];
    rig.post.shade = [0.6, 0.6, 0.62, 0.055];
    rig
}

/// How a line is covered by the cameras: turned, tilted, rolled, the lens, and how close.
const TAKES: [(f32, f32, f32, f32, f32); 7] = [
    // Low from the left, wide.
    (-31.0, 9.0, -6.0, 1.28, 0.84),
    // Down from the right.
    (25.0, -17.0, 6.0, 1.08, 0.84),
    // Straight on through a long lens.
    (3.0, 2.0, 0.0, 0.6, 0.78),
    // From the ground.
    (-12.0, 21.0, 9.0, 1.45, 0.82),
    // Hard round to the right.
    (36.0, 5.0, -8.0, 1.35, 0.84),
    // From above.
    (-7.0, -32.0, -5.0, 1.05, 0.84),
    // On its side.
    (9.0, -4.0, 13.0, 0.9, 0.8),
];

impl Stager<'_> {
    /// Whether a piece is a small word that leads up to the next.
    fn leading(&self, p: &Piece) -> bool {
        self.shot.words.get(p.of).is_some_and(leads)
    }

    /// Whether a beat is heard within `near` of `t`.
    pub(super) fn on_beat(&self, t: f32, near: f32) -> bool {
        let beats = &self.film.music.beats;
        let i = beats.partition_point(|b| *b < t - near);
        beats.get(i).is_some_and(|b| *b <= t + near)
    }

    /// The line in parts, each beginning at least `gap` after the last word of the one before
    /// and lasting at least `long`: where it breaks naturally first.
    fn parted(&self, order: &[usize], gap: f32, long: f32) -> Vec<Vec<usize>> {
        let words = &self.shot.words;
        let mut out: Vec<Vec<usize>> = Vec::new();
        for (k, &i) in order.iter().enumerate() {
            let new = match (out.last(), k.checked_sub(1).map(|b| order[b])) {
                (Some(p), Some(b)) => {
                    let since = words[i].at - words[b].at;
                    let natural = !leads(&words[b]) || self.shot.breaks.iter().any(|&b| b as usize == i);
                    words[i].tie != Tie::Tail && since >= if natural { gap } else { gap * 1.8 } && words[i].at - words[p[0]].at >= long
                }
                _ => true,
            };
            if new {
                out.push(vec![i]);
            } else if let Some(p) = out.last_mut() {
                p.push(i);
            }
        }
        while out.len() > 1 && self.shot.end - out.last().map_or(0.0, |p| self.when(p)) < long * 0.7 {
            let tail = out.pop().unwrap_or_default();
            if let Some(l) = out.last_mut() {
                l.extend(tail);
            }
        }
        out
    }

    /// Several cameras on one line, cut from one to the next where a word falls on a beat,
    /// and all of it at the end.
    pub fn cover(&mut self, st: &mut Station) {
        if !st.levels.is_empty() {
            return;
        }
        let tail = |p: &Piece| self.shot.words.get(p.of).is_some_and(|w| w.tie == Tie::Tail);
        // When, where, whether it leads up to the next, whether it belongs to the one before.
        let mut words: Vec<(f32, [Vec3; 4], bool, bool)> = st.words().map(|p| (p.sung, p.corners(), self.leading(p), tail(p))).collect();
        words.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(first) = words.first().map(|w| w.0) else { return };
        // Where one take ends and the next begins: never between small words and the one they
        // lead up to.
        let mut starts = vec![0];
        let mut since = first;
        for (k, (t, ..)) in words.iter().enumerate().skip(1) {
            let gone = t - since;
            if words[k - 1].2 || words[k].3 || words[k..].iter().all(|w| w.2) {
                continue;
            }
            if gone >= 0.95 || (gone >= 0.58 && self.on_beat(*t, 0.07)) {
                starts.push(k);
                since = *t;
            }
        }
        if starts.len() < 2 {
            return;
        }
        starts.truncate(4);
        let all = 0..st.points.len();
        let mut last = usize::MAX;
        st.looks.clear();
        let mean = st.angle[0].mix(st.angle[1], 0.5);
        for (n, &from) in starts.iter().enumerate() {
            let to = starts.get(n + 1).copied().unwrap_or(words.len());
            let a = st.points.len();
            // With what was sung only just before the cut.
            let before = words[..from].iter().rev().take_while(|w| words[from].0 - w.0 < 0.34).count();
            for (_, c, ..) in &words[from - before..to] {
                st.points.extend(c);
            }
            let mut take = (self.r(530 + n as u32) * TAKES.len() as f32) as usize % TAKES.len();
            if take == last {
                take = (take + 1 + (self.r(540 + n as u32) * 3.0) as usize) % TAKES.len();
            }
            last = take;
            let (yaw, pitch, roll, lens, zoom) = TAKES[take];
            let look = Look {
                zoom,
                turn: [yaw * DEG - mean.yaw, pitch * DEG - mean.pitch],
                roll: roll * DEG - mean.roll,
                lens,
                cut: true,
                ..Look::new(if n == 0 { self.shot.start } else { words[from].0 - 0.05 }, 0.0, a..st.points.len())
            };
            st.looks.push(self.evened(st, look));
        }
        // The whole of it, when there is time to see it.
        let sung = words.last().map_or(first, |w| w.0);
        if st.end - sung > 1.0 {
            let cut = self.r(550) < 0.5;
            st.looks.push(Look {
                cut,
                ..Look::new(sung + 0.42, if cut { 0.0 } else { 0.32 }, all)
            });
        }
    }

    /// A look from the side at something long, turned back and through a longer lens until its
    /// near end no longer towers over the far one.
    fn evened(&self, st: &Station, mut look: Look) -> Look {
        const MOST: f32 = 2.1;
        let mean = st.angle[0].mix(st.angle[1], 0.5);
        let points = &st.points[look.points.clone()];
        for _ in 0..8 {
            let mut angle = mean;
            angle.yaw += look.turn[0];
            angle.pitch += look.turn[1];
            angle.roll += look.roll;
            angle.spread = (angle.spread * look.lens).clamp(0.16, 0.95);
            let mut pose = frame(points, angle, self.aspect, st.safe);
            pose.dist /= look.zoom;
            let camera = pose.camera();
            let ahead = camera.axes()[2];
            let away = points.iter().map(|p| (*p - camera.eye).dot(ahead));
            let (near, far) = away.fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d), b.max(d)));
            if near > 0.0 && far <= near * MOST {
                break;
            }
            look.turn = [(look.turn[0] + mean.yaw) * 0.8 - mean.yaw, (look.turn[1] + mean.pitch) * 0.86 - mean.pitch];
            look.lens *= 0.9;
        }
        look
    }

    /// The first moment from `t` on that lies on a bar, or else on a beat, within `most`.
    pub(super) fn next_beat(&self, t: f32, most: f32) -> f32 {
        let music = &self.film.music;
        let bar = music.downbeats.iter().filter_map(|&d| music.beats.get(d as usize)).copied().find(|b| *b >= t);
        let beat = music.beats.get(music.beats.partition_point(|b| *b < t)).copied();
        bar.filter(|b| *b <= t + most).or(beat.filter(|b| *b <= t + most)).unwrap_or(t)
    }

    /// The camera begins on the first of what is sung and backs off as the rest comes: a look
    /// that takes in words still to come opens on those that are there, large and in the middle.
    pub fn follow(&mut self, st: &mut Station) {
        if !st.levels.is_empty() || self.calm {
            return;
        }
        let bounds = |c: &[Vec3]| c.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let mut words: Vec<(f32, [Vec3; 4], bool)> = st.words().map(|p| (p.sung, p.corners(), self.leading(p))).collect();
        words.sort_by(|a, b| a.0.total_cmp(&b.0));
        let looks = std::mem::take(&mut st.looks);
        for (i, look) in looks.iter().enumerate() {
            let until = looks.get(i + 1).map_or(st.end, |l| l.at);
            let whole: Vec<Vec3> = st.points[look.points.clone()].to_vec();
            let (lo, hi) = bounds(&whole);
            let middle = (lo + hi) * 0.5;
            let own: Vec<&(f32, [Vec3; 4], bool)> = words
                .iter()
                .filter(|w| {
                    let m = w.1.iter().copied().sum::<Vec3>() * 0.25;
                    m.cmpge(lo - 0.08).all() && m.cmple(hi + 0.08).all()
                })
                .collect();
            // Those sung by `t`, and after small words the one they lead up to.
            let by = |t: f32| {
                let mut n = own.iter().take_while(|w| w.0 <= t).count().max(1);
                while n < own.len() && own[n - 1].2 && own[n].0 < t + 1.2 {
                    n += 1;
                }
                n.min(own.len())
            };
            let mut shown = by(look.at + look.dur + 0.2);
            if look.tight || shown >= own.len() {
                st.looks.push(look.clone());
                continue;
            }
            let (mut at, mut dur, mut cut) = (look.at, look.dur, look.cut);
            loop {
                let a = st.points.len();
                let all = shown >= own.len();
                if all {
                    st.points.extend(whole.iter().copied());
                } else {
                    let on: Vec<Vec3> = own[..shown].iter().flat_map(|w| w.1).collect();
                    let (a, b) = bounds(&on);
                    st.points.extend(on);
                    // Not so close that a small word fills the picture.
                    st.points.extend(whole.iter().map(|c| (a + b) * 0.5 + (*c - middle) * 0.34));
                }
                st.looks.push(Look { at, dur, cut, points: a..st.points.len(), ..look.clone() });
                if all {
                    break;
                }
                let next = own[shown].0;
                (at, dur, cut) = ((next - 0.24).max(at + dur), 0.36, false);
                if at > until - 0.1 {
                    break;
                }
                shown = by(next + 0.42).max(shown + 1);
            }
        }
    }

    /// Darker air behind the words, where what is behind them is as loud as they are.
    pub fn hush(&self, st: &mut Station, staging: Staging) {
        let flat = matches!(staging, Staging::Poster | Staging::Align | Staging::Echo | Staging::Quiet | Staging::Heavy);
        if self.style.shade <= 0.0 || !flat {
            return;
        }
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for p in st.words() {
            for c in p.corners() {
                lo = lo.min(c - Vec3::Z * p.trail.0 as f32 * p.trail.1.z.abs());
                hi = hi.max(c);
            }
        }
        if lo.x > hi.x {
            return;
        }
        let mut body = Body::new(Mat4::IDENTITY);
        body.color = [0.001, 0.001, 0.0015, self.style.shade];
        body.mat = [Air::Glow as u32 as f32, 0.0, 0.0, 0.0];
        let (size, mid) = (hi - lo, (lo + hi) * 0.5);
        // Not over whoever stands beside them.
        let wide = if self.share.is_some_and(|s| !s.behind) { size.x * 1.25 + 1.5 } else { size.x * 1.7 + 4.0 };
        st.props.push(Prop {
            mesh: self.kit.quad,
            how: How::CLEAR,
            body,
            place: Mat4::from_translation(Vec3::new(mid.x, mid.y, lo.z - 1.3)) * Mat4::from_scale(Vec3::new(wide, size.y * 1.8 + 4.0, 1.0)),
            on: st.first() - 0.3,
            off: f32::MAX,
            come: Come::Fade,
            go: Go::Dust,
            from: Vec3::ZERO,
            seed: 0,
        });
    }

    /// What goes on while a line that has been sung stays: other cameras on it, bar by bar, or
    /// for a quiet one slow moves; and on a ground of its own the line again in other colours.
    /// Gives which of the pieces are the line again.
    pub fn linger(&mut self, st: &mut Station, staging: Staging) -> std::ops::Range<usize> {
        use Staging::*;
        let first = st.pieces.len();
        if !matches!(staging, Poster | Echo | Align | Stairs | Tower | Heavy | Burst | Tiles | Portrait | Quiet) || !st.levels.is_empty() || self.calm {
            return first..first;
        }
        let soft = matches!(self.film.look, crate::kinetic::film::Look::Dream | crate::kinetic::film::Look::Editorial | crate::kinetic::film::Look::Film);
        let loud = self.shot.energy > 0.4 && !soft && staging != Quiet;
        let moved = st.looks.last().map_or(st.start, |l| l.at + l.dur);
        let mut t = (st.read() + 0.45).max(moved + 0.5);
        // What is still there by then.
        let words: Vec<Piece> = st.pieces.iter().filter(|p| p.of != usize::MAX && p.life.is_none() && p.off > st.end).cloned().collect();
        if words.is_empty() {
            return first..first;
        }
        let largest = |a: &&Piece, b: &&Piece| (a.strong, a.radius()).partial_cmp(&(b.strong, b.radius())).unwrap_or(std::cmp::Ordering::Equal);
        let key: Vec<Vec3> = words.iter().max_by(largest).map(|p| p.corners().to_vec()).unwrap_or_default();
        let all: Vec<Vec3> = words.iter().flat_map(|p| p.corners()).collect();
        let mean = st.angle[0].mix(st.angle[1], 0.5);
        let mut last = usize::MAX;
        let mut shift = Vec3::ZERO;
        for k in 0..6u32 {
            let at = if loud { self.next_beat(t, 1.0) } else { t };
            if st.end - at < if loud { 0.7 } else { 1.5 } {
                break;
            }
            // The line again, in the other colours, all of it at once.
            if let (Some((_, other)), true, true) = (self.apart, loud && !self.steady, k % 2 == 0) {
                shift = Vec3::X * (420.0 + 160.0 * k as f32);
                let from = st.pieces.len();
                for p in &words {
                    let mut p = p.clone();
                    let loudest = p.strong || p.finish.face == self.style.key.face;
                    p.of = usize::MAX;
                    p.place = Mat4::from_translation(shift) * p.place;
                    let colours = if k % 4 == 0 { other } else { self.apart.map_or(other, |a| a.0) };
                    p.finish = cut(if loudest { colours.key } else { colours.ink }, colours.ground);
                    (p.on, p.sung, p.off) = (at - 0.02, at, f32::MAX);
                    p.come = Come::Hit;
                    p.fx = Fx::None;
                    p.trail = (0, Vec3::ZERO);
                    st.pieces.push(p);
                }
                let colours = if k % 4 == 0 { other } else { self.apart.map_or(other, |a| a.0) };
                let mid = all.iter().copied().sum::<Vec3>() / all.len() as f32 + shift;
                let back = st.pieces[from..].iter().flat_map(|p| p.corners().map(|c| c.z - p.deep)).fold(f32::MAX, f32::min);
                self.wall(st, mid.truncate().extend(back - 1.0), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, colours.ground, colours.ground);
            }
            let close = k % 2 == 1 && words.len() > 1;
            let mut take = (self.r(660 + k) * TAKES.len() as f32) as usize % TAKES.len();
            if take == last {
                take = (take + 2) % TAKES.len();
            }
            last = take;
            let (yaw, pitch, roll, lens, zoom) = TAKES[take];
            let much = if loud { 1.0 } else { 0.4 };
            let a = st.points.len();
            st.points.extend(if close { &key } else { &all }.iter().map(|c| *c + shift));
            let look = Look {
                zoom: if close { 1.12 } else { zoom },
                tight: close,
                turn: [yaw * much * DEG - if loud { mean.yaw } else { 0.0 }, pitch * much * DEG - if loud { mean.pitch } else { 0.0 }],
                roll: roll * much * DEG - if loud { mean.roll } else { 0.0 },
                lens: 1.0 + (lens - 1.0) * much,
                cut: loud,
                ..Look::new(at - 0.02, if loud { 0.0 } else { 1.5 }, a..st.points.len())
            };
            st.looks.push(self.evened(st, look));
            t = at + if loud { 1.35 } else { 2.7 };
        }
        first..st.pieces.len()
    }

    /// No look clips the edge of a word: one that is nearly all in the picture is taken in
    /// whole. What is cut in two or more is meant to be. `again` are the pieces that are the
    /// line once more.
    pub fn tidy(&self, st: &mut Station, again: std::ops::Range<usize>) {
        if !st.levels.is_empty() {
            return;
        }
        for i in 0..st.looks.len() {
            let there = st.looks[i].at + st.looks[i].dur;
            let until = st.looks.get(i + 1).map_or(st.end, |l| l.at);
            if until - there < 0.25 || st.looks[i].tight {
                continue;
            }
            for _ in 0..3 {
                let cameras = [there + 0.02, until - 0.04].map(|t| st.pose(t, self.aspect).camera());
                let clipped = |p: &Piece| {
                    cameras.iter().any(|camera| {
                        let Some([l, b, r, t]) = p.seen(camera, self.aspect) else { return false };
                        let inside = (r.min(1.0) - l.max(-1.0)).max(0.0) * (t.min(1.0) - b.max(-1.0)).max(0.0);
                        let share = inside / ((r - l) * (t - b)).max(1e-6);
                        (0.62..0.985).contains(&share)
                    })
                };
                let more: Vec<Vec3> = st
                    .pieces
                    .iter()
                    .enumerate()
                    .filter(|(k, p)| (p.of != usize::MAX && p.life.is_none()) || again.contains(k))
                    .map(|(_, p)| p)
                    .filter(|p| p.on < until - 0.15 && p.off > there + 0.1 && clipped(p))
                    .flat_map(|p| p.corners())
                    .collect();
                if more.is_empty() {
                    break;
                }
                let a = st.points.len();
                st.points.extend_from_within(st.looks[i].points.clone());
                st.points.extend(more);
                st.looks[i].points = a..st.points.len();
            }
        }
    }

    /// The words from piece `from` on as they are painted on the ground at depth `z`, a shade off
    /// it, before they are sung: where the line is going, and what holds the picture together
    /// until it is there.
    fn painted(&self, st: &mut Station, from: usize, z: f32, ground: [f32; 3], on: f32) {
        let shade = shade(ground, self.tones.pop);
        let own: Vec<Piece> = st.pieces[from..]
            .iter()
            .filter(|p| p.of != usize::MAX && p.life.is_none() && p.bend == 0.0 && p.place.z_axis.truncate().normalize_or_zero().z > 0.995)
            .cloned()
            .collect();
        for mut p in own {
            p.of = usize::MAX;
            p.place.w_axis.z = z;
            p.finish = Finish { make: Make::Flat, ..cut(shade, ground) };
            p.finish.side = shade;
            p.deep = 0.01;
            p.strong = false;
            p.fx = Fx::None;
            p.trail = (0, Vec3::ZERO);
            p.come = Come::Fade;
            p.on = on - 0.7;
            p.sung = p.on;
            st.pieces.push(p);
        }
    }

    /// A wall behind everything a line has, and the light on it.
    pub fn set_apart(&mut self, st: &mut Station, staging: Staging, p: &Paint) {
        let deep = matches!(staging, Staging::Stairs | Staging::Tower | Staging::Track | Staging::Queue | Staging::Ring | Staging::Cube | Staging::Corridor | Staging::Floor);
        st.apart = Some(rig(p.ground, self.seed, deep));
        if deep || staging == Staging::Burst || staging.wordless() {
            return;
        }
        // Behind the last of it, with room for a shadow.
        let mut back = 0.0f32;
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for q in st.pieces.iter().filter(|q| q.level == 0) {
            let far = q.deep + (q.trail.0 as f32 * -q.trail.1.z).max(0.0);
            for c in q.corners() {
                back = back.min(c.z - far);
                lo = lo.min(c);
                hi = hi.max(c);
            }
        }
        for q in &st.props {
            back = back.min(q.middle().z - q.place.z_axis.truncate().length() * 0.5);
        }
        let mid = if lo.x > hi.x { Vec3::ZERO } else { (lo + hi) * 0.5 };
        // Rows of type are painted on it.
        let z = back
            - match &self.share {
                _ if staging == Staging::Tiles => 0.03,
                // With room before it for whoever sings.
                Some(share) if share.behind => 7.0,
                Some(_) => 4.4,
                None => [0.45, 0.9, 1.5][(self.r(560) * 3.0) as usize % 3],
            };
        st.wall = Some(if staging == Staging::Tiles { 0.1 } else { z });
        let shade = shade(p.ground, p.key);
        if matches!(staging, Staging::Poster | Staging::Align | Staging::Heavy) && self.r(564) < 0.6 && !self.calm {
            self.painted(st, 0, z + 0.05, p.ground, self.shot.start);
        }
        let kind = if matches!(staging, Staging::Tiles | Staging::Dive) { 0 } else { (self.r(561) * 10.0) as u32 };
        match kind {
            // A photograph in dots of ink, behind the words.
            4..=6 => {
                self.wall(st, Vec3::new(mid.x, mid.y, z), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, p.ground, p.ground);
                self.photo(st, Vec3::new(mid.x, mid.y, z + 0.04), p);
            }
            // Two colours meeting on a slant.
            7..=8 => {
                self.wall(st, Vec3::new(mid.x, mid.y, z), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, p.ground, p.ground);
                let lean = [24.0, -24.0, 66.0, -66.0][(self.r(562) * 4.0) as usize % 4] * DEG;
                let way = Vec2::new(lean.cos(), lean.sin());
                let at = mid.truncate() + way * (30.0 + self.r(563) * 1.6);
                self.wall(st, at.extend(z + 0.22), lean, Vec2::new(60.0, 120.0), Stuff::Matte, shade, shade);
            }
            // Stripes, a shade apart.
            9 => {
                let lean = [0.0, 32.0, -32.0][(self.r(562) * 3.0) as usize % 3] * DEG;
                self.wall(st, Vec3::new(mid.x, mid.y, z), lean, Vec2::new(120.0, 120.0), Stuff::Stripes, p.ground, mix(p.ground, shade, 0.7));
            }
            _ => self.wall(st, Vec3::new(mid.x, mid.y, z), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, p.ground, p.ground),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn wall(&self, st: &mut Station, at: Vec3, lean: f32, size: Vec2, stuff: Stuff, color: [f32; 3], side: [f32; 3]) {
        let mut body = Body::new(Mat4::IDENTITY);
        body.color = [color[0], color[1], color[2], 1.0];
        body.side = [side[0], side[1], side[2], 0.0];
        body.mat = [stuff as u32 as f32, 0.0, 1.0, 0.0];
        body.fx = [0.0, 0.0, if stuff == Stuff::Stripes { 26.0 } else { 0.0 }, 0.0];
        st.props.push(Prop {
            mesh: self.kit.quad,
            how: How::SET,
            body,
            place: Mat4::from_rotation_translation(Quat::from_rotation_z(lean), at) * Mat4::from_scale(Vec3::new(size.x, size.y, 1.0)),
            on: self.shot.start - 2.0,
            off: f32::MAX,
            come: Come::Hit,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
    }

    /// Picture `layer` of the song's, cut to a frame of shape `frame`, in dots of two shades of
    /// the ground.
    pub(super) fn dots(&self, layer: usize, frame: f32, p: &Paint, fine: f32) -> Body {
        // Away from what has to be read on it.
        let ink = if luma(p.ground) < 0.03 {
            mix(p.ground, p.key, 0.3)
        } else if luma(p.ink) < 0.03 {
            mix(p.ground, BONE, 0.42)
        } else {
            mul(p.ground, 0.4)
        };
        // Dots of `side` where the picture is dark: the other way round when they are the lighter.
        let (color, side) = if luma(ink) > luma(p.ground) { (ink, p.ground) } else { (p.ground, ink) };
        let mut body = Body::new(Mat4::IDENTITY);
        body.color = [color[0], color[1], color[2], 1.0];
        body.side = [side[0], side[1], side[2], 0.0];
        body.mat = [Stuff::Dots as u32 as f32, 0.0, 1.0, 0.0];
        body.fx = [0.0, -fine, layer as f32, self.r(571)];
        body.act = crop(self.film, layer, frame);
        body
    }

    /// One of the song's photographs, or its cover, in two shades of the ground.
    fn photo(&self, st: &mut Station, at: Vec3, p: &Paint) {
        let photos = self.film.photos();
        let layer = if photos > 0 { 1 + (self.r(570) * photos as f32) as usize % photos } else { 0 };
        let own = if layer == 0 { 1.0 } else { self.film.pictures[layer - 1].aspect.clamp(0.6, 1.8) };
        let high = if self.tall() { 13.0 } else { 9.5 };
        let body = self.dots(layer, own, p, 3.1);
        let lean = either(self.seed, 572) * 7.0 * DEG;
        st.props.push(Prop {
            mesh: self.kit.quad,
            how: How::SET,
            body,
            place: Mat4::from_rotation_translation(Quat::from_rotation_z(lean), at + Vec3::X * either(self.seed, 573) * 2.5) * Mat4::from_scale(Vec3::new(high * own, high, 1.0)),
            on: self.shot.start - 2.0,
            off: f32::MAX,
            come: Come::Hit,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
    }

    /// One word to a cut, as large as the picture, on a ground that changes with it.
    pub fn burst(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 14);
        let phrases = self.spaced(phrases, 0.36);
        let paints = paints(self.film, self.shot.start, self.seed);
        let shape = self.shape() * 1.25;
        let steady = self.steady;
        let mut last = usize::MAX;
        for (k, phrase) in phrases.iter().enumerate() {
            let p = paints[if steady { 0 } else { k % paints.len().min(3) }];
            let x = 150.0 * k as f32;
            let b = self.block(phrase, 10.0, shape, if self.tall() { 3 } else { 2 });
            let a = st.points.len();
            let from = st.pieces.len();
            self.lay(&mut st, &b, Mat4::from_translation(Vec3::new(x, 0.0, 0.0)), |_| Mat4::IDENTITY);
            let next = phrases.get(k + 1).map(|n| self.when(n) - 0.05);
            for q in &mut st.pieces[from..] {
                q.finish = cut(if q.strong || q.finish.face == self.style.key.face { p.key } else { p.ink }, p.ground);
                q.deep *= 1.25;
                q.come = Come::Hit;
                if matches!(q.fx, Fx::Stretch | Fx::Big) {
                    q.fx = Fx::None;
                }
                q.off = next.unwrap_or(f32::MAX);
                q.go = Go::Cut;
            }
            let back = self.share.map_or(-2.6, |s| if s.behind { -9.0 } else { -5.6 });
            self.wall(&mut st, Vec3::new(x, b.h * 0.5, back), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, p.ground, p.ground);
            st.wall = Some(back);
            let mut take = (self.r(580 + k as u32) * TAKES.len() as f32) as usize % TAKES.len();
            if take == last {
                take = (take + 2) % TAKES.len();
            }
            last = take;
            let (yaw, pitch, roll, lens, _) = TAKES[take];
            // It grows with what is sung of it, always as large as the picture.
            let end = st.points.len();
            let corners: Vec<Vec3> = st.points[a..end].to_vec();
            let own = corners.len() / phrase.len().max(1);
            let mut order: Vec<usize> = (0..phrase.len()).collect();
            order.sort_by(|&x, &y| self.shot.words[phrase[x]].at.total_cmp(&self.shot.words[phrase[y]].at));
            let mut shown = 0;
            while shown < order.len() {
                let at = self.shot.words[phrase[order[shown]]].at;
                let first = shown == 0;
                // Words that come close together are one step,
                // and small ones are one with what they lead up to.
                while shown < order.len()
                    && (self.shot.words[phrase[order[shown]]].at < at + 0.12 || shown > 0 && (leads(&self.shot.words[phrase[order[shown - 1]]]) || self.shot.words[phrase[order[shown]]].tie == Tie::Tail))
                {
                    shown += 1;
                }
                let from = st.points.len();
                if own == 4 && shown < order.len() {
                    let on: Vec<Vec3> = order[..shown].iter().flat_map(|&w| corners[w * 4..w * 4 + 4].to_vec()).collect();
                    let middle = on.iter().copied().sum::<Vec3>() / on.len() as f32;
                    // Not so close that a small word is a wall.
                    st.points.extend(on.iter().copied());
                    st.points.extend(corners.iter().map(|c| middle.lerp(*c, 0.34)));
                } else {
                    st.points.extend(corners.iter().copied());
                }
                st.looks.push(Look {
                    zoom: 0.98,
                    turn: [yaw * 0.8 * DEG, pitch * 0.8 * DEG],
                    roll: roll * DEG,
                    lens,
                    cut: first,
                    ..Look::new(
                        if first && k == 0 { self.shot.start } else { at - if first { 0.05 } else { 0.1 } },
                        if first { 0.0 } else { 0.2 },
                        from..st.points.len(),
                    )
                });
                if own != 4 {
                    break;
                }
            }

        }
        let side = self.side(2);
        st.angle = [angle(side * -5.0, 0.0, 0.0, 0.5), angle(side * 5.0, 0.0, 0.0, 0.5)];
        st.push = 0.12;
        st
    }

    /// The line over and over, row on row sliding past each other, and before it the words as
    /// they are sung: out of their own row, or in a block of their own when the line is long.
    pub fn tiles(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let b = self.block(order, 40.0, 40.0, 1);
        if b.spots.is_empty() {
            return self.poster(order);
        }
        let ratio = b.w / b.h.max(0.1);
        let own_row = ratio < if self.tall() { 3.6 } else { 6.5 };
        let wide = if self.tall() { 7.6 } else { 10.0 };
        // The height of its letters: as large as the picture takes, or small behind a block.
        let high = if own_row { (wide / ratio).min(2.3) } else { [0.62, 0.8, 1.0][(self.r(590) * 3.0) as usize % 3] };
        let k = high / b.h.max(0.1);
        let (w, h) = (b.w * k + high * 0.36, high);
        let row = h * 1.2;
        let ground = self.tones.ground;
        // Two shades of the ground, taking turns.
        let shades = if luma(ground) < 0.03 {
            [mix(ground, self.tones.pop, 0.16), mix(ground, self.tones.pop, 0.09)]
        } else {
            [mul(ground, 0.74), mul(ground, 0.86)]
        };
        let (rows, cols) = (((8.0 / row).ceil() as i32).clamp(2, 9), ((13.0 / w).ceil() as i32).clamp(1, 5));
        let dir = self.side(2);
        let begin = self.shot.start - 0.3;
        let len = (self.shot.end - self.shot.start).max(0.3);
        for r in -rows..=rows {
            let way = if r % 2 == 0 { dir } else { -dir };
            let stays = r == 0 && own_row;
            let speed = if stays { 0.0 } else { way * (0.7 + 0.8 * rand(self.seed, (600 + r) as u32)) };
            // Half of its way before the middle of the line, half after.
            let off = if stays { 0.0 } else { either(self.seed, (640 + r) as u32) * w * 0.5 - speed * len * 0.5 };
            for c in -cols..=cols {
                for spot in &b.spots {
                    let at = Vec3::new(c as f32 * w + off + spot.at.x * k, r as f32 * row + spot.at.y * k, 0.0);
                    let mut p = self.piece(spot.i, spot.word.clone(), spot.size * k, Mat4::from_translation(at), spot.small);
                    p.of = usize::MAX;
                    p.finish = Finish {
                        make: Make::Flat,
                        ..cut(shades[r.rem_euclid(2) as usize], ground)
                    };
                    p.finish.side = p.finish.face;
                    p.deep = 0.01;
                    p.strong = false;
                    p.fx = Fx::None;
                    p.come = Come::Hit;
                    p.on = begin;
                    p.sung = begin;
                    p.drift = Vec3::X * speed;
                    st.pieces.push(p);
                }
            }
        }
        // What is sung, out of the wall.
        let from = st.pieces.len();
        if own_row {
            for spot in &b.spots {
                let at = Vec3::new(spot.at.x * k, spot.at.y * k, 0.8);
                let mut p = self.piece(spot.i, spot.word.clone(), spot.size * k, Mat4::from_translation(at), spot.small);
                p.deep = 0.65;
                st.pieces.push(p);
            }
            for q in &st.pieces[from..] {
                st.points.extend(q.corners());
            }
        } else {
            let block = self.block(order, 9.5, self.shape(), if self.tall() { 6 } else { 4 });
            let m = Mat4::from_translation(Vec3::new(0.0, -block.h * 0.5, 1.5));
            self.lay(&mut st, &block, m, |_| Mat4::IDENTITY);
        }
        for p in &mut st.pieces[from..] {
            p.come = if p.strong { Come::Hit } else { Come::Pop };
        }
        let all = 0..st.points.len();
        let start = self.shot.start;
        st.looks.push(Look { zoom: 0.92, ..Look::new(start, 0.0, all.clone()) });
        // In on it again as the word that matters is sung.
        let hit = self.shot.words[self.key].at;
        if hit > start + 0.5 && order.len() > 1 {
            st.looks.push(Look {
                zoom: 1.1,
                roll: self.side(3) * 5.0 * DEG,
                cut: true,
                ..Look::new(hit - 0.04, 0.0, all)
            });
        }
        let s = self.side(4);
        st.angle = [angle(s * -24.0, 6.0, s * -9.0, 0.52), angle(s * 12.0, -3.0, s * -5.0, 0.5)];
        st.push = 0.14;
        st
    }

    /// Each phrase on the face of a letter of the one before, the camera going in and in.
    pub fn dive(&mut self, order: &[usize]) -> Station {
        let phrases = self.parted(order, 0.4, 0.62);
        if phrases.len() < 2 || self.grey().is_some() {
            return self.poster(order);
        }
        let mut st = self.blank();
        let side = self.side(2);
        st.angle = [angle(side * -9.0, 3.0, side * -2.0, 0.5), angle(side * 9.0, -2.0, side * 2.0, 0.5)];
        let all = paints(self.film, self.shot.start, self.seed);
        let mut ground = self.tones.ground;
        let mut colours: Vec<[f32; 3]> = vec![self.tones.ink, self.tones.pop, ground];
        colours.extend(all.iter().map(|p| p.ground));
        let shape = self.shape() * 1.2;
        let blocks: Vec<Block> = phrases.iter().map(|p| self.block(p, 10.0, shape, if self.tall() { 4 } else { 2 })).collect();
        for (k, (phrase, b)) in phrases.iter().zip(&blocks).enumerate() {
            let a = st.points.len();
            let from_piece = st.pieces.len();
            self.lay(&mut st, b, Mat4::IDENTITY, |_| Mat4::IDENTITY);
            let points = a..st.points.len();
            // What reads best on the letter it stands on, the song's own first.
            let ink = colours.iter().copied().find(|c| contrast(*c, ground) >= 4.0).unwrap_or(if luma(ground) > 0.18 { BLACK } else { BONE });
            let key = colours.iter().copied().find(|c| *c != ink && contrast(*c, ground) >= 3.0).unwrap_or(ink);
            let loud = self.style.key.face;
            for q in &mut st.pieces[from_piece..] {
                q.finish = cut(if q.finish.face == loud { key } else { ink }, ground);
                q.level = k as u8;
                q.come = Come::Hit;
                // It has to stay where the camera goes in.
                q.fx = Fx::None;
                q.strong = false;
                q.deep = q.deep.min(0.8);
            }
            let level = if k == 0 {
                Level { place: Mat4::IDENTITY, scale: 1.0, turn: 0.0 }
            } else {
                let Some((heart, reach, face)) = self.heart(&st, (k - 1) as u8) else { return self.poster(order) };
                // Small enough that its whole picture lies inside the stroke.
                let pose = frame(&st.points[points.clone()], st.angle[0], self.aspect, st.safe);
                let high = pose.dist * pose.angle.spread;
                let wide = high * self.aspect;
                let scale = reach * 0.9 / (high.hypot(wide) * 1.12);
                if scale < 1.0 / 90.0 {
                    return self.poster(order);
                }
                debug_assert!(face == ground);
                let turn = either(self.seed, 620 + k as u32) * 26.0 * DEG;
                let deep = st.pieces[from_piece..].iter().map(|q| q.deep).fold(0.0, f32::max);
                Level {
                    place: Mat4::from_translation(heart + Vec3::Z * scale * (deep + 0.25))
                        * Mat4::from_rotation_z(turn)
                        * Mat4::from_scale(Vec3::splat(scale))
                        * Mat4::from_translation(-pose.focus.truncate().extend(0.0)),
                    scale,
                    turn,
                }
            };
            st.levels.push(level);
            // In the time between the last word of one and the first of the next.
            let at = self.when(phrase);
            let gap = if k == 0 { 0.0 } else { at - phrases[k - 1].iter().map(|&i| self.shot.words[i].at).fold(f32::MIN, f32::max) };
            let (from, dur) = (at - (gap * 0.55).clamp(0.2, 0.42), (gap * 0.7).clamp(0.3, 0.55));
            let deep = st.pieces[from_piece..].iter().map(|q| q.deep).fold(0.0, f32::max);
            self.painted(&mut st, from_piece, -deep - 0.23, ground, if k == 0 { self.shot.start - 0.1 } else { from });
            if k > 0 {
                // What is sung first there is there already, a speck in the letter.
                for q in st.pieces[from_piece..].iter_mut().filter(|q| self.shot.words.get(q.of).is_some_and(|w| w.at < at + 0.05)) {
                    q.on = q.on.min(from);
                }
            }
            st.looks.push(Look::new(if k == 0 { self.shot.start } else { from }, dur, points));
            // The colour of the letter the next one goes into.
            if let Some((_, _, face)) = self.heart(&st, k as u8) {
                ground = face;
            }
        }
        st
    }

    /// Where the camera can go into a phrase of a dive: the middle of its thickest letter, how
    /// far that reaches, and its colour.
    fn heart(&mut self, st: &Station, level: u8) -> Option<(Vec3, f32, [f32; 3])> {
        let mut best: Option<(f32, Vec3, f32, [f32; 3])> = None;
        let own: Vec<&Piece> = st.pieces.iter().filter(|p| p.level == level && p.of != usize::MAX).collect();
        let n = own.len().max(1) as f32;
        for (k, p) in own.into_iter().enumerate() {
            let word: &Arc<Cut> = &p.word;
            for l in &word.letters {
                let (at, r) = self.letters.heart(l.glyph);
                let reach = r * p.size;
                let q = (at + l.at - word.mid()) * p.size;
                // Rather a word sung late: that is where the eye is.
                let score = reach * (1.0 + 0.35 * k as f32 / n);
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, p.place.transform_point3(q.extend(0.0)), reach, p.finish.face));
                }
            }
        }
        best.map(|(_, at, r, face)| (at, r, face))
    }
}

/// Whether two grounds are the same to the eye; for whoever picks the next one.
pub fn alike(a: &Paint, b: &Paint) -> bool {
    let (a, b) = (super::encoded(a.ground), super::encoded(b.ground));
    art::contrast(a, b) < 1.2 && (0..3).all(|i| (a[i] - b[i]).abs() < 0.12)
}
