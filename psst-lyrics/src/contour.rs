//! The shape of a song from its start to its end, for drawing it as a line of bars.

use crate::{
    kinetic::music::{Music, ENERGY_STEP},
    model::Song,
};

/// How many steps a contour has.
pub const CONTOUR: usize = 256;

/// The song's shape from end to end, 0..1 for each of [`CONTOUR`] steps: how loud it is where that
/// was `heard`, and how much is sung elsewhere. Empty when neither is known.
pub fn contour(duration: f32, heard: Option<&Music>, song: Option<&Song>) -> Vec<f32> {
    let song = song.filter(|song| song.synced);
    if duration <= 0.0 || (heard.is_none() && song.is_none()) {
        return Vec::new();
    }
    let step = duration / CONTOUR as f32;
    // How much is sung: the share of each step with a word in it, and how quick the words are.
    let mut sung = vec![0.0f32; CONTOUR];
    for word in song.iter().flat_map(|s| &s.lines).flat_map(|l| &l.words) {
        let (a, b) = (word.start as f32 / step, (word.end as f32 / step).max(word.start as f32 / step));
        let quick = (0.34 / (word.end - word.start).max(0.12) as f32).clamp(0.55, 1.5);
        for (i, v) in sung.iter_mut().enumerate().take(b as usize + 1).skip(a as usize) {
            *v += (b.min(i as f32 + 1.0) - a.max(i as f32)).max(0.0) * quick;
        }
    }
    let most = sung.iter().copied().fold(0.0f32, f32::max).max(0.01);
    let mut out: Vec<f32> = sung.iter().map(|v| 0.1 + 0.8 * (v / most).powf(0.8)).collect();

    if let Some(music) = heard {
        // The loudest of each step, against the song's own quiet and loud.
        let loud: Vec<f32> = (0..CONTOUR)
            .map(|i| {
                let a = (i as f32 * step / ENERGY_STEP) as usize;
                let b = (((i + 1) as f32 * step / ENERGY_STEP) as usize).max(a + 1);
                let part = music.energy.get(a..b.min(music.energy.len())).unwrap_or(&[]);
                part.iter().map(|&v| v as f32).sum::<f32>() / part.len().max(1) as f32
            })
            .collect();
        let mut known: Vec<f32> = loud.iter().copied().filter(|&v| v > 0.0).collect();
        known.sort_by(f32::total_cmp);
        if let (Some(&low), Some(&high)) = (
            known.get(known.len() / 12),
            known.get(known.len().saturating_sub(1 + known.len() / 40)),
        ) {
            for (v, loud) in out.iter_mut().zip(loud).filter(|(_, loud)| *loud > 0.0) {
                let t = ((loud - low) / (high - low).max(1.0)).clamp(0.0, 1.0);
                *v = 0.16 + 0.84 * t.powf(1.25);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ipc::{LyricLine, LyricsStatus},
        kinetic::music::Source,
    };

    fn song() -> Song {
        let line = |start_ms: u64, text: &str| LyricLine {
            start_ms,
            end_ms: 0,
            text: text.into(),
            words: Vec::new(),
        };
        Song::build(
            LyricsStatus::Synced,
            &[line(20_000, "one two three four"), line(24_000, "five six"), line(60_000, "seven")],
            100.0,
        )
    }

    #[test]
    fn the_shape_follows_the_words() {
        let shape = contour(100.0, None, Some(&song()));
        assert_eq!(shape.len(), CONTOUR);
        let at = |t: f32| shape[(t / 100.0 * CONTOUR as f32) as usize];
        assert!(at(21.0) > 0.4, "sung: {}", at(21.0));
        assert!(at(5.0) < 0.2, "before the words: {}", at(5.0));
        assert!(at(45.0) < 0.2, "between them: {}", at(45.0));
    }

    #[test]
    fn the_shape_follows_what_was_heard() {
        // Heard for the first half only, loud in its second quarter.
        let mut music = Music { source: Source::Audio, ..Music::default() };
        music.energy = (0..1000)
            .map(|i| match i {
                0..=249 => 60,
                250..=499 => 220,
                _ => 0,
            })
            .collect();
        let shape = contour(100.0, Some(&music), Some(&song()));
        let at = |t: f32| shape[(t / 100.0 * CONTOUR as f32) as usize];
        assert!(at(10.0) < 0.3 && at(40.0) > 0.9, "{} {}", at(10.0), at(40.0));
        assert!(at(60.5) > 0.3, "not heard there yet, so the words stand in: {}", at(60.5));
        assert!(contour(100.0, None, None).is_empty());
    }
}
