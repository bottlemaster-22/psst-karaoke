//! Who plays what: which world each part of the song plays in, and how each line is staged.
//! Decided once for the whole film from what the director wrote, so that a chorus comes back
//! to the same place, a line that returns looks as it did, and nothing is done twice running.

use std::{collections::HashMap, ops::Range};

use super::staging::Staging;
use crate::kinetic::{
    director::{hash, Rng},
    film::*,
    genre::Genre,
    lexicon,
    theme::Theme,
};
use super::{crew::Who, direct::direct, sung::Plan};
use crate::tongue;

/// The places a film can play in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum World {
    /// One flat colour without corners, and big plain shapes in it.
    Studio,
    /// A street at night, wet, windows lit.
    City,
    /// Down a passage of lights.
    Tunnel,
    /// A bare concrete room, sun through the blinds.
    Room,
    /// Standing in still water under a big moon.
    Water,
    /// A concert: lamps, speakers, a wall of light, a crowd.
    Stage,
    /// A wall pasted with paper.
    Wall,
    /// A field of pillars moving with the music.
    Blocks,
    /// A church, arch after arch.
    Nave,
    /// Up among the clouds.
    Sky,
    /// Stacks of old televisions.
    Screens,
    /// A dark warehouse: walls of speakers, lamps through the smoke.
    Rave,
    /// A record lover's room at night.
    Den,
    /// An open road to a low sun.
    Road,
    /// A pizzeria after closing, for songs about its robots: the hall where the parties are,
    /// the show stage, the passage at the back, and the room with the monitors.
    Parlour,
    Showtime,
    Passage,
    Office,
    /// For those who are only a voice: a hall full of sticks of light, a world made of notes, the
    /// set of a music show, and the pads of the very machine that plays the song.
    Arena,
    Roll,
    OnAir,
    Pads,
}

impl World {
    pub const ALL: [World; 22] = [
        World::Studio,
        World::City,
        World::Tunnel,
        World::Room,
        World::Water,
        World::Stage,
        World::Wall,
        World::Blocks,
        World::Nave,
        World::Sky,
        World::Screens,
        World::Rave,
        World::Den,
        World::Road,
        World::Parlour,
        World::Showtime,
        World::Passage,
        World::Office,
        World::Arena,
        World::Roll,
        World::OnAir,
        World::Pads,
    ];

    /// Whether the page's own colour fills it, rather than the dark.
    pub fn flat(self) -> bool {
        matches!(self, World::Studio | World::Wall | World::Sky | World::Road | World::OnAir)
    }

    /// Whether it is a room of the house that keeps its robots: no song plays there but those
    /// that are about it.
    pub fn haunted(self) -> bool {
        matches!(self, World::Parlour | World::Showtime | World::Passage | World::Office)
    }
}

/// A stretch of the song in one world.
#[derive(Clone, Debug)]
pub struct Act {
    pub shots: Range<usize>,
    pub start: f32,
    pub end: f32,
    pub world: World,
    pub role: Role,
    pub energy: f32,
    pub seed: u32,
    /// How it takes over from the act before.
    pub enter: Trans,
}

/// How one shot is played.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub staging: Staging,
    pub seed: u32,
    /// The camera cuts to it rather than flying there.
    pub cut: bool,
    /// The word it is built on, or the way the camera takes where there are none.
    pub key: usize,
    /// It cuts away from the world to a flat ground of its own: which of the song's.
    pub apart: Option<u8>,
    /// Several cameras cover it, cut from one to the next.
    pub covered: bool,
    /// As it ends, one of the band comes at the camera.
    pub pounce: Option<Who>,
    /// Where whoever sings stands: the same number is the same place, 0 none of theirs.
    pub home: u16,
    /// The pictures of a line they sing.
    pub plan: Option<Plan>,
}

#[derive(Clone, Debug, Default)]
pub struct Cast {
    pub acts: Vec<Act>,
    pub parts: Vec<Part>,
}

/// Where each family of music plays: its places, with how well they suit a verse and a chorus.
fn places(genre: Genre) -> &'static [(World, f32, f32)] {
    use World::*;
    match genre {
        Genre::Phonk => &[(City, 1.3, 0.7), (Nave, 1.3, 1.4), (Water, 0.8, 0.8), (Room, 1.0, 0.3), (Tunnel, 0.8, 1.0), (Stage, 0.3, 1.2), (Screens, 0.7, 0.6)],
        Genre::Boombap => &[(City, 1.5, 0.9), (Wall, 1.2, 0.8), (Den, 1.2, 0.5), (Stage, 0.5, 1.4), (Studio, 0.9, 1.2), (Room, 0.8, 0.3)],
        Genre::Trap => &[(City, 1.4, 0.8), (Tunnel, 1.1, 1.3), (Stage, 0.5, 1.5), (Blocks, 0.9, 1.3), (Room, 0.8, 0.3), (Screens, 0.6, 0.6)],
        Genre::Soul => &[(Den, 1.4, 0.7), (City, 1.1, 0.8), (Water, 0.9, 1.0), (Stage, 0.6, 1.2), (Sky, 0.5, 1.0), (Room, 0.7, 0.4)],
        Genre::Emo => &[(Den, 1.3, 0.5), (Stage, 0.6, 1.6), (Wall, 1.2, 1.0), (Screens, 0.9, 0.8), (Room, 1.0, 0.4), (Road, 0.5, 0.8)],
        Genre::Indie => &[(Studio, 1.4, 1.7), (Den, 1.5, 0.9), (Wall, 1.2, 0.9), (Screens, 0.9, 0.9), (Road, 0.6, 0.9)],
        Genre::Bass => &[(Rave, 1.6, 1.8), (Tunnel, 1.4, 1.2), (Blocks, 0.9, 1.1), (City, 0.9, 0.5), (Stage, 0.3, 0.9)],
        Genre::Vocaloid => &[(Studio, 1.4, 1.6), (Blocks, 1.1, 1.5), (Screens, 1.1, 0.8), (City, 1.0, 0.6), (Sky, 0.8, 1.1), (Stage, 0.5, 1.3)],
        Genre::Kpop => &[(Studio, 1.5, 1.6), (Stage, 0.8, 1.6), (Blocks, 1.0, 1.3), (Sky, 0.7, 1.0), (Tunnel, 0.8, 1.0)],
        Genre::Hyperpop => &[(Screens, 1.3, 1.0), (Tunnel, 1.2, 1.4), (Studio, 1.0, 1.3), (Blocks, 1.1, 1.4), (Sky, 0.9, 1.1)],
        Genre::Club => &[(Rave, 1.3, 1.7), (Tunnel, 1.4, 1.5), (Blocks, 1.2, 1.4), (Stage, 0.4, 1.1), (Studio, 0.7, 0.7)],
        Genre::ArtPop => &[(Water, 1.2, 1.3), (Sky, 1.0, 1.4), (Room, 1.0, 0.6), (Studio, 0.9, 1.0), (Den, 0.9, 0.5)],
        Genre::Dream => &[(Water, 1.4, 1.4), (Sky, 1.3, 1.6), (Room, 0.9, 0.4), (Road, 0.7, 0.8)],
        Genre::Disco => &[(Studio, 1.4, 1.5), (Stage, 0.9, 1.5), (Blocks, 1.2, 1.4), (Tunnel, 0.9, 1.1), (Den, 0.6, 0.2)],
        Genre::Punk => &[(Wall, 1.6, 1.1), (Stage, 0.9, 1.6), (Studio, 0.9, 1.1), (City, 0.8, 0.5), (Den, 0.5, 0.2)],
        Genre::Metal => &[(Nave, 1.4, 1.4), (Stage, 0.8, 1.6), (Water, 0.8, 0.8), (Room, 0.9, 0.3), (Tunnel, 0.9, 1.0)],
        Genre::Rock => &[(Road, 1.3, 1.1), (Stage, 1.0, 1.7), (Wall, 1.1, 0.8), (City, 0.9, 0.6), (Studio, 0.5, 0.6)],
        Genre::Synthwave => &[(Road, 1.8, 1.9), (City, 1.2, 0.8), (Tunnel, 1.1, 1.2), (Screens, 0.8, 0.6), (Blocks, 0.6, 0.9)],
        Genre::Folk => &[(Road, 1.5, 1.4), (Den, 1.2, 0.6), (Water, 0.8, 1.0), (Sky, 0.8, 1.2), (Wall, 0.6, 0.4)],
        Genre::Jazz => &[(Den, 1.2, 0.6), (City, 1.3, 0.9), (Stage, 0.8, 1.3), (Room, 0.9, 0.5), (Water, 0.5, 0.7)],
        Genre::Score => &[(Nave, 1.3, 1.5), (Water, 1.1, 1.3), (Sky, 0.9, 1.3), (Room, 1.0, 0.4)],
        Genre::Pop => &[(Studio, 1.6, 1.7), (Sky, 0.9, 1.2), (Stage, 0.7, 1.4), (Blocks, 0.9, 1.2), (Den, 0.8, 0.3)],
        Genre::Latin => &[(Road, 1.2, 1.2), (Studio, 1.3, 1.4), (Stage, 0.8, 1.5), (Wall, 0.9, 0.6), (City, 0.8, 0.5)],
        Genre::Sun => &[(Studio, 1.3, 1.4), (Road, 1.2, 1.1), (Stage, 0.8, 1.4), (Wall, 1.0, 0.7), (Rave, 0.6, 0.8)],
    }
}

/// The worlds that suit a film: for its verses, its choruses, and the parts between.
fn worlds(film: &Film, rng: &mut Rng) -> [World; 5] {
    use World::*;
    if let Some(Theme::NightShift) = film.theme {
        return [Parlour, Showtime, Passage, Office, Office];
    }
    if !film.voices.is_empty() {
        return halls(film, rng);
    }
    let energy = if film.music.energy.is_empty() {
        0.5
    } else {
        film.music.energy.iter().map(|&e| e as f32).sum::<f32>() / film.music.energy.len() as f32 / 255.0
    };
    let bright = film.schemes.iter().chain([&film.scheme]).filter(|s| !s.dark()).count() * 2 > film.schemes.len() + 1;
    let pictures = !film.pictures.is_empty();
    let hard = energy > 0.55;
    // Each world with how well it suits, for a verse and for a chorus: the family's own, or
    // those of the look when nothing says what kind of music it is.
    let mut fit: Vec<(World, f32, f32)> = match film.look {
        _ if film.genre.is_some() => film.genre.map_or(Vec::new(), |g| places(g).to_vec()),
        Look::Gothic => vec![(Nave, 1.6, 1.4), (Water, 0.9, 1.0), (Room, 1.0, 0.3), (Stage, 0.3, 1.2), (City, 0.7, 0.4), (Tunnel, 0.5, 0.8)],
        Look::Neon | Look::Chrome => {
            vec![(City, 1.4, 0.9), (Tunnel, 1.1, 1.4), (Stage, 0.5, 1.3), (Water, 0.8, 0.8), (Blocks, 1.0, 1.4), (Screens, 0.7, 0.6)]
        }
        Look::Dream => vec![(Water, 1.3, 1.3), (Sky, 1.4, 1.6), (Room, 1.0, 0.3), (Studio, 0.6, 0.5), (Tunnel, 0.2, 0.4)],
        Look::Film | Look::Editorial => {
            vec![(Room, 1.5, 0.6), (Water, 1.1, 1.4), (City, 0.8, 0.6), (Wall, 1.0, 0.5), (Sky, 0.6, 1.1), (Studio, 0.4, 0.5)]
        }
        Look::Street => vec![
            (City, 1.6, 0.9),
            (Room, 1.0, 0.3),
            (Stage, 0.6, 1.6),
            (Screens, 0.9, 0.9),
            (Tunnel, 0.8, 1.1),
            (Blocks, 0.7, 1.1),
            (Water, 0.6, 0.7),
        ],
        Look::Zine => vec![(Wall, 1.6, 0.9), (Studio, 0.8, 1.2), (Screens, 0.9, 0.9), (Room, 0.8, 0.3), (Stage, 0.4, 1.0)],
        Look::Swiss => vec![(Wall, 1.2, 0.8), (Studio, 1.4, 1.4), (Blocks, 0.9, 1.2), (Room, 0.6, 0.3)],
        Look::Poster | Look::Cover | Look::Retro => {
            vec![(Studio, 1.7, 1.5), (Wall, 0.9, 0.6), (Blocks, 0.8, 1.3), (Stage, 0.5, 1.1), (Sky, 0.5, 0.8), (Tunnel, 0.5, 0.8)]
        }
    };
    for (world, verse, chorus) in &mut fit {
        let k: f32 = match world {
            // Night worlds want dark colours, flat ones colours that carry a whole wall.
            Studio | Sky if !bright => 0.35,
            Wall if !bright => 0.6,
            City | Nave | Room | Screens | Den if bright => 0.4,
            Stage | Water | Tunnel if bright => 0.6,
            _ => 1.0,
        } * match (*world, film.mood) {
            (Room | Water | City, Mood::Bleak) => 1.5,
            (Stage | Blocks | Studio, Mood::Bleak) => 0.45,
            (Room | City | Nave | Tunnel, Mood::Grim) => 1.3,
            (Sky | Studio, Mood::Grim) => 0.4,
            (Stage | City | Blocks, Mood::Hype) => 1.4,
            (Water | City | Tunnel, Mood::Sensual) => 1.35,
            _ => 1.0,
        };
        // A family's places are its own whatever the colours: those lean it less.
        let k = if film.genre.is_some() { k.powf(0.6) } else { k };
        let k = k * if *world == Screens && !pictures { 0.5 } else { 1.0 };
        *verse *= k * if hard && matches!(world, Sky | Water) { 0.6 } else { 1.0 };
        *chorus *= k * if hard && matches!(world, Room | Wall) { 0.6 } else { 1.0 };
    }
    let mut take = |of: usize, fit: &mut Vec<(World, f32, f32)>| -> World {
        let weights: Vec<(World, f32)> = fit.iter().map(|f| (f.0, if of == 0 { f.1 } else { f.2 }.powf(1.6))).collect();
        let world = rng.weighted(&weights);
        if fit.len() > 1 {
            fit.retain(|f| f.0 != world);
        }
        world
    };
    let chorus = take(1, &mut fit);
    let verse = take(0, &mut fit);
    let other = take(0, &mut fit);
    let last = take(1, &mut fit);
    let third = take(0, &mut fit);
    [verse, chorus, other, last, third]
}

/// Where those play who are only a voice: the choruses in their own hall, the rest among notes
/// and wherever else there is room for them.
fn halls(film: &Film, rng: &mut Rng) -> [World; 5] {
    use World::*;
    let bright = film.schemes.iter().chain([&film.scheme]).filter(|s| !s.dark()).count() * 2 > film.schemes.len() + 1;
    let light = if bright { 1.0 } else { 0.45 };
    let mut fit = match film.mood {
        Mood::Bleak => vec![(Roll, 1.0), (City, 1.1), (Water, 1.3), (Sky, 0.7 * light), (Room, 0.5)],
        Mood::Grim => vec![(Roll, 1.0), (City, 1.3), (Screens, 0.9), (Tunnel, 0.7), (Water, 0.8)],
        _ => vec![(Roll, 1.3), (OnAir, 1.4), (Pads, 1.3), (City, 0.8), (Screens, 0.5), (Sky, 0.6 * light)],
    };
    let mut take = || {
        let world = rng.weighted(&fit);
        fit.retain(|f| f.0 != world);
        world
    };
    let (verse, other, last) = (take(), take(), take());
    // The notes are never far off.
    let seen = [verse, other, last].contains(&Roll);
    [verse, Arena, other, if seen { last } else { Roll }, if seen { Arena } else { last }]
}

/// Plans the whole film.
pub fn cast(film: &Film) -> Cast {
    let seed = hash(&film.track_id) ^ hash(&film.title);
    let mut rng = Rng::new(seed ^ 0x3D);
    let mut cast = Cast::default();
    if film.shots.is_empty() {
        return cast;
    }
    let [verse, chorus, other, last, third] = worlds(film, &mut rng);
    // Some music is cut faster than other.
    let pace = film.genre.map_or(1.0, Genre::pace);
    // The song's parts, short ones run into the one before.
    let mut turn = 0;
    for (i, shot) in film.shots.iter().enumerate() {
        let scene = &film.scenes[film.scene_at(shot.start + 0.01).min(film.scenes.len().saturating_sub(1))];
        let role = scene.role;
        let fresh = match cast.acts.last() {
            None => true,
            Some(act) => {
                let same = (act.role == Role::Chorus) == (role == Role::Chorus);
                let long = shot.start - act.start;
                let most = (25.0 - 10.0 * scene.energy) / pace.sqrt();
                // A new part of the song, or one that has gone on too long in one place.
                let starts = film.scenes.iter().any(|s| s.start > act.start + 0.5 && (s.start - shot.start).abs() < 1.2);
                (!same && long > 5.0) || (starts && long > 11.0) || long > most
            }
        };
        if fresh {
            let world = match role {
                Role::Chorus => chorus,
                Role::Intro => verse,
                Role::Outro => cast.acts.first().map_or(verse, |a| a.world),
                Role::Break | Role::Bridge => last,
                Role::Verse => {
                    turn += 1;
                    [verse, other, third][(turn - 1) % 3]
                }
            };
            // Never the same place twice running, unless the song has nothing between.
            let world = match cast.acts.last() {
                Some(a) if a.world == world => [last, other, third, verse].into_iter().find(|w| *w != world).unwrap_or(world),
                _ => world,
            };
            if let Some(a) = cast.acts.last_mut() {
                a.end = shot.start;
                a.shots.end = i;
            }
            let hard = scene.energy > 0.5;
            // Whoever watches a house over its cameras only ever switches from one to the next.
            let enter = if i == 0 || world.haunted() {
                Trans::Cut
            } else if !film.voices.is_empty() {
                // Nobody is flown through or cut into slices.
                rng.weighted(&[(Trans::Cut, 1.2), (Trans::Whip, if hard { 1.0 } else { 0.3 }), (Trans::Wipe, 0.8), (Trans::Iris, if hard { 0.4 } else { 0.8 })])
            } else if role == Role::Chorus {
                rng.weighted(&[(Trans::Zoom, 1.2), (Trans::Wipe, 0.9), (Trans::Whip, 1.0), (Trans::Blinds, 0.7), (Trans::Cut, 0.8)])
            } else if hard {
                rng.weighted(&[(Trans::Whip, 1.0), (Trans::Cut, 1.0), (Trans::Wipe, 0.8), (Trans::Blinds, 0.8), (Trans::Iris, 0.4)])
            } else {
                rng.weighted(&[(Trans::Iris, 0.9), (Trans::Zoom, 0.7), (Trans::Wipe, 0.7), (Trans::Cut, 0.8)])
            };
            cast.acts.push(Act {
                shots: i..film.shots.len(),
                start: shot.start,
                end: film.duration.max(film.shots[film.shots.len() - 1].end),
                world,
                role,
                energy: scene.energy,
                // A place that comes back is the same place.
                seed: hash(&format!("{world:?}")) as u32 ^ seed as u32,
                enter,
            });
        }
    }
    let mut kept: HashMap<String, Vec<Kept>> = HashMap::new();
    let mut recent: Vec<Staging> = Vec::new();
    let mut act = 0;
    let mut since_cut = 0;
    // Lines since one stood on a ground of its own, and which ground that was; lines covered
    // by several cameras in a row.
    let mut since_apart = 1;
    let mut last_ground = u8::MAX;
    let mut covered_run = 0;
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film);
    let often = match film.mood {
        Mood::Hype => 0.72,
        Mood::Grim => 0.58,
        Mood::Neutral => 0.6,
        Mood::Sensual => 0.45,
        Mood::Bleak => 0.36,
    } * if soft { 0.45 } else { 1.0 } * pace;
    // What has played between lines so far, the last of it last.
    let mut takes: Vec<Staging> = Vec::new();
    // The way through a place that is next, so that none comes back before all have been used.
    let mut way = seed as usize % 12;
    // How often each quiet line has been on.
    let mut quiet: HashMap<String, u32> = HashMap::new();
    for (i, shot) in film.shots.iter().enumerate() {
        while act + 1 < cast.acts.len() && cast.acts[act + 1].shots.start <= i {
            act += 1;
        }
        let world = cast.acts[act].world;
        let lead: Vec<&Word> = shot.lead().map(|w| w.1).collect();
        let text: String = lead.iter().map(|w| lexicon::bare(&w.text)).collect::<Vec<_>>().join(" ");
        let page = shot.page.page;
        let fixed = match page {
            Page::Title => Some(Staging::Title),
            Page::Outro => Some(Staging::Outro),
            Page::Break => Some(take(film, world, shot.end - shot.start, i == cast.acts[act].shots.start, i > 0 && film.shots[i - 1].words.is_empty(), &takes, &mut rng)),
            Page::Spell => Some(Staging::Spell),
            Page::Heavy => Some(Staging::Heavy),
            _ if shot.words.is_empty() => Some(Staging::Vista),
            Page::Portrait if !matches!(world, World::Tunnel | World::Nave) && film.theme.is_none() && film.voices.is_empty() => Some(Staging::Portrait),
            Page::Quiet => Some(Staging::Quiet),
            _ => None,
        };
        let seed = hash(&text) as u32 ^ seed as u32 ^ if text.is_empty() { i as u32 * 7919 } else { 0 };
        // Never the first or the last of a world, so that it is seen to begin and to end in it;
        // and never two running.
        let shots = &cast.acts[act].shots;
        // A song that plays in a house of its own never leaves it.
        let room_apart = i > shots.start && i + 1 < shots.end && since_apart >= 1 && film.theme.is_none();
        let len = shot.end - shot.start;
        let mut apart = None;
        // A quiet line sung again and again is not the same picture again and again: another
        // place in it each time, and every third time something else altogether.
        let (fixed, seed) = match fixed {
            Some(Staging::Quiet) if !text.is_empty() => {
                let had = quiet.entry(text.clone()).or_default();
                *had += 1;
                let turn = *had - 1;
                // Nor is one small line after another, but in a song that is all like that.
                let run = recent.iter().rev().take_while(|s| **s == Staging::Quiet).count();
                let most = if soft { 3 } else if film.mood == Mood::Bleak { 2 } else { 1 };
                (if turn % 3 == 2 || run >= most { None } else { fixed }, seed ^ turn.wrapping_mul(0x9E37_79B9))
            }
            _ => (fixed, seed),
        };
        let (staging, seed) = match fixed {
            Some(s) if s.wordless() => {
                if s.apart() {
                    apart = Some(ground(&mut rng, last_ground));
                }
                if !matches!(s, Staging::Title | Staging::Outro) {
                    takes.push(s);
                }
                (s, seed)
            }
            Some(s) => {
                // The blow in the dark, or on a wall of colour.
                if s == Staging::Heavy && room_apart && rng.chance(if soft { 0.2 } else if film.mood == Mood::Bleak { 0.35 } else { 0.55 }) {
                    apart = Some(ground(&mut rng, last_ground));
                }
                (s, seed)
            }
            None => {
                // A line that comes back looks the way it did, unless that was only just on or
                // there is no room for it here: a hook sung over and over has a few looks to
                // go round.
                let had = kept.entry(text).or_default();
                let near = &recent[recent.len().saturating_sub(2)..];
                let fits = |k: &Kept| if k.apart.is_some() { room_apart } else { room(world, k.staging) > 0.0 };
                // Now and then it gets another look all the same.
                let anew = had.len() < 4 && rng.chance(0.35);
                let again = had.iter_mut().filter(|k| fits(k) && !near.contains(&k.staging)).min_by_key(|k| k.uses / 2);
                match again {
                    Some(k) if k.uses < 3 && !anew => {
                        k.uses += 1;
                        apart = k.apart;
                        (k.staging, k.seed)
                    }
                    _ => {
                        let away = room_apart && len > 0.7 && rng.chance((often * (0.45 + shot.energy) * if since_apart < 2 { 0.55 } else { 1.0 }).min(0.72));
                        let s = if away {
                            apart = Some(ground(&mut rng, last_ground));
                            choose_apart(film, shot, &lead, &recent, &mut rng)
                        } else {
                            choose(film, shot, &lead, world, &recent, &mut rng)
                        };
                        let seed = seed ^ (had.len() as u32).wrapping_mul(0x9E37);
                        if had.len() < 4 {
                            had.push(Kept { staging: s, seed, apart, uses: 1 });
                        }
                        (s, seed)
                    }
                }
            }
        };
        recent.push(staging);
        if recent.len() > 5 {
            recent.remove(0);
        }
        if let Some(g) = apart {
            last_ground = g;
        }
        // Mostly the camera travels; a loud line now and then is cut to.
        let first = cast.acts[act].shots.start == i;
        let after = since_apart == 0;
        // Between takes it is always a cut.
        let on = i > 0 && staging.wordless() && film.shots[i - 1].words.is_empty();
        let cut = first || on || apart.is_some() || after || (since_cut >= 2 && rng.chance(0.14 + 0.3 * shot.energy)) || staging == Staging::Heavy && rng.chance(0.5);
        since_cut = if cut { 0 } else { since_cut + 1 };
        since_apart = if apart.is_some() { 0 } else { since_apart + 1 };
        // Loud lines are cut like a video is, but not one after the other all along.
        let want = ((shot.energy - 0.28) * 1.4 * pace).clamp(0.0, 0.85) * if soft { 0.25 } else { 1.0 } * [1.0, 0.7, 0.25][covered_run.min(2)];
        let covered = len > 1.2 && rng.chance(want);
        covered_run = if covered { covered_run + 1 } else { 0 };
        cast.parts.push(Part {
            staging,
            seed,
            cut,
            key: if matches!(staging, Staging::Vista | Staging::Solo) {
                way += 1;
                way
            } else {
                shot.page.key as usize
            },
            apart,
            covered,
            pounce: None,
            home: 0,
            plan: None,
        });
    }
    if film.theme.is_some() {
        pounces(&mut cast, film);
    } else if !film.voices.is_empty() {
        direct(&mut cast, film);
    }
    cast
}

/// Nobody sings, the camera looks round, all is quiet: just before the voice is back one of
/// the band is right at the lens. That is only good if it is rare.
fn pounces(cast: &mut Cast, film: &Film) {
    let mut last = 0.0;
    let mut quiet: Option<f32> = None;
    for i in 0..cast.parts.len().saturating_sub(1) {
        let shot = &film.shots[i];
        if !matches!(cast.parts[i].staging, Staging::Vista | Staging::Break) {
            quiet = None;
            continue;
        }
        let from = *quiet.get_or_insert(shot.start);
        let back = !film.shots[i + 1].words.is_empty();
        if back && shot.end - from > 3.2 && shot.end - shot.start > 0.9 && shot.end - last > 40.0 {
            last = shot.end;
            let p = &mut cast.parts[i];
            p.pounce = Some(Who::ALL[p.seed as usize % 4]);
            if p.staging == Staging::Break {
                // No words in its way.
                (p.staging, p.key) = (Staging::Vista, i);
            }
            cast.parts[i + 1].cut = true;
        }
    }
}

/// What a take without words shows: the place itself, or something cut to, never the same
/// twice running. `first`: a world begins with it, so the world is what is seen; `on`: it
/// follows another take rather than a line.
fn take(film: &Film, world: World, len: f32, first: bool, on: bool, before: &[Staging], rng: &mut Rng) -> Staging {
    use Staging::*;
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film) || film.mood == Mood::Bleak;
    if !film.voices.is_empty() {
        // Whoever sings dances it, now and then with something else between, and never for long:
        // nobody looks away from a dance.
        let run = before.iter().rev().take_while(|s| **s == Solo).count();
        let other = if on && run > 0 { [0.0, 0.5, 1.6][run.min(2)] } else { 0.0 } * if len > 2.6 { 0.15 } else { 1.0 };
        let mut fit = vec![(Solo, 2.0), (Break, if len > 1.4 && !title_near(before) { 0.5 * other } else { 0.0 })];
        if !first {
            fit.extend([(Faces, if film.photos() == 0 { 0.0 } else { 0.5 * other }), (Rings, if soft { 0.0 } else { 0.5 * other }), (Banner, if soft { 0.1 } else { 0.7 } * other)]);
        }
        return rng.weighted(&fit);
    }
    let mut fit = vec![
        // A bare wall or room holds the eye for less long.
        (Vista, if matches!(world, World::Room | World::Studio) { 1.0 } else { 1.7 } * if on { 1.0 } else { 1.5 }),
        (Break, if len > 2.4 && !title_near(before) { 0.45 } else { 0.0 }),
    ];
    if !first && film.theme.is_none() {
        fit.extend([
            (Faces, if film.photos() == 0 { 0.5 } else { 1.5 }),
            (Record, if len > 1.5 { 0.9 } else { 0.0 }),
            (Rings, if soft { 0.0 } else { 1.0 }),
            (Banner, if soft { 0.15 } else { 0.9 }),
        ]);
    }
    for (s, w) in &mut fit {
        for (back, r) in before.iter().rev().enumerate() {
            if r == s {
                *w *= if *s == Vista { [0.12, 0.8, 1.0, 1.0, 1.0] } else { [0.0, 0.1, 0.3, 0.6, 0.8] }[back.min(4)];
            }
        }
    }
    rng.weighted(&fit)
}

/// Whether the song's name has only just been on.
fn title_near(before: &[Staging]) -> bool {
    before.len() < 4 || before[before.len() - 4..].contains(&Staging::Break)
}

/// How a line was played, for when it comes back.
struct Kept {
    staging: Staging,
    seed: u32,
    apart: Option<u8>,
    uses: u32,
}

/// Which of the song's flat grounds: its own colour first, and not the one just used.
fn ground(rng: &mut Rng, last: u8) -> u8 {
    let own: Vec<(u8, f32)> = [(0u8, 1.0f32), (1, 0.75), (2, 0.8)].into_iter().filter(|g| g.0 != last).collect();
    rng.weighted(&own)
}

/// The staging for a new line that stands on a ground of its own.
fn choose_apart(film: &Film, shot: &Shot, lead: &[&Word], recent: &[Staging], rng: &mut Rng) -> Staging {
    use Staging::*;
    let n = lead.len();
    let len = (shot.end - shot.start).max(0.3);
    let letters: usize = lead.iter().map(|w| tongue::length(&w.text) + 1).sum();
    let strong = lead.iter().filter(|w| !w.small).count();
    // Said over and over, or short enough to be.
    let bare: Vec<String> = lead.iter().map(|w| lexicon::bare(&w.text)).collect();
    let chant = (1..bare.len()).any(|i| bare[i] == bare[i - 1] || (i >= 3 && bare[i] == bare[i - 2] && bare[i - 1] == bare[i - 3]));
    // How far apart its words are sung.
    let step = len / n.max(1) as f32;
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film);
    let mut fit: Vec<(Staging, f32)> = vec![(Poster, 1.0)];
    // The camera goes where whoever sings cannot.
    let alone = if film.voices.is_empty() { 1.0 } else { 0.35 };
    let mut add = |s: Staging, w: f32| fit.push((s, w));
    if (2..=14).contains(&n) && len > 1.0 {
        add(Burst, if soft { 0.3 } else if (0.24..1.1).contains(&step) { 1.7 } else { 0.7 });
    }
    if n >= 1 && letters <= 26 && !soft {
        add(Tiles, if chant { 3.5 } else if letters <= 15 { 1.5 } else { 0.7 });
    }
    if n >= 3 && len > 1.7 {
        add(Dive, if soft { 0.9 } else { 1.5 } * alone);
        add(Stairs, if n <= 10 { 0.7 } else { 0.0 });
        add(Tower, if n <= 10 { 0.5 } else { 0.0 });
        add(Align, 0.5);
    }
    if strong >= 1 && n <= 9 {
        add(Echo, if strong <= 2 { 1.1 } else { 0.6 });
    }
    if (4..=12).contains(&n) && len > 1.8 && letters < 60 {
        add(Ring, 0.45);
        add(Cube, 0.5);
    }
    for (s, w) in &mut fit {
        for (back, r) in recent.iter().rev().enumerate() {
            if r == s {
                *w *= [0.0, 0.15, 0.35, 0.6, 0.8][back.min(4)];
            }
        }
    }
    if fit.iter().all(|(_, w)| *w <= 0.0) {
        return Poster;
    }
    rng.weighted(&fit)
}

/// What a place has no room for, and what it is made for.
pub fn room(world: World, staging: Staging) -> f32 {
    use Staging::*;
    match (world, staging) {
        (World::Sky, Floor | Track | Cube) => 0.0,
        (World::Wall, Poster | Echo) => 1.5,
        (World::Wall, Track) => 1.4,
        (World::Wall, _) => 0.0,
        // They need a ground of their own.
        (_, Burst | Tiles | Dive) => 0.0,
        (World::Tunnel, Queue | Corridor) => 2.2,
        (World::Tunnel, Stairs | Tower | Track | Ring | Cube) => 0.0,
        (World::Nave, Queue) => 1.5,
        (World::Nave, Track | Stairs) => 0.0,
        (World::Nave, Ring | Cube) => 0.6,
        (World::City | World::Tunnel, Floor) => 0.35,
        (World::City, Track | Corridor) => 1.4,
        (World::City, Cube | Tower) => 1.1,
        (World::Room, Floor | Poster | Align) => 1.3,
        (World::Room, Queue | Corridor | Track | Stairs) => 0.0,
        (World::Room, Ring | Cube | Tower) => 0.6,
        (World::Water, Floor | Cube) => 0.0,
        (World::Stage | World::Showtime | World::Arena, Queue | Corridor | Track | Stairs | Floor) => 0.0,
        // The notes lie there, and stand at its sides.
        (World::Roll | World::Pads, Floor | Track | Corridor) => 0.0,
        (World::OnAir, Queue | Corridor | Track | Stairs) => 0.0,
        (World::Screens | World::Office, Queue | Corridor | Stairs | Track) => 0.0,
        // Nothing as large as a wall between the reader and who is there.
        (World::Parlour | World::Showtime | World::Passage | World::Office, Track | Ring | Cube | Stairs) => 0.0,
        // A tower asks for a high ceiling, and stands before whoever is there.
        (World::Passage, Tower) => 0.15,
        (World::Parlour | World::Showtime | World::Office, Tower) => 0.45,
        (World::Passage, Queue | Corridor) => 1.8,
        (World::Passage, Floor) => 0.5,
        (World::Blocks, Floor | Track) => 0.0,
        _ => 1.0,
    }
}

/// The staging for a line that is new.
fn choose(film: &Film, shot: &Shot, lead: &[&Word], world: World, recent: &[Staging], rng: &mut Rng) -> Staging {
    use Staging::*;
    let n = lead.len();
    let len = (shot.end - shot.start).max(0.3);
    let pace = n as f32 / len;
    let loud = shot.energy;
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film);
    let letters: usize = lead.iter().map(|w| tongue::length(&w.text)).sum();
    let strong = lead.iter().filter(|w| !w.small).count();
    let mut fit: Vec<(Staging, f32)> = vec![(Poster, 1.0)];
    let alone = if film.voices.is_empty() { 1.0 } else { 0.35 };
    let mut add = |s: Staging, w: f32| fit.push((s, w));
    if n >= 3 {
        add(Align, if len > 1.6 { 0.9 } else { 0.0 });
        add(Floor, 0.8 * alone);
        add(Stairs, if len > 1.8 && n <= 12 { 0.9 } else { 0.0 });
        add(Tower, if n <= 12 { 0.7 } else { 0.0 });
    }
    if (2..=12).contains(&n) && len > 1.1 {
        add(Queue, if pace < 3.6 { 0.7 + 0.5 * loud } else { 0.3 } * alone);
    }
    if (4..=14).contains(&n) && len > 1.8 {
        add(Track, 0.9 * alone);
        add(Corridor, 0.7 * alone);
        add(Ring, if letters < 60 { 0.75 } else { 0.0 });
        add(Cube, 0.8);
    }
    if strong >= 1 && n <= 9 {
        add(Echo, if strong <= 2 { 1.3 } else { 0.7 });
    }
    if n <= 7 && loud < 0.4 {
        add(Quiet, if soft { 1.2 } else { 0.6 });
    }
    for (s, w) in &mut fit {
        *w *= room(world, *s);
        // Not what was just done.
        for (back, r) in recent.iter().rev().enumerate() {
            if r == s {
                *w *= [0.0, 0.12, 0.35, 0.6, 0.8][back.min(4)];
            }
        }
    }
    if fit.iter().all(|(_, w)| *w <= 0.0) {
        return Poster;
    }
    rng.weighted(&fit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_keep_to_places_of_their_own() {
        let of = |g: Genre| -> Vec<World> { places(g).iter().map(|p| p.0).collect() };
        for g in Genre::ALL {
            let own = of(g);
            assert!(own.len() >= 4, "{g:?} has {} places", own.len());
            assert!((1..own.len()).all(|i| !own[..i].contains(&own[i])), "{g:?} has a place twice");
            assert!(places(g).iter().all(|p| p.1 > 0.0 && p.2 > 0.0));
        }
        // Music that has nothing in common is never in the same place.
        for (a, b) in [
            (Genre::Indie, Genre::Bass),
            (Genre::Folk, Genre::Club),
            (Genre::Dream, Genre::Punk),
            (Genre::Indie, Genre::Metal),
            (Genre::Folk, Genre::Hyperpop),
        ] {
            let both: Vec<World> = of(a).into_iter().filter(|w| of(b).contains(w)).filter(|w| *w != World::Sky).collect();
            assert!(both.is_empty(), "{a:?} and {b:?} share {both:?}");
        }
    }

    #[test]
    fn every_shot_has_a_part_and_acts_cover_the_song() {
        let film = crate::kinetic::show::tests::film();
        let cast = cast(&film);
        assert_eq!(cast.parts.len(), film.shots.len());
        assert_eq!(cast.acts[0].shots.start, 0);
        for w in cast.acts.windows(2) {
            assert_eq!(w[0].shots.end, w[1].shots.start);
            assert_ne!(w[0].world, w[1].world, "the same place twice running");
        }
        assert_eq!(cast.acts.last().unwrap().shots.end, film.shots.len());
        // A line that cuts away has its world round it on both sides.
        for act in &cast.acts {
            for i in act.shots.clone() {
                if cast.parts[i].apart.is_some() && !cast.parts[i].staging.wordless() {
                    assert!(i > act.shots.start && i + 1 < act.shots.end, "line {i} is at the edge of its act");
                    assert!(cast.parts[i - 1].apart.is_none() && cast.parts[i].cut && cast.parts[i + 1].cut);
                } else {
                    assert_eq!(cast.parts[i].staging.apart(), cast.parts[i].apart.is_some(), "line {i} needs a ground of its own");
                }
            }
        }
        // Where nobody sings one thing follows another, and a world is seen as it begins.
        let mut long = film.clone();
        for s in long.shots.iter_mut().skip(3).take(12) {
            s.words.clear();
            s.page.page = Page::Break;
        }
        let takes = super::cast(&long);
        for i in 4..15 {
            let (was, is) = (&takes.parts[i - 1], &takes.parts[i]);
            assert!(is.staging.wordless() && is.cut);
            assert!(was.staging != is.staging || is.staging == Staging::Vista && was.key != is.key, "take {i} is the one before again: {:?}", is.staging);
            assert_eq!(is.staging.apart(), is.apart.is_some());
        }
        assert!(takes.acts.iter().all(|a| takes.parts[a.shots.start].apart.is_none()));
        // A song about the house stays in it.
        let mut night = film.clone();
        night.theme = Some(Theme::NightShift);
        let shift = super::cast(&night);
        assert!(shift.acts.iter().all(|a| a.world.haunted()) && shift.parts.iter().all(|p| p.apart.is_none()));
        assert!(cast.acts.iter().all(|a| !a.world.haunted()));
        // The same film is always played the same way.
        let again = super::cast(&film);
        assert!(cast.parts.iter().zip(&again.parts).all(|(a, b)| a.staging == b.staging && a.seed == b.seed));
    }
}
