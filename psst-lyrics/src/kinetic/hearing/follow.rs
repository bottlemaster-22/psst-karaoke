//! Following the beat of a song while it is heard.
//!
//! Three or four seconds of a song with drums in it are enough to say where its beat is. What is
//! said that early may be wrong, so it says how unsure it is; it is looked at again every second
//! with more of the song heard, and put right gently: beats that have passed stay as they were,
//! and those to come move onto the right places a little at a time.

use super::{Heard, CARRIED, FPS, MAX_PERIOD, MIN_PERIOD};
use crate::kinetic::music::{Music, Source, ENERGY_STEP};

/// Where the beat is looked for, in frames before and after the song's place: after it there is
/// something only where the song was heard before.
const BACK: usize = 1000;
const AHEAD: usize = 800;
/// Nothing is said of a beat before this many of them were heard: about a bar and a half.
const LEAST: usize = 290;
/// The shortest and longest beat looked for, in frames: from 166 to 55 a minute. Nobody counts
/// along any faster.
const QUICKEST: f32 = 36.0;
const SLOWEST: f32 = 110.0;
/// A beat longer than this, 86 a minute, may have three parts.
const THIRDS: f32 = 70.0;
/// How far ahead of all that says otherwise a beat has to be, in odds, to be believed at once,
/// and when the last look found the same. The first is right nine times out of ten.
const CLEAR: f32 = 5.0;
const AGREED: f32 = 2.5;
/// So much has to speak for a beat in every second heard, and the more the fewer those are: in
/// talk and in notes at any time there is always something that looks even for a while.
const EVERY: f32 = 3.0;
const FIRST: f32 = 10.0;
/// How much of what spoke for the beat a while ago counts at most.
const MINDED: f32 = 30.0;
/// How much shorter or longer a beat gets, in beats, while those said before are put right.
const EASE: f32 = 0.06;
/// How far from the song's place what starts there still counts for how long a beat is, and for
/// where the next one is, in frames.
const SETTLES: f32 = 300.0;
const LEANS: f32 = 150.0;

/// The beat as evenly spaced moments: that is what it is for some seconds of nearly any song,
/// and all through one that was made to a click.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Even {
    /// Frames from one beat to the next.
    period: f32,
    /// The frame of one of the beats.
    at: f32,
}

impl Even {
    /// The beat nearest to frame `f`.
    fn near(&self, f: f32) -> f32 {
        self.at + ((f - self.at) / self.period).round() * self.period
    }

    /// How far frame `f` is from the nearest beat, in beats.
    fn off(&self, f: f32) -> f32 {
        (f - self.near(f)) / self.period
    }

    /// Whether both say the same of the beat around frame `f`, be it that one counts it twice or
    /// half as fast: the beats of the slower one are beats of the other. Where they are so far
    /// apart that somebody could count twice as fast, both halves of them are.
    fn agrees(&self, other: &Even, f: f32) -> bool {
        let (slow, fast) = if self.period > other.period { (self, other) } else { (other, self) };
        let times = slow.period / fast.period;
        let off = fast.off(slow.near(f)).abs();
        let halves = fast.period > 2.0 * QUICKEST && 0.5 - off < 0.14;
        (times / times.round() - 1.0).abs() < 0.04 && (off < 0.14 || halves)
    }

    /// The beat after the one at `f`, `len` after the one before it: a little sooner or later than
    /// that if these are somewhere else, and how long it is then.
    fn next(&self, f: f32, len: f32) -> (f32, f32) {
        let ease = EASE * self.period;
        let len = len + (self.period - len).clamp(-ease, ease);
        let off = self.near(f + len) - (f + len);
        (f + len + off.clamp(-ease, ease), len)
    }

    /// The same beat counted as `other` counts it, on the beats of that around frame `f`.
    fn like(&self, other: &Even, f: f32) -> Even {
        let times = other.period / self.period;
        let period = self.period * if times > 1.0 { times.round() } else { 1.0 / (1.0 / times).round() };
        let step = self.pulse().min(period);
        Even { period, at: Even { period: step, ..*self }.near(other.near(f)) }
    }

    /// Frames from one beat to the next where every one is counted that could be.
    fn pulse(&self) -> f32 {
        if self.period > 2.0 * QUICKEST { self.period / 2.0 } else { self.period }
    }

    /// The same beat with a whole number of them a minute, or a half, if it is all but that:
    /// most songs are made to a click, and then it stays right a long way off.
    fn straight(self) -> Even {
        let whole = 6000.0 / ((12_000.0 / self.period).round() / 2.0);
        if (whole / self.period - 1.0).abs() < 0.002 { Even { period: whole, ..self } } else { self }
    }

    /// The same beat at the pace heads nod to, 150 down to 67 a minute and near 95. Where that
    /// leaves out every other one, those with more in `signs` stay.
    fn felt(self, signs: &Signs) -> Even {
        let far = |p: f32| (p / 63.0).log2().abs();
        let mut even = self;
        while even.period < MIN_PERIOD || (even.period * 2.0 <= MAX_PERIOD && far(even.period * 2.0) < far(even.period)) {
            let slow = Even { period: even.period * 2.0, at: even.at };
            let other = Even { at: even.at + even.period, ..slow };
            even = if signs.score(&slow) >= signs.score(&other) { slow } else { other };
        }
        while even.period > MAX_PERIOD {
            even.period /= 2.0;
        }
        even
    }
}

/// What speaks for a beat in a stretch of what was heard.
struct Signs {
    /// The frame it begins at.
    from: usize,
    /// For each frame the odds that what starts there is on a beat or half way to the next one,
    /// and not anywhere else, and those that it is a beat rather than half way.
    odds: Vec<[f32; 2]>,
    /// How much new sound starts in each.
    starts: Vec<f32>,
    known: usize,
}

fn param(name: &str, usual: f32) -> f32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}

/// How much speaks for beats of `period` with `on` on them, and `within` a part of the way to the
/// next one. The second half of a beat begins in the middle, or later where the song swings. A
/// half may be cut in two again, and a slow beat into three.
fn weigh(period: f32, on: [f32; 2], within: impl Fn(usize) -> f32) -> f32 {
    thread_local!(static C: f32 = param("C", 0.5));
    let c = C.with(|c| *c);
    let straight = within(2) + c * (within(1) + within(3) - 2.0).max(0.0);
    let thirds = if period > THIRDS { (within(0) - 1.0).max(0.0) } else { 0.0 };
    let swung = (within(5) + thirds).max(within(4)) - 2.0;
    on[0] + on[1] + straight.max(swung)
}

/// The parts of the way to the next beat [`weigh`] asks for.
const PARTS: [f32; 6] = [0.333, 0.25, 0.5, 0.75, 0.6, 0.667];

impl Signs {
    fn of(heard: &Heard, from: usize, to: usize) -> Self {
        let n = to.saturating_sub(from);
        let (mut odds, mut starts) = (vec![[0.0f32; 2]; n], vec![0.0f32; n]);
        // The kick and the bass tell a beat from the half of one, hats and snares and voices
        // hardly do: they are half way as often. Where nothing starts there is no beat.
        // How much each counts was counted in songs.
        let u = param("U", 0.0);
        for (values, [most, soon], hard) in [(&heard.low, [2.2f32, 3.0], 0.29f32), (&heard.high, [1.7, 1.6], 0.45), (&heard.onset, [3.7, 1.6], -0.29)] {
            let new = heard.novelty(values, from, from + n);
            for i in 0..n {
                let top = new[i.saturating_sub(1)..(i + 2).min(n)].iter().copied().fold(0.0, f32::max);
                let some = most * (1.0 - (-top / soon).exp());
                odds[i][0] += some - 0.8;
                odds[i][1] += hard * top.min(8.0) - 0.37 + u * (some - 1.2);
                starts[i] += new[i];
            }
        }
        let known = &heard.known[from..from + n];
        for (odds, _) in odds.iter_mut().zip(known).filter(|(_, known)| !**known) {
            *odds = [0.0; 2];
        }
        Self { from, odds, starts, known: known.iter().filter(|k| **k).count() }
    }

    /// How much more frame `f` looks like a beat than like the half of one.
    fn hard(&self, f: f32) -> f32 {
        self.odds.get((f - self.from as f32 + 0.5).max(0.0) as usize).map_or(0.0, |o| o[1])
    }

    /// How much speaks for `even`.
    fn score(&self, even: &Even) -> f32 {
        let sum = |late: f32| {
            let mut x = (even.at + late * even.period - self.from as f32).rem_euclid(even.period);
            let mut sum = [0.0f32; 2];
            while let Some(odds) = self.odds.get((x + 0.5) as usize) {
                sum = [sum[0] + odds[0], sum[1] + odds[1]];
                x += even.period;
            }
            sum
        };
        weigh(even.period, sum(0.0), |part| sum(PARTS[part])[0])
    }

    /// How near a `score` is to what can be found in sound without a beat, 0..1.
    fn thin(&self, score: f32) -> f32 {
        let seconds = self.known as f32 / FPS;
        (1.0 - (score / seconds - EVERY - FIRST / seconds) / 2.0).clamp(0.0, 1.0)
    }

    /// `even` moved and stretched by a hair to where most speaks for it.
    fn refined(&self, even: &Even, now: f32) -> (Even, f32) {
        let zero = even.near(now);
        // So much longer that the first beat is one frame off.
        let hair = even.period / self.odds.len().max(1) as f32;
        let mut best = (*even, f32::MIN);
        for longer in -2..=2 {
            for late in -2..=2 {
                let tried = Even { period: even.period + longer as f32 * hair, at: zero + late as f32 };
                let score = self.score(&tried);
                if score > best.1 {
                    best = (tried, score);
                }
            }
        }
        best
    }

    /// Everything the beat could be, and how much speaks for it. Two frames at a time are
    /// close enough for that.
    fn all(&self, hint: Option<f32>) -> Vec<(Even, f32)> {
        let odds: Vec<[f32; 2]> = self.odds.chunks(2).map(|two| two.iter().fold([f32::MIN; 2], |a, b| [a[0].max(b[0]), a[1].max(b[1])])).collect();
        let n = odds.len() as f32;
        let mut all = Vec::with_capacity(16_000);
        let mut sums: Vec<[f32; 2]> = Vec::with_capacity(64);
        let mut period = param("QUICKEST", QUICKEST) / 2.0;
        while period <= SLOWEST / 2.0 {
            // Most songs are near 120 a minute.
            let usual = (period / 25.0).log2();
            let mut extra = -2.0 * usual * usual;
            if hint.is_some_and(|hint| suits(period * 2.0, hint)) {
                extra += 1.5;
            }
            sums.clear();
            for first in 0..period.ceil() as usize {
                let (mut sum, mut x) = ([0.0f32; 2], first as f32 + 0.5);
                while x < n {
                    let odds = odds[x as usize];
                    sum = [sum[0] + odds[0], sum[1] + odds[1]];
                    x += period;
                }
                sums.push(sum);
            }
            let parts = PARTS.map(|part| ((part * period).round() as usize, (period - part * period).round() as usize));
            for (first, on) in sums.iter().enumerate() {
                let within = |part: usize| {
                    let (on, back) = parts[part];
                    sums[if first + on < sums.len() { first + on } else { first.saturating_sub(back) }][0]
                };
                all.push((Even { period: period * 2.0, at: self.from as f32 + first as f32 * 2.0 + 0.5 }, extra + weigh(period * 2.0, *on, within)));
            }
            period *= 1.0 + 2.0 / n;
        }
        all
    }

    /// `even` moved and stretched a little to lie right on what starts near its beats. What is
    /// near frame `now` counts most.
    fn settle(&self, even: Even, now: f32) -> Even {
        let zero = even.near(now);
        let reach = (even.period * 0.09).clamp(3.0, 6.0) as usize;
        let starts = &self.starts;
        // Which beat, how late what starts there is, and how much that counts.
        let mut found: Vec<[f32; 3]> = Vec::with_capacity(48);
        for k in ((self.from as f32 - zero) / even.period).ceil() as i32.. {
            let x = zero + k as f32 * even.period - self.from as f32;
            let i = (x + 0.5) as usize;
            if i + reach + 1 >= starts.len() {
                break;
            }
            if i < reach + 1 {
                continue;
            }
            let top = (i - reach..=i + reach).max_by(|a, b| starts[*a].total_cmp(&starts[*b])).unwrap_or(i);
            if starts[top] >= 1.0 {
                // Between two frames, to where it leans.
                let (a, b, c) = (starts[top - 1], starts[top], starts[top + 1]);
                found.push([k as f32, top as f32 + (c - a) / (a + b + c) - x, b.min(5.0)]);
            }
        }
        let around = |span: f32| found.iter().map(move |[k, late, much]| (*k, *late, much * (-(k * even.period).abs() / span).exp()));
        let (settles, leans) = (param("SETTLES", SETTLES), param("LEANS", LEANS));
        let (mut w, mut wk, mut wt, mut wkk, mut wkt) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for (k, late, much) in around(settles) {
            w += much;
            wk += much * k;
            wt += much * late;
            wkk += much * k * k;
            wkt += much * k * late;
        }
        if w < 4.0 {
            return even;
        }
        // A few beats that are early or late do not make it another tempo.
        let stiff = 4.0 * w;
        let whole = w * (wkk + stiff) - wk * wk;
        let longer = (w * wkt - wk * wt) / whole;
        // Somebody who plays by hand is a little early or late for a few beats.
        let (much, shift) = around(leans).fold((2.0, 0.0), |sum, (k, late, much)| (sum.0 + much, sum.1 + much * (late - longer * k)));
        Even { period: even.period + longer, at: zero + shift / much }
    }
}

/// Whether a beat of `period` goes with lines that seem to be sung to one of `hint`: how long a
/// bar is can be told from when lines start, but not how many beats there are in it.
fn suits(period: f32, hint: f32) -> bool {
    [0.5, 2.0 / 3.0, 0.75, 1.0, 4.0 / 3.0, 1.5, 2.0].iter().any(|times| (period / (hint * times) - 1.0).abs() < 0.006)
}

/// How far apart the places are at which the beat of a whole song is looked at, and how much of it
/// is looked at around each, in frames.
const STRIDE: usize = 200;
const AROUND: usize = 800;

/// The beat all through a song.
pub(super) struct Through {
    /// Every beat, in frames, up to the end of what was heard.
    pub beats: Vec<f32>,
    /// Frames from one to the next, in the middle of all.
    pub period: f32,
    /// How sure it is, 0..1.
    pub sure: f32,
}

/// The beat all through what was heard of a song: found where it is clearest and followed from
/// there to both ends. `None` where there is no clear one.
pub(super) fn through(heard: &Heard) -> Option<Through> {
    let n = heard.frames();
    let around = param("AROUND", AROUND as f32) as usize;
    let places: Vec<usize> = (STRIDE..n).step_by(STRIDE).collect();
    let look = |follower: &mut Follower, at: usize| {
        let signs = Signs::of(heard, at.saturating_sub(around), (at + around).min(n));
        if signs.known >= LEAST {
            follower.look(&signs, at as f32);
        } else {
            follower.even = follower.even.map(Even::straight);
        }
    };
    let starts = (0..places.len()).step_by(places.len() / 20 + 1).filter_map(|k| {
        let mut follower = Follower::default();
        look(&mut follower, places[k]);
        if follower.even.is_none() {
            look(&mut follower, places[k]);
        }
        follower.even.map(|_| (k, follower))
    });
    let (start, first) = starts.max_by(|a, b| a.1.sure.total_cmp(&b.1.sure))?;
    let mut evens = vec![first.even?; places.len()];
    let mut sure = Vec::new();
    for order in [(start..places.len()).collect::<Vec<_>>(), (0..start).rev().collect()] {
        let mut follower = first.clone();
        for k in order {
            look(&mut follower, places[k]);
            evens[k] = follower.even?;
            sure.push(1.0 - (-follower.sure / 5.0).exp().max(follower.thin));
        }
    }
    let even = |f: f32| evens[((f / STRIDE as f32 + 0.5) as usize).clamp(1, evens.len()) - 1];
    let mut beats = Vec::with_capacity(n / 40);
    let (mut at, mut len) = (even(0.0).at.rem_euclid(even(0.0).period), even(0.0).period);
    while at < n as f32 {
        beats.push(at);
        (at, len) = even(at).next(at, len);
    }
    let mut periods: Vec<f32> = evens.iter().map(|e| e.period).collect();
    periods.sort_by(f32::total_cmp);
    Some(Through { beats, period: periods[periods.len() / 2], sure: sure.iter().sum::<f32>() / sure.len() as f32 })
}

/// Says where the beat of a song is while it plays, from what was heard of it by then.
#[derive(Clone, Default)]
pub struct Follower {
    /// Frames per beat, as the words suggest.
    hint: Option<f32>,
    even: Option<Even>,
    /// How far ahead of anything that says otherwise it is, and how near the little that speaks
    /// for it is to what there always is, 0..1.
    sure: f32,
    thin: f32,
    /// How much more spoke for the beats than for the places between them before what is looked
    /// at now, up to which frame, and how many frames there are from one to the next.
    before: f32,
    weighed: usize,
    pulse: f32,
    /// Whether the song has jumped since the last look.
    anew: bool,
    /// What the last look found that was not believed.
    maybe: Option<Even>,
    /// The beats, in seconds, as they were said, and how hard each is.
    said: Vec<f32>,
    hard: Vec<f32>,
    /// Which of every four of them starts a bar.
    bar: usize,
    /// When it was asked last, in the song.
    last: Option<f32>,
    /// Loudness in decibels of every step so far, and when it was measured last.
    loud: Vec<f32>,
    measured: f32,
    pub probe: Option<[f32; 6]>,
}

impl Follower {
    /// `hint` is how many seconds a beat has as the words suggest it.
    pub fn new(hint: Option<f32>) -> Self {
        Self { hint: hint.map(|h| h * FPS), ..Self::default() }
    }

    /// Whether it is time to look again, `now` seconds into the song.
    pub fn due(&self, now: f32) -> bool {
        let wait = if self.even.is_some() { 1.0 } else { 0.5 };
        self.last.is_none_or(|last| !(last - 0.2..last + wait).contains(&now))
    }

    /// The beat as far as it is known `now` seconds into the song, carried on a few seconds past
    /// it, and with it how unsure it is.
    pub fn follow(&mut self, heard: &Heard, now: f32) -> Option<Music> {
        let jumped = self.last.is_none_or(|last| !(last - 0.2..last + 3.0).contains(&now));
        self.last = Some(now);
        let f = now.max(0.0) * FPS;
        // A little more than is looked at, for what is just being left behind.
        let from = (f as usize).saturating_sub(BACK + 120);
        let to = (f as usize + AHEAD).min(heard.frames());
        if jumped {
            // What was known of another part of the song may not be right here. Its beat is
            // carried on until this part was heard for a while.
            self.even = self.even.map(Even::straight);
            self.sure = self.sure.min(AGREED);
            self.anew = true;
            self.maybe = None;
            self.before *= 0.5;
            self.weighed = from;
        }
        let signs = Signs::of(heard, from, to);
        let was = self.even;
        if signs.known >= LEAST {
            self.look(&signs, f);
        }
        let even = self.even?;
        self.lay(&even, now, jumped || was.is_none());
        Some(self.music(heard, &signs, now))
    }

    /// Looks for the beat in `signs`, and believes what it finds if that is clear enough.
    fn look(&mut self, signs: &Signs, now: f32) {
        self.remember(signs, now);
        let all = signs.all(self.hint);
        let best = |which: &dyn Fn(&Even) -> bool| {
            let best = all.iter().filter(|(even, _)| which(even)).max_by(|a, b| a.1.total_cmp(&b.1));
            best.map(|(even, _)| signs.refined(even, now))
        };
        let other = |found: &Even| best(&|even| !even.agrees(found, now));
        let Some(mut found) = best(&|_| true) else { return };
        let mut rival = other(&found.0);
        if let Some(better) = rival.filter(|rival| rival.1 > found.1) {
            found = better;
            rival = other(&found.0);
        }
        let (found, score) = found;
        let ahead = score - rival.map_or(0.0, |rival| rival.1);
        if let Ok(v) = std::env::var("TRUTH") {
            let v: Vec<f32> = v.split(',').map(|v| v.parse().unwrap()).collect();
            let t = Even { period: v[0], at: v[1] };
            let shift = |by: f32| signs.score(&Even { at: t.at + by * t.period, ..t });
            let refined = |by: f32| signs.refined(&Even { at: t.at + by * t.period, ..t }, now).1;
            let hards = |by: f32| { let mut x = t.near(signs.from as f32) + by * t.period; let (mut a, mut n) = (0.0, 0); while x < signs.from as f32 + signs.odds.len() as f32 { a += signs.hard(x); n += 1; x += t.period; } (a, n) };
            eprintln!("   {:.1}: true {:.1} half {:.1}  refined {:.1} {:.1}  two apart {:.1} {:.1} / {:.1} {:.1}  hard {:?} {:?}", now / FPS, shift(0.0), shift(0.5), refined(0.0), refined(0.5),
                signs.score(&Even { period: 2.0 * t.period, at: t.at }), signs.score(&Even { period: 2.0 * t.period, at: t.at + t.period }), signs.score(&Even { period: 2.0 * t.period, at: t.at + 0.5 * t.period }), signs.score(&Even { period: 2.0 * t.period, at: t.at + 1.5 * t.period }), hards(0.0), hards(0.5));
        }
        if std::env::var("LOOK").is_ok() {
            eprintln!("{:.1}: found {:.1}@{:.1} score {score:.1} per second {:.2}, ahead {ahead:.1} of {:?}; before {:.1} sure {:.1} even {:?}", now / FPS, 6000.0 / found.period, found.near(now) - now, score * 100.0 / signs.known as f32, rival.map(|(e, _)| (6000.0 / e.period, e.near(now) - now)), self.before, self.sure, self.even.map(|e| (6000.0 / e.period, e.near(now) - now)));
        }
        self.probe = Some([found.period, found.near(now), ahead, score * 100.0 / signs.known as f32, signs.known as f32 / 100.0, rival.map_or(0.0, |r| r.0.period)]);
        let again = self.maybe.take().is_some_and(|maybe| maybe.agrees(&found, now));
        self.thin = signs.thin(score);
        if self.thin >= 1.0 {
            // Nothing here is a beat. One known before may well go on below it.
            self.sure *= 0.8;
            return;
        }
        let settled = |even: Even| signs.settle(signs.settle(even, now), now);
        match self.even {
            Some(even) if even.agrees(&found, now) => {
                let ahead = ahead + self.before.max(0.0);
                self.sure += (ahead - self.sure) * param("EASY", 0.4);
                self.even = Some(settled(found.like(&even, now)));
                self.pulse = found.pulse();
            }
            Some(even) => {
                let own = best(&|other| other.agrees(&even, now)).map_or(0.0, |own| own.1);
                let against = score - own - self.before;
                // A song that goes on elsewhere keeps its tempo, but not to the hundredth of a second.
                let times = even.period / found.period;
                let shifted = self.anew && (times / times.round() - 1.0).abs() < 0.03;
                if against > if shifted { AGREED } else { CLEAR } && (again || shifted) {
                    self.believe(settled(found.felt(signs)), &found, ahead);
                } else {
                    self.maybe = Some(found);
                    self.sure = (self.sure - 0.2 * against).max(0.0);
                    self.even = Some(settled(even));
                }
            }
            None if ahead > CLEAR || (again && ahead > AGREED) => self.believe(settled(found.felt(signs)), &found, ahead),
            None => self.maybe = Some(found),
        }
        self.anew = false;
    }

    fn believe(&mut self, even: Even, found: &Even, ahead: f32) {
        self.even = Some(even);
        self.pulse = found.pulse();
        self.sure = ahead;
        self.before = 0.0;
    }

    /// Keeps in mind what spoke for the beat a while ago: where a song has as much between its
    /// beats as on them for some bars, those before tell which is which.
    fn remember(&mut self, signs: &Signs, now: f32) {
        let until = (now as usize).saturating_sub(BACK);
        let since = self.weighed.max(signs.from);
        self.weighed = until;
        let Some(even) = self.even.filter(|_| until > since) else { return };
        let mut x = even.near(since as f32);
        while x < until as f32 {
            if x >= since as f32 {
                self.before += signs.hard(x) - signs.hard(x + self.pulse / 2.0);
            }
            x += self.pulse;
        }
        self.before = (self.before * 0.985).min(MINDED);
    }

    /// Lays the beats to come onto `even`: at once where nobody moves to them yet, else the
    /// next ones come a little sooner or later until they are right.
    fn lay(&mut self, even: &Even, now: f32, at_once: bool) {
        let period = even.period / FPS;
        let kept = self.said.partition_point(|b| *b <= if at_once { now - period } else { now + 0.1 });
        self.said.truncate(kept);
        self.hard.truncate(kept);
        let until = now + CARRIED;
        let grid = |t: f32| even.near(t * FPS) / FPS;
        let (mut t, mut len) = match self.said[..] {
            [] => {
                let first = (even.at / FPS).rem_euclid(period);
                self.said.push(first);
                (first, period)
            }
            [t] => (t, period),
            [.., a, b] => (b, b - a),
        };
        if at_once {
            // Beats nobody heard, up to where the song is now.
            let next = grid(t + period * 0.75);
            (t, len) = (if next > t + period * 0.5 { next } else { next + period }, period);
            if t < until && self.said.last().is_some_and(|b| *b < t) {
                self.said.push(t);
            }
        }
        while t < until {
            len += (period - len).clamp(-EASE * period, EASE * period);
            let off = grid(t + len) - (t + len);
            t += len + off.clamp(-EASE * period, EASE * period);
            self.said.push(t);
        }
    }

    /// What is known by now, for whoever plays to it.
    fn music(&mut self, heard: &Heard, signs: &Signs, now: f32) -> Music {
        let period = self.even.map_or(60.0, |e| e.period);
        let begins = self.said.partition_point(|b| b * FPS < signs.from as f32 + 5.0);
        let frames: Vec<usize> = self.said[begins..].iter().map(|b| (b * FPS + 0.5) as usize).take_while(|f| f + 5 < signs.from + signs.starts.len()).collect();
        // How hard they hit, against the harder ones around.
        let top = |f: usize| signs.starts[f - signs.from - 3..f - signs.from + 4].iter().copied().fold(0.0, f32::max);
        let tops: Vec<f32> = frames.iter().map(|f| top(*f)).collect();
        let most = super::percentile(&tops, 0.9).max(1e-6);
        let strength: Vec<f32> = tops.iter().map(|t| (t / most).min(1.0)).collect();
        self.count(heard, begins, &frames, &strength, period);
        // Those to come are taken to be like those before them at the same place in a bar.
        let like = |i: usize| {
            let same = strength.iter().enumerate().filter(|(k, _)| (begins + k) % 4 == i % 4).map(|(_, s)| *s);
            same.clone().sum::<f32>() / same.count().max(1) as f32
        };
        let doubt = self.doubt(signs, heard, now);
        for i in self.hard.len()..self.said.len() {
            self.hard.push(like(i) * (1.0 - doubt));
        }
        for i in 0..frames.len() {
            if self.said[begins + i] < now - 1.2 {
                self.hard[begins + i] = strength[i];
            } else if self.said[begins + i] > now + 0.1 {
                self.hard[begins + i] = like(begins + i) * (1.0 - doubt);
            }
        }
        let energy = self.loudness(heard, now);
        Music {
            source: Source::Audio,
            tempo: 60.0 * FPS / period,
            downbeats: (0..self.said.len()).filter(|i| i % 4 == self.bar).map(|i| i as u32).collect(),
            beats: self.said.clone(),
            energy,
            strength: self.hard.iter().map(|h| (h * 255.0).round() as u8).collect(),
            doubt,
            ..Music::default()
        }
    }

    /// Finds out which of every four beats starts a bar. It has to be clearly another one to
    /// be counted otherwise than before.
    fn count(&mut self, heard: &Heard, begins: usize, frames: &[usize], strength: &[f32], period: f32) {
        if frames.len() < 8 {
            return;
        }
        let places = heard.places(0, frames, strength, period);
        let fits = |bar: usize| -> f32 { places.iter().enumerate().map(|(i, p)| p[(begins + i + 4 - bar) % 4]).sum() };
        let best = (0..4).max_by(|a, b| fits(*a).total_cmp(&fits(*b))).unwrap_or(0);
        if fits(best) > fits(self.bar) + 3.0 {
            self.bar = best;
        }
    }

    /// How loud the song is up to where the beat is carried on to. Only what may have been heard
    /// since the last look is worked out.
    fn loudness(&mut self, heard: &Heard, now: f32) -> Vec<u8> {
        let ends = (heard.frames() as f32 / FPS).max(now) + CARRIED;
        let steps = (ends / ENERGY_STEP).ceil() as usize + 1;
        let old = ((self.measured.min(now) / ENERGY_STEP) as usize).saturating_sub(3).min(self.loud.len());
        self.measured = now;
        self.loud.truncate(old);
        self.loud.extend((old..steps).map(|k| heard.decibels(k)));
        super::shaped(&self.loud)
    }

    /// How unsure the beat is `now`, 0..1: nothing is sure after a few seconds, nor where the
    /// song was not heard just before.
    fn doubt(&self, signs: &Signs, heard: &Heard, now: f32) -> f32 {
        let f = ((now * FPS) as usize).min(heard.frames());
        let near = heard.known[f.saturating_sub(300)..f].iter().filter(|k| **k).count();
        let short = 0.5 * (1.0 - (signs.known as f32 - LEAST as f32) / 400.0);
        let deaf = if near < 150 { 0.8 } else { 0.0 };
        (-self.sure / 5.0).exp().max(self.thin).max(short).max(deaf).clamp(0.0, 1.0)
    }
}
