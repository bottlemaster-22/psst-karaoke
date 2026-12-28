//! What the singers do in a film: whose each line is, how it shares the picture with them, what
//! they dance to which beats, and the face that goes with it.

use super::{
    clear::{left, passes},
    dance::{Dancer, Over, Step},
    moves::{Piece, OVER},
    place::{side, Place, Set, Share},
    shape, sing, Face, Who,
};
use crate::{
    kinetic::{
        film::{Film, Layout, Mood, Role, Shot},
        hearing::CARRIED,
        music::{Music, Source, ENERGY_STEP},
        show::{
            motion::{lerp, rand, smooth},
            staging::Staging,
            station::Station,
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
    if staging.wordless() || staging == Sung {
        // They have the picture to themselves, or with the song's name, or it is arranged round them.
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
    /// The beat it begins on, as the dances count.
    begins: f32,
    piece: usize,
    /// Which beat of the song, counted as the dances count, is the first of the dance, and how
    /// many of its beats were left out.
    zero: f32,
    skip: f32,
    /// What it was picked for: a part of the song, and how lively it should be.
    role: Role,
    want: f32,
    /// Whether it waits for a cut with each of them.
    waits: [Wait; 2],
}

/// Another dance waits for a cut of the camera to begin with, where there is one while the last
/// one still goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Wait {
    /// Nobody has seen yet whether it does.
    #[default]
    Open,
    No,
    For(f32),
}

/// What is danced through a song: the recorded dances one after another. A dance goes on from
/// line to line as long as it lasts, and another one begins where the picture changes anyway.
#[derive(Clone, Debug, Default)]
pub struct Steps {
    runs: Vec<Run>,
    /// How many beats of a dance one of the music is, and at which tempo of it.
    rate: f32,
    tempo: f32,
    heard: bool,
    /// What the count is ahead of that of the music, to go on from where it was when the beat
    /// becomes known better; and by how much more for a moment, from when on in the music.
    base: f32,
    lag: [f32; 2],
}

/// What is danced to which music, for whoever has to know where that takes somebody.
#[derive(Clone, Copy)]
pub struct Dance<'a> {
    pub steps: &'a Steps,
    pub music: &'a Music,
    /// How far the music runs before the words.
    pub shift: f32,
}

impl Dance<'_> {
    /// Where in which dance whoever has a place in `st` is at `t`; one who is `still` only has a
    /// pose there.
    pub fn step(&self, place: &Place, st: &Station, dancer: &Dancer, t: f32, still: bool) -> Step {
        self.steps.at(self.music, &Stay { who: place.who, long: place.stay, cuts: &cuts(place, st) }, t, t + self.shift, &dancer.moves.pieces, still)
    }
}

/// What finds the first cut of the camera between two times for whoever has a place in `st`:
/// beside a line nobody dances on through one, so there is none but at the end.
fn cuts<'a>(place: &'a Place, st: &'a Station) -> impl Fn(f32, f32) -> Option<f32> + 'a {
    move |after, before| {
        let within = |c: &f32| *c > after && *c < before;
        if st.share.is_some() || place.home {
            place.cut.then_some(place.stay[1]).filter(within)
        } else {
            st.looks.iter().filter(|l| l.cut).map(|l| l.at).find(within)
        }
    }
}

/// The time somebody is there in one go: who, from when to when, and what finds the first cut
/// of the camera between two times.
pub struct Stay<'a> {
    pub who: Who,
    pub long: [f32; 2],
    pub cuts: &'a dyn Fn(f32, f32) -> Option<f32>,
}

/// How many beats a second somebody moves to when no beat has been heard yet.
const IDLE: f32 = 1.2;
/// How long before a line whoever sings it may already be there.
const EARLY: f32 = 0.35;
/// What starts so close to where a place begins or ends belongs to it all the way.
const CLOSE: f32 = 0.7;
/// How many beats before the end of a dance another one begins: both are danced while somebody
/// goes over.
const LAP: f32 = 4.0;
/// For how long whatever becomes known of the beat changes nothing of what is to be danced, and
/// how long they take to be right on a beat that is a little off where they had it.
const SOON: f32 = 1.0;
const EVEN: f32 = 1.6;
/// How far ahead ways over from dance to dance are looked into while the beat is still being
/// found: until what comes later is there, all of that has been planned anew.
const SIGHT: f32 = 6.0;
/// And how many of those that were never tried before are at once, the nearest first: the
/// picture waits for it.
const TRIES: usize = 6;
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
    pub fn of(film: &Film, music: &Music, ahead: f32, dancers: &[&Dancer]) -> Steps {
        let mut steps = Steps::counting(music);
        steps.pick(film, music, ahead, dancers, f32::MIN, None);
        steps
    }

    /// Whatever becomes known of the beat after `now`, it is settled which dances have begun and
    /// which wait for a cut with somebody who is there in `st` then.
    pub fn settle(&mut self, music: &Music, place: &Place, st: &Station, now: f32, ahead: f32) {
        for k in 0..self.runs.len() {
            let run = self.runs[k];
            if run.from <= now && run.from > now - 8.0 && run.waits[place.who as usize] == Wait::Open {
                let cut = self.waits(music, &Stay { who: place.who, long: place.stay, cuts: &cuts(place, st) }, &run, ahead);
                self.runs[k].waits[place.who as usize] = cut.map_or(Wait::No, Wait::For);
            }
        }
    }

    /// The cut that `run` waits for, if it does.
    fn waits(&self, music: &Music, stay: &Stay, run: &Run, ahead: f32) -> Option<f32> {
        match run.waits[stay.who as usize] {
            Wait::Open => (stay.cuts)(run.from - 0.06, self.time(music, run.begins + LAP - 0.4) - ahead),
            Wait::No => None,
            Wait::For(cut) => Some(cut),
        }
    }

    /// The same when the beat turns out otherwise than it `was` thought to be, `now` in the film:
    /// what is danced goes on from where it is, and only what begins after that is picked again.
    pub fn renewed(&self, film: &Film, was: &Music, music: &Music, ahead: f32, now: f32, dancers: &[&Dancer]) -> Steps {
        let mut steps = Steps::counting(music);
        if self.heard && steps.heard && (steps.tempo / self.tempo).ln().abs() < 0.08 {
            // Nobody changes between half and full time with a tempo that is right between them.
            steps.rate = self.rate;
        }
        let mt = now + ahead;
        let (on, there) = (self.beat(was, mt), steps.beat(music, mt));
        let whole = steps.rate.min(1.0);
        steps.base = ((on - there) / whole).round() * whole;
        steps.lag = [on - there - steps.base, mt];
        let kept = self.runs.partition_point(|r| r.from <= now + SOON);
        steps.runs.extend_from_slice(&self.runs[..kept]);
        if steps.heard && !self.heard {
            // What they moved to for want of a beat was not picked for this one.
            steps.runs.iter_mut().for_each(|r| r.want = -1.0);
        }
        steps.pick(film, music, ahead, dancers, now + SOON, Some(self));
        steps
    }

    /// How the dances count the beats of this music.
    fn counting(music: &Music) -> Steps {
        let heard = music.source == Source::Audio && music.beats.len() > 8;
        let tempo = if heard { 1.0 / music.beat_len().max(0.2) } else { IDLE } * 60.0;
        // Nobody dances at a hundred and seventy, and nobody waits a second for a step.
        let rate = match tempo {
            _ if !heard => 1.0,
            fast if fast > 152.0 => 0.5,
            slow if slow < 74.0 => 2.0,
            _ => 1.0,
        };
        Steps { rate, tempo, heard, ..Steps::default() }
    }

    /// Picks what begins after `since`: what was planned `before` for a moment stays if it will
    /// still do. All of the `dancers` know the same dances.
    fn pick(&mut self, film: &Film, music: &Music, ahead: f32, dancers: &[&Dancer], since: f32, before: Option<&Steps>) {
        let Some(pieces) = dancers.first().map(|d| &d.moves.pieces) else { return };
        let pace = self.tempo * self.rate;
        let first = if self.heard { music.downbeats.first().map_or(0.0, |d| (*d % 4) as f32) * self.rate + self.base } else { self.base };
        let calm = match film.mood {
            Mood::Bleak => 0.4,
            Mood::Grim => 0.7,
            Mood::Sensual => 0.7,
            Mood::Neutral => 0.95,
            Mood::Hype => 1.1,
        };
        let loudness = |all: &[u8]| all.iter().map(|e| f32::from(*e)).sum::<f32>() / all.len().max(1) as f32 / 255.0;
        // How much of the song has been heard, where it is still being heard for the first time.
        let live = self.heard && film.music.source != Source::Audio;
        let known = if live { music.energy.len().saturating_sub((CARRIED / ENERGY_STEP) as usize).max(1) } else { usize::MAX };
        let known_to = known as f32 * ENERGY_STEP;
        let heard = &music.energy[..known.min(music.energy.len())];
        let (mean, last) = (loudness(heard), loudness(&heard[heard.len().saturating_sub((4.0 / ENERGY_STEP) as usize)..]));
        let seed = crate::kinetic::director::hash(&film.track_id) as u32 ^ 0xDA4C;
        let mut left = if live && before.is_some() { TRIES } else { usize::MAX };
        let role_of = |s: &Shot| film.scenes.get(film.scene_at(s.start + 0.01)).map_or(Role::Verse, |s| s.role);
        let ends = |i: usize| film.shots.get(i + 1).map_or(film.duration.max(film.shots[i].end), |s| s.start);
        for (i, shot) in film.shots.iter().enumerate() {
            let from = (shot.start - EARLY).max(0.0);
            let until = ends(i).max(from + 0.1);
            if until <= since {
                continue;
            }
            let role = role_of(shot);
            let middle = (from + until) / 2.0 + ahead;
            let loud = match self.heard {
                true if live && middle > known_to => last,
                true => music.energy_at(middle),
                false => 0.3,
            };
            let lifts = match role {
                Role::Break => 0.32,
                Role::Chorus => 0.22,
                // Nobody sings: this is when they dance, under the song's name too.
                _ if bare(shot) => 0.22,
                Role::Intro | Role::Outro => -0.12,
                _ => 0.0,
            };
            let want = if self.heard { ((0.55 + (loud - mean) * 1.2 + lifts) * calm).clamp(0.05, 1.0) } else { 0.3 * calm };
            let room = room(shot);
            let (mut b, end) = (self.beat(music, from + ahead), self.beat(music, until + ahead));
            // For how long it goes on like this, however often the picture changes: a dance has
            // its beginning there and is danced to its end.
            let same = film.shots[i..].iter().take_while(|s| role_of(s) == role && bare(s) == bare(shot)).count();
            let long = self.beat(music, ends(i + same.max(1) - 1) + ahead);
            let mut at = from;
            if let Some(run) = self.runs.last().copied() {
                let piece = &pieces[run.piece];
                let lasts = piece.beats - (end - run.zero) > -0.25;
                let under_way = from <= since;
                // On with what is danced already, for as long as it lasts and the song is the same.
                let fits = piece.roams < room + 0.1 && run.role == role && (run.want - want).abs() < 0.3;
                let woken = run.want < 0.0;
                if lasts && if under_way { !woken } else { fits } {
                    continue;
                }
                if under_way {
                    // Nothing changes before the end of it; or on the next bar, now that there are bars.
                    let soon = self.beat(music, since + ahead);
                    b = if woken { ((soon - first) / 4.0).ceil() * 4.0 + first } else { (run.zero + piece.beats - LAP).max(soon) };
                    at = self.time(music, b) - ahead;
                }
            }
            while b < end - 0.35 {
                let need = long.max(end) - b;
                let k = self.runs.len() as u32;
                // Dances begin where the song has a bar, the one that is about to come if it is that
                // near; the first one may be a little into its own.
                let bar = ((b + 1.0 - first) / 4.0).floor() * 4.0 + first;
                let into = b - bar;
                let worth = |p: usize| {
                    let piece = &pieces[p];
                    if piece.roams > room + 0.16 {
                        // There is no room for that one, whatever else would be right about it.
                        return 0.0;
                    }
                    let tempo = (pace / piece.bpm).ln() / 0.17;
                    let much = (piece.lively - want) / 0.2;
                    let short = ((need + into).min(32.0) - piece.beats).max(0.0) / 8.0;
                    let far = (piece.roams - room).max(0.0) / 0.12;
                    let back = self.runs.iter().rev().position(|r| r.piece == p).map_or(1.0, |n| [0.0, 0.05, 0.12, 0.25, 0.4, 0.6][n.min(5)]);
                    (-tempo * tempo - much * much - short * short - far * far).exp() * back
                };
                let mut weights: Vec<f32> = (0..pieces.len()).map(worth).collect();
                let best = weights.iter().fold(0.0, |a: f32, w| a.max(*w));
                let mut planned = before.filter(|b| b.heard == self.heard).and_then(|b| b.runs.iter().find(|r| (r.from - at).abs() < 0.3));
                planned = planned.filter(|r| weights[r.piece] > 0.35 * best);
                // Somewhere into it, as long as the rest will do.
                let spare = |piece: usize| ((pieces[piece].beats - need - into) / 4.0).floor().max(0.0);
                // Wherever the camera does not cut one is gone over to from the one before.
                let goes_on = self.runs.last().map(|r| (r.piece, b - r.zero));
                let choose = |weights: &[f32]| match planned.filter(|r| weights[r.piece] > 0.0) {
                    Some(r) => (r.piece, r.skip.min(spare(r.piece) * 4.0)),
                    None => {
                        let sum: f32 = weights.iter().sum();
                        let mut left = rand(seed, 5 * k) * sum;
                        let piece = weights
                            .iter()
                            .position(|w| {
                                left -= w;
                                left <= 0.0 && *w > 0.0
                            })
                            .unwrap_or(0);
                        let spare = spare(piece);
                        (piece, (rand(seed, 5 * k + 1) * (spare + 1.0)).floor().min(spare) * 4.0)
                    }
                };
                let (mut piece, mut skip) = choose(&weights);
                if let Some(last) = goes_on.filter(|_| !live || before.is_none() || at < since + SIGHT) {
                    // No arm is to pass through anything on the way.
                    let first = (piece, skip);
                    let mut passes = |to| {
                        dancers.iter().all(|d| {
                            d.ways.known(last, to).unwrap_or_else(|| {
                                if left == 0 {
                                    return true;
                                }
                                left -= 1;
                                passes(d, last, to)
                            })
                        })
                    };
                    let mut tries = 0..12;
                    while !passes((piece, skip + into)) {
                        weights[piece] = 0.0;
                        if tries.next().is_none() || weights.iter().all(|w| *w < 1e-3 * best) {
                            (piece, skip) = first;
                            break;
                        }
                        (piece, skip) = choose(&weights);
                    }
                }
                let run = Run { from: at, begins: b, piece, zero: bar - skip, skip, role, want, waits: [Wait::Open; 2] };
                self.runs.push(run);
                let over = run.zero + pieces[piece].beats;
                if over >= end - 0.35 {
                    break;
                }
                // On a bar, and later than the last one began.
                let over = (over - LAP).max(b + LAP.min(over - b));
                b = over;
                at = self.time(music, over) - ahead;
            }
        }
        log::debug!("danced from when on: {:?}", self.runs.iter().map(|r| (r.from, r.piece)).collect::<Vec<_>>());
    }

    /// The beats of the dances up to `t` of the music.
    fn beat(&self, music: &Music, t: f32) -> f32 {
        self.even(music, t) + self.lag[0] * (1.0 - smooth((t - self.lag[1]) / EVEN))
    }

    /// The same without what is left to catch up with.
    fn even(&self, music: &Music, t: f32) -> f32 {
        self.base + if self.heard { counted(music, t) * self.rate } else { t * IDLE }
    }

    /// And when that beat is.
    fn time(&self, music: &Music, beat: f32) -> f32 {
        let beat = beat - self.base;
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

    /// Where whoever is there for a `stay` is in a dance at `t`, `mt` of the music. One who is
    /// `still` holds the pose the dance is remembered by.
    pub fn at(&self, music: &Music, stay: &Stay, t: f32, mt: f32, pieces: &[Piece], still: bool) -> Step {
        let place = stay.long;
        let cut = |r: &Run| self.waits(music, stay, r, mt - t);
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
        let since = beat - run.begins;
        let left = left(since);
        let before = self.runs[k - 1];
        Step { last: (left > 0.0).then_some(Over { from: (before.piece, beat - before.zero), left, half: OVER * 0.5 - since }), ..step }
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
                let steps = Steps::of(&film, &film.music, 0.0, &super::super::dancers(&film));
                let mut seen = std::collections::HashSet::new();
                for (i, shot) in film.shots.iter().enumerate() {
                    let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
                    let mut t = shot.start;
                    while t < until {
                        let step = steps.at(&film.music, &Stay { who: Who::Miku, long: [shot.start, until], cuts: &|_, _| None }, t, t, pieces, false);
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

    /// What is known of a beat `now` seconds into a song: a little off, and at times with the
    /// bars counted from another beat or at half the tempo.
    fn heard(tempo: f32, now: f32) -> Music {
        let k = now as u32;
        let off = |seed: u32| rand(seed, k) * 2.0 - 1.0;
        let period = 60.0 / tempo * (1.0 + 0.004 * off(1)) * if rand(2, k) > 0.9 { 2.0 } else { 1.0 };
        // Right about now, whatever that makes of the start.
        let origin = (now / (60.0 / tempo)).round() * 60.0 / tempo + 0.012 * off(3);
        let (beats, _) = crate::kinetic::music::grid(period, origin, now + CARRIED);
        let bar = if rand(4, k) > 0.8 { 1 } else { 0 };
        let downbeats = (bar..beats.len() as u32).step_by(4).collect();
        let energy = (0..((now + CARRIED) / ENERGY_STEP) as usize).map(|i| (150.0 + 70.0 * (i as f32 * 0.013).sin()) as u8).collect();
        Music { source: Source::Audio, tempo: 60.0 / period, beats, downbeats, energy, ..Music::default() }
    }

    #[test]
    fn they_dance_on_while_the_beat_is_being_found() {
        for (artist, tempo) in [("Somebody, Hatsune Miku", 128.0f32), ("Somebody, Kasane Teto", 96.0), ("Hatsune Miku, Kasane Teto", 170.0)] {
            let mut film = film_of(&LINES, artist);
            film.music = Music { source: Source::Lyrics, ..Music::default() };
            let dancers = super::super::dancers(&film);
            let pieces = &dancers[0].moves.pieces;
            // Everybody in one place, so that all that changes is what is danced.
            let place = [0.0, film.duration];
            let step = |steps: &Steps, music: &Music, t: f32| steps.at(music, &Stay { who: Who::Miku, long: place, cuts: &|_, _| None }, t, t, pieces, false);
            let mut music = film.music.clone();
            let mut steps = Steps::of(&film, &music, 0.0, &dancers);
            let mut danced = std::collections::HashSet::new();
            for second in 7..70 {
                let now = second as f32;
                let news = heard(tempo, now);
                let next = steps.renewed(&film, &music, &news, 0.0, now, &dancers);
                // Nothing of it is to be seen then or in the next moments.
                for i in 0..9 {
                    let t = now + i as f32 * 0.1;
                    let (a, b) = (step(&steps, &music, t), step(&next, &news, t));
                    assert_eq!(a.at.0, b.at.0, "{artist}: another dance at {t}");
                    assert!((a.at.1 - b.at.1).abs() < 0.03 + 0.11 * i as f32, "{artist}: beat {:.2} and now {:.2} at {t}", a.at.1, b.at.1);
                    let left = |s: Step| s.last.map_or(0.0, |l| l.left);
                    assert!((left(a) - left(b)).abs() < 0.01 + 0.08 * i as f32, "{artist}: from {:?} and now {:?} at {t}", a.last, b.last);
                }
                // And before the next news they are on a beat of it, not between two: where they
                // dance at half the tempo, every other one is between two of theirs.
                let t = now + EVEN;
                let whole = if tempo > 152.0 { 0.5 } else { 1.0 };
                let off = (step(&next, &news, t).at.1 - counted(&news, t) * next.rate).rem_euclid(whole);
                assert!(!next.heard || off.min(whole - off) < 0.02, "{artist}: {off:.2} beats off at {t}");
                danced.insert(step(&next, &news, now).at.0);
                (steps, music) = (next, news);
            }
            assert!(danced.len() >= 4, "{artist}: only {} dances", danced.len());
        }
    }
}
