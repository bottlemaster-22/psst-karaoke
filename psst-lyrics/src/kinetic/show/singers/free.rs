//! Looks from close by with nothing before the face: what will be danced is known, so the camera
//! takes the side from which no arm is in the way.

use glam::{Quat, Vec3};

use super::{
    bones::{finger, Whole, ARM, EYE, FORE, HAND, HEAD},
    Place, Steps,
};
use crate::kinetic::{
    music::Music,
    show::{motion::sat, station::Station},
};

/// The camera is on somebody's face from here on, of a look's `near`.
const CLOSE: f32 = 0.5;
/// It never goes farther round than this for it, in radians.
const FAR: f32 = 0.78;

/// How far the camera of `st` has gone along with whoever dances there at `t`; `shift` is how far
/// the music runs before the words.
pub fn along(st: &Station, steps: &Steps, music: &Music, t: f32, shift: f32) -> Vec3 {
    let (much, near) = st.follows(t);
    if much <= 0.0 {
        return Vec3::ZERO;
    }
    let all = st.places.iter().filter_map(|p| {
        let dancer = p.who.dancer()?;
        Some(p.goes(st, dancer, steps, music, t, t + shift, near) - p.strays(st, dancer, steps, music, t, shift))
    });
    all.sum::<Vec3>() / st.places.len().max(1) as f32 * much
}

/// How near the ways from `a` to `b` and from `c` to `d` come to each other.
fn gap(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv, uw, vw) = (u.dot(u), u.dot(v), v.dot(v), u.dot(w), v.dot(w));
    let across = uu * vv - uv * uv;
    let s = if across > 1e-6 { sat((uv * vw - vv * uw) / across) } else { 0.0 };
    let r = sat((uv * s + vw) / vv.max(1e-6));
    let s = sat((uv * r - uw) / uu.max(1e-6));
    (a + u * s).distance(c + v * r)
}

/// How much of a face is behind the arms for somebody at `eye`, all as `whole` has it.
fn hidden(whole: &Whole, eye: Vec3) -> f32 {
    let head = whole.turn[HEAD as usize];
    let (left, right) = (whole.at[EYE as usize], whole.at[EYE as usize + 1]);
    let (mid, front) = ((left + right) * 0.5, head * Vec3::Z * 0.03);
    let arms: [_; 2] = [0u8, 1].map(|s| {
        let [shoulder, elbow, wrist] = [ARM, FORE, HAND].map(|b| whole.at[(b + s) as usize]);
        let tip = whole.at[finger(s as usize, 2, 2) as usize];
        [(shoulder, elbow, 0.045), (elbow, wrist, 0.065), (wrist, tip + (tip - wrist) * 0.2, 0.05)]
    });
    let face = [(left, 0.3), (right, 0.3), (mid - head * Vec3::Y * 0.035, 0.2), (mid - head * Vec3::Y * 0.075, 0.2)];
    face.into_iter()
        .map(|(p, much)| {
            let p = p + front;
            let to = p + (eye - p).normalize_or_zero() * 1.4;
            much * arms.iter().flatten().map(|&(a, b, r)| sat((r + 0.015 - gap(p, to, a, b)) / 0.03)).fold(0.0, f32::max)
        })
        .sum()
}

/// A moment of a take from close by: whoever it is of, where they are and how much it counts.
struct Moment {
    t: f32,
    much: f32,
    whole: Whole,
    foot: Vec3,
    along: Vec3,
}

/// The moments of the take that begins with look `i`, and of whom it is; nothing when no face is
/// to be seen in it from close by.
fn moments(st: &Station, i: usize, steps: &Steps, music: &Music, shift: f32, aspect: f32) -> Option<(Place, Vec<Moment>)> {
    let [from, to] = st.take(st.looks[i].at + 1e-3);
    let ahead = |t: f32| along(st, steps, music, t, shift);
    let whose = |p: &&Place| {
        let (a, b) = (from.max(p.from), to.min(p.to));
        let t = (a + b) * 0.5;
        let mut camera = st.pose(t, aspect).camera();
        camera.eye += ahead(t);
        camera.project(p.eyes(), aspect).0.abs()
    };
    let p = *st.places.iter().filter(|p| p.from < to && p.to > from).min_by(|a, b| whose(a).total_cmp(&whose(b)))?;
    let dancer = p.who.dancer()?;
    let n = ((to - from) / 0.08).ceil().max(1.0);
    let mut out = Vec::new();
    for k in 0..n as usize {
        let t = from + (k as f32 + 0.5) / n * (to - from);
        let (much, near) = st.follows(t);
        let much = much * sat((near - CLOSE) / 0.2);
        if much <= 0.0 {
            continue;
        }
        let step = steps.at(music, [p.from, p.to], &st.looks, t, t + shift, &dancer.moves.pieces, false);
        let (whole, _) = dancer.at(&step, t, [0.0; 2]);
        // A cut is when a face is looked for.
        let much = much * if t - from < 0.4 { 2.0 } else { 1.0 };
        out.push(Moment { t, much, whole, foot: p.spot.foot - p.strays(st, dancer, steps, music, t, shift), along: ahead(t) });
    }
    (!out.is_empty()).then_some((p, out))
}

/// How much of the face is hidden through all of a take, as the looks of `st` are.
fn covered(st: &Station, p: &Place, all: &[Moment], aspect: f32) -> f32 {
    let back = Quat::from_rotation_y(-p.spot.yaw);
    let (mut sum, mut of) = (0.0, 0.0);
    for m in all {
        let eye = st.pose(m.t, aspect).camera().eye + m.along;
        sum += m.much * hidden(&m.whole, back * (eye - m.foot) / p.spot.size);
        of += m.much;
    }
    sum / of.max(1e-3)
}

/// Turns every look from close by at whoever dances in `st` to where their face is free.
pub fn freed(st: &mut Station, steps: &Steps, music: &Music, shift: f32, aspect: f32) {
    let takes: Vec<usize> = (0..st.looks.len()).filter(|&i| i == 0 || st.looks[i].cut).collect();
    for (n, &i) in takes.iter().enumerate() {
        let next = takes.get(n + 1).copied().unwrap_or(st.looks.len());
        let Some((place, all)) = moments(st, i, steps, music, shift, aspect) else { continue };
        let own: Vec<f32> = st.looks[i..next].iter().map(|l| l.turn[0]).collect();
        let turned = |st: &mut Station, side: f32, more: f32| {
            for (l, a) in st.looks[i..next].iter_mut().zip(&own) {
                l.turn[0] = a * side + more;
            }
        };
        let mut best = (covered(st, &place, &all, aspect), 1.0, 0.0);
        for (side, more) in [1.0f32, -1.0].into_iter().flat_map(|s| [0.0f32, 0.16, -0.16, 0.32, -0.32, 0.5, -0.5].map(|m| (s, m))) {
            // As good as nothing in the way.
            if best.0 < 0.02 {
                break;
            }
            if own.iter().any(|a| (a * side + more).abs() > FAR) {
                continue;
            }
            turned(st, side, more);
            let worth = covered(st, &place, &all, aspect) + 0.12 * more.abs() + if side < 0.0 { 0.01 } else { 0.0 };
            if worth < best.0 {
                best = (worth, side, more);
            }
        }
        turned(st, best.1, best.2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        kinetic::{
            show::tests::{film_of, stood, LINES},
            show::World,
            FONT_FILES,
        },
        text::TextEngine,
    };

    #[test]
    fn a_face_looked_at_from_close_by_is_free() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        for artist in ["Somebody, Hatsune Miku", "Somebody, Kasane Teto", "Hatsune Miku, Kasane Teto"] {
            let mut all = [Vec::new(), Vec::new()];
            for id in 0..4 {
                let mut film = film_of(&LINES, artist);
                film.track_id = format!("free{id}");
                let pieces = &film.voices[0].dancer().expect("a dancer").moves.pieces;
                let steps = Steps::of(&film, &film.music, 0.0, pieces);
                for (mut stations, _) in stood(&film, World::Arena, None, false, 1.78, &mut text) {
                    for st in stations.iter_mut().filter(|s| s.share.is_none() && !s.places.is_empty()) {
                        for much in &mut all {
                            for i in (0..st.looks.len()).filter(|&i| i == 0 || st.looks[i].cut) {
                                if let Some((place, seen)) = moments(st, i, &steps, &film.music, 0.0, 1.78) {
                                    much.push(covered(st, &place, &seen, 1.78));
                                }
                            }
                            freed(st, &steps, &film.music, 0.0, 1.78);
                        }
                    }
                }
            }
            let [before, after] = all.map(|v| (v.iter().sum::<f32>() / v.len().max(1) as f32, v.iter().copied().fold(0.0, f32::max), v.len()));
            println!("{artist}: {} looks, {:.1}% hidden and now {:.1}%, at worst {:.0}% and now {:.0}%", after.2, 100.0 * before.0, 100.0 * after.0, 100.0 * before.1, 100.0 * after.1);
            assert!(after.2 > 0 && after.0 < 0.05, "{artist}");
        }
    }
}
