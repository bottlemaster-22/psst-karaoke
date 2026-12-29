//! Hearing the song itself.
//!
//! Psst can listen to what it plays. Each 10 ms of the song is boiled down to a few numbers: how
//! much new sound started (over all, low down where the kick and bass live, and higher up where
//! the snare and the voice live) and how loud it is; every 100 ms also which notes sound and how
//! bright it is. The beat, the bars, loudness, drops, sections, key and where the drums come in
//! are worked out from those numbers: while the song plays from the last half minute heard, and
//! once it has been heard from all of it. The numbers are kept per song, so the next time it
//! plays the film is made from the real thing.
//!
//! The cost is one 1024-point FFT per 10 ms of song, a 4096-point one per 100 ms, and a beat
//! tracker over a few thousand numbers now and then: well under one percent of one core.

use std::io::{self, Read, Write};
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

use super::music::{shape_envelope, Feel, HeardSection, Music, Source, ENERGY_STEP};

mod follow;

pub use follow::Follower;

/// Frames per second of song.
pub const FPS: f32 = 100.0;
/// One slow frame (notes and brightness) every this many frames.
pub const SLOW: usize = 10;
const BANDS: usize = 40;
/// The kick and the bass live below this.
const LOW_HZ: f32 = 160.0;
/// The snare's crack and the voice live below this.
const HIGH_HZ: f32 = 5000.0;
/// The shortest and longest beat looked for, in frames: 150 down to 67 beats a minute.
const MIN_PERIOD: f32 = 40.0;
const MAX_PERIOD: f32 = 90.0;
/// How far past what was heard the live beat is carried on, in seconds.
pub const CARRIED: f32 = 8.0;

/// Everything heard of one song: a few numbers for each 10 ms of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// How much new sound starts in each frame.
    pub onset: Vec<f32>,
    /// The same below 160 Hz: the kick and the bass.
    pub low: Vec<f32>,
    /// The same from 160 Hz to 5 kHz: the snare and the voice.
    pub high: Vec<f32>,
    /// Loudness in decibels; NaN where nothing was heard.
    pub loud: Vec<f32>,
    /// Whether the onsets of a frame are known.
    pub known: Vec<bool>,
    /// The notes sounding, every [`SLOW`] frames, the loudest 1.
    pub chroma: Vec<[f32; 12]>,
    /// The spectral centroid in Hz every [`SLOW`] frames; 0 where unknown.
    pub bright: Vec<f32>,
}

/// What the song turned out to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Hearing {
    pub music: Music,
    pub feel: Feel,
    pub sections: Vec<HeardSection>,
    pub key: Option<Key>,
    /// How clearly there is a beat to follow, 0..1.
    pub clarity: f32,
    /// When the drums come in, if the song opens without them for a while.
    pub intro_end: Option<f32>,
    /// How much of the song was heard, 0..1.
    pub coverage: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// 0 is C, 1 is C sharp, up to 11 for B.
    pub tonic: u8,
    pub minor: bool,
    /// How much better this key fits than the next best, about 0..0.3.
    pub clarity: f32,
}

impl Key {
    pub fn name(&self) -> String {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        format!(
            "{} {}",
            NAMES[self.tonic as usize % 12],
            if self.minor { "minor" } else { "major" }
        )
    }
}

/// Listens to audio as it arrives and keeps what it heard.
pub struct Ear {
    heard: Heard,
    rate: u32,
    win: usize,
    slow_win: usize,
    fft: Option<Arc<dyn RealToComplex<f32>>>,
    slow_fft: Option<Arc<dyn RealToComplex<f32>>>,
    hann: Vec<f32>,
    slow_hann: Vec<f32>,
    /// The band of each bin of the fast FFT; `u8::MAX` for none.
    band_of: Vec<u8>,
    used_bands: f32,
    low_band: [bool; BANDS],
    high_band: [bool; BANDS],
    low_count: f32,
    high_count: f32,
    /// The pitch class of each bin of the slow FFT and how much it counts.
    pitch_of: Vec<(u8, f32)>,
    slow_freq: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    slow_input: Vec<f32>,
    slow_spectrum: Vec<Complex<f32>>,
    slow_scratch: Vec<Complex<f32>>,
    run: Option<Run>,
}

/// Audio heard without a break.
struct Run {
    /// Song time of `buf[0]`.
    t0: f64,
    /// Mono samples from `t0` on.
    buf: Vec<f32>,
    /// The next frame to work out.
    next: i64,
    /// The bands of the frame before `next`, when it was worked out in this run.
    prev: Option<[f32; BANDS]>,
}

impl Default for Ear {
    fn default() -> Self {
        Self::new(Heard::default())
    }
}

impl Ear {
    /// Listens on from what was heard before.
    pub fn new(heard: Heard) -> Self {
        Self {
            heard,
            rate: 0,
            win: 0,
            slow_win: 0,
            fft: None,
            slow_fft: None,
            hann: Vec::new(),
            slow_hann: Vec::new(),
            band_of: Vec::new(),
            used_bands: 1.0,
            low_band: [false; BANDS],
            high_band: [false; BANDS],
            low_count: 1.0,
            high_count: 1.0,
            pitch_of: Vec::new(),
            slow_freq: Vec::new(),
            input: Vec::new(),
            spectrum: Vec::new(),
            scratch: Vec::new(),
            slow_input: Vec::new(),
            slow_spectrum: Vec::new(),
            slow_scratch: Vec::new(),
            run: None,
        }
    }

    pub fn heard(&self) -> &Heard {
        &self.heard
    }

    pub fn into_heard(self) -> Heard {
        self.heard
    }

    /// Forgets where the last audio ended, after a seek or a pause.
    pub fn break_off(&mut self) {
        self.run = None;
    }

    fn set_rate(&mut self, rate: u32) {
        self.rate = rate;
        self.win = if rate > 64_000 {
            2048
        } else if rate > 32_000 {
            1024
        } else {
            512
        };
        self.slow_win = self.win * 4;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.win);
        let slow = planner.plan_fft_forward(self.slow_win);
        self.input = fft.make_input_vec();
        self.spectrum = fft.make_output_vec();
        self.scratch = fft.make_scratch_vec();
        self.slow_input = slow.make_input_vec();
        self.slow_spectrum = slow.make_output_vec();
        self.slow_scratch = slow.make_scratch_vec();
        self.fft = Some(fft);
        self.slow_fft = Some(slow);
        self.hann = hann(self.win);
        self.slow_hann = hann(self.slow_win);

        // Bands evenly spaced in pitch as the ear hears it, 30 Hz to 12 kHz.
        let mel = |f: f32| 2595.0 * (1.0 + f / 700.0).log10();
        let top = 12_000f32.min(rate as f32 / 2.0);
        let (m0, m1) = (mel(30.0), mel(top));
        let bin_hz = rate as f32 / self.win as f32;
        let mut counts = [0u32; BANDS];
        self.band_of = (0..=self.win / 2)
            .map(|k| {
                let f = k as f32 * bin_hz;
                if !(30.0..top).contains(&f) {
                    return u8::MAX;
                }
                let b = (((mel(f) - m0) / (m1 - m0)) * BANDS as f32) as usize;
                let b = b.min(BANDS - 1);
                counts[b] += 1;
                b as u8
            })
            .collect();
        let inverse = |m: f32| 700.0 * (10f32.powf(m / 2595.0) - 1.0);
        self.used_bands = counts.iter().filter(|&&c| c > 0).count().max(1) as f32;
        for (b, &count) in counts.iter().enumerate() {
            let centre = inverse(m0 + (b as f32 + 0.5) / BANDS as f32 * (m1 - m0));
            self.low_band[b] = count > 0 && centre < LOW_HZ;
            self.high_band[b] = count > 0 && (LOW_HZ..HIGH_HZ).contains(&centre);
        }
        self.low_count = self.low_band.iter().filter(|&&b| b).count().max(1) as f32;
        self.high_count = self.high_band.iter().filter(|&&b| b).count().max(1) as f32;

        let slow_hz = rate as f32 / self.slow_win as f32;
        self.slow_freq = (0..=self.slow_win / 2)
            .map(|k| k as f32 * slow_hz)
            .collect();
        self.pitch_of = self
            .slow_freq
            .iter()
            .map(|&f| {
                if !(110.0..5000.0).contains(&f) {
                    return (u8::MAX, 0.0);
                }
                // Semitones above C0.
                let semis = 12.0 * (f / 16.351_6).log2();
                let nearest = semis.round();
                let off = (semis - nearest).abs();
                // High notes are mostly overtones; let the low and middle count most.
                let weight = (1.0 - off * 1.5) * if f > 2000.0 { 0.5 } else { 1.0 };
                ((nearest as i64).rem_euclid(12) as u8, weight.max(0.0))
            })
            .collect();
    }

    /// Hears `samples`, interleaved with `channels` channels at `rate`, the first of which plays
    /// at song time `at` seconds.
    pub fn push(&mut self, at: f64, samples: &[f32], channels: usize, rate: u32) {
        if channels == 0 || rate < 8000 || samples.len() < channels {
            return;
        }
        if rate != self.rate {
            self.set_rate(rate);
            self.run = None;
        }
        let r = rate as f64;
        let follows = self
            .run
            .as_ref()
            .is_some_and(|run| (at - (run.t0 + run.buf.len() as f64 / r)).abs() < 0.04);
        if !follows {
            let margin = self.slow_win as f64 / 2.0 / r;
            let next = ((at + margin) * FPS as f64).ceil() as i64;
            self.run = Some(Run {
                t0: at,
                buf: Vec::with_capacity(self.slow_win * 4),
                next: next.max(0),
                prev: None,
            });
        }
        if let Some(run) = &mut self.run {
            let scale = 1.0 / channels as f32;
            run.buf.extend(
                samples
                    .chunks_exact(channels)
                    .map(|c| c.iter().sum::<f32>() * scale),
            );
        }
        self.work();
    }

    fn work(&mut self) {
        let Some(mut run) = self.run.take() else {
            return;
        };
        let r = self.rate as f64;
        loop {
            let f = run.next;
            let centre = ((f as f64 / FPS as f64 - run.t0) * r).round() as i64;
            let slow = (f as usize).is_multiple_of(SLOW);
            let reach = if slow { self.slow_win } else { self.win } as i64 / 2;
            if centre + reach > run.buf.len() as i64 {
                break;
            }
            let start = centre - self.win as i64 / 2;
            if start < 0 {
                run.next += 1;
                run.prev = None;
                continue;
            }
            let start = start as usize;
            let mut prev = run.prev.take();
            self.frame(f as usize, &run.buf[start..start + self.win], &mut prev);
            run.prev = prev;
            if slow {
                let s = centre - self.slow_win as i64 / 2;
                if s >= 0 {
                    let s = s as usize;
                    self.slow_frame(f as usize / SLOW, &run.buf[s..s + self.slow_win]);
                }
            }
            run.next += 1;
        }
        // Let go of what no later frame needs.
        let centre = ((run.next as f64 / FPS as f64 - run.t0) * r).round() as i64;
        let keep_from = centre - self.slow_win as i64 / 2 - 1;
        if keep_from > self.slow_win as i64 {
            let n = keep_from as usize;
            run.buf.drain(..n);
            run.t0 += n as f64 / r;
        }
        self.run = Some(run);
    }

    fn frame(&mut self, f: usize, x: &[f32], prev: &mut Option<[f32; BANDS]>) {
        let Some(fft) = self.fft.clone() else {
            return;
        };
        let mut power = 0.0f32;
        for ((slot, &s), &w) in self.input.iter_mut().zip(x).zip(&self.hann) {
            *slot = s * w;
            power += s * s;
        }
        if fft
            .process_with_scratch(&mut self.input, &mut self.spectrum, &mut self.scratch)
            .is_err()
        {
            return;
        }
        let mut bands = [0.0f32; BANDS];
        for (c, &b) in self.spectrum.iter().zip(&self.band_of) {
            if b != u8::MAX {
                bands[b as usize] += c.norm_sqr();
            }
        }
        // Log-compressed magnitude: a louder playback volume only adds a constant, which the
        // differences below don't see.
        let norm = 4.0 / self.win as f32;
        for b in &mut bands {
            *b = (1.0 + 1000.0 * b.sqrt() * norm).ln();
        }
        self.heard.reach(f);
        self.heard.loud[f] = 10.0 * (power / x.len() as f32 + 1e-12).log10();
        if let Some(p) = prev {
            let (mut all, mut low, mut high) = (0.0f32, 0.0f32, 0.0f32);
            for b in 0..BANDS {
                let d = (bands[b] - p[b]).max(0.0);
                all += d;
                if self.low_band[b] {
                    low += d;
                } else if self.high_band[b] {
                    high += d;
                }
            }
            self.heard.onset[f] = all / self.used_bands;
            self.heard.low[f] = low / self.low_count;
            self.heard.high[f] = high / self.high_count;
            self.heard.known[f] = true;
        }
        *prev = Some(bands);
    }

    fn slow_frame(&mut self, k: usize, x: &[f32]) {
        let Some(fft) = self.slow_fft.clone() else {
            return;
        };
        let mut power = 0.0f32;
        for ((slot, &s), &w) in self.slow_input.iter_mut().zip(x).zip(&self.slow_hann) {
            *slot = s * w;
            power += s * s;
        }
        if fft
            .process_with_scratch(
                &mut self.slow_input,
                &mut self.slow_spectrum,
                &mut self.slow_scratch,
            )
            .is_err()
        {
            return;
        }
        let mut chroma = [0.0f32; 12];
        let (mut num, mut den) = (0.0f32, 0.0f32);
        for ((c, &f), &(pc, w)) in self
            .slow_spectrum
            .iter()
            .zip(&self.slow_freq)
            .zip(&self.pitch_of)
        {
            let m = c.norm();
            if (60.0..11_000.0).contains(&f) {
                num += f * m;
                den += m;
            }
            if pc < 12 {
                chroma[pc as usize] += m * w;
            }
        }
        let quiet = power / x.len() as f32 <= 1e-7;
        let top = chroma.iter().copied().fold(0.0f32, f32::max);
        if quiet || top <= 1e-9 {
            chroma = [0.0; 12];
        } else {
            for c in &mut chroma {
                *c /= top;
            }
        }
        self.heard.reach_slow(k);
        self.heard.chroma[k] = chroma;
        self.heard.bright[k] = if den > 1e-9 && !quiet { num / den } else { 0.0 };
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos())
        .collect()
}

const MAGIC: &[u8; 8] = b"PSSTEAR1";

impl Heard {
    /// Frames worked out so far, heard or not.
    pub fn frames(&self) -> usize {
        self.onset.len()
    }

    /// Seconds of the song heard.
    pub fn seconds(&self) -> f32 {
        self.known.iter().filter(|&&k| k).count() as f32 / FPS
    }

    /// How much of a song `duration` seconds long was heard, 0..1.
    pub fn coverage(&self, duration: f32) -> f32 {
        (self.seconds() / duration.max(1.0)).min(1.0)
    }

    fn reach(&mut self, f: usize) {
        if self.onset.len() <= f {
            let n = f + 1;
            self.onset.resize(n, 0.0);
            self.low.resize(n, 0.0);
            self.high.resize(n, 0.0);
            self.loud.resize(n, f32::NAN);
            self.known.resize(n, false);
        }
    }

    fn reach_slow(&mut self, k: usize) {
        if self.chroma.len() <= k {
            self.chroma.resize(k + 1, [0.0; 12]);
            self.bright.resize(k + 1, 0.0);
        }
    }

    /// Writes what was heard compactly: a byte per number.
    pub fn save(&self, w: &mut impl Write) -> io::Result<()> {
        let n = self.frames();
        let slow = self.chroma.len();
        w.write_all(MAGIC)?;
        w.write_all(&(n as u32).to_le_bytes())?;
        w.write_all(&(slow as u32).to_le_bytes())?;
        for values in [&self.onset, &self.low, &self.high] {
            let scale = byte_scale(values, &self.known);
            w.write_all(&scale.to_le_bytes())?;
            let bytes: Vec<u8> = values
                .iter()
                .map(|&v| (v / scale).round().clamp(0.0, 255.0) as u8)
                .collect();
            w.write_all(&bytes)?;
        }
        let loud: Vec<u8> = self
            .loud
            .iter()
            .map(|&db| {
                if db.is_finite() {
                    ((db + 100.0) * 2.5).round().clamp(1.0, 255.0) as u8
                } else {
                    0
                }
            })
            .collect();
        w.write_all(&loud)?;
        let mut bits = vec![0u8; n.div_ceil(8)];
        for (i, &k) in self.known.iter().enumerate() {
            if k {
                bits[i / 8] |= 1 << (i % 8);
            }
        }
        w.write_all(&bits)?;
        let mut notes = Vec::with_capacity(slow * 13);
        for (c, &b) in self.chroma.iter().zip(&self.bright) {
            notes.extend(
                c.iter()
                    .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
            );
            notes.push((b / 50.0).round().clamp(0.0, 255.0) as u8);
        }
        w.write_all(&notes)
    }

    pub fn load(r: &mut impl Read) -> io::Result<Heard> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "not a heard file");
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(bad());
        }
        let mut word = [0u8; 4];
        r.read_exact(&mut word)?;
        let n = u32::from_le_bytes(word) as usize;
        r.read_exact(&mut word)?;
        let slow = u32::from_le_bytes(word) as usize;
        // An hour of song at most.
        if n > 3600 * FPS as usize || slow > n / SLOW + 2 {
            return Err(bad());
        }
        let read_values = |r: &mut dyn Read| -> io::Result<Vec<f32>> {
            let mut word = [0u8; 4];
            r.read_exact(&mut word)?;
            let scale = f32::from_le_bytes(word);
            let mut bytes = vec![0u8; n];
            r.read_exact(&mut bytes)?;
            Ok(bytes.iter().map(|&b| b as f32 * scale).collect())
        };
        let onset = read_values(r)?;
        let low = read_values(r)?;
        let high = read_values(r)?;
        let mut loud = vec![0u8; n];
        r.read_exact(&mut loud)?;
        let loud = loud
            .iter()
            .map(|&b| {
                if b == 0 {
                    f32::NAN
                } else {
                    b as f32 / 2.5 - 100.0
                }
            })
            .collect();
        let mut bits = vec![0u8; n.div_ceil(8)];
        r.read_exact(&mut bits)?;
        let known = (0..n).map(|i| bits[i / 8] & (1 << (i % 8)) != 0).collect();
        let mut notes = vec![0u8; slow * 13];
        r.read_exact(&mut notes)?;
        let mut chroma = Vec::with_capacity(slow);
        let mut bright = Vec::with_capacity(slow);
        for row in notes.chunks_exact(13) {
            let mut c = [0.0f32; 12];
            for (slot, &b) in c.iter_mut().zip(row) {
                *slot = b as f32 / 255.0;
            }
            chroma.push(c);
            bright.push(row[12] as f32 * 50.0);
        }
        Ok(Heard {
            onset,
            low,
            high,
            loud,
            known,
            chroma,
            bright,
        })
    }

    /// Works out everything from all that was heard of a song `duration` seconds long; `None`
    /// until at least twenty seconds of it were heard.
    pub fn hear(&self, duration: f32) -> Option<Hearing> {
        if self.seconds() < 20.0 {
            return None;
        }
        let duration = duration.max(self.frames() as f32 / FPS);
        let n = self.frames();
        let beats = self.beats(0, n, None);
        let energy = self.energy(duration);
        let mut music = Music {
            source: Source::None,
            energy,
            ..Music::default()
        };
        let mut clarity = 0.0;
        let mut ratio = 1.0;
        let mut intro_end = None;
        if let Some(b) = &beats {
            clarity = b.clarity;
            ratio = b.ratio;
            fill_beats(&mut music, b, self, duration);
            intro_end = self.intro_end(b);
        }
        let sections = self.sections(&music, duration);
        music.hits = self.hits(&music, &sections, duration);
        let key = self.key();
        let feel = self.feel(&music, key, ratio, duration);
        Some(Hearing {
            music,
            feel,
            sections,
            key,
            clarity,
            intro_end,
            coverage: self.coverage(duration),
        })
    }
}

/// The scale that puts the loudest values that matter near 250.
fn byte_scale(values: &[f32], known: &[bool]) -> f32 {
    let mut v: Vec<f32> = values
        .iter()
        .zip(known)
        .filter(|(_, &k)| k)
        .map(|(&v, _)| v)
        .collect();
    if v.is_empty() {
        return 1.0;
    }
    v.sort_by(f32::total_cmp);
    let top = v[((v.len() as f32 * 0.999) as usize).min(v.len() - 1)];
    (top / 250.0).max(1e-6)
}

/// The beat of a stretch of song.
struct Beats {
    /// Frames per beat.
    period: f32,
    /// The frame of each beat.
    frames: Vec<usize>,
    /// The same, to the fraction of a frame.
    exact: Vec<f32>,
    /// How hard each beat hits, 0..1.
    strength: Vec<f32>,
    /// The beats that start a bar, as indices into `frames`.
    downbeats: Vec<u32>,
    clarity: f32,
    /// How much more starts on the beat than off it.
    ratio: f32,
}

/// Fills in `music`'s beat from `b`, carried on at the same pace to `duration`.
fn fill_beats(music: &mut Music, b: &Beats, heard: &Heard, duration: f32) {
    let mut times: Vec<f32> = b.exact.iter().map(|f| f / FPS).collect();
    let mut strength: Vec<u8> = b
        .strength
        .iter()
        .map(|&s| (s * 255.0).round() as u8)
        .collect();
    let mut downbeats = b.downbeats.clone();
    let step = b.period / FPS;
    // Carry the beat on past what was heard, and past the start back to zero.
    if let Some(&last) = times.last() {
        let bar_of_last = downbeats
            .last()
            .map(|&d| (times.len() as u32 - 1 - d) as usize % 4);
        let mut t = last + step;
        let mut k = bar_of_last.map_or(1, |p| p + 1);
        while t < duration {
            if k.is_multiple_of(4) && bar_of_last.is_some() {
                downbeats.push(times.len() as u32);
            }
            times.push(t);
            // Unheard beats pulse gently.
            let f = (t * FPS) as usize;
            strength.push(if heard.known.get(f).copied().unwrap_or(false) {
                90
            } else {
                110
            });
            t += step;
            k += 1;
        }
    }
    if let Some(&first) = times.first() {
        let mut before = Vec::new();
        let mut t = first - step;
        while t >= 0.0 {
            before.push(t);
            t -= step;
        }
        if !before.is_empty() {
            before.reverse();
            let shift = before.len() as u32;
            strength.splice(0..0, std::iter::repeat_n(60u8, before.len()));
            // Keep bars of four reaching back.
            let mut lead = Vec::new();
            if let Some(&d0) = downbeats.first() {
                let mut d = d0 as i64 + shift as i64 - 4;
                while d >= 0 {
                    lead.push(d as u32);
                    d -= 4;
                }
                lead.reverse();
            }
            for d in &mut downbeats {
                *d += shift;
            }
            downbeats.splice(0..0, lead);
            before.extend(times);
            times = before;
        }
    }
    music.source = Source::Audio;
    music.tempo = 60.0 * FPS / b.period;
    music.beats = times;
    music.downbeats = downbeats;
    music.strength = strength;
}

impl Heard {
    /// Onsets, of all sound or of some of it, with the slow swell taken out, so only what
    /// sticks out of its surroundings counts, scaled so the typical onset is about 1.
    fn novelty(&self, onset: &[f32], from: usize, to: usize) -> Vec<f32> {
        let n = to - from;
        let x: Vec<f32> = (from..to)
            .map(|i| if self.known[i] { onset[i] } else { 0.0 })
            .collect();
        let mut sum = vec![0.0f64; n + 1];
        let mut count = vec![0u32; n + 1];
        for i in 0..n {
            sum[i + 1] = sum[i] + x[i] as f64;
            count[i + 1] = count[i] + self.known[from + i] as u32;
        }
        let radius = 50;
        let mut y: Vec<f32> = (0..n)
            .map(|i| {
                if !self.known[from + i] {
                    return 0.0;
                }
                let a = i.saturating_sub(radius);
                let b = (i + radius + 1).min(n);
                let c = (count[b] - count[a]).max(1) as f64;
                let mean = ((sum[b] - sum[a]) / c) as f32;
                (x[i] - mean).max(0.0)
            })
            .collect();
        let (mut sq, mut c) = (0.0f64, 0u32);
        for (v, &k) in y.iter().zip(&self.known[from..to]) {
            if k {
                sq += (v * v) as f64;
                c += 1;
            }
        }
        let rms = (sq / c.max(1) as f64).sqrt() as f32;
        if rms > 1e-9 {
            for v in &mut y {
                *v /= rms;
            }
        }
        y
    }

    fn beats(&self, from: usize, to: usize, prefer: Option<f32>) -> Option<Beats> {
        if to <= from + 4 * MAX_PERIOD as usize {
            return None;
        }
        let known = &self.known[from..to];
        let n = to - from;
        let o = self.novelty(&self.onset, from, to);
        let max_lag = (MAX_PERIOD * 2.0) as usize + 4;
        let ac = autocorrelate(&o, known, max_lag);
        let (period, _) = find_period(&ac, prefer);
        let local = smooth(&o, (period / 32.0).max(1.0));
        let mut frames = track(&local, period, 100.0);
        if frames.len() < 4 {
            return None;
        }
        self.onto_the_kick(from, &mut frames, &o, period);
        let mut exact: Option<Vec<f32>> = None;
        let mut period = period;
        if std::env::var("DP").is_err() {
            if let Some(t) = follow::through(self) {
                let sits = |frames: &mut dyn Iterator<Item = usize>| {
                    let (mut on, mut all) = (0, 0);
                    for f in frames.filter(|f| known[*f]) {
                        on += (o[f.saturating_sub(2)..(f + 3).min(n)].iter().any(|o| *o > 1.0)) as usize;
                        all += 1;
                    }
                    on as f32 / all.max(1) as f32
                };
                let (even, tracked) = (sits(&mut t.beats.iter().map(|b| (b.round() as usize).min(n - 1))), sits(&mut frames.iter().copied()));
                if std::env::var("SITS").is_ok() { println!("     sure {:.2} sits {even:.2} tracked {tracked:.2}", t.sure); }
                frames = t.beats.iter().map(|b| (b.round() as usize).min(n - 1)).collect();
                exact = Some(t.beats);
                period = t.period;
            }
        }

        // How hard each beat hits: the biggest onset right at it.
        let peak = |f: usize| -> f32 {
            let a = f.saturating_sub(3);
            let b = (f + 4).min(o.len());
            o[a..b].iter().copied().fold(0.0, f32::max)
        };
        let raw: Vec<f32> = frames.iter().map(|&f| peak(f)).collect();
        let heard_raw: Vec<f32> = frames
            .iter()
            .zip(&raw)
            .filter(|(&f, _)| known[f])
            .map(|(_, &s)| s)
            .collect();
        let top = percentile(&heard_raw, 0.9).max(1e-6);
        let strength: Vec<f32> = raw.iter().map(|&s| (s / top).clamp(0.0, 1.0)).collect();

        // How much more starts on the beat than between beats.
        let mut on = 0.0f32;
        let mut off = 0.0f32;
        let mut count = 0;
        for &f in &frames {
            if !known[f] {
                continue;
            }
            on += peak(f);
            let mut between = 0.0;
            for q in [0.25f32, 0.5, 0.75] {
                let g = f + (period * q).round() as usize;
                if g < o.len() {
                    between += peak(g);
                }
            }
            off += between / 3.0;
            count += 1;
        }
        let ratio = if count > 0 { on / off.max(1e-6) } else { 1.0 };
        // A beat worth following stands out of the autocorrelation, and most of its beats land
        // on something: sparse sounds (a voice alone, a dog) give the tracker onsets to land
        // on, but only now and then and with no steady pulse behind them.
        let base: f32 = ac[20..=max_lag].iter().sum::<f32>() / (max_lag - 19) as f32;
        let prominence = sample(&ac, period) - base;
        let heard_beats = frames.iter().filter(|&&f| known[f]).count().max(1) as f32;
        let solid = frames
            .iter()
            .zip(&strength)
            .filter(|(&f, &s)| known[f] && s >= 0.25)
            .count() as f32
            / heard_beats;
        let clarity = (((prominence - 0.08) / 0.1).clamp(0.0, 1.0)
            * ((solid - 0.45) / 0.3).clamp(0.0, 1.0))
        .sqrt();

        let downbeats = self.downbeats(from, &frames, &strength, period);
        Some(Beats {
            period,
            exact: exact.unwrap_or_else(|| frames.iter().map(|&f| (f + from) as f32).collect()),
            frames: frames.iter().map(|&f| f + from).collect(),
            strength,
            downbeats,
            clarity,
            ratio,
        })
    }

    /// Heads nod on the kick. A tracker following everything that starts can as well land on
    /// the snare between the kicks, a backbeat that makes every move on the beat look late or
    /// early; when the kick lands between the beats found more than on them, the beats move
    /// half a beat onto it.
    fn onto_the_kick(&self, from: usize, frames: &mut Vec<usize>, o: &[f32], period: f32) {
        let n = o.len();
        let half = (period * 0.5).round() as usize;
        let peak = |v: &[f32], f: usize| -> f32 {
            let a = (from + f).saturating_sub(3);
            let b = (from + f + 4).min(from + n).min(v.len());
            (a..b).filter(|&i| self.known[i]).map(|i| v[i]).fold(0.0, f32::max)
        };
        let (mut on, mut off, mut count) = (0.0f32, 0.0f32, 0);
        for &f in frames.iter() {
            if f + half >= n || !self.known[from + f] {
                continue;
            }
            on += peak(&self.low, f);
            off += peak(&self.low, f + half);
            count += 1;
        }
        if count < 8 || off <= on * 1.25 {
            return;
        }
        // Moved, and each settled on the strongest start within a few frames, kick first.
        let settle = |f: usize| -> usize {
            let a = f.saturating_sub(3);
            let b = (f + 4).min(n);
            (a..b)
                .max_by(|&x, &y| {
                    let sx = o[x] + 2.0 * self.low[from + x];
                    let sy = o[y] + 2.0 * self.low[from + y];
                    sx.total_cmp(&sy)
                })
                .unwrap_or(f)
        };
        let mut moved: Vec<usize> = Vec::with_capacity(frames.len() + 1);
        if let Some(&first) = frames.first() {
            if first >= half {
                moved.push(settle(first - half));
            }
        }
        for &f in frames.iter() {
            if f + half < n {
                let g = settle(f + half);
                if moved.last().is_none_or(|&last| g > last) {
                    moved.push(g);
                }
            }
        }
        if moved.len() >= 4 {
            *frames = moved;
        }
    }

    /// How well each beat fits each place in a bar: the kick tends to land on one and three, the
    /// snare on two and four, and the chords change on one.
    fn places(&self, from: usize, frames: &[usize], strength: &[f32], period: f32) -> Vec<[f32; 4]> {
        let peak = |v: &[f32], f: usize| -> f32 {
            let f = f + from;
            let a = f.saturating_sub(4);
            let b = (f + 5).min(v.len());
            (a..b)
                .filter(|&i| self.known[i])
                .map(|i| v[i])
                .fold(0.0, f32::max)
        };
        let kick: Vec<f32> = frames.iter().map(|&f| peak(&self.low, f)).collect();
        let snare: Vec<f32> = frames.iter().map(|&f| peak(&self.high, f)).collect();
        let kick_top = percentile(&kick, 0.9).max(1e-6);
        let snare_top = percentile(&snare, 0.9).max(1e-6);
        // How much the notes change at each beat.
        let span = (period * 2.0) as usize;
        let change: Vec<f32> = frames
            .iter()
            .map(|&f| {
                let f = f + from;
                let before = self.mean_chroma(f.saturating_sub(span), f);
                let after = self.mean_chroma(f, f + span);
                match (before, after) {
                    (Some(a), Some(b)) => 1.0 - cosine(&a, &b),
                    _ => 0.0,
                }
            })
            .collect();
        let change_top = percentile(&change, 0.9).max(1e-6);
        (0..frames.len())
            .map(|i| {
                let d = kick[i] / kick_top - snare[i] / snare_top;
                let c = (change[i] / change_top).min(1.5);
                [d + 0.8 * c + 0.2 * strength[i], -d, 0.5 * d, -d]
            })
            .collect()
    }

    /// The beats that start a bar: bars of four, allowed to slip now and then.
    fn downbeats(&self, from: usize, frames: &[usize], strength: &[f32], period: f32) -> Vec<u32> {
        let n = frames.len();
        if n < 8 {
            return Vec::new();
        }
        let emit = self.places(from, frames, strength, period);
        // Viterbi over where in the bar each beat falls.
        let slip = 2.5;
        let mut score = emit[0];
        let mut back = vec![[0u8; 4]; n];
        for i in 1..n {
            let mut next = [f32::MIN; 4];
            for s in 0..4 {
                for (p, &ps) in score.iter().enumerate() {
                    let cost = if (p + 1) % 4 == s { 0.0 } else { slip };
                    let v = ps - cost;
                    if v > next[s] {
                        next[s] = v;
                        back[i][s] = p as u8;
                    }
                }
                next[s] += emit[i][s];
            }
            score = next;
        }
        let mut s = (0..4)
            .max_by(|&a, &b| score[a].total_cmp(&score[b]))
            .unwrap_or(0);
        let mut states = vec![0u8; n];
        for i in (0..n).rev() {
            states[i] = s as u8;
            s = back[i][s] as usize;
        }
        states
            .iter()
            .enumerate()
            .filter(|(_, &s)| s == 0)
            .map(|(i, _)| i as u32)
            .collect()
    }

    fn mean_chroma(&self, a: usize, b: usize) -> Option<[f32; 12]> {
        let (ka, kb) = (a / SLOW, (b / SLOW).min(self.chroma.len()));
        let mut out = [0.0f32; 12];
        let mut any = false;
        for c in self.chroma.get(ka..kb)? {
            if c.iter().any(|&v| v > 0.0) {
                any = true;
                for (o, &v) in out.iter_mut().zip(c) {
                    *o += v;
                }
            }
        }
        any.then_some(out)
    }

    /// Loudness in decibels of the `k`th [`ENERGY_STEP`] of the song; NaN where none of it was heard.
    fn decibels(&self, k: usize) -> f32 {
        let per = (ENERGY_STEP * FPS).round() as usize;
        let (mut p, mut c) = (0.0f64, 0);
        for &v in self.loud.iter().skip(k * per).take(per) {
            if v.is_finite() {
                p += 10f64.powf(v as f64 / 10.0);
                c += 1;
            }
        }
        if c == 0 {
            f32::NAN
        } else {
            (10.0 * (p / c as f64).log10()) as f32
        }
    }

    /// Loudness every [`ENERGY_STEP`] seconds, 0..255, over the whole song.
    fn energy(&self, duration: f32) -> Vec<u8> {
        let steps = (duration / ENERGY_STEP).ceil() as usize + 1;
        let db: Vec<f32> = (0..steps).map(|k| self.decibels(k)).collect();
        shaped(&db)
    }

    /// Sections: where the sound changes for good, on bar lines, at least four bars apart.
    fn sections(&self, music: &Music, duration: f32) -> Vec<HeardSection> {
        let bars: Vec<f32> = music
            .downbeats
            .iter()
            .filter_map(|&d| music.beats.get(d as usize).copied())
            .collect();
        if bars.len() < 12 {
            return Vec::new();
        }
        // Each bar's sound: loudness, onsets low and high, and its notes.
        let mut feats: Vec<Vec<f32>> = Vec::with_capacity(bars.len());
        let mut heard_bar = Vec::with_capacity(bars.len());
        let mut bar_db = Vec::with_capacity(bars.len());
        for (j, &start) in bars.iter().enumerate() {
            let end = bars.get(j + 1).copied().unwrap_or(duration);
            let (a, b) = (
                (start * FPS) as usize,
                ((end * FPS) as usize).min(self.frames()),
            );
            let (mut p, mut on, mut lo, mut hi, mut c) = (0.0f64, 0.0, 0.0, 0.0, 0);
            for i in a..b {
                if self.known[i] {
                    p += 10f64.powf(self.loud[i] as f64 / 10.0);
                    on += self.onset[i];
                    lo += self.low[i];
                    hi += self.high[i];
                    c += 1;
                }
            }
            heard_bar.push(c * 2 > b.saturating_sub(a));
            let c = c.max(1) as f32;
            let db = (10.0 * (p / c as f64 + 1e-12).log10()) as f32;
            bar_db.push(db);
            let mut f = vec![db, on / c, lo / c, hi / c];
            let notes = self.mean_chroma(a, b).unwrap_or([0.0; 12]);
            let norm = notes.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
            f.extend(notes.iter().map(|v| v / norm));
            feats.push(f);
        }
        // Standardise the first four so each counts about the same as the notes.
        for d in 0..4 {
            let vals: Vec<f32> = feats.iter().map(|f| f[d]).collect();
            let mean = vals.iter().sum::<f32>() / vals.len() as f32;
            let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / vals.len() as f32)
                .sqrt()
                .max(1e-6);
            for f in &mut feats {
                f[d] = (f[d] - mean) / sd * 0.5;
            }
        }
        let k = 4usize;
        let novelty: Vec<f32> = (0..bars.len())
            .map(|j| {
                if j < 2 || j + 2 > bars.len() || !heard_bar[j] {
                    return 0.0;
                }
                let a = j.saturating_sub(k);
                let b = (j + k).min(bars.len());
                let mean = |r: std::ops::Range<usize>| -> Vec<f32> {
                    let mut m = vec![0.0f32; feats[0].len()];
                    for f in &feats[r.clone()] {
                        for (x, y) in m.iter_mut().zip(f) {
                            *x += y;
                        }
                    }
                    m.iter().map(|x| x / r.len() as f32).collect()
                };
                let (x, y) = (mean(a..j), mean(j..b));
                x.iter()
                    .zip(&y)
                    .map(|(p, q)| (p - q).powi(2))
                    .sum::<f32>()
                    .sqrt()
            })
            .collect();
        let mean = novelty.iter().sum::<f32>() / novelty.len() as f32;
        let sd =
            (novelty.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / novelty.len() as f32).sqrt();
        let mut cuts: Vec<usize> = Vec::new();
        let mut order: Vec<usize> = (0..bars.len()).collect();
        order.sort_by(|&a, &b| novelty[b].total_cmp(&novelty[a]));
        for j in order {
            if novelty[j] <= mean + 0.6 * sd {
                break;
            }
            let local_max =
                (j.saturating_sub(2)..(j + 3).min(bars.len())).all(|i| novelty[i] <= novelty[j]);
            if local_max && cuts.iter().all(|&c| c.abs_diff(j) >= 4) {
                cuts.push(j);
            }
        }
        cuts.sort_unstable();
        let song_db = {
            let heard: Vec<f32> = bar_db
                .iter()
                .zip(&heard_bar)
                .filter(|(_, &h)| h)
                .map(|(&d, _)| d)
                .collect();
            heard.iter().sum::<f32>() / heard.len().max(1) as f32
        };
        let mut starts = vec![0usize];
        starts.extend(cuts);
        let mut out = Vec::with_capacity(starts.len());
        for (i, &j) in starts.iter().enumerate() {
            let end_bar = starts.get(i + 1).copied().unwrap_or(bars.len());
            let start = if j == 0 { 0.0 } else { bars[j] };
            let end = if end_bar >= bars.len() {
                duration
            } else {
                bars[end_bar]
            };
            let dbs: Vec<f32> = (j..end_bar)
                .filter(|&b| heard_bar[b])
                .map(|b| bar_db[b])
                .collect();
            let loudness = if dbs.is_empty() {
                0.0
            } else {
                dbs.iter().sum::<f32>() / dbs.len() as f32 - song_db
            };
            out.push(HeardSection {
                start,
                end,
                loudness,
            });
        }
        out
    }

    /// Drops and hard hits: the sound jumping up after something quieter, or one onset far
    /// bigger than any around it. Kept two seconds apart, and rare.
    fn hits(&self, music: &Music, sections: &[HeardSection], duration: f32) -> Vec<f32> {
        let per = (ENERGY_STEP * FPS).round() as usize;
        let steps = self.frames() / per;
        if steps < 20 {
            return Vec::new();
        }
        let db: Vec<f32> = (0..steps)
            .map(|k| {
                let (mut p, mut c) = (0.0f64, 0);
                for i in k * per..(k + 1) * per {
                    if self.known[i] {
                        p += 10f64.powf(self.loud[i] as f64 / 10.0);
                        c += 1;
                    }
                }
                if c == 0 {
                    f32::NAN
                } else {
                    (10.0 * (p / c as f64).log10()) as f32
                }
            })
            .collect();
        let heard_db: Vec<f32> = db.iter().copied().filter(|v| v.is_finite()).collect();
        let loud_enough = percentile(&heard_db, 0.55);
        let o = self.novelty(&self.onset, 0, self.frames());
        let snap = |t: f32| music.snap(t, 0.12).unwrap_or(t);
        let mean = |r: std::ops::Range<usize>| -> Option<f32> {
            let v = db.get(r)?;
            v.iter()
                .all(|x| x.is_finite())
                .then(|| v.iter().sum::<f32>() / v.len() as f32)
        };
        let mut hits: Vec<(f32, f32)> = Vec::new();
        // A drop: two seconds clearly louder than the two before, and loud in itself. A beat
        // that stops for a moment each bar doesn't count.
        let w = 20;
        for k in w..steps.saturating_sub(w) {
            let (Some(before), Some(after)) = (mean(k - w..k), mean(k..k + w)) else {
                continue;
            };
            let rise = after - before;
            let edge = mean(k - 3..k)
                .zip(mean(k..k + 3))
                .map_or(0.0, |(x, y)| y - x);
            if rise >= 6.0 && edge >= 3.0 && after >= loud_enough {
                // At the biggest onset around the jump.
                let (f0, f1) = ((k * per).saturating_sub(30), ((k + 3) * per).min(o.len()));
                let at = (f0..f1)
                    .max_by(|&x, &y| o[x].total_cmp(&o[y]))
                    .unwrap_or(k * per);
                hits.push((snap(at as f32 / FPS), rise * 4.0));
            }
        }
        // One onset towering over every other, out of something calmer.
        let heard_o: Vec<f32> = o
            .iter()
            .zip(&self.known)
            .filter(|(_, &k)| k)
            .map(|(&v, _)| v)
            .collect();
        let tower = (percentile(&heard_o, 0.995) * 2.2).max(10.0);
        for (i, &v) in o.iter().enumerate() {
            let k = i / per;
            if v < tower || k < 20 {
                continue;
            }
            let calm = mean(k - 20..k)
                .zip(mean(k..k + 5))
                .map_or(0.0, |(x, y)| y - x);
            if calm >= 3.0
                && db
                    .get(k)
                    .is_some_and(|&d| d.is_finite() && d >= loud_enough)
            {
                hits.push((snap(i as f32 / FPS), v * 2.0));
            }
        }
        for pair in sections.windows(2) {
            if pair[1].loudness - pair[0].loudness >= 3.5 {
                hits.push((snap(pair[1].start), 40.0));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut kept: Vec<(f32, f32)> = Vec::new();
        for h in hits {
            match kept.last_mut() {
                Some(last) if h.0 - last.0 < 2.0 => {
                    if h.1 > last.1 {
                        *last = h;
                    }
                }
                _ => kept.push(h),
            }
        }
        // Rare: one every ten seconds at most, the strongest kept.
        let cap = ((duration / 10.0) as usize).max(1);
        if kept.len() > cap {
            let mut by_strength = kept.clone();
            by_strength.sort_by(|a, b| b.1.total_cmp(&a.1));
            let floor = by_strength[cap - 1].1;
            kept.retain(|h| h.1 >= floor);
            kept.truncate(cap);
        }
        kept.into_iter().map(|h| h.0).collect()
    }

    /// When the drums come in: the first run of eight beats that really hit, if that is a
    /// while into the song.
    fn intro_end(&self, b: &Beats) -> Option<f32> {
        let n = b.frames.len();
        if n < 12 {
            return None;
        }
        let at = (0..n.saturating_sub(8)).find(|&i| {
            let s: f32 = b.strength[i..i + 8].iter().sum::<f32>() / 8.0;
            s >= 0.45 && b.frames[i..i + 8].iter().all(|&f| self.known[f])
        })?;
        let t = b.frames[at] as f32 / FPS;
        if t < 3.0 {
            return None;
        }
        // On the bar line, if there is one close by.
        let bar = b
            .downbeats
            .iter()
            .map(|&d| d as usize)
            .filter(|&d| d <= at && at - d < 4)
            .max()
            .unwrap_or(at);
        Some(b.frames[bar] as f32 / FPS)
    }

    /// The key: the notes heard over the whole song against the usual weight of each note in
    /// major and minor keys.
    fn key(&self) -> Option<Key> {
        const MAJOR: [f32; 12] = [
            6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
        ];
        const MINOR: [f32; 12] = [
            6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
        ];
        let mut total = [0.0f32; 12];
        let mut frames = 0;
        for c in &self.chroma {
            if c.iter().any(|&v| v > 0.0) {
                frames += 1;
                for (t, &v) in total.iter_mut().zip(c) {
                    *t += v;
                }
            }
        }
        if frames < 100 {
            return None;
        }
        let mut fits: Vec<(f32, u8, bool)> = Vec::with_capacity(24);
        for tonic in 0..12u8 {
            for (profile, minor) in [(&MAJOR, false), (&MINOR, true)] {
                let rotated: [f32; 12] =
                    std::array::from_fn(|i| profile[(i + 12 - tonic as usize) % 12]);
                fits.push((pearson(&total, &rotated), tonic, minor));
            }
        }
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (best, tonic, minor) = fits[0];
        Some(Key {
            tonic,
            minor,
            clarity: (best - fits[1].0).max(0.0),
        })
    }

    fn feel(&self, music: &Music, key: Option<Key>, ratio: f32, duration: f32) -> Feel {
        let mean_energy = if music.energy.is_empty() {
            0.5
        } else {
            music.energy.iter().map(|&e| e as f32).sum::<f32>() / music.energy.len() as f32 / 255.0
        };
        // Squashed masters barely rise above their own average: read that as loud, whatever
        // the playback volume was.
        let heard_db: Vec<f32> = self
            .loud
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        let mean_power = heard_db
            .iter()
            .map(|&d| 10f64.powf(d as f64 / 10.0))
            .sum::<f64>()
            / heard_db.len().max(1) as f64;
        let crest = percentile(&heard_db, 0.99) - (10.0 * mean_power.max(1e-12).log10()) as f32;
        let loud = ((9.0 - crest) / 6.0).clamp(0.0, 1.0);
        let centroids: Vec<f32> = self.bright.iter().copied().filter(|&b| b > 0.0).collect();
        let centroid = centroids.iter().sum::<f32>() / centroids.len().max(1) as f32;
        let _ = duration;
        Feel {
            tempo: music.tempo,
            energy: (mean_energy * 0.5 + loud * 0.5).clamp(0.0, 1.0),
            bright: ((centroid - 900.0) / 2600.0).clamp(0.0, 1.0),
            minor: key.is_some_and(|k| k.minor && k.clarity > 0.02),
            punch: ((ratio - 1.2) / 1.3).clamp(0.0, 1.0),
            heard: true,
        }
    }
}

/// Loudness in decibels made into 0..255: what wasn't heard takes the nearest that was.
fn shaped(db: &[f32]) -> Vec<u8> {
    let Some(first) = db.iter().copied().find(|v| v.is_finite()) else {
        return Vec::new();
    };
    let mut last = first;
    let whole: Vec<f32> = db
        .iter()
        .map(|&v| {
            if v.is_finite() {
                last = v;
            }
            last
        })
        .collect();
    shape_envelope(&whole)
}

fn autocorrelate(o: &[f32], known: &[bool], max_lag: usize) -> Vec<f32> {
    let n = o.len();
    let mut ac = vec![0.0f32; max_lag + 1];
    for (lag, slot) in ac.iter_mut().enumerate() {
        if lag >= n {
            break;
        }
        let (mut s, mut c) = (0.0f32, 0u32);
        for i in 0..n - lag {
            if known[i] && known[i + lag] {
                s += o[i] * o[i + lag];
                c += 1;
            }
        }
        *slot = if c > 0 { s / c as f32 } else { 0.0 };
    }
    let zero = ac[0].max(1e-9);
    for v in &mut ac {
        *v /= zero;
    }
    ac
}

fn sample(ac: &[f32], lag: f32) -> f32 {
    let i = lag.floor().max(0.0) as usize;
    if i + 1 >= ac.len() {
        return *ac.last().unwrap_or(&0.0);
    }
    let f = lag - i as f32;
    ac[i] * (1.0 - f) + ac[i + 1] * f
}

/// The beat period, in frames, that best explains the onsets: the period and its double both
/// line up, and the felt pace is near 95 beats a minute (so trap at 140 is heard in half time,
/// as heads nod to it).
fn find_period(ac: &[f32], prefer: Option<f32>) -> (f32, f32) {
    let prior = |p: f32| {
        let x = (p / 63.0).log2();
        (-0.5 * x * x).exp()
    };
    // The half beat must line up too: that turns away three-eighth periods that steady hats
    // would otherwise make look as good as the beat.
    let score =
        |p: f32| (sample(ac, p) + 0.5 * sample(ac, 2.0 * p) + 0.5 * sample(ac, 0.5 * p)) * prior(p);
    let mut best = (MIN_PERIOD, f32::MIN);
    let mut p = MIN_PERIOD;
    while p <= MAX_PERIOD {
        let s = score(p);
        if s > best.1 {
            best = (p, s);
        }
        p += 0.25;
    }
    if let Some(q) = prefer.filter(|q| (MIN_PERIOD..=MAX_PERIOD).contains(q)) {
        // Climb to the nearest peak from last time's period and keep it unless it lost clearly.
        let mut q = q;
        for _ in 0..16 {
            let here = score(q);
            if q + 0.25 <= MAX_PERIOD && score(q + 0.25) > here {
                q += 0.25;
            } else if q - 0.25 >= MIN_PERIOD && score(q - 0.25) > here {
                q -= 0.25;
            } else {
                break;
            }
        }
        if score(q) >= 0.85 * best.1 {
            best = (q, score(q));
        }
    }
    // Finer, between the quarter frames.
    let (p, _) = best;
    let (a, b, c) = (score(p - 0.25), score(p), score(p + 0.25));
    let curve = a - 2.0 * b + c;
    let shift = if curve < 0.0 {
        (0.5 * (a - c) / curve * 0.25).clamp(-0.25, 0.25)
    } else {
        0.0
    };
    (p + shift, best.1)
}

fn smooth(o: &[f32], sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as isize;
    let kernel: Vec<f32> = (-r..=r)
        .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp())
        .collect();
    let n = o.len() as isize;
    (0..n)
        .map(|i| {
            let mut s = 0.0;
            for (j, &k) in kernel.iter().enumerate() {
                let idx = i + j as isize - r;
                if (0..n).contains(&idx) {
                    s += o[idx as usize] * k;
                }
            }
            s
        })
        .collect()
}

/// Ellis's beat tracker: the chain of beats that lands on the most onset while keeping close
/// to the period, found by dynamic programming.
fn track(local: &[f32], period: f32, tightness: f32) -> Vec<usize> {
    let n = local.len();
    let lo = (period * 0.5).round().max(1.0) as usize;
    let hi = (period * 2.0).round() as usize;
    let penalty: Vec<f32> = (0..=hi)
        .map(|d| {
            if d < lo {
                f32::NEG_INFINITY
            } else {
                -tightness * (d as f32 / period).ln().powi(2)
            }
        })
        .collect();
    let threshold = 0.01 * local.iter().copied().fold(0.0, f32::max);
    let mut cum = vec![0.0f32; n];
    let mut back = vec![usize::MAX; n];
    let mut first = true;
    for i in 0..n {
        let mut best = f32::NEG_INFINITY;
        let mut arg = usize::MAX;
        for d in lo..=hi {
            // Reaching back before the start counts as starting there.
            let s = if d > i {
                penalty[d]
            } else {
                cum[i - d] + penalty[d]
            };
            if s > best {
                best = s;
                arg = if d > i { usize::MAX } else { i - d };
            }
        }
        cum[i] = local[i] + best.max(f32::MIN / 2.0);
        if first && local[i] < threshold {
            back[i] = usize::MAX;
        } else {
            back[i] = arg;
            first = false;
        }
    }
    // The last beat: the last peak of the running score that holds up against the others.
    let peaks: Vec<usize> = (1..n.saturating_sub(1))
        .filter(|&i| cum[i] > cum[i - 1] && cum[i] >= cum[i + 1])
        .collect();
    if peaks.is_empty() {
        return Vec::new();
    }
    let mut values: Vec<f32> = peaks.iter().map(|&i| cum[i]).collect();
    values.sort_by(f32::total_cmp);
    let median = values[values.len() / 2];
    let Some(&last) = peaks.iter().rev().find(|&&i| cum[i] * 2.0 > median) else {
        return Vec::new();
    };
    let mut beats = vec![last];
    let mut b = last;
    while back[b] != usize::MAX {
        b = back[b];
        beats.push(b);
    }
    beats.reverse();
    beats
}

fn percentile(values: &[f32], q: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut v = values.to_vec();
    v.sort_by(f32::total_cmp);
    v[((v.len() as f32 * q) as usize).min(v.len() - 1)]
}

fn cosine(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na < 1e-9 || nb < 1e-9 {
        1.0
    } else {
        dot / (na * nb)
    }
}

fn pearson(a: &[f32; 12], b: &[f32; 12]) -> f32 {
    let ma = a.iter().sum::<f32>() / 12.0;
    let mb = b.iter().sum::<f32>() / 12.0;
    let (mut num, mut da, mut db) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        num += (x - ma) * (y - mb);
        da += (x - ma).powi(2);
        db += (y - mb).powi(2);
    }
    num / (da.sqrt() * db.sqrt()).max(1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    struct Noise(u32);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        }
    }

    /// A drum loop: kick on one and three, snare on two and four, hats on the eighths, and a
    /// chord that changes every bar.
    fn drums(bpm: f32, seconds: f32, start: f32) -> Vec<f32> {
        let n = (seconds * RATE as f32) as usize;
        let mut out = vec![0.0f32; n];
        let beat = 60.0 / bpm;
        let mut noise = Noise(7);
        let mut t = start;
        let mut k = 0;
        while t < seconds {
            let i0 = (t * RATE as f32) as usize;
            let bar_pos = k % 4;
            let end = (i0 + RATE as usize / 4).min(n);
            for (j, s) in out[i0.min(end)..end].iter_mut().enumerate() {
                let dt = j as f32 / RATE as f32;
                if bar_pos == 0 || bar_pos == 2 {
                    let f = 55.0 + 60.0 * (-dt * 30.0).exp();
                    *s += 0.8 * (std::f32::consts::TAU * f * dt).sin() * (-dt * 12.0).exp();
                } else {
                    *s += 0.5 * noise.next() * (-dt * 25.0).exp();
                }
            }
            // Hats on the eighths.
            for h in [0.0, 0.5] {
                let i1 = ((t + h * beat) * RATE as f32) as usize;
                let end = (i1 + RATE as usize / 40).min(n);
                for (j, s) in out[i1.min(end)..end].iter_mut().enumerate() {
                    let dt = j as f32 / RATE as f32;
                    *s += 0.12 * noise.next() * (-dt * 120.0).exp();
                }
            }
            t += beat;
            k += 1;
        }
        // A soft chord, changing each bar.
        let chords = [[261.6, 329.6, 392.0], [220.0, 261.6, 329.6]];
        for (i, s) in out.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            if t < start {
                continue;
            }
            let bar = ((t - start) / (beat * 4.0)) as usize;
            for f in chords[bar % 2] {
                *s += 0.04 * (std::f32::consts::TAU * f * t).sin();
            }
        }
        out
    }

    fn listen(samples: &[f32], chunk: usize) -> Heard {
        let mut ear = Ear::default();
        let mut at = 0.0f64;
        for piece in samples.chunks(chunk) {
            ear.push(at, piece, 1, RATE);
            at += piece.len() as f64 / RATE as f64;
        }
        ear.into_heard()
    }

    #[test]
    fn finds_the_tempo_beats_and_bars_of_a_drum_loop() {
        let bpm = 96.0;
        let audio = drums(bpm, 40.0, 0.5);
        let heard = listen(&audio, 441);
        let hearing = heard.hear(40.0).expect("heard enough");
        let m = &hearing.music;
        assert!((m.tempo - bpm).abs() < 1.5, "tempo {}", m.tempo);
        // Every beat within 20 ms of a drum hit.
        let beat = 60.0 / bpm;
        for &b in m.beats.iter().filter(|&&b| b > 2.0 && b < 38.0) {
            let k = ((b - 0.5) / beat).round();
            let want = 0.5 + k * beat;
            assert!((b - want).abs() < 0.02, "beat {b} vs {want}");
        }
        // Bars start on the kick that follows a chord change: beats 0, 4, 8...
        let starts: Vec<f32> = m
            .downbeats
            .iter()
            .map(|&d| m.beats[d as usize])
            .filter(|&t| t > 4.0 && t < 36.0)
            .collect();
        assert!(!starts.is_empty());
        for t in starts {
            let k = ((t - 0.5) / beat).round() as i64;
            assert_eq!(k.rem_euclid(4), 0, "downbeat at {t} is beat {k}");
        }
        assert!(hearing.clarity > 0.5, "clarity {}", hearing.clarity);
    }

    #[test]
    fn half_time_beats_land_on_the_kick_not_the_snare() {
        // Synth pop at 170 a minute, heard in half time: a kick on one and three, a clap on
        // two and four much louder than it, and a bass note under each kick.
        let bpm = 170.0;
        let seconds = 40.0;
        let n = (seconds * RATE as f32) as usize;
        let mut audio = vec![0.0f32; n];
        let beat = 60.0 / bpm;
        let mut noise = Noise(11);
        let mut k = 0;
        let mut t = 0.3;
        while t < seconds {
            let i0 = (t * RATE as f32) as usize;
            let end = (i0 + RATE as usize / 3).min(n);
            for (j, s) in audio[i0.min(end)..end].iter_mut().enumerate() {
                let dt = j as f32 / RATE as f32;
                if k % 2 == 0 {
                    let f = 50.0 + 50.0 * (-dt * 30.0).exp();
                    *s += 0.5 * (std::f32::consts::TAU * f * dt).sin() * (-dt * 10.0).exp();
                } else {
                    *s += 0.9 * noise.next() * (-dt * 14.0).exp();
                }
            }
            t += beat;
            k += 1;
        }
        let m = listen(&audio, 1024).hear(seconds).unwrap().music;
        let kicks = |b: f32| {
            let k = ((b - 0.3) / (2.0 * beat)).round();
            (b - (0.3 + k * 2.0 * beat)).abs()
        };
        let on: Vec<f32> = m.beats.iter().copied().filter(|&b| b > 3.0 && b < 37.0).collect();
        let near = on.iter().filter(|&&b| kicks(b) < 0.03).count();
        assert!(
            near * 10 >= on.len() * 9,
            "{near} of {} beats on the kick at tempo {}",
            on.len(),
            m.tempo
        );
    }

    #[test]
    fn hears_trap_in_half_time() {
        // Hats and snares at 140 a minute: heads nod at 70.
        let audio = drums(140.0, 40.0, 0.0);
        let hearing = listen(&audio, 1024).hear(40.0).unwrap();
        let t = hearing.music.tempo;
        assert!(
            (t - 140.0).abs() < 2.0 || (t - 70.0).abs() < 1.5,
            "tempo {t}"
        );
    }

    #[test]
    fn noise_has_no_clear_beat() {
        let mut noise = Noise(3);
        let mut audio = vec![0.0f32; RATE as usize * 40];
        // Random bursts.
        let mut t = 0usize;
        while t < audio.len() {
            let len = 2000 + (noise.next().abs() * 20_000.0) as usize;
            let amp = noise.next().abs();
            for s in audio.iter_mut().skip(t).take(len) {
                *s = amp * noise.next() * 0.5;
            }
            t += len + (noise.next().abs() * 15_000.0) as usize;
        }
        let hearing = listen(&audio, 777).hear(40.0).unwrap();
        assert!(hearing.clarity < 0.35, "clarity {}", hearing.clarity);
    }

    #[test]
    fn chunk_sizes_dont_change_what_is_heard() {
        let audio = drums(120.0, 6.0, 0.25);
        let a = listen(&audio, 441);
        let b = listen(&audio, 4096);
        assert_eq!(a.frames(), b.frames());
        for i in 0..a.frames() {
            assert_eq!(a.known[i], b.known[i]);
            assert!((a.onset[i] - b.onset[i]).abs() < 1e-4, "frame {i}");
        }
    }

    #[test]
    fn keeps_time_across_a_seek() {
        // Hear 10 s, jump to 30 s and hear 10 s more: frames land at the song's own times.
        let audio = drums(100.0, 45.0, 0.0);
        let mut ear = Ear::default();
        let r = RATE as usize;
        ear.push(0.0, &audio[..10 * r], 1, RATE);
        ear.push(30.0, &audio[30 * r..40 * r], 1, RATE);
        let heard = ear.heard();
        assert!(heard.known[500] && !heard.known[2000] && heard.known[3500]);
        let mut whole = Ear::default();
        whole.push(0.0, &audio[..40 * r], 1, RATE);
        for i in 3100..3900 {
            assert!((heard.onset[i] - whole.heard().onset[i]).abs() < 1e-3);
        }
    }

    #[test]
    fn saves_and_loads_what_it_heard() {
        let audio = drums(110.0, 30.0, 0.0);
        let heard = listen(&audio, 2048);
        let mut bytes = Vec::new();
        heard.save(&mut bytes).unwrap();
        // About five and a half bytes per 10 ms.
        assert!(bytes.len() < heard.frames() * 6 + 1000);
        let back = Heard::load(&mut bytes.as_slice()).unwrap();
        assert_eq!(back.frames(), heard.frames());
        assert_eq!(back.known, heard.known);
        let a = heard.hear(30.0).unwrap();
        let b = back.hear(30.0).unwrap();
        assert!((a.music.tempo - b.music.tempo).abs() < 0.5);
        assert!(Heard::load(&mut &b"nonsense"[..]).is_err());
    }

    #[test]
    fn live_beat_runs_ahead_of_what_was_heard() {
        let audio = drums(90.0, 20.0, 0.0);
        let heard = listen(&audio, 512);
        let (music, period) = heard.live(15.0, None).expect("a beat by now");
        assert!((music.tempo - 90.0).abs() < 1.5, "tempo {}", music.tempo);
        assert!(*music.beats.last().unwrap() > 20.0);
        // Steady: the next look keeps the same period.
        let (again, p2) = heard.live(18.0, Some(period)).unwrap();
        assert!((p2 - period).abs() < 0.5 && (again.tempo - music.tempo).abs() < 0.5);
    }

    #[test]
    fn finds_where_the_drums_come_in() {
        // Eight seconds of chord alone, then the drums.
        let mut audio = drums(100.0, 40.0, 8.0);
        for (i, s) in audio.iter_mut().enumerate().take(8 * RATE as usize) {
            let t = i as f32 / RATE as f32;
            *s += 0.05 * (std::f32::consts::TAU * 220.0 * t).sin();
        }
        let hearing = listen(&audio, 1000).hear(40.0).unwrap();
        let end = hearing.intro_end.expect("an intro");
        assert!((end - 8.0).abs() < 1.3, "intro ends at {end}");
    }
}

#[cfg(test)]
mod clicks {
    use super::*;

    #[test]
    fn beats_land_on_the_clicks() {
        let rate = 48_000u32;
        let mut y = vec![0.0f32; rate as usize * 30];
        let mut seed = 1u32;
        let mut clicks = Vec::new();
        let mut t = 0.5f32;
        while t < 29.0 {
            clicks.push(t);
            let i = (t * rate as f32) as usize;
            for k in 0..(0.03 * rate as f32) as usize {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let n = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
                y[i + k] += n * (-(k as f32) / rate as f32 * 80.0).exp();
            }
            t += 0.6;
        }
        let mut ear = Ear::default();
        ear.push(0.0, &y, 1, rate);
        let h = ear.heard().hear(30.0).unwrap();
        let mut errs: Vec<f32> = h
            .music
            .beats
            .iter()
            .filter(|&&b| b > 1.0 && b < 28.0)
            .map(|&b| {
                let c = clicks
                    .iter()
                    .copied()
                    .min_by(|x, y| (x - b).abs().total_cmp(&(y - b).abs()))
                    .unwrap();
                b - c
            })
            .collect();
        errs.sort_by(f32::total_cmp);
        let median = errs[errs.len() / 2];
        assert!(
            median.abs() < 0.008,
            "beats {:.1} ms off the clicks",
            median * 1000.0
        );
    }
}
