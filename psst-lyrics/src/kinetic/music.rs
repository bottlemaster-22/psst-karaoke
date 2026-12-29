//! The song's beat and loudness: from Spotify's audio analysis when it can be had, otherwise
//! guessed from when the lines start. Worked out once per song; read every frame with a binary
//! search or two.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Seconds between two loudness samples.
pub const ENERGY_STEP: f32 = 0.1;

/// The beat and loudness a film plays to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Music {
    pub source: Source,
    /// Beats per minute; 0 when unknown.
    pub tempo: f32,
    /// Every beat, in seconds.
    pub beats: Vec<f32>,
    /// The beats that start a bar, as indices into `beats`.
    pub downbeats: Vec<u32>,
    /// Loudness, 0..255, every [`ENERGY_STEP`] seconds.
    pub energy: Vec<u8>,
    /// Drops and hard hits, in seconds.
    pub hits: Vec<f32>,
    /// How hard each beat really hits, 0..255; empty when every beat counts in full.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strength: Vec<u8>,
    /// How unsure the beat is, 0..1: 0 for one that is known, more where a song is heard for the
    /// first time or only some of it was heard.
    #[serde(default, skip_serializing_if = "sure")]
    pub doubt: f32,
}

fn sure(doubt: &f32) -> bool {
    *doubt == 0.0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// Nothing known: no beat, loudness from the words alone.
    #[default]
    None,
    /// The beat was worked out from when the lines start.
    Lyrics,
    /// Spotify's analysis of the recording.
    Audio,
}

impl Music {
    /// How loud the song is at `t`, 0..1.
    pub fn energy_at(&self, t: f32) -> f32 {
        if self.energy.is_empty() {
            return 0.5;
        }
        let x = (t / ENERGY_STEP).max(0.0);
        let i = (x as usize).min(self.energy.len() - 1);
        let j = (i + 1).min(self.energy.len() - 1);
        let f = (x - i as f32).clamp(0.0, 1.0);
        let a = self.energy[i] as f32 / 255.0;
        let b = self.energy[j] as f32 / 255.0;
        a + (b - a) * f
    }

    /// The last beat at or before `t`: its index and how long ago it was.
    pub fn beat_at(&self, t: f32) -> Option<(usize, f32)> {
        let i = self.beats.partition_point(|&b| b <= t);
        if i == 0 {
            return None;
        }
        Some((i - 1, t - self.beats[i - 1]))
    }

    /// Seconds per beat; half a second when the beat is unknown.
    pub fn beat_len(&self) -> f32 {
        if self.tempo > 1.0 {
            60.0 / self.tempo
        } else {
            0.5
        }
    }

    fn is_downbeat(&self, index: usize) -> bool {
        self.downbeats.binary_search(&(index as u32)).is_ok()
    }

    /// How hard beat `index` hits, 0..1: what was heard, or 1 when nothing says otherwise.
    pub fn strength(&self, index: usize) -> f32 {
        self.strength.get(index).map_or(1.0, |&s| s as f32 / 255.0)
    }

    /// 1 on a beat, falling away before the next: downbeats land full, the others softer.
    pub fn pulse(&self, t: f32) -> f32 {
        let Some((i, since)) = self.beat_at(t) else {
            return 0.0;
        };
        let len = self.beat_len();
        if since > len * 1.5 {
            return 0.0;
        }
        let accent = if self.is_downbeat(i) { 1.0 } else { 0.55 };
        accent * self.strength(i) * (-since / (len * 0.22).max(0.05)).exp()
    }

    /// 1 on the first beat of a bar, falling away over the bar.
    pub fn bar_pulse(&self, t: f32) -> f32 {
        let Some((i, _)) = self.beat_at(t) else {
            return 0.0;
        };
        // The last downbeat at or before beat `i`.
        let k = self.downbeats.partition_point(|&d| d as usize <= i);
        if k == 0 {
            return 0.0;
        }
        let at = self.beats[self.downbeats[k - 1] as usize];
        let since = t - at;
        (-since / (self.beat_len() * 0.6).max(0.1)).exp()
    }

    /// Beats counted from the start of the song at `t`, with the fraction since the last one.
    pub fn beat_phase(&self, t: f32) -> f32 {
        match self.beat_at(t) {
            Some((i, since)) => {
                let len = self
                    .beats
                    .get(i + 1)
                    .map_or(self.beat_len(), |n| n - self.beats[i])
                    .max(0.05);
                i as f32 + (since / len).min(1.0)
            }
            None => t / self.beat_len(),
        }
    }

    /// The bar playing at `t`: its number and how far through it, 0..1.
    pub fn bar_at(&self, t: f32) -> Option<(usize, f32)> {
        let (i, _) = self.beat_at(t)?;
        let k = self.downbeats.partition_point(|&d| d as usize <= i);
        if k == 0 {
            return None;
        }
        let start = self.beats[self.downbeats[k - 1] as usize];
        let end = self
            .downbeats
            .get(k)
            .and_then(|&d| self.beats.get(d as usize).copied())
            .unwrap_or(start + self.beat_len() * 4.0);
        let f = ((t - start) / (end - start).max(0.1)).clamp(0.0, 1.0);
        Some((k - 1, f))
    }

    /// The nearest `div`th of a beat to `t`, when within half a step of it.
    pub fn on_grid(&self, t: f32, div: f32) -> Option<f32> {
        let (b, _) = self.beat_at(t)?;
        let len = self
            .beats
            .get(b + 1)
            .map_or(self.beat_len(), |n| n - self.beats[b]);
        let step = len / div;
        let snapped = self.beats[b] + ((t - self.beats[b]) / step).round() * step;
        ((snapped - t).abs() <= step * 0.45).then_some(snapped)
    }

    /// Pulls the words of a line onto the grid, all but the first, whose time is the line's
    /// own: sung words land on eighths, or sixteenths when `fast`. `shift` is how far the
    /// music runs ahead of the words. They keep their order.
    pub fn snap_words(&self, times: &mut [f32], fast: bool, shift: f32) {
        if self.source != Source::Audio || self.beats.len() <= 4 {
            return;
        }
        let div = if fast { 4.0 } else { 2.0 };
        for i in 1..times.len() {
            if let Some(snapped) = self.on_grid(times[i] + shift, div) {
                let snapped = snapped - shift;
                if snapped > times[i - 1] + 0.04 {
                    times[i] = snapped;
                }
            }
        }
    }

    /// 1 at a hit, gone after half a second.
    pub fn hit(&self, t: f32) -> f32 {
        let i = self.hits.partition_point(|&h| h <= t);
        if i == 0 {
            return 0.0;
        }
        let since = t - self.hits[i - 1];
        if since > 0.5 {
            0.0
        } else {
            (1.0 - since / 0.5).powi(2)
        }
    }

    /// The nearest beat to `t` within `reach` seconds.
    pub fn snap(&self, t: f32, reach: f32) -> Option<f32> {
        let i = self.beats.partition_point(|&b| b < t);
        let mut best: Option<f32> = None;
        for j in [i.wrapping_sub(1), i] {
            if let Some(&b) = self.beats.get(j) {
                if (b - t).abs() <= reach && best.is_none_or(|x| (b - t).abs() < (x - t).abs()) {
                    best = Some(b);
                }
            }
        }
        best
    }
}

/// What the song sounds like overall, for choosing the film's look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// Beats per minute, 0 when unknown.
    pub tempo: f32,
    /// Mean loudness, 0..1.
    pub energy: f32,
    /// How bright the sound is, 0..1.
    pub bright: f32,
    /// In a minor key.
    pub minor: bool,
    /// How hard the drums hit, 0..1.
    pub punch: f32,
    /// Whether this came from the recording.
    pub heard: bool,
}

impl Default for Feel {
    fn default() -> Self {
        Self {
            tempo: 0.0,
            energy: 0.5,
            bright: 0.5,
            minor: false,
            punch: 0.5,
            heard: false,
        }
    }
}

/// A section boundary heard in the recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeardSection {
    pub start: f32,
    pub end: f32,
    /// Loudness against the song's average, in decibels.
    pub loudness: f32,
}

/// Spotify's audio analysis, as much of it as the director reads.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub duration: f32,
    pub tempo: f32,
    pub loudness: f32,
    pub minor: bool,
    pub beats: Vec<f32>,
    pub bars: Vec<f32>,
    pub tatums: Vec<f32>,
    pub sections: Vec<(f32, f32, f32)>,
    pub segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Segment {
    pub start: f32,
    pub duration: f32,
    pub loudness_start: f32,
    pub loudness_max: f32,
    pub loudness_max_time: f32,
    /// The second timbre coefficient: brightness.
    pub bright: f32,
}

fn num(v: &Value, key: &str) -> f32 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn starts(v: &Value, key: &str) -> Vec<f32> {
    let mut out: Vec<f32> = v
        .get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|x| num(x, "start")).collect())
        .unwrap_or_default();
    out.retain(|t| t.is_finite() && *t >= 0.0);
    out.sort_by(f32::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    out
}

impl Analysis {
    /// Reads Spotify's audio analysis JSON. Missing parts are left empty; `None` when it holds
    /// no beats and no segments at all.
    pub fn from_json(bytes: &[u8]) -> Option<Analysis> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        Self::from_value(&v)
    }

    pub fn from_value(v: &Value) -> Option<Analysis> {
        let track = v.get("track").cloned().unwrap_or(Value::Null);
        let sections = v
            .get("sections")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|s| (num(s, "start"), num(s, "duration"), num(s, "loudness")))
                    .filter(|s| s.0.is_finite() && s.1 > 0.0)
                    .collect()
            })
            .unwrap_or_default();
        let segments: Vec<Segment> = v
            .get("segments")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|s| Segment {
                        start: num(s, "start"),
                        duration: num(s, "duration"),
                        loudness_start: num(s, "loudness_start"),
                        loudness_max: num(s, "loudness_max"),
                        loudness_max_time: num(s, "loudness_max_time"),
                        bright: s
                            .get("timbre")
                            .and_then(Value::as_array)
                            .and_then(|t| t.get(1))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0) as f32,
                    })
                    .filter(|s| s.start.is_finite() && s.duration > 0.0)
                    .collect()
            })
            .unwrap_or_default();
        let analysis = Analysis {
            duration: num(&track, "duration"),
            tempo: num(&track, "tempo"),
            loudness: num(&track, "loudness"),
            minor: track.get("mode").and_then(Value::as_i64) == Some(0),
            beats: starts(v, "beats"),
            bars: starts(v, "bars"),
            tatums: starts(v, "tatums"),
            sections,
            segments,
        };
        if analysis.beats.is_empty() && analysis.segments.is_empty() {
            return None;
        }
        Some(analysis)
    }

    /// The film's music, the song's feel, and the sections heard in it.
    pub fn hear(&self, duration: f32) -> (Music, Feel, Vec<HeardSection>) {
        let duration = duration.max(self.duration).max(1.0);
        let energy = self.envelope(duration);
        let mut downbeats = Vec::new();
        for &bar in &self.bars {
            let i = self.beats.partition_point(|&b| b < bar - 0.08);
            if let Some(&b) = self.beats.get(i) {
                if (b - bar).abs() <= 0.08 && downbeats.last() != Some(&(i as u32)) {
                    downbeats.push(i as u32);
                }
            }
        }
        let tempo = if self.tempo > 30.0 {
            self.tempo
        } else if self.beats.len() > 8 {
            let span = self.beats[self.beats.len() - 1] - self.beats[0];
            60.0 * (self.beats.len() - 1) as f32 / span.max(1.0)
        } else {
            0.0
        };

        // Sections, with loudness against the song's average.
        let mean = if self.sections.is_empty() {
            self.loudness
        } else {
            let total: f32 = self.sections.iter().map(|s| s.1).sum();
            self.sections.iter().map(|s| s.2 * s.1).sum::<f32>() / total.max(1e-3)
        };
        let sections: Vec<HeardSection> = self
            .sections
            .iter()
            .map(|&(start, len, loud)| HeardSection {
                start,
                end: start + len,
                loudness: loud - mean,
            })
            .collect();

        let hits = self.hits(&sections);
        let mean_energy = if energy.is_empty() {
            0.5
        } else {
            energy.iter().map(|&e| e as f32).sum::<f32>() / energy.len() as f32 / 255.0
        };
        let (bright, punch) = if self.segments.is_empty() {
            (0.5, 0.5)
        } else {
            let n = self.segments.len() as f32;
            let bright = self.segments.iter().map(|s| s.bright).sum::<f32>() / n;
            let attack = self
                .segments
                .iter()
                .map(|s| (s.loudness_max - s.loudness_start).max(0.0))
                .sum::<f32>()
                / n;
            (
                ((bright + 10.0) / 110.0).clamp(0.0, 1.0),
                (attack / 22.0).clamp(0.0, 1.0),
            )
        };
        // Loud masters read as energetic even when they never let up.
        let loud = ((self.loudness + 18.0) / 14.0).clamp(0.0, 1.0);
        let feel = Feel {
            tempo,
            energy: (mean_energy * 0.5 + loud * 0.5).clamp(0.0, 1.0),
            bright,
            minor: self.minor,
            punch,
            heard: true,
        };
        let music = Music {
            source: if self.beats.is_empty() {
                Source::None
            } else {
                Source::Audio
            },
            tempo,
            beats: self.beats.clone(),
            downbeats,
            energy,
            hits,
            strength: Vec::new(),
            doubt: 0.0,
        };
        (music, feel, sections)
    }

    /// Loudness every [`ENERGY_STEP`], scaled to the song's own range.
    fn envelope(&self, duration: f32) -> Vec<u8> {
        if self.segments.is_empty() {
            return Vec::new();
        }
        let n = (duration / ENERGY_STEP).ceil() as usize + 1;
        let mut db = vec![-60.0f32; n];
        // Each segment rises from its start to its peak, then holds until the next.
        for (k, s) in self.segments.iter().enumerate() {
            let end = self
                .segments
                .get(k + 1)
                .map_or(s.start + s.duration, |next| next.start);
            let peak_at = s.start + s.loudness_max_time.clamp(0.0, s.duration);
            let i0 = (s.start / ENERGY_STEP).floor().max(0.0) as usize;
            let i1 = ((end / ENERGY_STEP).ceil() as usize).min(n);
            for (i, slot) in db.iter_mut().enumerate().take(i1).skip(i0) {
                let t = i as f32 * ENERGY_STEP;
                let v = if t < peak_at && peak_at > s.start {
                    let f = ((t - s.start) / (peak_at - s.start)).clamp(0.0, 1.0);
                    s.loudness_start + (s.loudness_max - s.loudness_start) * f
                } else {
                    s.loudness_max
                };
                *slot = slot.max(v);
            }
        }
        shape_envelope(&db)
    }

    /// Hard hits and drops: sudden jumps in loudness, kept apart.
    fn hits(&self, sections: &[HeardSection]) -> Vec<f32> {
        let mut hits: Vec<(f32, f32)> = Vec::new();
        if !self.segments.is_empty() {
            let mut peaks: Vec<f32> = self.segments.iter().map(|s| s.loudness_max).collect();
            peaks.sort_by(f32::total_cmp);
            let loud = peaks[(peaks.len() as f32 * 0.75) as usize];
            for s in &self.segments {
                let attack = s.loudness_max - s.loudness_start;
                if attack >= 14.0 && s.loudness_max >= loud {
                    hits.push((s.start + s.loudness_max_time.min(0.05), attack));
                }
            }
        }
        // A section much louder than the one before is a drop.
        for pair in sections.windows(2) {
            if pair[1].loudness - pair[0].loudness >= 3.5 {
                hits.push((pair[1].start, 40.0));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Keep the strongest within any two seconds.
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
        kept.into_iter().map(|h| h.0).collect()
    }
}

/// Loudness in decibels every [`ENERGY_STEP`] made into 0..255: following the peaks quickly,
/// letting go slowly, smoothed over about a second and scaled to the song's own range.
pub(crate) fn shape_envelope(db: &[f32]) -> Vec<u8> {
    let n = db.len();
    if n == 0 {
        return Vec::new();
    }
    // Follow the peaks quickly and let go slowly, then smooth over about a second.
    let mut follow = Vec::with_capacity(n);
    let mut level = db[0];
    for &v in db {
        level = if v > level {
            level + (v - level) * 0.6
        } else {
            level + (v - level) * 0.12
        };
        follow.push(level);
    }
    let radius = 4usize;
    let smooth: Vec<f32> = (0..n)
        .map(|i| {
            let a = i.saturating_sub(radius);
            let b = (i + radius + 1).min(n);
            follow[a..b].iter().sum::<f32>() / (b - a) as f32
        })
        .collect();
    let mut sorted = smooth.clone();
    sorted.sort_by(f32::total_cmp);
    let lo = sorted[(sorted.len() as f32 * 0.08) as usize];
    let hi = sorted[((sorted.len() as f32 * 0.97) as usize).min(sorted.len() - 1)];
    let range = (hi - lo).max(4.0);
    smooth
        .iter()
        .map(|&v| (((v - lo) / range).clamp(0.0, 1.0) * 0.92 * 255.0 + 0.08 * 255.0) as u8)
        .collect()
}

/// A beat grid that explains when the lines start, if there clearly is one: the period and
/// the time of one beat. Lines start on beats and half beats; random starts find no grid.
pub fn guess_beat(onsets: &[f32]) -> Option<(f32, f32)> {
    if onsets.len() < 16 {
        return None;
    }
    let n = onsets.len() as f32;
    let coherence = |p: f32| -> (f32, f32) {
        let (mut c, mut s) = (0.0f32, 0.0f32);
        for &t in onsets {
            let a = TAU * t / p;
            c += a.cos();
            s += a.sin();
        }
        ((c * c + s * s).sqrt() / n, s.atan2(c))
    };
    let score = |p: f32| -> f32 {
        let (r1, _) = coherence(p);
        let (r2, _) = coherence(p * 0.5);
        let bpm = 60.0 / p;
        let prior = (-(bpm / 112.0).ln().powi(2) / (2.0 * 0.32f32.powi(2))).exp();
        // Lines start on beats and half beats, so the half-beat grid counts most; the beat
        // itself breaks ties between grids that fit equally well.
        (0.3 * r1 + 0.7 * r2) * (0.7 + 0.3 * prior)
    };
    let mut best = (0.0f32, 0.0f32);
    let mut p = 0.33f32;
    while p <= 1.0 {
        let s = score(p);
        if s > best.0 {
            best = (s, p);
        }
        p += 0.001;
    }
    // Refine.
    let mut fine = best;
    let mut q = best.1 - 0.0012;
    while q <= best.1 + 0.0012 {
        let s = score(q);
        if s > fine.0 {
            fine = (s, q);
        }
        q += 0.00005;
    }
    let period = fine.1;
    let (r1, phase) = coherence(period);
    let (r2, _) = coherence(period * 0.5);
    if r1.max(r2) < 0.5 {
        return None;
    }
    let origin = (phase / TAU).rem_euclid(1.0) * period;
    // Most lines must sit on the grid (beats or half beats), clearly more than chance would put
    // there: a fine grid catches stray starts too.
    let half = period * 0.5;
    let reach = (half * 0.22).min(0.07);
    let chance = 2.0 * reach / half;
    let on = onsets
        .iter()
        .filter(|&&t| {
            let x = ((t - origin) / half).rem_euclid(1.0);
            x.min(1.0 - x) * half <= reach
        })
        .count() as f32;
    if on / n < (chance + 0.45 * (1.0 - chance)).max(0.62) {
        return None;
    }
    Some((period, origin))
}

/// Beats every `period` seconds through `origin`, over the song.
pub fn grid(period: f32, origin: f32, duration: f32) -> (Vec<f32>, Vec<u32>) {
    let mut beats = Vec::new();
    let first = origin.rem_euclid(period);
    let mut t = first;
    while t < duration {
        beats.push(t);
        t += period;
    }
    // Bars of four, counted from the beat nearest the origin.
    let anchor = ((origin - first) / period).round() as i64;
    let downbeats = (0..beats.len() as u32)
        .filter(|&i| (i as i64 - anchor).rem_euclid(4) == 0)
        .collect();
    (beats, downbeats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analysis_json() -> String {
        let mut beats = Vec::new();
        let mut segments = Vec::new();
        let mut t = 0.5;
        let mut k = 0;
        while t < 60.0 {
            beats.push(format!(r#"{{"start":{t},"duration":0.5,"confidence":0.9}}"#));
            let loud = if t > 30.0 { -6.0 } else { -14.0 };
            let attack = if k % 4 == 0 { 18.0 } else { 6.0 };
            segments.push(format!(
                r#"{{"start":{t},"duration":0.5,"confidence":0.8,"loudness_start":{},"loudness_max":{loud},"loudness_max_time":0.03,"timbre":[40,60,0],"pitches":[]}}"#,
                loud - attack
            ));
            t += 0.5;
            k += 1;
        }
        let bars: Vec<String> = beats.iter().step_by(4).cloned().collect();
        format!(
            r#"{{"track":{{"duration":60,"tempo":120,"loudness":-9,"mode":0}},"beats":[{}],"bars":[{}],"tatums":[],"sections":[{{"start":0,"duration":30,"loudness":-14}},{{"start":30,"duration":30,"loudness":-6}}],"segments":[{}]}}"#,
            beats.join(","),
            bars.join(","),
            segments.join(",")
        )
    }

    #[test]
    fn hears_beats_bars_energy_and_drops() {
        let a = Analysis::from_json(analysis_json().as_bytes()).unwrap();
        let (music, feel, sections) = a.hear(60.0);
        assert_eq!(music.source, Source::Audio);
        assert!((music.tempo - 120.0).abs() < 0.5);
        assert!(music.downbeats.len() >= 28);
        assert!(feel.minor && feel.heard);
        assert_eq!(sections.len(), 2);
        // The second half is louder.
        assert!(music.energy_at(45.0) > music.energy_at(15.0) + 0.3);
        // The jump at 30 s is a hit.
        assert!(music.hits.iter().any(|&h| (h - 30.0).abs() < 0.6), "{:?}", music.hits);
        // Pulses land on beats.
        assert!(music.pulse(10.5) > 0.5);
        assert!(music.pulse(10.74) < music.pulse(10.51));
        assert_eq!(music.snap(10.43, 0.1), Some(10.5));
    }

    #[test]
    fn tolerates_missing_and_odd_fields() {
        assert!(Analysis::from_json(b"{}").is_none());
        let a = Analysis::from_json(br#"{"beats":[{"start":1.0},{"start":null},{"start":2.0}]}"#)
            .unwrap();
        assert_eq!(a.beats.len(), 3);
        let (music, _, _) = a.hear(10.0);
        assert!(music.energy.is_empty());
        assert_eq!(music.energy_at(3.0), 0.5);
    }

    #[test]
    fn finds_a_grid_only_when_there_is_one() {
        // Lines on a 96 BPM grid, on beats and half beats, with a little slop.
        let period = 60.0 / 96.0;
        let mut onsets = Vec::new();
        let mut k = 0u32;
        let mut t = 3.0;
        while onsets.len() < 48 {
            let slop = ((k * 7919) % 11) as f32 * 0.004 - 0.02;
            onsets.push(t + slop);
            t += period * [4.0, 3.5, 4.0, 4.5, 4.0, 8.0][(k % 6) as usize];
            k += 1;
        }
        let (p, origin) = guess_beat(&onsets).expect("a grid");
        assert!((p - period).abs() < 0.004, "{p}");
        let x = ((3.0 - origin) / (p * 0.5)).rem_euclid(1.0);
        assert!(x.min(1.0 - x) < 0.15);

        // Starts scattered at random find nothing.
        let mut seed = 12345u32;
        let random: Vec<f32> = (0..48)
            .map(|i| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                i as f32 * 3.7 + (seed >> 16) as f32 / 65536.0 * 3.0
            })
            .collect();
        assert!(guess_beat(&random).is_none());
    }

    #[test]
    fn words_snap_to_the_grid_and_bars_are_counted() {
        let (beats, downbeats) = grid(0.5, 0.0, 20.0);
        let music = Music {
            source: Source::Audio,
            tempo: 120.0,
            beats,
            downbeats,
            ..Music::default()
        };
        // Eighths of a 0.5 s beat are 0.25 s apart; halfway between two is too close to call.
        assert_eq!(music.on_grid(1.16, 2.0), Some(1.25));
        assert_eq!(music.on_grid(1.34, 2.0), Some(1.25));
        assert_eq!(music.on_grid(1.125, 2.0), None);
        let mut times = [1.0, 1.21, 1.47, 1.79];
        music.snap_words(&mut times, false, 0.0);
        assert_eq!(times, [1.0, 1.25, 1.5, 1.75]);
        // The first word keeps the line's own time; order holds.
        let mut tight = [2.02, 2.05, 2.08];
        music.snap_words(&mut tight, true, 0.0);
        assert_eq!(tight[0], 2.02);
        assert!(tight[1] > tight[0] && tight[2] > tight[1]);
        // With the music running ahead of the words, they land on its grid.
        let mut shifted = [1.0, 1.08];
        music.snap_words(&mut shifted, false, 0.1);
        assert!((shifted[1] + 0.1 - 1.25).abs() < 1e-5);
        let (bar, f) = music.bar_at(2.5).unwrap();
        assert_eq!(bar, 1);
        assert!((f - 0.25).abs() < 1e-4);
        // A guessed beat leaves the words alone.
        let guessed = Music {
            source: Source::Lyrics,
            ..music.clone()
        };
        let mut same = [1.0, 1.13];
        guessed.snap_words(&mut same, false, 0.0);
        assert_eq!(same, [1.0, 1.13]);
    }
}
