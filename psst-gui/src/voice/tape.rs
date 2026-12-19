//! A song's audio the way Whisper hears it: 16 kHz mono, each sample at its place in the
//! song. Captured audio arrives in packets stamped with their song time; each is low-passed
//! and thinned out to the tape's rate where it belongs, so pauses, seeks and gaps leave
//! silence where nothing was heard rather than shifting what comes after.

/// Samples a second on the tape.
pub const RATE: u32 = 16_000;
/// Half the low-pass filter, in input samples.
const HALF: usize = 32;
/// What was heard is counted in tenths of a second.
const BLOCK: usize = RATE as usize / 10;
/// The length of each of those, in seconds.
pub const BLOCK_SECONDS: f32 = BLOCK as f32 / RATE as f32;

pub struct Tape {
    samples: Vec<f32>,
    /// Per tenth of a second of the song: whether any of it was heard.
    heard: Vec<bool>,
    /// The song's own length, in samples; the tape runs a little past it.
    song: usize,
    rate: u32,
    filter: Vec<f32>,
    /// Mono input not used up yet, at `rate`.
    input: Vec<f32>,
    /// Song time of the first input sample since the last break, and how many have been
    /// let go since.
    first: f64,
    used: u64,
    started: bool,
    /// The next tape sample to make.
    next: i64,
}

impl Tape {
    pub fn new(duration: f32) -> Self {
        let song = (duration.max(0.0) as f64 * RATE as f64).ceil() as usize;
        let len = song + 2 * RATE as usize;
        Self {
            samples: vec![0.0; len],
            heard: vec![false; len.div_ceil(BLOCK)],
            song,
            rate: 0,
            filter: Vec::new(),
            input: Vec::new(),
            first: 0.0,
            used: 0,
            started: false,
            next: 0,
        }
    }

    /// Adds a packet of interleaved audio whose first frame plays at song time `at`.
    pub fn push(&mut self, at: f64, interleaved: &[f32], channels: usize, rate: u32) {
        if channels == 0 || rate < RATE || !rate.is_multiple_of(RATE) {
            return;
        }
        if rate != self.rate {
            self.rate = rate;
            self.filter = low_pass(rate);
            self.started = false;
        }
        let r = rate as f64;
        let expected = self.first + (self.used + self.input.len() as u64) as f64 / r;
        if !self.started || (at - expected).abs() > 0.004 {
            self.input.clear();
            self.first = at;
            self.used = 0;
            self.started = true;
            self.next = ((at + HALF as f64 / r) * RATE as f64).ceil() as i64;
        }
        let scale = 1.0 / channels as f32;
        self.input.extend(
            interleaved
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() * scale),
        );
        let taps = self.filter.len();
        loop {
            let t = self.next as f64 / RATE as f64;
            let centre = ((t - self.first) * r).round() as i64 - self.used as i64;
            let from = centre - HALF as i64;
            if from < 0 {
                self.next += 1;
                continue;
            }
            let from = from as usize;
            if from + taps > self.input.len() {
                // Let go of what no later sample needs.
                self.input.drain(..from);
                self.used += from as u64;
                break;
            }
            let sum: f32 = self.input[from..from + taps]
                .iter()
                .zip(&self.filter)
                .map(|(x, h)| x * h)
                .sum();
            if self.next >= 0 {
                let i = self.next as usize;
                if i < self.samples.len() {
                    self.samples[i] = sum;
                    self.heard[i / BLOCK] = true;
                }
            }
            self.next += 1;
        }
    }

    /// The audio stops following on: a pause, a seek, a dropout.
    pub fn break_off(&mut self) {
        self.started = false;
    }

    /// How much of the song was heard, from 0 to 1.
    #[cfg(test)]
    pub fn coverage(&self) -> f32 {
        let blocks = self.song.div_ceil(BLOCK).max(1);
        let heard = self.heard[..blocks.min(self.heard.len())]
            .iter()
            .filter(|h| **h)
            .count();
        heard as f32 / blocks as f32
    }

    /// How many seconds of the song were heard.
    pub fn heard_seconds(&self) -> f32 {
        let blocks = self.song.div_ceil(BLOCK).min(self.heard.len());
        self.heard[..blocks].iter().filter(|h| **h).count() as f32 * BLOCK_SECONDS
    }

    #[cfg(test)]
    pub fn into_samples(self) -> Vec<f32> {
        self.samples
    }

    /// The samples, and per tenth of a second whether any of it was heard.
    pub fn into_parts(self) -> (Vec<f32>, Vec<bool>) {
        (self.samples, self.heard)
    }
}

/// A windowed-sinc low-pass that keeps what Whisper listens to, below 7.2 kHz, for audio at
/// `rate`.
fn low_pass(rate: u32) -> Vec<f32> {
    let cutoff = 7_200.0 / rate as f64;
    let taps = 2 * HALF + 1;
    let mut h: Vec<f64> = (0..taps)
        .map(|n| {
            let x = n as f64 - HALF as f64;
            let sinc = if x == 0.0 {
                2.0 * cutoff
            } else {
                (2.0 * std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let w = n as f64 / (taps - 1) as f64;
            let blackman = 0.42 - 0.5 * (2.0 * std::f64::consts::PI * w).cos()
                + 0.08 * (4.0 * std::f64::consts::PI * w).cos();
            sinc * blackman
        })
        .collect();
    let sum: f64 = h.iter().sum();
    for v in &mut h {
        *v /= sum;
    }
    h.into_iter().map(|v| v as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Stereo at 48 kHz in packets of 10 ms, from `from` to `to` seconds of the song.
    fn play(tape: &mut Tape, from: f64, to: f64, tone: impl Fn(f64) -> f32) {
        let rate = 48_000.0;
        let mut at = from;
        while at < to - 1e-9 {
            let packet: Vec<f32> = (0..480)
                .flat_map(|k| {
                    let v = tone(at + k as f64 / rate);
                    [v, v]
                })
                .collect();
            tape.push(at, &packet, 2, 48_000);
            at += 480.0 / rate;
        }
    }

    #[test]
    fn audio_lands_at_its_song_time() {
        let mut tape = Tape::new(4.0);
        let tone = |t: f64| (TAU * 440.0 * t).sin() as f32 * 0.5;
        play(&mut tape, 0.0, 1.0, tone);
        // A seek: a second is skipped.
        tape.break_off();
        play(&mut tape, 2.0, 3.0, tone);
        assert!((tape.coverage() - 0.5).abs() < 0.02, "{}", tape.coverage());
        let samples = tape.into_samples();
        let mut worst: f32 = 0.0;
        for i in (RATE as usize / 10)..(RATE as usize * 9 / 10) {
            let t = i as f64 / RATE as f64;
            worst = worst.max((samples[i] - tone(t)).abs());
            let t = 2.0 + t;
            worst = worst.max((samples[i + 2 * RATE as usize] - tone(t)).abs());
        }
        assert!(worst < 0.01, "the tone is where it was played: off by {worst}");
        // Nothing was heard between.
        assert!(samples[RATE as usize + 4_000..2 * RATE as usize - 100]
            .iter()
            .all(|s| *s == 0.0));
    }

    #[test]
    fn what_whisper_cannot_use_is_filtered_out() {
        let mut tape = Tape::new(2.0);
        // 12 kHz would fold back to 4 kHz at the tape's rate.
        play(&mut tape, 0.0, 1.0, |t| (TAU * 12_000.0 * t).sin() as f32);
        let samples = tape.into_samples();
        let loudest = samples[1_000..15_000]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loudest < 0.01, "{loudest}");
    }
}
