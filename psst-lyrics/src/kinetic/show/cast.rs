//! Who plays what: which world each part of the song plays in, and how each line is staged.
//! Decided once for the whole film from what the director wrote, so that a chorus comes back
//! to the same place, a line that returns looks as it did, and nothing is done twice running.

use std::{collections::HashMap, ops::Range};

use super::staging::Staging;
use crate::kinetic::{
    director::{hash, Rng},
    film::*,
    lexicon,
};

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
}

impl World {
    pub const ALL: [World; 11] = [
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
    ];

    /// Whether the page's own colour fills it, rather than the dark.
    pub fn flat(self) -> bool {
        matches!(self, World::Studio | World::Wall | World::Sky)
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
    /// The word it is built on.
    pub key: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Cast {
    pub acts: Vec<Act>,
    pub parts: Vec<Part>,
}

/// The worlds that suit a film: for its verses, its choruses, and the parts between.
fn worlds(film: &Film, rng: &mut Rng) -> [World; 5] {
    use World::*;
    let energy = if film.music.energy.is_empty() {
        0.5
    } else {
        film.music.energy.iter().map(|&e| e as f32).sum::<f32>() / film.music.energy.len() as f32 / 255.0
    };
    let bright = film.schemes.iter().chain([&film.scheme]).filter(|s| !s.dark()).count() * 2 > film.schemes.len() + 1;
    let pictures = !film.pictures.is_empty();
    let hard = energy > 0.55;
    // Each world with how well it suits, for a verse and for a chorus.
    let mut fit: Vec<(World, f32, f32)> = match film.look {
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
        let k = match world {
            // Night worlds want dark colours, flat ones colours that carry a whole wall.
            Studio | Sky if !bright => 0.35,
            Wall if !bright => 0.6,
            City | Nave | Room | Screens if bright => 0.4,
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
        } * if *world == Screens && !pictures { 0.5 } else { 1.0 };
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

/// Plans the whole film.
pub fn cast(film: &Film) -> Cast {
    let seed = hash(&film.track_id) ^ hash(&film.title);
    let mut rng = Rng::new(seed ^ 0x3D);
    let mut cast = Cast::default();
    if film.shots.is_empty() {
        return cast;
    }
    let [verse, chorus, other, last, third] = worlds(film, &mut rng);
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
                let most = 25.0 - 10.0 * scene.energy;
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
            let enter = if i == 0 {
                Trans::Cut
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
    let mut kept: HashMap<String, Vec<(Staging, u32, u32)>> = HashMap::new();
    let mut recent: Vec<Staging> = Vec::new();
    let mut act = 0;
    let mut since_cut = 0;
    for (i, shot) in film.shots.iter().enumerate() {
        while act + 1 < cast.acts.len() && cast.acts[act + 1].shots.start <= i {
            act += 1;
        }
        let world = cast.acts[act].world;
        let lead: Vec<&Word> = shot.words.iter().filter(|w| !w.aside).collect();
        let text: String = lead.iter().map(|w| lexicon::bare(&w.text)).collect::<Vec<_>>().join(" ");
        let page = shot.page.page;
        let fixed = match page {
            Page::Title => Some(Staging::Title),
            Page::Outro => Some(Staging::Outro),
            Page::Break => Some(Staging::Break),
            Page::Spell => Some(Staging::Spell),
            Page::Heavy => Some(Staging::Heavy),
            _ if shot.words.is_empty() => Some(Staging::Break),
            Page::Portrait if !matches!(world, World::Tunnel | World::Nave) => Some(Staging::Portrait),
            Page::Quiet => Some(Staging::Quiet),
            _ => None,
        };
        let seed = hash(&text) as u32 ^ seed as u32 ^ if text.is_empty() { i as u32 * 7919 } else { 0 };
        let (staging, seed) = match fixed {
            Some(s) => (s, seed),
            None => {
                // A line that comes back looks the way it did, unless that was only just on or
                // there is no room for it here: a hook sung over and over has a few looks to
                // go round.
                let had = kept.entry(text).or_default();
                let near = &recent[recent.len().saturating_sub(2)..];
                let again = had.iter_mut().filter(|(s, _, _)| room(world, *s) > 0.0 && !near.contains(s)).min_by_key(|(_, _, uses)| *uses / 2);
                match again {
                    Some((s, seed, uses)) if *uses < 3 => {
                        *uses += 1;
                        (*s, *seed)
                    }
                    _ => {
                        let s = choose(film, shot, &lead, world, &recent, &mut rng);
                        let seed = seed ^ (had.len() as u32).wrapping_mul(0x9E37);
                        if had.len() < 4 {
                            had.push((s, seed, 1));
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
        // Mostly the camera travels; a loud line now and then is cut to.
        let first = cast.acts[act].shots.start == i;
        let cut = first || (since_cut >= 2 && rng.chance(0.14 + 0.3 * shot.energy)) || staging == Staging::Heavy && rng.chance(0.5);
        since_cut = if cut { 0 } else { since_cut + 1 };
        cast.parts.push(Part {
            staging,
            seed,
            cut,
            key: shot.page.key as usize,
        });
    }
    cast
}

/// What a place has no room for, and what it is made for.
pub fn room(world: World, staging: Staging) -> f32 {
    use Staging::*;
    match (world, staging) {
        (World::Sky, Floor | Track | Cube) => 0.0,
        (World::Wall, Poster | Echo) => 1.5,
        (World::Wall, Track) => 1.4,
        (World::Wall, _) => 0.0,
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
        (World::Stage, Queue | Corridor | Track | Stairs | Floor) => 0.0,
        (World::Screens, Queue | Corridor | Stairs | Track) => 0.0,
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
    let letters: usize = lead.iter().map(|w| w.text.chars().count()).sum();
    let strong = lead.iter().filter(|w| !lexicon::is_stopword(&w.text)).count();
    let mut fit: Vec<(Staging, f32)> = vec![(Poster, 1.0)];
    let mut add = |s: Staging, w: f32| fit.push((s, w));
    if n >= 3 {
        add(Align, if len > 1.6 { 0.9 } else { 0.0 });
        add(Floor, 0.8);
        add(Stairs, if len > 1.8 && n <= 12 { 0.9 } else { 0.0 });
        add(Tower, if n <= 12 { 0.7 } else { 0.0 });
    }
    if (2..=12).contains(&n) && len > 1.1 {
        add(Queue, if pace < 3.6 { 0.7 + 0.5 * loud } else { 0.3 });
    }
    if (4..=14).contains(&n) && len > 1.8 {
        add(Track, 0.9);
        add(Corridor, 0.7);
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
        // The same film is always played the same way.
        let again = super::cast(&film);
        assert!(cast.parts.iter().zip(&again.parts).all(|(a, b)| a.staging == b.staging && a.seed == b.seed));
    }
}
