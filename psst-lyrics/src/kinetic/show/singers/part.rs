//! What the singers do in a film: whose each line is, how it shares the picture with them, what
//! they dance to which beats, and the face that goes with it.

use super::{
    dance::Step,
    moves::Piece,
    place::{side, Set, Share},
    shape, sing, Face, Who,
};
use crate::{
    kinetic::{
        film::{Film, Layout, Mood, Role, Shot},
        music::{Music, Source},
        show::{
            motion::{lerp, rand, smooth},
            staging::Staging,
            station::Look,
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
    if staging.wordless() {
        // They have the picture to themselves, or with the song's name.
        return None;
    }
    if aspect < BOTH && who.len() > 1 {
        // One of them at a time where there is no room for both.
        who = vec![who[(rand(seed, 61) * 2.0) as usize % 2]];
    }
    let flat = matches!(staging, Poster | Align | Quiet | Heavy | Echo | Burst);
    let most = if who.len() > 1 { 0.62 } else if shot.heavy { 0.5 } else { BEHIND };
    let set = if flat && rand(seed, 63) < most { Set::Behind } else { Set::Beside };
    let share = Share::new(set, &who, aspect, side(crate::kinetic::director::hash(&film.track_id) as u32, i))?;
    Some(if barred { share.barred() } else { share })
}

/// One dance and from when on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    from: f32,
    piece: usize,
    /// Which beat of the song, counted as the dances count, is the first of the dance.
    zero: f32,
}

/// What is danced through a song: the recorded dances one after another. A dance goes on from
/// line to line as long as it lasts, and another one begins where the picture changes anyway.
#[derive(Clone, Debug, Default)]
pub struct Steps {
    runs: Vec<Run>,
    /// How many beats of a dance one of the music is.
    rate: f32,
    heard: bool,
}

/// How many beats a second somebody moves to when no beat has been heard yet.
const IDLE: f32 = 1.2;
/// How long before a line whoever sings it may already be there.
const EARLY: f32 = 0.35;
/// What starts so close to where a place begins or ends belongs to it all the way.
const CLOSE: f32 = 0.7;
/// How many beats going over from one dance to another takes, and how many before the end of the
/// one the other begins: both are danced while it does.
const OVER: f32 = 2.2;
const LAP: f32 = 4.0;
/// How far a dance may go from where it stands beside a line, and where there is nothing to read
/// and the camera goes along.
const ROOM: [f32; 2] = [0.5, 1.1];
/// And beside the song's name, which the camera stands still for.
const BESIDE: f32 = 0.3;

/// How far a dance may go from where it stands in a shot.
pub fn room(shot: &Shot) -> f32 {
    if matches!(shot.layout, Layout::Title | Layout::Outro) {
        BESIDE
    } else {
        ROOM[usize::from(bare(shot))]
    }
}

/// Whether nobody sings in a shot: there is nothing in it but the song's name, if that.
fn bare(shot: &Shot) -> bool {
    shot.words.is_empty() || matches!(shot.layout, Layout::Title | Layout::Interlude | Layout::Outro)
}

impl Steps {
    /// Picks the dances for a film with this beat. `ahead` is how far the music runs before the words.
    pub fn of(film: &Film, music: &Music, ahead: f32, pieces: &[Piece]) -> Steps {
        let heard = music.source == Source::Audio && music.beats.len() > 8;
        let own = if heard { 1.0 / music.beat_len().max(0.2) } else { IDLE };
        // Nobody dances at a hundred and seventy, and nobody waits a second for a step.
        let rate = match own * 60.0 {
            _ if !heard => 1.0,
            fast if fast > 152.0 => 0.5,
            slow if slow < 74.0 => 2.0,
            _ => 1.0,
        };
        let mut steps = Steps { runs: Vec::new(), rate, heard };
        let pace = own * rate * 60.0;
        let first = if heard { music.downbeats.first().map_or(0.0, |d| (*d % 4) as f32) * rate } else { 0.0 };
        let calm = match film.mood {
            Mood::Bleak => 0.4,
            Mood::Grim => 0.7,
            Mood::Sensual => 0.7,
            Mood::Neutral => 0.95,
            Mood::Hype => 1.1,
        };
        let mean = {
            let all = &music.energy;
            all.iter().map(|e| f32::from(*e)).sum::<f32>() / all.len().max(1) as f32 / 255.0
        };
        let seed = crate::kinetic::director::hash(&film.track_id) as u32 ^ 0xDA4C;
        let mut used: Vec<usize> = Vec::new();
        let mut was: Option<(Run, Role, f32)> = None;
        let role_of = |s: &Shot| film.scenes.get(film.scene_at(s.start + 0.01)).map_or(Role::Verse, |s| s.role);
        let ends = |i: usize| film.shots.get(i + 1).map_or(film.duration.max(film.shots[i].end), |s| s.start);
        for (i, shot) in film.shots.iter().enumerate() {
            let from = (shot.start - EARLY).max(0.0);
            let until = ends(i).max(from + 0.1);
            let role = role_of(shot);
            let loud = if heard { music.energy_at((from + until) / 2.0 + ahead) } else { 0.3 };
            let lifts = match role {
                Role::Break => 0.32,
                Role::Chorus => 0.22,
                // Nobody sings: this is when they dance, under the song's name too.
                _ if bare(shot) => 0.22,
                Role::Intro | Role::Outro => -0.12,
                _ => 0.0,
            };
            let want = if heard { ((0.55 + (loud - mean) * 1.2 + lifts) * calm).clamp(0.05, 1.0) } else { 0.3 * calm };
            let room = room(shot);
            let (mut b, end) = (steps.beat(music, from + ahead), steps.beat(music, until + ahead));
            // For how long it goes on like this, however often the picture changes: a dance has
            // its beginning there and is danced to its end.
            let same = film.shots[i..].iter().take_while(|s| role_of(s) == role && bare(s) == bare(shot)).count();
            let long = steps.beat(music, ends(i + same.max(1) - 1) + ahead);
            // On with what is danced already, for as long as it lasts and the song is the same.
            if let Some((run, before, wanted)) = was {
                let lasts = pieces[run.piece].beats - (end - run.zero) > -0.25 && pieces[run.piece].roams < room + 0.1;
                if lasts && before == role && (wanted - want).abs() < 0.3 {
                    continue;
                }
            }
            let mut at = from;
            while b < end - 0.35 {
                let need = long.max(end) - b;
                let k = steps.runs.len() as u32;
                // Dances begin where the song has a bar, the one that is about to come if it is that
                // near; the first one may be a little into its own.
                let bar = ((b + 1.0 - first) / 4.0).floor() * 4.0 + first;
                let into = b - bar;
                let worth = |p: usize| {
                    let piece = &pieces[p];
                    let tempo = (pace / piece.bpm).ln() / 0.17;
                    let much = (piece.lively - want) / 0.2;
                    let short = ((need + into).min(32.0) - piece.beats).max(0.0) / 8.0;
                    let far = (piece.roams - room).max(0.0) / 0.12;
                    let back = used.iter().rev().position(|u| *u == p).map_or(1.0, |n| [0.0, 0.05, 0.12, 0.25, 0.4, 0.6][n.min(5)]);
                    (-tempo * tempo - much * much - short * short - far * far).exp() * back
                };
                let weights: Vec<f32> = (0..pieces.len()).map(worth).collect();
                let sum: f32 = weights.iter().sum();
                let mut left = rand(seed, 5 * k) * sum;
                let piece = weights
                    .iter()
                    .position(|w| {
                        left -= w;
                        left <= 0.0 && *w > 0.0
                    })
                    .unwrap_or(0);
                // Somewhere into it, as long as the rest will do.
                let spare = ((pieces[piece].beats - need - into) / 4.0).floor().max(0.0);
                let skip = (rand(seed, 5 * k + 1) * (spare + 1.0)).floor().min(spare) * 4.0;
                let run = Run { from: at, piece, zero: bar - skip };
                steps.runs.push(run);
                used.push(piece);
                was = Some((run, role, want));
                let over = run.zero + pieces[piece].beats;
                if over >= end - 0.35 {
                    break;
                }
                // On a bar, and later than the last one began.
                let over = (over - LAP).max(b + LAP.min(over - b));
                b = over;
                at = steps.time(music, over) - ahead;
            }
        }
        log::debug!("danced from when on: {:?}", steps.runs.iter().map(|r| (r.from, r.piece)).collect::<Vec<_>>());
        steps
    }

    /// The beats of the dances up to `t` of the music.
    fn beat(&self, music: &Music, t: f32) -> f32 {
        if self.heard {
            counted(music, t) * self.rate
        } else {
            t * IDLE
        }
    }

    /// And when that beat is.
    fn time(&self, music: &Music, beat: f32) -> f32 {
        if !self.heard {
            return beat / IDLE;
        }
        let beat = beat / self.rate;
        let (len, last) = (music.beat_len(), music.beats.len() - 1);
        if beat <= 0.0 {
            music.beats[0] + beat * len
        } else if beat >= last as f32 {
            music.beats[last] + (beat - last as f32) * len
        } else {
            let i = beat as usize;
            lerp(music.beats[i], music.beats[i + 1], beat - i as f32)
        }
    }

    /// Where whoever stands at a place from `place[0]` to `place[1]` is in a dance at `t`, `mt`
    /// of the music, with the camera on them as `looks` say. One who is `still` holds the pose
    /// the dance is remembered by.
    #[allow(clippy::too_many_arguments)]
    pub fn at(&self, music: &Music, place: [f32; 2], looks: &[Look], t: f32, mt: f32, pieces: &[Piece], still: bool) -> Step {
        let ahead = mt - t;
        // Another dance waits for a cut to begin with, where there is one while the last one
        // still goes on.
        let cut = |r: &Run| {
            let last = self.time(music, self.beat(music, r.from + ahead) + LAP - 0.4) - ahead;
            looks.iter().filter(|l| l.cut && l.at > r.from - 0.06).map(|l| l.at).find(|c| *c < last)
        };
        let told = |r: &Run| {
            let from = cut(r).unwrap_or(r.from);
            from > place[0] + CLOSE && from > t.min(place[1] - CLOSE)
        };
        let k = self.runs.partition_point(|r| !told(r)).max(1) - 1;
        let Some(run) = self.runs.get(k) else { return Step::default() };
        if still {
            return Step { at: (run.piece, pieces[run.piece].pose), last: None };
        }
        let beat = self.beat(music, mt);
        let step = Step { at: (run.piece, beat - run.zero), last: None };
        if run.from <= place[0] + CLOSE || k == 0 || cut(run).is_some() {
            return step;
        }
        // The picture did not change where the dance did.
        let since = beat - self.beat(music, run.from + ahead);
        let left = 1.0 - smooth(since / OVER);
        let before = self.runs[k - 1];
        Step { last: (left > 0.0).then_some(((before.piece, beat - before.zero), left)), ..step }
    }

    /// Which beat of the bar the music is at, for the light they stand on.
    pub fn count(&self, music: &Music, mt: f32) -> f32 {
        if self.heard {
            counted(music, mt)
        } else {
            mt * IDLE
        }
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
    s[shape::DROWSY] = 0.4 * sad;
    if s[shape::BLINK] < 0.0 {
        s[shape::BLINK] *= 1.0 - sad;
    }
    if sad > 0.0 {
        for glad in [shape::WINK, shape::WINK + 1, shape::LAUGH, shape::GRIN, shape::SPARKLE] {
            s[glad] = 0.0;
        }
    }
    if film.mood == Mood::Hype && shot.heavy {
        // Eyes wide open as it hits.
        let since = t - shot.start;
        s[shape::BROWS_CROSS] = 0.5;
        s[shape::BROWS_GLAD] = 0.0;
        s[shape::WIDE] = 0.7 * smooth((since + 0.05) / 0.08) * (1.0 - smooth((since - 0.5) / 0.4)) * (1.0 - s[shape::LAUGH]);
        if s[shape::BLINK] < 0.0 {
            s[shape::BLINK] *= 1.0 - s[shape::WIDE];
        }
    }
    let bare = bare(shot);
    if bare && sad == 0.0 {
        // Nothing to sing: a grin at whoever watches, every now and then.
        let since = t - shot.start;
        let grin = 0.8 * smooth((since - 0.5) / 0.25) * (1.0 - smooth((since - 2.3) / 0.4));
        s[shape::GRIN] = s[shape::GRIN].max(grin);
        s[shape::SMILE] *= 1.0 - s[shape::GRIN];
    }
    if bare {
        return;
    }
    let mine = own.contains(&who);
    // The backing vocal is the other one's, where there is one.
    let answer = if film.voices.len() > 1 { !mine || own.len() > 1 } else { mine };
    sing(face, shot, t, mine, answer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::show::tests::{film_of, LINES};

    #[test]
    fn there_is_a_step_for_every_moment() {
        for artist in ["Somebody, Hatsune Miku", "Somebody, Kasane Teto", "Hatsune Miku, Kasane Teto"] {
            let mut film = film_of(&LINES, artist);
            for tempo in [68.0f32, 96.0, 120.0, 174.0] {
                let (beats, downbeats) = crate::kinetic::music::grid(60.0 / tempo, 0.1, 72.0);
                (film.music.tempo, film.music.beats, film.music.downbeats) = (tempo, beats, downbeats);
                let pieces = &film.voices[0].dancer().expect("a dancer").moves.pieces;
                let steps = Steps::of(&film, &film.music, 0.0, pieces);
                let mut seen = std::collections::HashSet::new();
                for (i, shot) in film.shots.iter().enumerate() {
                    let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
                    let mut t = shot.start;
                    while t < until {
                        let step = steps.at(&film.music, [shot.start, until], &[], t, t, pieces, false);
                        let piece = &pieces[step.at.0];
                        seen.insert(step.at.0);
                        assert!((-0.8..piece.beats + 0.4).contains(&step.at.1), "{artist} at {tempo}: beat {:.2} of {} at {t:.2} s", step.at.1, piece.name);
                        assert!(bare(shot) || piece.roams < ROOM[0] + 0.2, "{artist} at {tempo}: {} goes {} m beside a line", piece.name, piece.roams);
                        t += 0.05;
                    }
                }
                assert!(seen.len() >= 4, "{artist} at {tempo}: only {} dances", seen.len());
            }
        }
    }
}
