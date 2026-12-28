//! The colour of their hair is for whoever sings alone: behind it or in front of it that colour
//! would swallow them, so a song of theirs has another in its place.

use super::{encoded, linear, lifted, Tones};
use crate::kinetic::{
    director::hash,
    film::{Film, Scheme},
    palette::{self, lch, oklab, own_light},
};

/// What can stand in for it: gold, rose, violet, blue, orange and sky.
const OTHERS: [f32; 6] = [90.0, 352.0, 302.0, 264.0, 56.0, 228.0];

/// Lightness, chroma and hue of an sRGB colour.
fn parts(c: [f32; 3]) -> (f32, f32, f32) {
    let lab = oklab(c);
    (lab[0], lab[1].hypot(lab[2]), palette::hue(lab))
}

fn gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The hues of the hair of everybody who sings in `film`.
fn hair(film: &Film) -> Vec<f32> {
    film.voices.iter().map(|who| parts(encoded(who.colors()[0])).2).collect()
}

/// `c` as rich as it is, at another hue; what is light there has that hue's own light.
fn turned(c: [f32; 3], hue: f32) -> [f32; 3] {
    let (l, much, was) = parts(c);
    let most = |l: f32, h: f32| parts(lch(l, 0.4, h)).1.max(0.01);
    let to = if l > 0.42 { l + (own_light(hue) - own_light(was)) } else { l };
    lch(to, (much / most(l, was)).min(1.0) * most(to, hue), hue)
}

/// The colours of a song with nothing in them that is the colour of its singers' hair.
pub fn beside(film: &Film, s: &Scheme) -> Scheme {
    let hair = hair(film);
    let all = [s.bg, s.ink, s.accent, s.accent2];
    let clash = |c: &[f32; 3]| {
        let (_, much, hue) = parts(*c);
        much > 0.045 && hair.iter().any(|&h| gap(h, hue) < 38.0)
    };
    if !all.iter().any(clash) {
        return *s;
    }
    let mut taken: Vec<f32> = all.iter().filter(|c| !clash(c)).map(|&c| parts(c)).filter(|p| p.1 > 0.06).map(|p| p.2).collect();
    let mut left: Vec<f32> = OTHERS.into_iter().filter(|&o| hair.iter().all(|&h| gap(h, o) > 60.0)).collect();
    let turn = hash(&film.track_id) as usize % left.len().max(1);
    left.rotate_left(turn);
    // The ground and what is like it stay alike; a second accent has a colour of its own.
    let mut next = || {
        let far = |h: f32| taken.iter().map(|&t| gap(h, t)).fold(360.0, f32::min);
        let hue = left.iter().copied().find(|&h| far(h) >= 45.0).or_else(|| left.iter().copied().max_by(|a, b| far(*a).total_cmp(&far(*b)))).unwrap_or(90.0);
        taken.push(hue);
        hue
    };
    let first = next();
    let second = if clash(&s.accent2) && (clash(&s.accent) || clash(&s.bg)) { next() } else { first };
    let to = |c: [f32; 3], hue: f32| if clash(&c) { turned(c, hue) } else { c };
    Scheme { bg: to(s.bg, first), ink: to(s.ink, first), accent: to(s.accent, first), accent2: to(s.accent2, second) }
}

/// `t` where the light is `lights`, the most of it first: the words that matter are neither its
/// colour nor that of the hair.
pub fn before(film: &Film, t: Tones, lights: [[f32; 3]; 3]) -> Tones {
    let hair = hair(film);
    let (a, b) = (parts(encoded(lights[0])).2, parts(encoded(lights[1])).2);
    let clear = |c: [f32; 3], but: Option<f32>| {
        let (_, much, hue) = parts(c);
        much > 0.06 && gap(hue, a) >= 40.0 && gap(hue, b) >= 34.0 && hair.iter().all(|&h| gap(h, hue) >= 40.0) && but.is_none_or(|h| gap(h, hue) >= 40.0)
    };
    let own = [encoded(t.pop), encoded(t.pop2), encoded(lights[2])];
    let rest = OTHERS.map(|h| lch(own_light(h), 0.19, h));
    let ink = encoded(t.ink);
    let pop = own.iter().chain(&rest).copied().find(|&c| clear(c, None)).unwrap_or(ink);
    let but = parts(pop).2;
    let pop2 = own[1..].iter().chain(&rest).copied().find(|&c| clear(c, Some(but))).unwrap_or(ink);
    let ground = encoded(t.ground);
    let lit = |c: [f32; 3]| linear(lifted(c, ground, 4.2));
    Tones { pop: lit(pop), pop2: lit(pop2), deco: lit(pop2), ..t }
}
