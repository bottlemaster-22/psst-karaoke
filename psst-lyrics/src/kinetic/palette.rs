//! Colours from the cover: the film's stage, ink and accents are the cover's own colours,
//! made to read.
//!
//! The cover's pixels are sorted into a few clusters in OKLab, where distances match what the
//! eye sees. The cluster with the most colour in a fair share of the picture gives the accent;
//! the cover's main colour tints the stage. Then each is set where it works on screen: the
//! stage deep (or pale, for a light film), the accent bright and rich enough to carry a word,
//! the ink a white or black with a little of the stage's hue in it. A cover with no colour at
//! all keeps its greys and takes one accent from the look.

use super::{
    director::Rng,
    film::{Look, Mood, Scheme},
    genre::{Genre, Ground, Tint},
};
use crate::cover::Cover;

/// How a film's stage sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Deep and dark, the words lit up on it.
    Dark,
    /// Pale paper, the words printed on it.
    Light,
    /// The accent itself, flat and loud.
    Loud,
}

/// A colour in OKLab: lightness 0..1 and two opponent axes.
type Lab = [f32; 3];

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub fn oklab(rgb: [f32; 3]) -> Lab {
    let [r, g, b] = rgb.map(to_linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Linear RGB, possibly outside 0..1.
fn linear_of(lab: Lab) -> [f32; 3] {
    let [l, a, b] = lab;
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_4 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

/// The sRGB colour of lightness `l`, chroma `c` and hue `h` (degrees), with the chroma cut
/// back until it can be shown.
pub fn lch(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let fits = |c: f32| linear_of([l, c * cos, c * sin]).iter().all(|&v| (-0.0005..=1.0005).contains(&v));
    let mut c = c.max(0.0);
    if !fits(c) {
        let (mut lo, mut hi) = (0.0f32, c);
        for _ in 0..18 {
            let mid = (lo + hi) * 0.5;
            if fits(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        c = lo;
    }
    linear_of([l, c * cos, c * sin]).map(|v| to_srgb(v.clamp(0.0, 1.0)))
}

/// The most chroma a screen can show at lightness `l` and hue `h`.
fn most(l: f32, h: f32) -> f32 {
    let lab = oklab(lch(l, 0.4, h));
    chroma(lab)
}

/// How light a hue is where it is most itself. Reds and blues are deep; a gold or a lime set as
/// deep as they are is only olive.
pub fn own_light(h: f32) -> f32 {
    const AT: [[f32; 2]; 13] = [
        [0.0, 0.65],
        [28.0, 0.64],
        [55.0, 0.73],
        [80.0, 0.81],
        [105.0, 0.87],
        [125.0, 0.83],
        [145.0, 0.77],
        [170.0, 0.79],
        [200.0, 0.80],
        [235.0, 0.73],
        [262.0, 0.66],
        [320.0, 0.67],
        [360.0, 0.65],
    ];
    let h = h.rem_euclid(360.0);
    let i = AT.partition_point(|row| row[0] <= h).clamp(1, AT.len() - 1);
    let (a, b) = (AT[i - 1], AT[i]);
    a[1] + (b[1] - a[1]) * ((h - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0)
}

/// `c` with the light its hue needs, as rich there as it was, and never darker than it was. A
/// dark song keeps it a shade deeper.
pub fn alight(c: [f32; 3], mood: Mood) -> [f32; 3] {
    let lab = oklab(c);
    let (much, h) = (chroma(lab), hue(lab));
    let l = own_light(h) - if mood.dark() { 0.03 } else { 0.0 };
    if much < 0.03 || l <= lab[0] {
        return c;
    }
    let rich = (much / most(lab[0], h).max(0.01)).min(0.97);
    lch(l, rich * most(l, h), h)
}

fn chroma(lab: Lab) -> f32 {
    (lab[1] * lab[1] + lab[2] * lab[2]).sqrt()
}

pub fn hue(lab: Lab) -> f32 {
    lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0)
}

fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// A group of the cover's pixels: their mean colour and what share of the cover they are.
#[derive(Clone, Copy, Debug)]
struct Cluster {
    lab: Lab,
    share: f32,
}

/// Sorts `pixels` into `k` clusters, starting from colours spread over the lightnesses so the
/// result is always the same for the same cover.
fn clusters(pixels: &[Lab], k: usize) -> Vec<Cluster> {
    if pixels.is_empty() {
        return Vec::new();
    }
    let mut by_light: Vec<Lab> = pixels.to_vec();
    by_light.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut centres: Vec<Lab> = (0..k)
        .map(|i| by_light[((i as f32 + 0.5) / k as f32 * by_light.len() as f32) as usize % by_light.len()])
        .collect();
    // Colour counts a little more than lightness, so a small vivid patch keeps its cluster.
    let far = |p: Lab, c: Lab| (p[0] - c[0]).powi(2) + 2.0 * ((p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2));
    let mut owner = vec![0usize; pixels.len()];
    for _ in 0..12 {
        for (o, &p) in owner.iter_mut().zip(pixels) {
            *o = (0..centres.len())
                .min_by(|&a, &b| far(p, centres[a]).total_cmp(&far(p, centres[b])))
                .unwrap_or(0);
        }
        let mut sums = vec![([0.0f32; 3], 0usize); centres.len()];
        for (&o, p) in owner.iter().zip(pixels) {
            for (sum, v) in sums[o].0.iter_mut().zip(p) {
                *sum += v;
            }
            sums[o].1 += 1;
        }
        for (c, (sum, n)) in centres.iter_mut().zip(&sums) {
            if *n > 0 {
                *c = sum.map(|v| v / *n as f32);
            }
        }
    }
    let mut counts = vec![0usize; centres.len()];
    for &o in &owner {
        counts[o] += 1;
    }
    centres
        .into_iter()
        .zip(counts)
        .filter(|(_, n)| *n > 0)
        .map(|(lab, n)| Cluster {
            lab,
            share: n as f32 / pixels.len() as f32,
        })
        .collect()
}

/// How much a colour marks a picture out: how strong it is, whether there is enough of it to
/// matter, and whether it is lost in the dark.
fn weight(lab: Lab, share: f32, strong: f32) -> f32 {
    strong.powf(1.4) * (share + 0.02).sqrt() * (lab[0] / 0.35).min(1.0)
}

/// The strong colours that mark a picture out, the first of them first. Each is its hue and chroma. They are looked for round the
/// circle of hues, so that a teal and an orange as light as each other stay two colours.
fn marks(pixels: &[Lab]) -> Vec<(f32, f32)> {
    const BINS: usize = 36;
    // What the pixels of each hue add up to: their number, and by how strong they are, so that a
    // dull ground of the same hue does not water a colour down, their weight, colour and chroma.
    #[derive(Clone, Copy, Default)]
    struct Bin {
        n: f32,
        weight: f32,
        lab: [f32; 3],
        strong: f32,
    }
    let mut bins = [Bin::default(); BINS];
    for p in pixels.iter().filter(|p| chroma(**p) >= 0.03) {
        let bin = &mut bins[(hue(*p) / 360.0 * BINS as f32) as usize % BINS];
        let c = chroma(*p);
        let w = c * c;
        bin.n += c;
        bin.weight += w;
        bin.strong += c * w;
        for (sum, v) in bin.lab.iter_mut().zip(p) {
            *sum += v * w;
        }
    }
    let all = pixels.len().max(1) as f32;
    let mut out = Vec::new();
    while out.len() < 4 {
        // Five bins together are one colour in light and shade.
        let mut best: Option<(f32, usize, (f32, f32))> = None;
        for k in 0..BINS {
            if bins[k].weight == 0.0 {
                continue;
            }
            let mut own = Bin::default();
            for j in 0..5 {
                let bin = &bins[(k + BINS + j - 2) % BINS];
                own.n += bin.n;
                own.weight += bin.weight;
                own.strong += bin.strong;
                for (sum, v) in own.lab.iter_mut().zip(&bin.lab) {
                    *sum += v;
                }
            }
            let (lab, strong) = (own.lab.map(|v| v / own.weight), own.strong / own.weight);
            // As many pixels as would make this much colour, all as strong as that.
            let share = own.n / strong / all;
            if share < 0.01 {
                continue;
            }
            let score = weight(lab, share, strong);
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, k, (hue(lab), strong)));
            }
        }
        let Some((_, k, mark)) = best else { break };
        for j in 0..5 {
            bins[(k + BINS + j - 2) % BINS] = Default::default();
        }
        if mark.1 < 0.07 {
            break;
        }
        out.push(mark);
    }
    out
}

/// What the cover's colours are, for choosing a stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverColours {
    /// The colour that marks the cover out: its hue and chroma. `None` for a cover of greys.
    pub accent: Option<(f32, f32)>,
    /// A second colour of its own, apart from the first.
    pub second: Option<(f32, f32)>,
    /// The hue and chroma of most of the cover.
    pub main: (f32, f32),
    /// How bright the cover is, 0..1.
    pub luma: f32,
    /// How much of the cover is light, 0..1.
    pub light_share: f32,
}

impl CoverColours {
    /// Of a record without a cover: its family picks.
    pub const NONE: Self = Self {
        accent: None,
        second: None,
        main: (0.0, 0.0),
        luma: 0.3,
        light_share: 0.0,
    };
}

/// Reads the cover's colours.
pub fn read(cover: &Cover) -> CoverColours {
    let image = cover
        .mips
        .iter()
        .find(|m| m.width() <= 64)
        .unwrap_or(&cover.soft);
    let pixels: Vec<Lab> = image
        .pixels()
        .map(|p| oklab([p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]))
        .collect();
    let light_share = pixels.iter().filter(|p| p[0] > 0.8).count() as f32 / pixels.len().max(1) as f32;
    let found = clusters(&pixels, 6);
    let mut marks = marks(&pixels);
    // A cover without any may still have a tint all over.
    let mut tints: Vec<&Cluster> = found.iter().filter(|c| chroma(c.lab) >= 0.035 && c.share >= 0.01).collect();
    tints.sort_by(|a, b| weight(b.lab, b.share, chroma(b.lab)).total_cmp(&weight(a.lab, a.share, chroma(a.lab))));
    marks.extend(tints.into_iter().map(|c| (hue(c.lab), chroma(c.lab))));
    let accent = marks.first().copied();
    let second = accent.and_then(|(h, _)| marks.iter().copied().find(|m| hue_gap(m.0, h) >= 40.0));
    // The main colour: the largest cluster with any colour, else the largest.
    let main = found
        .iter()
        .filter(|c| chroma(c.lab) >= 0.015)
        .max_by(|a, b| a.share.total_cmp(&b.share))
        .or_else(|| found.iter().max_by(|a, b| a.share.total_cmp(&b.share)))
        .map_or((0.0, 0.0), |c| (hue(c.lab), chroma(c.lab)));
    CoverColours {
        accent,
        second,
        main,
        luma: cover.luma,
        light_share,
    }
}

/// The accent a look reaches for when the cover has no colour of its own.
fn look_accent(look: Look, rng: &mut Rng) -> f32 {
    let pick = |rng: &mut Rng, hues: &[f32]| hues[rng.below(hues.len())];
    match look {
        Look::Street | Look::Gothic => pick(rng, &[27.0, 85.0, 150.0, 200.0, 265.0]),
        Look::Neon => pick(rng, &[350.0, 210.0, 300.0]),
        Look::Chrome => pick(rng, &[220.0, 300.0]),
        Look::Dream => pick(rng, &[300.0, 250.0, 15.0]),
        Look::Retro => pick(rng, &[55.0, 35.0]),
        Look::Poster | Look::Cover | Look::Zine => pick(rng, &[27.0, 95.0, 255.0]),
        Look::Swiss => 27.0,
        Look::Film | Look::Editorial => pick(rng, &[60.0, 27.0]),
    }
}

/// Where a look puts its stage, for this cover.
pub fn stage_for(look: Look, energy: f32, colours: &CoverColours) -> Stage {
    let colourless = colours.accent.is_none();
    let bright = colours.luma > 0.6 || colours.light_share > 0.45;
    match look {
        Look::Neon | Look::Chrome | Look::Gothic => Stage::Dark,
        Look::Zine | Look::Swiss | Look::Editorial => Stage::Light,
        Look::Dream | Look::Film => {
            if bright && !colourless {
                Stage::Light
            } else {
                Stage::Dark
            }
        }
        Look::Street => {
            if bright && !colourless {
                Stage::Light
            } else {
                Stage::Dark
            }
        }
        Look::Poster | Look::Cover | Look::Retro => {
            if colourless {
                if bright {
                    Stage::Light
                } else {
                    Stage::Dark
                }
            } else if bright {
                Stage::Light
            } else if energy > 0.55 && colours.luma > 0.3 {
                Stage::Loud
            } else {
                Stage::Dark
            }
        }
    }
}

/// The accent a song reaches for when its cover has no colour: its mood first, then its look.
fn mood_accent(mood: Mood, look: Look, rng: &mut Rng) -> (f32, f32) {
    let pick = |rng: &mut Rng, hues: &[f32]| hues[rng.below(hues.len())];
    match mood {
        // Blood red most often; now and then a sick green, a bruise violet or a sodium orange,
        // so that every dark song does not look the same.
        Mood::Grim => (pick(rng, &[25.0, 25.0, 25.0, 140.0, 295.0, 50.0]), 0.19),
        Mood::Bleak => (pick(rng, &[235.0, 250.0, 200.0]), 0.07),
        Mood::Sensual => (pick(rng, &[350.0, 330.0, 15.0]), 0.2),
        Mood::Hype => (pick(rng, &[85.0, 150.0, 265.0, 40.0]), 0.18),
        Mood::Neutral => (look_accent(look, rng), 0.17),
    }
}

/// Pinks, roses and magentas: candy colours a dark song should not wear.
fn pinkish(h: f32) -> bool {
    !(25.0..300.0).contains(&h)
}

/// Reds read as salmon and pink when they are made light; they stay red set deeper.
fn reddish(h: f32) -> bool {
    hue_gap(h, 18.0) < 32.0 || hue_gap(h, 345.0) < 18.0
}

/// The hue of `tint` farthest from every one of `taken`, if one is at least `gap` degrees off.
pub fn away(tint: &Tint, taken: &[f32], gap: f32) -> Option<f32> {
    let room = |h: f32| taken.iter().map(|&t| hue_gap(h, t)).fold(360.0, f32::min);
    tint.hues.into_iter().filter(|&h| room(h) >= gap).max_by(|&a, &b| room(a).total_cmp(&room(b)))
}

/// The film's colours from its cover, kept to the song's mood and to the family of music it
/// belongs to: a dark song gets a near-black stage and bone, steel or a deep red; a vivid one a
/// flat loud stage; and the colour beside the cover's own is one of the family's.
pub fn scheme(
    look: Look,
    energy: f32,
    colours: &CoverColours,
    mood: Mood,
    vivid: f32,
    genre: Option<Genre>,
    rng: &mut Rng,
) -> Scheme {
    let tint = genre.map(Genre::tint);
    // Of a cover's two colours the one that is the family's own leads.
    let (first, second) = match (colours.accent, colours.second, &tint) {
        (Some(a), Some(b), Some(t)) if hue_gap(b.0, t.hues[0]) < 35.0 && hue_gap(a.0, t.hues[0]) > 60.0 && b.1 >= (a.1 * 0.4).max(0.05) => (Some(b), Some(a)),
        (a, b, _) => (a, b),
    };
    let pale = colours.light_share > 0.35 || colours.luma > 0.62;
    let given = match tint.map(|t| t.ground) {
        Some(Ground::Dark) => Some(Stage::Dark),
        Some(Ground::Light) => Some(Stage::Light),
        Some(Ground::Loud) => Some(Stage::Loud),
        Some(Ground::Print) if pale || rng.chance(0.35) => Some(Stage::Light),
        Some(Ground::Print) => Some(Stage::Loud),
        Some(Ground::Cover) | None => None,
    };
    let mut stage = given.unwrap_or_else(|| stage_for(look, energy, colours));
    if mood.dark() {
        if stage == Stage::Loud {
            stage = Stage::Dark;
        }
    } else if given.is_none() && vivid >= 0.6 && !(stage == Stage::Light && colours.light_share > 0.5) {
        stage = Stage::Loud;
    }
    let (mut acc_h, mut acc_c) = match (first, &tint) {
        (Some(accent), _) => accent,
        // A cover without colour takes the family's, or its mood's where that is dark.
        (None, Some(t)) if !mood.dark() => (rng.weighted(&[(t.hues[0], 1.0), (t.hues[1], 0.6), (t.hues[2], 0.3)]), 0.18),
        _ => mood_accent(mood, look, rng),
    };
    match mood {
        // Blood, not bubblegum.
        Mood::Grim if pinkish(acc_h) => {
            acc_h = 25.0;
            acc_c = acc_c.max(0.17);
        }
        // Sorrow keeps the cover's colour but takes the sugar out of it: pinks and roses
        // cool to a bruised violet.
        Mood::Bleak if pinkish(acc_h) => {
            acc_h = 285.0;
            acc_c *= 0.6;
        }
        Mood::Bleak if colours.accent.is_some() => acc_c *= 0.6,
        _ => {}
    }
    // A cover of soft colour still gets an accent with life in it; a loud one keeps its own.
    let acc_c = match mood {
        Mood::Bleak => acc_c.clamp(0.05, 0.1),
        _ if vivid >= 0.6 => (acc_c * 1.4).clamp(0.16, 0.24),
        _ => (acc_c * 1.35).clamp(0.13, 0.22),
    };
    let (main_h, main_c) = if colours.main.1 >= 0.015 { colours.main } else { (acc_h, 0.0) };
    // The family's own colour beside the cover's; the cover's second one only where the family
    // has none far enough from the first.
    let second = tint
        .as_ref()
        .and_then(|t| away(t, &[acc_h], 45.0))
        .map(|h| (h, 0.16))
        .or(second);
    build(stage, mood, (acc_h, acc_c), (main_h, main_c), second)
}

/// A scheme for `stage` round an accent, the cover's main colour and its second.
fn build(stage: Stage, mood: Mood, accent: (f32, f32), main: (f32, f32), second: Option<(f32, f32)>) -> Scheme {
    let (acc_h, acc_c) = accent;
    let (main_h, main_c) = main;
    match stage {
        Stage::Dark => {
            let (bg, ink) = if mood.dark() {
                let ink_h = if mood == Mood::Grim { 85.0 } else { 240.0 };
                (lch(0.12, (main_c * 0.4).clamp(0.004, 0.02), main_h), lch(0.95, 0.008, ink_h))
            } else {
                (lch(0.17, (main_c * 0.7).clamp(0.012, 0.045), main_h), lch(0.96, 0.012, main_h))
            };
            let accent = match mood {
                Mood::Grim => lch(0.58, acc_c.max(0.18), acc_h),
                Mood::Bleak => lch(0.78, acc_c, acc_h),
                _ if reddish(acc_h) => lch(0.64, acc_c.max(0.17), acc_h),
                _ => lch(0.74, acc_c, acc_h),
            };
            let accent2 = match (mood, second) {
                (Mood::Bleak, _) => lch(0.62, 0.02, acc_h),
                (Mood::Grim, _) => lch(0.72, 0.015, 80.0),
                (_, Some((h, c))) => lch(0.82, (c * 1.2).clamp(0.07, 0.16), h),
                (_, None) => lch(0.86, 0.05, acc_h + 30.0),
            };
            Scheme {
                bg,
                ink,
                accent,
                accent2,
            }
        }
        Stage::Light => {
            // Paper takes a little of the cover's main colour; the ink is near black.
            let bg = lch(0.94, (main_c * 0.5).clamp(0.008, 0.03), main_h);
            let ink = lch(0.2, 0.02, main_h);
            let accent = lch(0.56, acc_c.max(0.15), acc_h);
            let accent2 = match second {
                Some((h, c)) => lch(0.45, (c * 1.2).clamp(0.09, 0.17), h),
                None => lch(0.32, 0.08, acc_h + 25.0),
            };
            Scheme {
                bg,
                ink,
                accent,
                accent2,
            }
        }
        Stage::Loud => loud(
            acc_h,
            acc_c,
            second.map(|s| s.0).filter(|&p| hue_gap(p, partner(acc_h)) < 50.0).unwrap_or(partner(acc_h)),
        ),
    }
}

/// A flat loud stage of hue `h`, with words in white or black and a second colour `pop_h`
/// that reads on it.
/// The colour the loud words take on a flat stage of hue `h`: the pairings of poster print,
/// yellow on red and blue, pink on green, cyan on orange.
fn partner(h: f32) -> f32 {
    let h = h.rem_euclid(360.0);
    match h {
        h if h < 50.0 => 98.0,
        h if h < 70.0 => 205.0,
        h if h < 130.0 => 15.0,
        h if h < 180.0 => 350.0,
        h if h < 230.0 => 95.0,
        h if h < 285.0 => 100.0,
        h if h < 325.0 => 125.0,
        _ => 95.0,
    }
}

fn loud(h: f32, c: f32, pop_h: f32) -> Scheme {
    // Yellows and limes only shine light, with black on them; every other colour is set deep
    // enough for white.
    let sunny = (70.0..=130.0).contains(&h);
    let bg = lch(if sunny { 0.87 } else { 0.52 }, c.max(0.16), h);
    let white = lch(0.985, 0.008, h);
    let black = lch(0.17, 0.02, h);
    let (ink, accent, accent2) = if sunny {
        (black, lch(0.42, 0.17, pop_h), white)
    } else {
        // The loud words in a light colour of their own: yellow on red, pink on blue.
        (white, lch(0.9, 0.17, pop_h), black)
    };
    Scheme {
        bg,
        ink,
        accent,
        accent2,
    }
}

/// More colour worlds for a vivid song, beside its first scheme: flat stages in hues round the
/// wheel from the cover's, or in the hues of its family of music, each with words in a colour
/// from another. Empty for any other song.
pub fn worlds(first: &Scheme, colours: &CoverColours, mood: Mood, vivid: f32, genre: Option<Genre>, rng: &mut Rng) -> Vec<Scheme> {
    if vivid < 0.55 || mood.dark() {
        return Vec::new();
    }
    let lab = oklab(first.accent);
    let base = colours.accent.map_or_else(|| hue(lab), |a| a.0);
    let tint = genre.map(Genre::tint);
    // The cover's second colour when it has one, else the family's, else a hue well round the
    // wheel.
    let second = colours
        .second
        .map(|s| s.0)
        .filter(|&h| hue_gap(h, base) >= 60.0)
        .or_else(|| away(tint.as_ref()?, &[base], 50.0))
        .unwrap_or_else(|| base + 150.0 + rng.range(-25.0, 25.0));
    let third = if let Some(h) = tint.as_ref().and_then(|t| away(t, &[base, second], 40.0)) {
        h
    } else {
        let candidates = [base + 90.0, base + 230.0, base - 70.0, second + 110.0];
        candidates
            .into_iter()
            .map(|h| h.rem_euclid(360.0))
            .max_by(|a, b| {
                let score = |h: f32| hue_gap(h, base).min(hue_gap(h, second));
                score(*a).total_cmp(&score(*b))
            })
            .unwrap_or(base + 90.0)
    };
    let hues = [base.rem_euclid(360.0), second.rem_euclid(360.0), third];
    let c = 0.19;
    vec![
        *first,
        loud(hues[1], c, partner(hues[1])),
        loud(hues[2], c, partner(hues[2])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::art::contrast;

    #[test]
    fn oklab_goes_there_and_back() {
        for c in [[0.9, 0.2, 0.1], [0.1, 0.5, 0.9], [0.5, 0.5, 0.5], [1.0, 1.0, 0.0]] {
            let lab = oklab(c);
            let back = linear_of(lab).map(|v| to_srgb(v.clamp(0.0, 1.0)));
            for k in 0..3 {
                assert!((back[k] - c[k]).abs() < 1e-3, "{c:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn colours_as_light_as_each_other_stay_apart() {
        let of = |c: [f32; 3], n: usize| std::iter::repeat_n(oklab(c), n);
        let pixels: Vec<Lab> = of([0.03, 0.08, 0.1], 2600)
            .chain(of([0.94, 0.92, 0.82], 380))
            .chain(of([0.09, 0.72, 0.7], 320))
            .chain(of([1.0, 0.47, 0.19], 300))
            .collect();
        let found = marks(&pixels);
        assert!(found.len() >= 2, "{found:?}");
        let near = |h: f32| found[..2].iter().any(|m| hue_gap(m.0, h) < 15.0 && m.1 > 0.1);
        assert!(near(190.0) && near(48.0), "teal and orange, not the mud between them: {found:?}");
        assert!(marks(&of([0.5; 3], 100).collect::<Vec<_>>()).is_empty(), "a grey picture has none");
    }

    #[test]
    fn a_deep_gold_is_made_gold_and_a_red_stays_red() {
        let ochre = lch(0.56, 0.2, 85.0);
        let lit = oklab(alight(ochre, Mood::Grim));
        assert!(lit[0] > 0.76, "light enough to be gold: {}", lit[0]);
        assert!(chroma(lit) > chroma(oklab(ochre)) * 1.2, "and rich");
        assert!(hue_gap(hue(lit), 85.0) < 3.0, "of the same hue");
        let red = lch(0.6, 0.2, 27.0);
        assert!((oklab(alight(red, Mood::Grim))[0] - 0.6).abs() < 0.03);
        // Never darker, and a grey is left alone.
        let pale = lch(0.9, 0.08, 250.0);
        assert_eq!(alight(pale, Mood::Neutral), pale);
        assert_eq!(alight([0.4; 3], Mood::Neutral), [0.4; 3]);
    }

    #[test]
    fn every_stage_reads() {
        let mut rng = Rng::new(3);
        for &look in &Look::ALL {
            for accent in [None, Some((20.0, 0.05)), Some((140.0, 0.2)), Some((260.0, 0.1))] {
                for luma in [0.1, 0.5, 0.8] {
                    let colours = CoverColours {
                        accent,
                        second: Some((200.0, 0.06)),
                        main: (60.0, 0.03),
                        luma,
                        light_share: luma * 0.5,
                    };
                    for genre in [None].into_iter().chain(Genre::ALL.map(Some)) {
                        let s = scheme(look, 0.7, &colours, Mood::Neutral, 0.4, genre, &mut rng);
                        // Display type: large-text contrast is the bar, and most stages clear
                        // it by far.
                        assert!(contrast(s.ink, s.bg) >= 4.5, "{look:?} {genre:?} {accent:?} {luma}: ink");
                        assert!(contrast(s.accent, s.bg) >= 3.0, "{look:?} {genre:?} {accent:?} {luma}: accent");
                    }
                }
            }
        }
    }
}
