//! Timing every sung word from the song itself.
//!
//! Spotify's synced lyrics say when each line starts, often a little early or late, and
//! nothing about the words within it. Once Psst has heard a song through, its audio goes to
//! Whisper, a speech recogniser that runs on the CPU, a stretch at a time, with the lines
//! sung just before as context. Whatever it makes out is matched to the lyrics
//! ([`psst_lyrics::align`]), so each line starts when its first words were really sung and
//! each word lands where it was heard. The result is kept beside the song's film as
//! [`TIMING_FILE`], and the film is made again from it.
//!
//! This runs once per song, on one background thread at the lowest priority, so a game
//! keeps the CPU it wants; a four-minute song takes about a minute. The speech model, 57 MB,
//! is downloaded the first time it is needed.

pub mod tape;
#[cfg(feature = "voice")]
mod whisper;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
#[cfg(feature = "voice")]
use std::sync::atomic::{AtomicBool, Ordering};

use crossbeam_channel::Receiver;
#[cfg(feature = "voice")]
use crossbeam_channel::Sender;
use psst_lyrics::{LyricLine, LyricsPayload};
use serde::{Deserialize, Serialize};

use crate::data::Track;

/// The lyrics as timed from the song, kept beside its film.
pub const TIMING_FILE: &str = "timing.json";

/// A song heard through, to be timed.
pub struct Job {
    pub track: Arc<Track>,
    /// The song's Dynamic Lyrics folder, which holds its lyrics.
    pub folder: PathBuf,
    /// The song at [`tape::RATE`], mono, as it was heard.
    pub tape: Vec<f32>,
}

/// What [`TIMING_FILE`] holds.
#[derive(Serialize, Deserialize)]
pub struct Timing {
    /// The text of each line it was made for, to tell whether the lyrics changed since.
    pub texts: Vec<String>,
    pub lines: Vec<LyricLine>,
    /// Words of the lyrics matched to words heard, of all of them.
    pub matched: usize,
    pub total: usize,
}

impl Timing {
    /// The timing kept in `folder`, if it was made for these very lines.
    pub fn load(folder: &Path, lines: &[LyricLine]) -> Option<Self> {
        let bytes = fs::read(folder.join(TIMING_FILE)).ok()?;
        let timing: Timing = serde_json::from_slice(&bytes).ok()?;
        let same = timing.texts.len() == lines.len()
            && timing.lines.len() == lines.len()
            && timing.texts.iter().zip(lines).all(|(t, l)| *t == l.text);
        same.then_some(timing)
    }
}

/// Times `lyrics` from what was heard of the song, where that was done for these lines.
pub fn apply_timing(folder: &Path, lyrics: &mut LyricsPayload) -> bool {
    let Some(timing) = Timing::load(folder, &lyrics.lines) else {
        return false;
    };
    for (line, timed) in lyrics.lines.iter_mut().zip(timing.lines) {
        line.start_ms = timed.start_ms;
        line.words = timed.words;
    }
    true
}

/// Whether the lyrics are sung in English, which is all the speech model knows.
pub fn sounds_english(lines: &[LyricLine]) -> bool {
    const COMMON: &[&str] = &[
        "the", "you", "i", "and", "to", "my", "it", "in", "of", "is", "that", "your", "we", "be",
        "all", "what", "don't", "i'm", "know", "just", "like", "with", "for", "this", "but",
        "on", "love", "oh", "can", "when", "yeah", "they", "it's", "was", "get", "she", "he",
        "got", "never", "baby", "up", "down", "now", "are",
    ];
    let mut words = 0usize;
    let mut common = 0usize;
    let (mut letters, mut plain) = (0usize, 0usize);
    for line in lines {
        for c in line.text.chars().filter(|c| c.is_alphabetic()) {
            letters += 1;
            plain += c.is_ascii() as usize;
        }
        for word in line.text.split_whitespace() {
            let word = word
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_lowercase()
                .replace('’', "'");
            words += 1;
            common += COMMON.contains(&word.as_str()) as usize;
        }
    }
    words >= 12 && plain as f32 >= letters as f32 * 0.97 && common as f32 >= words as f32 * 0.15
}

/// The worker that times songs, one at a time.
pub struct Voice {
    #[cfg(feature = "voice")]
    jobs: Sender<Job>,
    #[cfg(feature = "voice")]
    worker: Arc<Worker>,
    #[cfg(feature = "voice")]
    exited: Receiver<()>,
    done: Receiver<Arc<Track>>,
}

/// What the app and the worker both see.
#[cfg(feature = "voice")]
#[derive(Default)]
pub struct Worker {
    /// The app is closing: stop at the next chance.
    pub stop: AtomicBool,
    /// A song is being timed.
    pub busy: AtomicBool,
}

impl Voice {
    /// Starts the worker. The speech model is kept in `models`.
    #[cfg_attr(not(feature = "voice"), allow(unused_variables))]
    pub fn start(models: Option<PathBuf>, proxy: Option<String>) -> Self {
        #[cfg(feature = "voice")]
        {
            let (jobs, rx) = crossbeam_channel::unbounded();
            let (done_tx, done) = crossbeam_channel::unbounded();
            let (exited_tx, exited) = crossbeam_channel::bounded(1);
            let worker = Arc::new(Worker::default());
            if let Some(models) = models {
                let shared = worker.clone();
                let spawned = std::thread::Builder::new()
                    .name("voice".into())
                    .spawn(move || {
                        whisper::run(models, proxy, rx, done_tx, &shared);
                        let _ = exited_tx.send(());
                    });
                if let Err(err) = spawned {
                    log::warn!("voice: could not start: {err}");
                }
            }
            Self {
                jobs,
                worker,
                exited,
                done,
            }
        }
        #[cfg(not(feature = "voice"))]
        {
            Self {
                done: crossbeam_channel::never(),
            }
        }
    }

    /// Whether this build can time songs at all.
    pub const AVAILABLE: bool = cfg!(feature = "voice");

    /// Whether this PC can: the speech model is built for the vector instructions of every
    /// x86 CPU since 2013, and would crash on one without them.
    pub fn supported() -> bool {
        #[cfg(target_arch = "x86_64")]
        {
            Self::AVAILABLE
                && std::arch::is_x86_feature_detected!("avx2")
                && std::arch::is_x86_feature_detected!("fma")
                && std::arch::is_x86_feature_detected!("f16c")
                && std::arch::is_x86_feature_detected!("bmi2")
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            Self::AVAILABLE
        }
    }

    #[cfg_attr(not(feature = "voice"), allow(unused_variables))]
    pub fn send(&self, job: Job) {
        #[cfg(feature = "voice")]
        let _ = self.jobs.send(job);
    }

    /// Songs timed since the last call, whose films are to be made again.
    pub fn take_done(&self) -> Vec<Arc<Track>> {
        self.done.try_iter().collect()
    }

    /// The app is closing. Whisper, if it is at work, stops within a moment; it is waited
    /// for, so that none of it is left running as the app ends.
    pub fn stop(&self) {
        #[cfg(feature = "voice")]
        {
            self.worker.stop.store(true, Ordering::Relaxed);
            if self.worker.busy.load(Ordering::Relaxed) {
                let _ = self.exited.recv_timeout(std::time::Duration::from_secs(3));
            }
        }
    }
}

/// Stretches of the song to hear at once, each within Whisper's thirty seconds and cut
/// between lines, with the lines sung just before each: `(from, to, before)` in seconds.
///
/// Whisper takes its hint as what was said before. Given the very words of the stretch, it
/// takes them as heard already and makes out next to nothing: on a test song it heard 26
/// words that way, against 490 with the lines before.
pub fn stretches(lines: &[LyricLine], length: f32) -> Vec<(f32, f32, String)> {
    const MOST: f32 = 29.5;
    const AROUND: f32 = 2.0;
    let sung: Vec<(f32, f32, &str)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.text.chars().any(|c| c.is_alphanumeric()))
        .map(|(i, l)| {
            let start = l.start_ms as f32 / 1000.0;
            let next = lines
                .get(i + 1)
                .map_or(length, |n| n.start_ms as f32 / 1000.0);
            let end = next.min(start + 10.0).max(start + 0.5);
            (start, end, l.text.as_str())
        })
        .collect();
    let mut out: Vec<(f32, f32, String)> = Vec::new();
    let mut k = 0;
    while k < sung.len() {
        let floor = out.last().map_or(0.0, |o| o.1);
        let from = (sung[k].0 - AROUND).max(floor).max(0.0);
        let mut to = (sung[k].1 + AROUND).min(from + MOST);
        let before = sung[k.saturating_sub(3)..k]
            .iter()
            .map(|s| s.2)
            .collect::<Vec<_>>()
            .join(" ");
        k += 1;
        while k < sung.len() && sung[k].1 + AROUND - from <= MOST {
            to = sung[k].1 + AROUND;
            k += 1;
        }
        let to = to.min(length);
        if to - from > 0.5 {
            out.push((from, to, before));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(ms: u64, text: &str) -> LyricLine {
        LyricLine {
            start_ms: ms,
            end_ms: 0,
            text: text.into(),
            words: Vec::new(),
        }
    }

    #[test]
    fn stretches_fit_whisper_and_cover_every_line() {
        let lines: Vec<LyricLine> = (0..30)
            .map(|i| line(10_000 + i * 4_000, "paper boats along the gutter"))
            .chain([line(200_000, ""), line(230_000, "late line at last")])
            .collect();
        let s = stretches(&lines, 240.0);
        for w in &s {
            assert!(w.1 - w.0 <= 29.5 + 1e-3, "{:?}", (w.0, w.1));
        }
        for pair in s.windows(2) {
            assert!(pair[1].0 >= pair[0].1 - 1e-3, "no stretch is heard twice");
        }
        for l in lines.iter().filter(|l| !l.text.is_empty()) {
            let at = l.start_ms as f32 / 1000.0;
            assert!(s.iter().any(|w| w.0 <= at && at < w.1), "{at} is heard");
        }
        // The long gap before the last line is not listened to.
        assert!(s.iter().all(|w| !(w.0 < 215.0 && w.1 > 215.0)));
        // Each stretch comes with the lines before it.
        assert!(s[0].2.is_empty());
        assert!(s.last().unwrap().2.starts_with("paper boats"));
        assert!(!s.last().unwrap().2.contains("late line"));
    }

    #[test]
    fn english_is_told_from_other_languages() {
        let en = [
            line(0, "I don't know what you want from me tonight"),
            line(1, "Running down the road and it's all on fire"),
            line(2, "We could be the ones that never get away"),
        ];
        let es = [
            line(0, "No sé lo que quieres de mí esta noche"),
            line(1, "Corriendo por la calle y todo está en llamas"),
            line(2, "Podemos ser los que nunca se van de aquí"),
        ];
        assert!(sounds_english(&en));
        assert!(!sounds_english(&es));
    }

    #[test]
    fn timing_is_used_only_for_the_lines_it_was_made_for() {
        let dir = std::env::temp_dir().join(format!("psst-timing-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let lines = vec![line(1_000, "one two"), line(5_000, "three four")];
        let mut timed = lines.clone();
        timed[0].start_ms = 1_300;
        timed[0].words = vec![Some(1_300), Some(1_700)];
        let timing = Timing {
            texts: lines.iter().map(|l| l.text.clone()).collect(),
            lines: timed,
            matched: 2,
            total: 4,
        };
        fs::write(dir.join(TIMING_FILE), serde_json::to_vec(&timing).unwrap()).unwrap();
        let mut payload = LyricsPayload {
            track_id: "x".into(),
            status: psst_lyrics::LyricsStatus::Synced,
            lines: lines.clone(),
        };
        assert!(apply_timing(&dir, &mut payload));
        assert_eq!(payload.lines[0].start_ms, 1_300);
        assert_eq!(payload.lines[0].words, vec![Some(1_300), Some(1_700)]);
        // Changed lyrics leave it unused.
        let mut changed = LyricsPayload {
            lines: vec![line(1_000, "one two"), line(5_000, "three five")],
            ..payload
        };
        assert!(!apply_timing(&dir, &mut changed));
        assert_eq!(changed.lines[0].start_ms, 1_000);
        let _ = fs::remove_dir_all(&dir);
    }
}
