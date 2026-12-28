//! The art direction of a film: its colours, its type, and how each page is set.
//!
//! Colours come from a set of designed schemes rather than straight off the cover: a cover's
//! own colours are often muddy next to each other, while a scheme is a flat stage, an ink that
//! reads on it and two accents that belong together. The cover picks the scheme: its strongest
//! hue, how bright it is and how much colour it has, with the film's look deciding whether the
//! stage is loud, dark, light or soft.
//!
//! Pages follow what lyric videos do: most lines are posters that build as they are sung, a
//! fast run goes a word at a time, a chorus gets walls, rings and extruded words and keeps the
//! same design each time it comes back, and soft parts stay small.

use std::collections::HashMap;

use super::{
    director::{hsv, Rng},
    film::*,
    genre::Genre,
    lexicon,
    theme::Theme,
};
use crate::{
    cover::Cover,
    tongue::{self, Tongue},
};

/// How loud a scheme's stage is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// One flat, saturated colour.
    Loud,
    /// Near black with bright accents.
    Dark,
    /// Paper or cream with strong ink.
    Light,
    /// Warm or dusky dark with quiet accents.
    Soft,
}

struct Designed {
    family: Family,
    /// The hue the scheme is built round, in degrees; `None` for one without colour.
    hue: Option<f32>,
    bg: u32,
    ink: u32,
    accent: u32,
    accent2: u32,
}

const fn d(family: Family, hue: Option<f32>, bg: u32, ink: u32, accent: u32, accent2: u32) -> Designed {
    Designed {
        family,
        hue,
        bg,
        ink,
        accent,
        accent2,
    }
}

use Family::*;

/// Every scheme a film can have.
const SCHEMES: &[Designed] = &[
    // A flat colour, white words, black for the hard ones.
    d(Loud, Some(140.0), 0x0B7A33, 0xFFFFFF, 0x0B0B0B, 0xF4F1E6),
    d(Loud, Some(228.0), 0x1E3FD0, 0xFFD21F, 0xFF3B7F, 0xFFFFFF),
    d(Loud, Some(4.0), 0xD7261E, 0xFFF4E0, 0x111111, 0xFFD23F),
    d(Loud, Some(340.0), 0xF2709C, 0x1A0A12, 0xFFFFFF, 0x7A0F3A),
    d(Loud, Some(20.0), 0xFF5A1F, 0x1A1A1A, 0xFFFFFF, 0xFFE3C4),
    d(Loud, Some(268.0), 0x6C2BD9, 0xFFFFFF, 0xFFE14D, 0xFF5FA2),
    d(Loud, Some(50.0), 0xFFD60A, 0x111111, 0xE8282B, 0xFFFFFF),
    d(Loud, Some(180.0), 0x0B7373, 0xFFFFFF, 0xFFD23F, 0x0B2A2A),
    d(Loud, Some(245.0), 0x2D2AE0, 0xD7FF3A, 0xFFFFFF, 0xFF4F8B),
    d(Loud, Some(300.0), 0xB62BC9, 0xFFFFFF, 0x1B0B2E, 0xFFD84D),
    // Black, white and one or two bright colours.
    d(Dark, Some(50.0), 0x121212, 0xFFFFFF, 0xFFD400, 0xE5322D),
    d(Dark, Some(60.0), 0x141313, 0xFFE600, 0xD11F5A, 0xFFFFFF),
    d(Dark, Some(190.0), 0x07070B, 0xFFFFFF, 0x26E0FF, 0xFF3DCB),
    d(Dark, None, 0x050505, 0xF2F2F2, 0xFFFFFF, 0x8A8A8A),
    d(Dark, Some(0.0), 0x0B0606, 0xF4EDE4, 0xD11A1A, 0xFF6A3D),
    d(Dark, Some(225.0), 0x0C1633, 0xF6E7C1, 0xE9B949, 0x4C7DFF),
    d(Dark, Some(110.0), 0x0B1F14, 0xE9F5E1, 0x9BE35A, 0xF2C14E),
    d(Dark, Some(285.0), 0x1A0B2E, 0xFFFFFF, 0xFF4FB2, 0x8C6BFF),
    d(Dark, Some(330.0), 0x101010, 0xFFFFFF, 0xFF2E88, 0x3DDCFF),
    // Paper and cream.
    d(Light, Some(42.0), 0xF6F0E1, 0x2A2A2A, 0xE9A900, 0xB3261E),
    d(Light, Some(230.0), 0xF7F7F5, 0x151515, 0x3D5AFE, 0xFF6B57),
    d(Light, Some(325.0), 0xFAF7F8, 0x121212, 0xE0479E, 0x7A2BD9),
    d(Light, Some(145.0), 0xF3EFE3, 0x1B1B1B, 0x1F8A4C, 0xE4572E),
    d(Light, Some(5.0), 0xF2EEE6, 0x141414, 0xE02D1B, 0x2A5CFF),
    d(Light, Some(180.0), 0xF4EFE6, 0x18302E, 0x0E9E9E, 0xFF7A1A),
    d(Light, Some(350.0), 0xFDF0F3, 0x1E2A55, 0xF0457F, 0xFFB627),
    d(Light, Some(265.0), 0xEFE9FB, 0x24123F, 0x7C3AED, 0xFF6B9A),
    d(Light, None, 0xF4F4F2, 0x111111, 0x111111, 0x8C8C8C),
    // Warm and dusky darks for slow songs.
    d(Soft, Some(30.0), 0x17110E, 0xF3E6D3, 0xE7A55C, 0xC0583A),
    d(Soft, Some(220.0), 0x101826, 0xE8ECF5, 0x9DB8FF, 0xF5B6C6),
    d(Soft, Some(345.0), 0x1D1013, 0xF7E3E6, 0xE58FA3, 0xC9A27A),
    d(Soft, Some(120.0), 0x0F1712, 0xE7EFE4, 0x9CC5A1, 0xE3B86A),
    d(Soft, Some(270.0), 0x15111F, 0xEDE7F7, 0xB49CFF, 0xF2B5D4),
    d(Soft, None, 0x121212, 0xEAE6E1, 0xBDB6AD, 0x7D766E),
];

fn rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

/// What the cover's colour is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverColour {
    /// Its strongest hue, in degrees.
    pub hue: f32,
    /// How much of it is colour at all, 0..1.
    pub colour: f32,
    /// How bright it is, 0..1.
    pub luma: f32,
}

/// The cover's strongest hue: the most of saturated, bright pixels, over a smoothed wheel.
pub fn cover_colour(cover: &Cover) -> CoverColour {
    let image = cover
        .mips
        .iter()
        .find(|m| m.width() <= 64)
        .unwrap_or(&cover.soft);
    let mut wheel = [0.0f32; 36];
    let mut total = 0.0f32;
    let mut count = 0usize;
    for p in image.pixels() {
        let c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
        let (h, s, v) = hsv(c);
        count += 1;
        if s < 0.18 || v < 0.15 {
            continue;
        }
        // Vivid, bright colour counts most; a little hue on grey barely at all.
        let w = (s - 0.18) * v * v;
        wheel[((h / 10.0) as usize).min(35)] += w;
        total += w;
    }
    let mut best = (0usize, -1.0f32);
    for i in 0..36 {
        let v = wheel[(i + 35) % 36] * 0.5 + wheel[i] + wheel[(i + 1) % 36] * 0.5;
        if v > best.1 {
            best = (i, v);
        }
    }
    CoverColour {
        hue: best.0 as f32 * 10.0 + 5.0,
        colour: (total / count.max(1) as f32 * 3.0).clamp(0.0, 1.0),
        luma: cover.luma,
    }
}

fn hue_gap(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// How a look wants its stage.
fn family_for(look: Look, energy: f32, cover: Option<CoverColour>) -> Family {
    let grey = cover.is_some_and(|c| c.colour < 0.06);
    let bright = cover.is_some_and(|c| c.luma > 0.62);
    let dark_cover = cover.is_some_and(|c| c.luma < 0.22);
    match look {
        Look::Neon | Look::Chrome | Look::Gothic => Dark,
        Look::Street => {
            if energy > 0.62 && !dark_cover && !grey {
                Loud
            } else {
                Dark
            }
        }
        Look::Zine | Look::Swiss | Look::Editorial => Light,
        Look::Dream | Look::Film => {
            if bright && !grey {
                Light
            } else {
                Soft
            }
        }
        Look::Poster | Look::Cover | Look::Retro => {
            if grey {
                if bright {
                    Light
                } else {
                    Dark
                }
            } else if dark_cover && energy < 0.55 {
                Dark
            } else {
                Loud
            }
        }
    }
}

/// The scheme for a film of `look` with `cover`.
pub fn scheme_for(look: Look, energy: f32, cover: Option<CoverColour>, rng: &mut Rng) -> Scheme {
    let family = family_for(look, energy, cover);
    let candidates: Vec<&Designed> = SCHEMES.iter().filter(|s| s.family == family).collect();
    let pick = match cover {
        // A cover with colour: the scheme whose hue is nearest, the colourless one for grey.
        Some(c) => {
            let grey = c.colour < 0.06;
            let mut scored: Vec<(f32, &Designed)> = candidates
                .iter()
                .map(|s| {
                    let score = match (s.hue, grey) {
                        (None, true) => 0.0,
                        (None, false) => 80.0,
                        (Some(_), true) => 120.0,
                        (Some(h), false) => hue_gap(h, c.hue),
                    };
                    (score, *s)
                })
                .collect();
            scored.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Near ties go either way, so two covers of one colour don't always look alike.
            let near: Vec<&Designed> = scored
                .iter()
                .take_while(|(s, _)| *s <= scored[0].0 + 12.0)
                .map(|(_, d)| *d)
                .collect();
            near[rng.below(near.len())]
        }
        None => candidates[rng.below(candidates.len())],
    };
    Scheme {
        bg: rgb(pick.bg),
        ink: rgb(pick.ink),
        accent: rgb(pick.accent),
        accent2: rgb(pick.accent2),
    }
}

/// The type a family of music is set in.
pub fn typo_of(genre: Genre, rng: &mut Rng) -> Typo {
    let faces = genre.typo();
    let mut pick = |from: &[Face]| from[rng.below(from.len())];
    Typo {
        big: pick(faces.big),
        key: pick(faces.key),
        small: pick(faces.small),
        flair: faces.flair,
        glow: matches!(genre, Genre::Club | Genre::Synthwave | Genre::Dream | Genre::Bass),
    }
}

/// The type for a look.
pub fn typo_for(look: Look, mood: Mood, rng: &mut Rng) -> Typo {
    let pick = |rng: &mut Rng, faces: &[Face]| faces[rng.below(faces.len())];
    let hard = matches!(mood, Mood::Grim | Mood::Hype);
    // Heavy capitals for what is stressed, and for the words between them something that is
    // their opposite: an italic with thick and thin, a typewriter, a plain grotesque.
    let (big, small, flair) = match look {
        Look::Poster | Look::Cover => (pick(rng, &[Face::Anton, Face::Anton, Face::BarlowCondensed]), pick(rng, &[Face::Playfair, Face::Playfair, Face::Inter]), Face::PermanentMarker),
        Look::Street => (pick(rng, &[Face::Anton, Face::BarlowCondensed]), Face::Playfair, Face::Pirata),
        Look::Zine => (pick(rng, &[Face::Anton, Face::BarlowCondensed]), Face::SpecialElite, Face::PermanentMarker),
        Look::Neon => (pick(rng, &[Face::Unbounded, Face::Syne]), Face::SpaceMono, Face::Pacifico),
        Look::Chrome => (Face::Unbounded, Face::SpaceMono, Face::Pacifico),
        Look::Gothic => (Face::Anton, Face::DmSerifItalic, Face::Pirata),
        Look::Dream => (Face::DmSerif, Face::DmSerifItalic, Face::DmSerifItalic),
        Look::Film | Look::Editorial => (pick(rng, &[Face::DmSerif, Face::YoungSerif]), Face::DmSerifItalic, Face::DmSerifItalic),
        Look::Retro => (Face::Poppins, Face::Shrikhand, Face::Shrikhand),
        Look::Swiss => (Face::ArchivoBlack, Face::Inter, Face::SpaceMono),
    };
    let key = match look {
        Look::Gothic => Face::Pirata,
        Look::Street if hard && rng.chance(0.35) => Face::Pirata,
        Look::Retro => Face::Shrikhand,
        _ => big,
    };
    Typo {
        big,
        key,
        small,
        flair,
        glow: matches!(look, Look::Neon | Look::Dream),
    }
}

/// WCAG contrast of two sRGB colours.
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    fn lin(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let l = |c: [f32; 3]| 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    let (x, y) = (l(a), l(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The colours that go on a page's stage: words, the words that matter, and a third.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inks {
    pub ground: [f32; 3],
    pub ink: [f32; 3],
    pub pop: [f32; 3],
    pub pop2: [f32; 3],
    /// For shapes and copies that need not be read: the scheme's colour that stands out most
    /// from the stage, readable or not.
    pub deco: [f32; 3],
}

/// The inks for `ground` from `scheme`: the scheme's own ink when it reads, the accents for
/// the loud words when they read well enough, and never a colour on itself.
pub fn inks(scheme: &Scheme, ground: Swatch) -> Inks {
    let g = scheme.get(ground);
    let others: Vec<[f32; 3]> = Swatch::ALL
        .iter()
        .filter(|&&s| s != ground)
        .map(|&s| scheme.get(s))
        .collect();
    let best = others
        .iter()
        .copied()
        .max_by(|a, b| contrast(*a, g).total_cmp(&contrast(*b, g)))
        .unwrap_or([1.0; 3]);
    let ink = if ground != Swatch::Ink && contrast(scheme.ink, g) >= 4.5 {
        scheme.ink
    } else if ground == Swatch::Ink && contrast(scheme.bg, g) >= 4.5 {
        scheme.bg
    } else {
        best
    };
    let colourful = |c: [f32; 3]| {
        let (_, s, v) = hsv(c);
        s * v
    };
    let mut accents: Vec<[f32; 3]> = others
        .iter()
        .copied()
        .filter(|&c| c != ink && contrast(c, g) >= 2.6)
        .collect();
    accents.sort_by(|a, b| colourful(*b).total_cmp(&colourful(*a)));
    let pop = accents.first().copied().unwrap_or(ink);
    let pop2 = accents.get(1).copied().unwrap_or(ink);
    let apart = |c: [f32; 3]| (0..3).map(|k| (c[k] - g[k]).powi(2)).sum::<f32>().sqrt();
    let deco = others
        .iter()
        .copied()
        .filter(|&c| c != ink && apart(c) > 0.3)
        .max_by(|a, b| (colourful(*a) + apart(*a) * 0.5).total_cmp(&(colourful(*b) + apart(*b) * 0.5)))
        .unwrap_or(pop);
    Inks {
        ground: g,
        ink,
        pop,
        pop2,
        deco,
    }
}

/// The grounds a scheme can put under a page: its stage, and the colours its other colours
/// read on.
fn grounds(scheme: &Scheme) -> Vec<Swatch> {
    Swatch::ALL
        .iter()
        .copied()
        .filter(|&s| {
            let g = scheme.get(s);
            let readable = Swatch::ALL
                .iter()
                .filter(|&&o| o != s && contrast(scheme.get(o), g) >= 4.5)
                .count();
            s == Swatch::Bg || readable >= 1
        })
        .collect()
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The word a page is built on: a word that matters, the longest of them, and never a particle.
fn key_word(words: &[Word]) -> usize {
    let score = |w: &Word| {
        let letters: usize = w.text.chars().filter(|c| c.is_alphanumeric()).map(|c| 1 + tongue::broad(c) as usize).sum();
        let mut s = letters.min(9) as f32;
        if w.emphasis {
            s += 6.0;
        }
        if w.small {
            s -= 8.0;
        }
        if w.aside {
            s -= 10.0;
        }
        if w.tie == Tie::Tail {
            s -= 20.0;
        }
        s
    };
    (0..words.len())
        .max_by(|&a, &b| score(&words[a]).total_cmp(&score(&words[b])).then(b.cmp(&a)))
        .unwrap_or(0)
}

/// Sets the film's scheme, type and pages. `vivid` is how much colour the song wants.
pub fn dress(film: &mut Film, cover: Option<&Cover>, seed: u64, vivid: f32) {
    let mut rng = Rng::new(seed ^ 0xA27_D1EC7);
    let energy = if film.music.energy.is_empty() {
        0.5
    } else {
        film.music.energy.iter().map(|&e| e as f32).sum::<f32>() / film.music.energy.len() as f32 / 255.0
    };
    film.schemes.clear();
    film.worlds.clear();
    film.scheme = match cover.map(super::palette::read).or(film.genre.map(|_| super::palette::CoverColours::NONE)) {
        Some(colours) => {
            log::info!("Dynamic Lyrics: the cover's mark is {:.2?}, beside it {:.2?}, most of it {:.2?} (hue and strength)", colours.accent, colours.second, colours.main);
            let first = super::palette::scheme(film.look, energy, &colours, film.mood, vivid, film.genre, &mut rng);
            film.schemes = super::palette::worlds(&first, &colours, film.mood, vivid, film.genre, &mut rng);
            first
        }
        None => scheme_for(film.look, energy, None, &mut rng),
    };
    if !film.schemes.is_empty() {
        film.worlds = worlds_for(&film.scenes);
    }
    film.typo = match (film.theme, film.genre) {
        // Like the bills of the house, and a note somebody typed for whoever has the next shift.
        (Some(Theme::NightShift), _) => Typo { big: Face::Anton, key: Face::Anton, small: Face::SpecialElite, flair: Face::Shrikhand, glow: true },
        (None, Some(genre)) => typo_of(genre, &mut rng),
        (None, None) => typo_for(film.look, film.mood, &mut rng),
    };
    speak(film, &mut Rng::new(seed ^ 0x5E7_1FACE));
    settle_ties(film);
    plan_pages(film, &mut rng);
}

/// A particle hangs from the word before it and says nothing by itself: it is never loud, and
/// one that begins a line has nothing to hang from.
fn settle_ties(film: &mut Film) {
    for shot in &mut film.shots {
        let all = shot.answers();
        for line in shot.lines() {
            let words = &mut shot.words[line];
            if let Some(first) = words.iter_mut().find(|w| all || !w.aside).filter(|w| w.tie == Tie::Tail) {
                first.tie = Tie::Free;
                first.small = true;
            }
            for w in words.iter_mut().filter(|w| w.tie == Tie::Tail) {
                (w.small, w.emphasis, w.fx) = (true, false, Fx::None);
            }
        }
    }
}

/// The two faces a song in Japanese is set in: one for its words and one for the word a line is
/// built on. Fat ones for loud songs, one cut with a brush among them for rough ones, and for
/// quiet ones the one with thick and thin.
fn japanese(genre: Option<Genre>, look: Look, mood: Mood, rng: &mut Rng) -> (Face, Face) {
    use Face::*;
    use Genre::*;
    let quiet = matches!(look, Look::Dream | Look::Editorial | Look::Film) || matches!(genre, Some(Soul | ArtPop | Dream | Folk | Jazz | Score));
    let rough = mood == Mood::Grim || matches!(genre, Some(Phonk | Trap | Emo | Bass | Punk | Metal | Rock));
    let sets: &[(Face, Face)] = match () {
        _ if quiet => &[(Kaisei, Dela), (Kaisei, Reggae), (Dela, Kaisei)],
        _ if rough => &[(Dela, Reggae), (Reggae, Dela), (Reggae, Kaisei)],
        _ => &[(Dela, Reggae), (Dela, Kaisei), (Reggae, Dela), (Kaisei, Dela), (Dela, DotGothic)],
    };
    sets[rng.below(sets.len())]
}

/// Where the film's faces lack the song's letters, others like them take their places.
fn speak(film: &mut Film, rng: &mut Rng) {
    let words = || film.shots.iter().flat_map(|s| s.words.iter().chain(&s.adlibs));
    let mut letters: Vec<char> = words().flat_map(|w| w.text.chars()).filter(|c| c.is_alphanumeric() && !c.is_ascii()).collect();
    // By how often they come, not by how many there are: one name in another script is no
    // reason to give up the type.
    let ascii = words().flat_map(|w| w.text.chars()).filter(char::is_ascii_alphanumeric).count();
    if letters.is_empty() || letters.len() * 50 < ascii {
        return;
    }
    letters.sort_unstable();
    letters.dedup();
    let said: String = letters.into_iter().collect();
    let own = (film.tongue == Tongue::Japanese).then(|| japanese(film.genre, film.look, film.mood, rng));
    let typo = &mut film.typo;
    // A character missing here and there is written another way or borrowed.
    if let Some((words, key)) = own.filter(|(a, b)| a.covers(&said).min(b.covers(&said)) > 0.9) {
        (typo.big, typo.small, typo.key, typo.flair) = (words, words, key, key);
    } else {
        let apart = typo.small != typo.big;
        for face in [&mut typo.big, &mut typo.key, &mut typo.small, &mut typo.flair] {
            *face = face.speaking(&said);
        }
        // Small words are still to be another face than the big ones: with thick and thin.
        if apart && typo.small == typo.big {
            typo.small = Face::Playfair.speaking(&said);
        }
    }
    if film.tongue != Tongue::English || typo.big == Face::Han {
        log::info!("Dynamic Lyrics: words in {:?}, set in {:?}, {:?} and {:?}", film.tongue, typo.big, typo.key, typo.small);
    }
}

/// Which colour world each scene plays in: the choruses in one of their own, every time; the
/// verses and the rest taking turns between the others.
fn worlds_for(scenes: &[Scene]) -> Vec<u8> {
    let mut turn = 0u8;
    scenes
        .iter()
        .map(|scene| match scene.role {
            Role::Chorus => 1,
            Role::Intro | Role::Outro => 0,
            _ => {
                let world = if turn.is_multiple_of(2) { 0 } else { 2 };
                turn = turn.wrapping_add(1);
                world
            }
        })
        .collect()
}

/// How quiet the film is overall: slow looks and soft songs keep pages small.
fn soft(film: &Film) -> bool {
    matches!(film.look, Look::Dream | Look::Editorial | Look::Film)
}

/// The word a heavy line turns on: its heaviest, the later one of equals.
fn heaviest_word(words: &[Word], tongue: Tongue) -> usize {
    let mut best = (key_word(words), 0.0f32);
    for (i, w) in words.iter().enumerate().filter(|(_, w)| !w.aside && w.tie != Tie::Tail) {
        let g = lexicon::gravity(tongue.key(&w.text));
        if g <= 0.0 {
            continue;
        }
        let score = g + tongue::length(&w.text).min(10) as f32 * 0.02 + i as f32 * 0.001;
        if score > best.1 {
            best = (i, score);
        }
    }
    best.0
}

fn plan_pages(film: &mut Film, rng: &mut Rng) {
    let scheme = film.scheme;
    let alt_grounds: Vec<Swatch> = grounds(&scheme)
        .into_iter()
        .filter(|&g| g != Swatch::Bg)
        .collect();
    let soft = soft(film);
    let dark = scheme.dark();
    let wide = matches!(film.typo.big, Face::Unbounded | Face::Syne | Face::RubikMono);
    let pictures = film.photos();
    // The ground a chorus flips to: one of the scheme's own colours that words read on.
    let chorus_ground = if alt_grounds.is_empty() || soft {
        Swatch::Bg
    } else {
        alt_grounds[rng.below(alt_grounds.len())]
    };
    let mut kept: HashMap<String, PagePlan> = HashMap::new();
    let mut last_page = Page::Title;
    let mut recent: Vec<Page> = Vec::new();
    let mut last_scene = usize::MAX;
    let mut left = rng.chance(0.5);
    let mut last_portrait = f32::MIN;
    let mut portraits = 0usize;
    let mut since_trans = 0usize;
    let scenes = film.scenes.clone();
    for i in 0..film.shots.len() {
        let shot = &film.shots[i];
        let scene_index = film.scene_at(shot.start + 0.01);
        let scene = &scenes[scene_index];
        let new_scene = scene_index != last_scene;
        last_scene = scene_index;
        let chorus = shot.chorus || scene.role == Role::Chorus;
        let n = shot.words.len();
        let len = (shot.end - shot.start).max(0.2);
        let sung = shot
            .words
            .last()
            .map_or(len, |w| (w.at + w.hold - shot.words[0].at).max(0.2));
        let pace = n as f32 / sung;
        let heavy = shot.heavy;
        let key = if heavy { heaviest_word(&shot.words, film.tongue) } else { key_word(&shot.words) } as u8;
        let mut plan = PagePlan {
            key,
            ..PagePlan::default()
        };
        let text = normalize(&shot.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "));
        plan.page = match shot.layout {
            Layout::Title => Page::Title,
            Layout::Interlude => Page::Break,
            Layout::Outro => Page::Outro,
            Layout::Subtitle => Page::Quiet,
            Layout::Spell => Page::Spell,
            _ if n == 0 => Page::Break,
            _ => {
                if let Some(again) = kept.get(&text) {
                    // A line that comes back comes back the way it looked.
                    let mut again = *again;
                    again.key = key;
                    again.flash = false;
                    film.shots[i].page = again;
                    last_page = again.page;
                    recent.push(again.page);
                    since_trans += 1;
                    continue;
                }
                if heavy {
                    Page::Heavy
                } else {
                    let portrait = pictures > 0 && (3..=10).contains(&n) && shot.start - last_portrait >= 20.0;
                    choose(
                        Choice {
                            n,
                            pace,
                            energy: shot.energy,
                            chorus,
                            soft,
                            dark,
                            wide,
                            last: last_page,
                            recent: &recent,
                            one_big: shot.words.iter().filter(|w| !w.small).count() <= 2,
                            portrait,
                        },
                        rng,
                    )
                }
            }
        };
        plan.ground = match plan.page {
            Page::Break | Page::Title | Page::Outro | Page::Quiet | Page::Heavy | Page::Portrait => Swatch::Bg,
            _ if chorus => chorus_ground,
            // A line set as a centrepiece gets a stage of its own colour.
            Page::Extrude | Page::Ring | Page::Spell if !soft && !alt_grounds.is_empty() => {
                alt_grounds[(i + key as usize) % alt_grounds.len()]
            }
            _ => Swatch::Bg,
        };
        // Loud runs strobe the stage between the scheme's colours, a word at a time.
        plan.strobe = plan.page == Page::Punch && chorus && shot.energy > 0.7 && !soft && alt_grounds.len() >= 2;
        // A chorus arrives with a flash, and so does a hard hit after a quiet stretch.
        plan.flash = !soft && new_scene && chorus && matches!(scene.role, Role::Chorus);
        // Posters hang from the left now and then, as a run, never every other page.
        if new_scene {
            left = rng.chance(if wide { 0.15 } else { 0.45 });
        }
        plan.left = left && matches!(plan.page, Page::Stack | Page::Chips | Page::Wall);
        // The camera: how it moves over this page, and whether the page sits at an angle.
        plan.cam = match plan.page {
            Page::Stack | Page::Chips => {
                rng.weighted(&[(Cam::Follow, 1.3), (Cam::Reveal, 1.0), (Cam::Wide, 0.7), (Cam::Drift, 0.9)])
            }
            Page::Column => rng.weighted(&[(Cam::Follow, 1.2), (Cam::Drift, 1.0), (Cam::Wide, 0.5)]),
            Page::Extrude | Page::Wall => rng.weighted(&[(Cam::Follow, 1.0), (Cam::Reveal, 0.9), (Cam::Wide, 0.6)]),
            Page::Quiet => rng.weighted(&[(Cam::Follow, 1.0), (Cam::Drift, 1.0)]),
            Page::Portrait => rng.weighted(&[(Cam::Drift, 1.0), (Cam::Wide, 1.0)]),
            _ => Cam::Follow,
        };
        if matches!(plan.page, Page::Stack | Page::Chips | Page::Column | Page::Wall) && !soft && rng.chance(0.22) {
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            plan.tilt = (side * rng.range(4.0, 9.0)).round() as i8;
        }
        if plan.page == Page::Portrait {
            plan.picture = 1 + (portraits % pictures.max(1)) as u8;
            portraits += 1;
            last_portrait = shot.start;
        }
        // How it comes on: most pages cut, a new section often slides, zooms or wipes in,
        // and now and then a page within one does. A flash or a heavy line is its own entrance.
        let after_title = i > 0 && film.shots[i - 1].page.page == Page::Title;
        let chance = if plan.flash || heavy || i == 0 || after_title {
            0.0
        } else if new_scene {
            0.7
        } else if since_trans >= 3 {
            0.2
        } else {
            0.0
        };
        if rng.chance(chance) {
            plan.trans = if soft {
                rng.weighted(&[(Trans::Zoom, 1.0), (Trans::Iris, 0.8), (Trans::Wipe, 0.6)])
            } else {
                rng.weighted(&[
                    (Trans::Whip, 1.2),
                    (Trans::Zoom, 1.0),
                    (Trans::Wipe, 1.0),
                    (Trans::Iris, 0.6),
                    (Trans::Blinds, 0.7),
                ])
            };
            since_trans = 0;
        } else {
            since_trans += 1;
        }
        if !text.is_empty() && !matches!(plan.page, Page::Title | Page::Break | Page::Outro) {
            kept.insert(text, plan);
        }
        film.shots[i].page = plan;
        last_page = plan.page;
        recent.push(plan.page);
    }
}

struct Choice<'a> {
    n: usize,
    pace: f32,
    energy: f32,
    chorus: bool,
    soft: bool,
    dark: bool,
    wide: bool,
    last: Page,
    /// The pages before this one, oldest first.
    recent: &'a [Page],
    one_big: bool,
    /// Whether an artist's photo may take this page.
    portrait: bool,
}

/// A page for a line, by what the line is like, weighed against the pages just used so a
/// song keeps changing: the same special page never twice running, and less of what has
/// just been seen.
fn choose(c: Choice, rng: &mut Rng) -> Page {
    use Page::*;
    let photo = |w: f32| if c.portrait { w } else { 0.0 };
    let mut options: Vec<(Page, f32)> = if c.soft {
        if c.chorus {
            vec![(Stack, 2.0), (Extrude, 1.0), (Wall, 0.7), (Ring, 0.4), (Portrait, photo(1.2))]
        } else {
            vec![(Stack, 2.0), (Quiet, 1.2), (Column, 0.8), (Chips, 0.4), (Portrait, photo(1.0))]
        }
    } else if c.pace > 3.4 && c.n >= 6 {
        // A fast run: a word at a time, a column, the line stacked whole as it comes.
        vec![
            (Punch, if c.energy > 0.55 { 1.6 } else { 1.0 }),
            (Stack, 1.6),
            (Column, 1.2),
            (Chips, 0.9),
            (Wall, 0.4),
            (Portrait, photo(0.7)),
        ]
    } else if c.n <= 2 && c.one_big {
        vec![
            (Extrude, if c.energy > 0.45 { 2.0 } else { 0.8 }),
            (Stack, 1.0),
            (Punch, 0.8),
            (Ring, if c.chorus { 0.8 } else { 0.3 }),
        ]
    } else if c.chorus {
        vec![
            (Stack, 1.6),
            (Wall, 1.2),
            (Extrude, if c.n <= 7 { 1.2 } else { 0.3 }),
            (Ring, if c.n <= 6 { 0.9 } else { 0.0 }),
            (Chips, 0.9),
            (Punch, 0.6),
            (Portrait, photo(1.0)),
        ]
    } else {
        vec![
            (Stack, 2.0),
            (Chips, 1.1),
            (Column, 1.0),
            (Punch, if c.n >= 4 { 0.9 } else { 0.3 }),
            (Extrude, if c.n <= 7 { 0.8 } else { 0.2 }),
            (Wall, if c.n <= 9 { 0.6 } else { 0.0 }),
            (Quiet, if c.energy < 0.5 { 0.6 } else { 0.15 }),
            (Ring, if c.n <= 6 { 0.3 } else { 0.0 }),
            (Portrait, photo(1.3)),
        ]
    };
    for (page, w) in options.iter_mut() {
        if c.dark && c.wide && *page == Column {
            *w *= 1.5;
        }
        let used = c.recent.iter().rev().take(4).filter(|&&r| r == *page).count() as f32;
        if *page == c.last && *page != Stack {
            *w = 0.0;
        } else {
            *w /= 1.0 + used * if *page == Stack { 0.5 } else { 1.2 };
        }
    }
    options.retain(|(_, w)| *w > 0.0);
    if options.is_empty() {
        return Stack;
    }
    rng.weighted(&options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scheme_reads() {
        for s in SCHEMES {
            let scheme = Scheme {
                bg: rgb(s.bg),
                ink: rgb(s.ink),
                accent: rgb(s.accent),
                accent2: rgb(s.accent2),
            };
            let inks = inks(&scheme, Swatch::Bg);
            assert!(
                contrast(inks.ink, inks.ground) >= 4.5,
                "{:06x} ink on stage reads too faintly",
                s.bg
            );
            assert!(contrast(inks.pop, inks.ground) >= 2.6, "{:06x} accent", s.bg);
            for g in grounds(&scheme) {
                let on = super::inks(&scheme, g);
                assert!(contrast(on.ink, on.ground) >= 4.5, "{:06x} on {g:?}", s.bg);
            }
        }
    }

    #[test]
    fn hue_picks_the_nearest_scheme() {
        let mut rng = Rng::new(1);
        let green = CoverColour {
            hue: 140.0,
            colour: 0.5,
            luma: 0.4,
        };
        let s = scheme_for(Look::Poster, 0.7, Some(green), &mut rng);
        assert_eq!(s.bg, rgb(0x0B7A33));
        let grey = CoverColour {
            hue: 0.0,
            colour: 0.01,
            luma: 0.1,
        };
        let s = scheme_for(Look::Neon, 0.7, Some(grey), &mut rng);
        assert_eq!(s.bg, rgb(0x050505));
    }

    /// Songs in Japanese are set in two faces that go together, not all of them in the same two,
    /// and quiet ones in others than rough ones.
    #[test]
    fn japanese_songs_have_faces_of_their_own() {
        let mut seen = std::collections::HashSet::new();
        for genre in Genre::ALL.into_iter().map(Some).chain([None]) {
            for look in [Look::Poster, Look::Dream, Look::Neon] {
                for seed in 0..12 {
                    let (words, key) = japanese(genre, look, Mood::Hype, &mut Rng::new(seed));
                    assert!(words != key && words.square() && key.square());
                    // Letters of a few dots are for one huge word, not for all of them.
                    assert!(words != Face::DotGothic);
                    seen.insert((words, key));
                }
            }
        }
        assert!(seen.len() >= 6, "{seen:?}");
        let of = |genre| (0..40).map(|seed| japanese(Some(genre), Look::Poster, Mood::Hype, &mut Rng::new(seed)).0).collect::<std::collections::HashSet<_>>();
        assert!(of(Genre::Vocaloid).len() > 1);
        assert!(!of(Genre::Folk).contains(&Face::Reggae) && !of(Genre::Metal).contains(&Face::Kaisei));
    }

    /// The word a line is built on is one that says something.
    #[test]
    fn no_line_is_built_on_a_particle() {
        let word = |text: &str, tie| Word::plain(text, tie, tie == Tie::Tail, 0.0, 0.4);
        let words = [word("空", Tie::Free), word("からこそ", Tie::Tail), word("へ", Tie::Tail)];
        assert_eq!(key_word(&words), 0);
        assert_eq!(heaviest_word(&words, Tongue::Japanese), 0);
    }
}
