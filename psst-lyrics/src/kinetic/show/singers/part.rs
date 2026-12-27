//! What the singers do in a film: whose each line is, how it shares the picture with them, what
//! they dance to which beats, and the face that goes with it.

use super::{
    dance::{Drive, DANCES},
    place::{side, Set, Share},
    shape, sing, Face, Who,
};
use crate::{
    kinetic::{
        film::{Film, Mood, Role, Shot},
        music::{Music, Source},
        show::{
            motion::{lerp, rand, smooth},
            staging::Staging,
        },
    },
};

/// How often a line stands before its singer rather than beside them.
const BEHIND: f32 = 0.3;
/// How wide a window has to be for both of them and the words between.
const BOTH: f32 = 1.35;

/// Whose line `i` is, the one that stands first first: where two sing they take turns, two lines
/// each, and have the chorus together.
pub fn sung_by(film: &Film, i: usize, role: Role) -> Vec<Who> {
    let [a, b] = film.voices[..] else { return film.voices.first().copied().into_iter().collect() };
    if role == Role::Chorus || film.shots[i].words.is_empty() {
        return vec![a, b];
    }
    let scene = film.scene_at(film.shots[i].start + 0.01);
    let from = film.scenes.get(scene).map_or(0.0, |s| s.start - 0.01);
    let line = film.shots[..i].iter().rev().take_while(|s| s.start >= from).filter(|s| !s.words.is_empty()).count();
    let turn = scene + line / 2 + usize::from(film.shots[i].answers());
    vec![if turn.is_multiple_of(2) { a } else { b }]
}

/// How line `i` shares the picture with whoever sings it; not at all when it is nobody's.
/// `barred` is whether the picture has bars above and below.
pub fn share(film: &Film, i: usize, staging: Staging, role: Role, seed: u32, aspect: f32, barred: bool) -> Option<Share> {
    use Staging::*;
    let mut who = sung_by(film, i, role);
    let shot = &film.shots[i];
    if staging.wordless() && !matches!(staging, Title | Break | Outro) {
        return None;
    }
    if aspect < BOTH && who.len() > 1 {
        // One of them at a time where there is no room for both.
        who = vec![who[(rand(seed, 61) * 2.0) as usize % 2]];
    }
    let flat = matches!(staging, Poster | Align | Quiet | Heavy | Echo | Title | Break | Outro | Burst);
    let most = if staging.wordless() { 1.0 } else if who.len() > 1 { 0.62 } else if shot.heavy { 0.5 } else { BEHIND };
    let set = if flat && rand(seed, 63) < most { Set::Behind } else { Set::Beside };
    let share = Share::new(set, &who, aspect, side(crate::kinetic::director::hash(&film.track_id) as u32, i))?;
    Some(if barred { share.barred() } else { share })
}

/// What is danced to each eight beats of a song.
#[derive(Clone, Debug, Default)]
pub struct Steps {
    all: Vec<(u8, bool)>,
    /// How many beats of the music lie before the first of the eight.
    from: f32,
    /// How many beats of the dance one of the music is, and how many of those there are a second.
    rate: f32,
    pace: f32,
    /// How much of what a dance has in it the song wants, at its quietest and its loudest.
    much: [f32; 2],
    heard: bool,
}

/// How many beats a second somebody sways when no beat has been heard yet.
const SWAY: f32 = 0.9;

impl Steps {
    /// Picks the dances for a film with this beat. `ahead` is how far the music runs before the words.
    pub fn of(film: &Film, music: &Music, ahead: f32) -> Steps {
        let heard = music.source == Source::Audio && music.beats.len() > 8;
        let own = if heard { 1.0 / music.beat_len().max(0.2) } else { SWAY };
        // Nobody dances four steps a second, and nothing lively goes in slow motion.
        let rate = if own > 2.75 {
            0.5
        } else if own < 1.15 && film.mood != Mood::Bleak && heard {
            2.0
        } else {
            1.0
        };
        let from = if heard { music.downbeats.first().map_or(0.0, |d| (*d % 4) as f32) * rate } else { 0.0 };
        let last = if heard { music.beats.len() as f32 * rate } else { film.duration * SWAY };
        let calm = match film.mood {
            Mood::Bleak => 0.45,
            Mood::Grim => 0.7,
            Mood::Sensual => 0.75,
            Mood::Neutral => 0.95,
            Mood::Hype => 1.1,
        };
        let mean = {
            let all = &music.energy;
            all.iter().map(|e| f32::from(*e)).sum::<f32>() / all.len().max(1) as f32 / 255.0
        };
        let seed = crate::kinetic::director::hash(&film.track_id) as u32 ^ 0xDA4C;
        let blocks = (last / 8.0).ceil() as usize + 3;
        let mut all: Vec<(u8, bool)> = Vec::with_capacity(blocks);
        for k in 0..blocks {
            // How much goes on in these eight beats against the rest of the song.
            let beat = (k as f32 - 1.0) * 8.0 + 4.0 + from;
            let t = if heard { music.beats[((beat / rate) as usize).min(music.beats.len() - 1)] - ahead } else { beat / SWAY };
            let role = film.scenes.get(film.scene_at(t)).map(|s| s.role);
            let loud = if heard { music.energy_at(t + ahead) } else { 0.3 };
            let lifts = match role {
                Some(Role::Chorus) => 0.22,
                Some(Role::Break) => 0.12,
                Some(Role::Intro | Role::Outro) => -0.15,
                _ => 0.0,
            };
            let want = if heard { ((0.5 + (loud - mean) * 1.3 + lifts) * calm).clamp(0.1, 1.0) } else { 0.32 * calm };
            let near = &all[all.len().saturating_sub(3)..];
            let weights: Vec<f32> = DANCES
                .iter()
                .enumerate()
                .map(|(i, (_, lively))| {
                    let back = near.iter().rev().position(|n| n.0 as usize == i);
                    let off = (lively - want) / 0.2;
                    (-off * off).exp() * [0.0, 0.1, 0.4, 1.0][back.unwrap_or(3)]
                })
                .collect();
            let sum: f32 = weights.iter().sum();
            let mut at = rand(seed, 3 * k as u32) * sum;
            let which = weights.iter().position(|w| {
                at -= w;
                at <= 0.0
            });
            all.push((which.unwrap_or(1) as u8, rand(seed, 3 * k as u32 + 1) < 0.5));
        }
        Steps { all, from, rate, pace: own * rate, much: [0.68 * calm.clamp(0.75, 1.05), 1.0 * calm.clamp(0.8, 1.05)], heard }
    }

    /// The dance of the `block`th eight beats. Another singer has the same from the other side.
    pub fn plan(&self, other: bool) -> impl Fn(i32) -> (usize, bool) + '_ {
        move |block: i32| {
            let Some(&(which, flip)) = self.all.get((block + 1).clamp(0, self.all.len() as i32 - 1) as usize) else { return (0, other) };
            (which as usize, flip != other)
        }
    }

    /// Where the dance is at `t` of the music.
    pub fn beat(&self, music: &Music, t: f32) -> f32 {
        if self.heard {
            counted(music, t) * self.rate - self.from
        } else {
            t * SWAY
        }
    }

    /// What the music makes of the dance there, `loud` as it is.
    pub fn drive(&self, beat: f32, loud: f32, watcher: [f32; 2]) -> Drive {
        Drive { beat, pace: self.pace, much: lerp(self.much[0], self.much[1], loud), hard: loud, watcher }
    }

    /// Whether what goes on at a beat is more than swaying.
    pub fn lively(&self, beat: f32) -> bool {
        let block = (beat / 8.0).floor() as i32;
        self.heard && DANCES[self.plan(false)(block).0.min(DANCES.len() - 1)].1 > 0.3
    }
}

/// The beats up to `t`, counted on at the same pace before the first and after the last of them.
fn counted(music: &Music, t: f32) -> f32 {
    let len = music.beat_len();
    match (music.beats.first(), music.beats.last()) {
        (Some(first), _) if t < *first => (t - first) / len,
        (_, Some(last)) if t >= *last => (music.beats.len() - 1) as f32 + (t - last) / len,
        _ => music.beat_phase(t),
    }
}

/// The face for a moment of a line: what the dance makes of it, the mood of the song, and the
/// words where it is theirs to sing.
pub fn look(face: &mut Face, film: &Film, shot: &Shot, t: f32, who: Who, own: &[Who]) {
    let sad = match film.mood {
        Mood::Bleak => 1.0,
        Mood::Grim => 0.55,
        _ => 0.0,
    };
    let s = &mut face.shapes;
    s[shape::SMILE] *= 1.0 - 0.85 * sad;
    s[shape::BROWS_GLAD] *= 1.0 - sad;
    s[shape::BROWS_SAD] = 0.75 * sad;
    for wink in [shape::WINK, shape::WINK + 1] {
        if sad > 0.0 {
            s[wink] = 0.0;
        }
    }
    if film.mood == Mood::Hype && shot.heavy {
        s[shape::BROWS_CROSS] = 0.5;
        s[shape::BROWS_GLAD] = 0.0;
    }
    if shot.words.is_empty() && sad == 0.0 {
        // Nothing to sing: a grin at whoever watches, every now and then.
        let since = t - shot.start;
        s[shape::GRIN] = 0.8 * smooth((since - 0.5) / 0.25) * (1.0 - smooth((since - 2.3) / 0.4));
        s[shape::SMILE] *= 1.0 - s[shape::GRIN];
    }
    let mine = own.contains(&who);
    // The backing vocal is the other one's, where there is one.
    let answer = if film.voices.len() > 1 { !mine || own.len() > 1 } else { mine };
    sing(face, shot, t, mine, answer);
}
