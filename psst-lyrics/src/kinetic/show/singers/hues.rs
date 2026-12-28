//! The colours of a song of theirs: three hues that belong together, for every place it goes to.
//! None of them is the colour of the hair of whoever sings, which it would swallow.

use super::{encoded, linear, lifted, Tones};
use crate::kinetic::{
    director::hash,
    film::{Film, Mood, Role},
    palette::{self, lch, oklab},
};

/// Hues that make a stage: the light that fills it, the deep it stands in, and the spark on
/// top of both. For Miku, whose hair is teal; for Teto, whose is red; and for the two of them.
#[rustfmt::skip]
const TRIOS: [&[[f32; 3]]; 3] = [
    &[[355.0, 291.0, 95.0], [306.0, 268.0, 352.0], [50.0, 338.0, 97.0], [92.0, 283.0, 352.0], [265.0, 296.0, 354.0], [124.0, 299.0, 350.0], [27.0, 266.0, 93.0]],
    &[[208.0, 263.0, 97.0], [264.0, 294.0, 200.0], [303.0, 270.0, 196.0], [92.0, 292.0, 210.0], [166.0, 274.0, 98.0], [124.0, 262.0, 205.0]],
    &[[299.0, 268.0, 93.0], [92.0, 291.0, 262.0], [264.0, 290.0, 95.0], [124.0, 294.0, 264.0], [316.0, 277.0, 118.0]],
];

const BONE: [f32; 3] = [0.955, 0.945, 0.92];
const BLACK: [f32; 3] = [0.055, 0.05, 0.06];

/// Lightness, chroma and hue of an sRGB colour.
fn parts(c: [f32; 3]) -> (f32, f32, f32) {
    let lab = oklab(c);
    (lab[0], lab[1].hypot(lab[2]), palette::hue(lab))
}

fn gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// What `at` says at hue `h`, going evenly from one of its rows to the next round the wheel.
fn along(at: &[[f32; 2]], h: f32) -> f32 {
    let h = h.rem_euclid(360.0);
    let i = at.partition_point(|row| row[0] <= h).clamp(1, at.len() - 1);
    let (a, b) = (at[i - 1], at[i]);
    a[1] + (b[1] - a[1]) * ((h - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0)
}

/// `h` as a lamp shines it: as light as it can be without going pale.
fn lamp(h: f32) -> [f32; 3] {
    const AT: [[f32; 2]; 13] = [
        [0.0, 0.655],
        [28.0, 0.67],
        [50.0, 0.75],
        [92.0, 0.88],
        [124.0, 0.88],
        [166.0, 0.86],
        [205.0, 0.80],
        [235.0, 0.68],
        [264.0, 0.565],
        [292.0, 0.55],
        [305.0, 0.60],
        [320.0, 0.63],
        [360.0, 0.655],
    ];
    lch(along(&AT, h), 0.28, h)
}

/// `h` as ink or paint has it, for whole walls and pages.
fn print(h: f32) -> [f32; 3] {
    const AT: [[f32; 2]; 13] = [
        [0.0, 0.60],
        [28.0, 0.62],
        [50.0, 0.71],
        [92.0, 0.85],
        [124.0, 0.84],
        [166.0, 0.77],
        [205.0, 0.71],
        [235.0, 0.60],
        [264.0, 0.51],
        [292.0, 0.48],
        [305.0, 0.53],
        [320.0, 0.57],
        [360.0, 0.60],
    ];
    lch(along(&AT, h), 0.25, h)
}

/// `h` as deep as a stage curtain.
fn deep(h: f32, l: f32) -> [f32; 3] {
    lch(l, 0.2, h)
}

/// The three hues of `film`, when somebody sings in it: such as go with its cover, or with what
/// it is about, and others for another song.
fn trio(film: &Film) -> Option<[f32; 3]> {
    let who = match film.voices[..] {
        [] => return None,
        [who] => who as usize,
        _ => 2,
    };
    let hair: Vec<f32> = film.voices.iter().map(|who| parts(encoded(who.colors()[0])).2).collect();
    // The strongest colour of the cover. One in the colour of their hair says nothing.
    let s = &film.scheme;
    let cover = [s.accent, s.bg, s.accent2]
        .map(parts)
        .into_iter()
        .filter(|p| p.1 > 0.07)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|p| p.2)
        .filter(|&h| hair.iter().all(|&x| gap(h, x) > 40.0));
    let cool = |h: f32| (232.0..325.0).contains(&h);
    let sunny = |h: f32| (70.0..215.0).contains(&h);
    let far = |t: &[f32; 3]| {
        let from = cover.map_or(0.0, |h| gap(t[0], h).min(gap(t[1], h) + 14.0).min(gap(t[2], h) + 34.0));
        let off = match film.mood {
            Mood::Bleak if !cool(t[0]) => 80.0,
            Mood::Grim if sunny(t[0]) => 60.0,
            Mood::Sensual if sunny(t[0]) => 50.0,
            Mood::Hype if cool(t[0]) => 24.0,
            _ => 0.0,
        };
        from + off
    };
    let mut all = TRIOS[who].to_vec();
    let turn = hash(&film.track_id) as usize;
    // Where nothing tells them apart it is the song that does.
    let n = all.len();
    all.rotate_left(turn % n);
    all.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let near = all.iter().filter(|t| far(t) < far(&all[0]) + 22.0).count();
    Some(all[(turn / n) % near])
}

/// What shines on a stage of theirs at `at`, the most of it first: the song's three hues, in
/// another order for each kind of part, and the same again whenever that is back.
pub fn lights(film: &Film, at: f32) -> Option<[[f32; 3]; 3]> {
    let [main, low, spark] = trio(film)?;
    let order = match role(film, at) {
        Role::Chorus => [main, low, spark],
        Role::Verse => [low, main, spark],
        Role::Bridge | Role::Break => [spark, main, low],
        _ => [main, spark, low],
    };
    let dim = film.mood == Mood::Bleak;
    Some(order.map(|h| {
        let c = lamp(h);
        linear(if dim { lch(parts(c).0, parts(c).1 * 0.62, h) } else { c })
    }))
}

fn role(film: &Film, at: f32) -> Role {
    film.scenes.get(film.scene_at(at)).map_or(Role::Verse, |s| s.role)
}

/// The colours of a dark place in a song of theirs: words that matter in its light, the air in
/// its deep.
pub fn night(film: &Film, at: f32) -> Option<Tones> {
    let [main, low, spark] = trio(film)?;
    let chorus = role(film, at) == Role::Chorus;
    let ground = lch(0.2, 0.06, low);
    let quiet = if film.mood == Mood::Bleak { 0.6 } else { 1.0 };
    let lit = |h: f32| {
        let c = lamp(h);
        linear(lifted(lch(parts(c).0, parts(c).1 * quiet, h), ground, 4.2))
    };
    let (pop, pop2) = if chorus { (lit(spark), lit(main)) } else { (lit(main), lit(spark)) };
    Some(Tones {
        ground: linear(ground),
        ink: linear(BONE),
        pop,
        pop2,
        deco: pop2,
        air: linear(lch(0.55, 0.13 * quiet, low)),
    })
}

/// The colours of a bright one: `which` of the three hues it is painted in, the light (0), the
/// deep (1) or the spark (2), and what reads on that.
pub fn day(film: &Film, which: usize) -> Option<Tones> {
    let all = trio(film)?;
    let which = which % 3;
    // Whoever has to be seen before it is a light figure: nothing here is as light as paper.
    let ground = if which == 1 { deep(all[1], 0.4) } else { print(all[which]) };
    let dark = art_contrast(BONE, ground) > art_contrast(BLACK, ground) * 0.7;
    let ink = if dark { BONE } else { BLACK };
    let rest = [(which + 2) % 3, (which + 1) % 3].map(|k| if dark { lamp(all[k]) } else { deep(all[k], 0.38) });
    let reads = |c: &[f32; 3], least: f32| art_contrast(*c, ground) >= least;
    let pop = rest.iter().copied().filter(|c| reads(c, 2.4)).max_by(|a, b| art_contrast(*a, ground).total_cmp(&art_contrast(*b, ground)));
    let pop = pop.unwrap_or(if dark { BLACK } else { BONE });
    let pop2 = rest.iter().copied().find(|c| *c != pop && reads(c, 1.5)).unwrap_or(ink);
    let other = if which == 1 { print(all[0]) } else { deep(all[1], 0.36) };
    Some(Tones {
        ground: linear(ground),
        ink: linear(ink),
        pop: linear(pop),
        pop2: linear(pop2),
        deco: linear(other),
        air: linear(lch(0.5, 0.12, all[1])),
    })
}

fn art_contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    crate::kinetic::art::contrast(a, b)
}

/// `t` where the light is `lights`, the most of it first: the words that matter are neither its
/// colour nor that of the hair.
pub fn before(film: &Film, t: Tones, lights: [[f32; 3]; 3]) -> Tones {
    let hair: Vec<f32> = film.voices.iter().map(|who| parts(encoded(who.colors()[0])).2).collect();
    let (a, b) = (parts(encoded(lights[0])).2, parts(encoded(lights[1])).2);
    let clear = |c: [f32; 3], but: Option<f32>| {
        let (_, much, hue) = parts(c);
        much > 0.06 && gap(hue, a) >= 40.0 && gap(hue, b) >= 30.0 && hair.iter().all(|&h| gap(h, hue) >= 40.0) && but.is_none_or(|h| gap(h, hue) >= 40.0)
    };
    let own = [encoded(lights[2]), encoded(t.pop), encoded(t.pop2)];
    let ink = encoded(t.ink);
    let pop = own.into_iter().find(|&c| clear(c, None)).unwrap_or(ink);
    let but = parts(pop).2;
    let pop2 = own.into_iter().find(|&c| clear(c, Some(but))).unwrap_or(ink);
    let ground = encoded(t.ground);
    let lit = |c: [f32; 3]| linear(lifted(c, ground, 4.2));
    Tones { pop: lit(pop), pop2: lit(pop2), deco: lit(pop2), ..t }
}
