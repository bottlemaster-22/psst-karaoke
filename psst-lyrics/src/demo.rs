//! A stand-in player for trying the window without Psst: two made-up songs with original words,
//! painted covers and a clock that plays, pauses, seeks and skips.

use std::time::Instant;

use image::{Rgba, RgbaImage};

use crate::ipc::{LyricLine, LyricsPayload, LyricsStatus, TrackInfo};

pub struct DemoTrack {
    pub info: TrackInfo,
    lines: &'static [(u64, &'static str)],
}

impl DemoTrack {
    pub fn lyrics(&self) -> LyricsPayload {
        LyricsPayload {
            track_id: self.info.id.clone(),
            status: LyricsStatus::Synced,
            lines: self
                .lines
                .iter()
                .map(|(start_ms, text)| LyricLine {
                    start_ms: *start_ms,
                    end_ms: 0,
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
        }
    }
}

const GLASS_HARBOR: &[(u64, &str)] = &[
    (6000, "Streetlights hum a quiet tune"),
    (9200, "Painting gold across the room"),
    (12400, "I count the seconds, one by one"),
    (15800, "Waiting on a borrowed sun"),
    (19500, "♪"),
    (27000, "Hold on, hold on"),
    (29600, "The night is young and so are we"),
    (33000, "Hold on, hold on"),
    (35600, "Let the harbor carry me"),
    (39500, "Ooooh"),
    (44000, "Glass and neon, salt and rain"),
    (47200, "Every wave just says your name"),
    (50600, "And if the tide forgets the shore"),
    (54000, "I'll still be dancing on the floor"),
    (58500, "♪"),
];

const PAPER_SATELLITES: &[(u64, &str)] = &[
    (2800, "We built a rocket out of paper and glue"),
    (6400, "Painted the windows a midnight blue"),
    (10000, "Counted to ten and we let it fly"),
    (13200, "Two paper satellites lighting up the sky"),
    (16800, "Round and round, round and round we go"),
    (20500, "Spinning through the static and the radio glow"),
    (25000, "Say it again, say it again"),
    (28400, "Say it like the summer's never gonna end"),
    (33000, "♪"),
    (40000, "Round and round"),
    (42600, "Round and round we go"),
];

pub fn tracks() -> Vec<DemoTrack> {
    vec![
        DemoTrack {
            info: TrackInfo {
                id: "demo:glass-harbor".into(),
                title: "Glass Harbor".into(),
                artist: "The Night Ferries".into(),
                album: "Lanterns".into(),
                duration_ms: 66_000,
            },
            lines: GLASS_HARBOR,
        },
        DemoTrack {
            info: TrackInfo {
                id: "demo:paper-satellites".into(),
                title: "Paper Satellites".into(),
                artist: "Lumen Coast".into(),
                album: "Static Bloom".into(),
                duration_ms: 50_000,
            },
            lines: PAPER_SATELLITES,
        },
    ]
}

/// Plays the demo tracks in a loop.
pub struct DemoPlayer {
    tracks: Vec<DemoTrack>,
    index: usize,
    position: f64,
    at: Instant,
    playing: bool,
}

impl DemoPlayer {
    pub fn new(index: usize) -> Self {
        let tracks = tracks();
        Self {
            index: index % tracks.len(),
            tracks,
            position: 0.0,
            at: Instant::now(),
            playing: true,
        }
    }

    pub fn track(&self) -> &DemoTrack {
        &self.tracks[self.index]
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn position(&self) -> f64 {
        if self.playing {
            self.position + self.at.elapsed().as_secs_f64()
        } else {
            self.position
        }
    }

    pub fn seek(&mut self, position: f64) {
        let duration = self.track().info.duration_ms as f64 / 1000.0;
        self.position = position.clamp(0.0, duration);
        self.at = Instant::now();
    }

    pub fn play_pause(&mut self) {
        self.position = self.position();
        self.at = Instant::now();
        self.playing = !self.playing;
    }

    /// Moves to another track, wrapping around.
    pub fn skip(&mut self, step: i32) {
        let count = self.tracks.len() as i32;
        self.index = (self.index as i32 + step).rem_euclid(count) as usize;
        self.position = 0.0;
        self.at = Instant::now();
        self.playing = true;
    }

    /// Goes to the next track when this one is over. Returns whether it did.
    pub fn advance(&mut self) -> bool {
        let duration = self.track().info.duration_ms as f64 / 1000.0;
        if self.playing && self.position() >= duration {
            self.skip(1);
            true
        } else {
            false
        }
    }
}

/// A painted cover for demo track `index`.
pub fn cover(index: usize) -> RgbaImage {
    match index % 2 {
        0 => harbor_cover(512),
        _ => satellite_cover(512),
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn pixel(rgb: [f32; 3]) -> Rgba<u8> {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Rgba([c(rgb[0]), c(rgb[1]), c(rgb[2]), 255])
}

/// A cheap, repeatable hash to scatter details.
fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Dusk over a harbour: a low sun, a violet sky and a sea striped with its reflection.
fn harbor_cover(size: u32) -> RgbaImage {
    let horizon = 0.62;
    RgbaImage::from_fn(size, size, |px, py| {
        let u = px as f32 / size as f32;
        let v = py as f32 / size as f32;
        let sun = (u - 0.5, v - horizon + 0.07);
        let sun_d = (sun.0 * sun.0 + sun.1 * sun.1).sqrt();
        if v < horizon {
            let t = v / horizon;
            let mut rgb = mix([0.13, 0.07, 0.30], [0.62, 0.19, 0.42], t * 1.1);
            rgb = mix(rgb, [1.0, 0.55, 0.32], smooth(0.55, 1.0, t));
            // The sun and its halo.
            rgb = mix(
                rgb,
                [1.0, 0.78, 0.45],
                (1.0 - smooth(0.0, 0.42, sun_d)) * 0.55,
            );
            rgb = mix(rgb, [1.0, 0.93, 0.72], 1.0 - smooth(0.105, 0.112, sun_d));
            // A few thin clouds.
            let band = ((v * 38.0 + (u * 5.0).sin() * 0.8).sin() * 0.5 + 0.5).powf(14.0);
            rgb = mix(rgb, [0.95, 0.5, 0.45], band * smooth(0.2, 0.5, t) * 0.35);
            pixel(rgb)
        } else {
            let t = (v - horizon) / (1.0 - horizon);
            let mut rgb = mix([0.36, 0.13, 0.32], [0.05, 0.05, 0.16], t.powf(0.7));
            // Broken stripes of sunlight on the water.
            let wobble = (v * 160.0).sin() * 0.012 + (v * 57.0 + u * 9.0).sin() * 0.008;
            let column = 1.0 - smooth(0.02, 0.16 + t * 0.12, (u - 0.5 + wobble).abs());
            let ripple = ((v - horizon) * 300.0 / (0.25 + t)).sin() * 0.5 + 0.5;
            rgb = mix(
                rgb,
                [1.0, 0.7, 0.42],
                column * smooth(0.35, 0.9, ripple) * (1.0 - t * 0.7),
            );
            pixel(rgb)
        }
    })
}

/// A night sky with stars, an orbit and two small satellites.
fn satellite_cover(size: u32) -> RgbaImage {
    RgbaImage::from_fn(size, size, |px, py| {
        let u = px as f32 / size as f32;
        let v = py as f32 / size as f32;
        let glow_d = ((u - 0.28).powi(2) + (v - 0.8).powi(2)).sqrt();
        let mut rgb = mix([0.03, 0.06, 0.18], [0.04, 0.34, 0.42], v * 0.9);
        rgb = mix(
            rgb,
            [0.2, 0.75, 0.7],
            (1.0 - smooth(0.0, 0.55, glow_d)) * 0.5,
        );
        rgb = mix(
            rgb,
            [0.55, 0.25, 0.65],
            (1.0 - smooth(0.0, 0.5, ((u - 0.85).powi(2) + (v - 0.15).powi(2)).sqrt())) * 0.35,
        );
        // Stars.
        let cell = 9;
        let (cx, cy) = (px / cell, py / cell);
        let star = hash(cx, cy);
        if star > 0.93 {
            let sx = (cx * cell) as f32 + hash(cy, cx) * cell as f32;
            let sy = (cy * cell) as f32 + hash(cx + 7, cy + 3) * cell as f32;
            let d = ((px as f32 - sx).powi(2) + (py as f32 - sy).powi(2)).sqrt();
            let bright = (star - 0.93) / 0.07;
            rgb = mix(
                rgb,
                [1.0, 0.97, 0.9],
                (1.0 - smooth(0.4, 1.6 + bright, d)) * (0.5 + 0.5 * bright),
            );
        }
        // An orbit, slightly tilted.
        let (ox, oy) = (u - 0.5, v - 0.52);
        let (a, b) = (0.34, 0.12);
        let (c, s) = (0.25f32.cos(), 0.25f32.sin());
        let (rx, ry) = (ox * c + oy * s, -ox * s + oy * c);
        let ring = ((rx / a).powi(2) + (ry / b).powi(2)).sqrt();
        rgb = mix(
            rgb,
            [0.85, 0.95, 1.0],
            (1.0 - smooth(0.0, 0.025, (ring - 1.0).abs())) * 0.6,
        );
        // Two satellites on the orbit.
        for angle in [0.6f32, 3.9] {
            let (ex, ey) = (a * angle.cos(), b * angle.sin());
            let (sx, sy) = (ex * c - ey * s + 0.5, ex * s + ey * c + 0.52);
            let d = (u - sx).abs() + (v - sy).abs();
            rgb = mix(rgb, [1.0, 1.0, 1.0], 1.0 - smooth(0.012, 0.018, d));
            rgb = mix(rgb, [0.7, 0.95, 1.0], (1.0 - smooth(0.0, 0.09, d)) * 0.35);
        }
        pixel(rgb)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Song;

    #[test]
    fn demo_songs_have_lines_interludes_and_covers() {
        for (index, track) in tracks().iter().enumerate() {
            let payload = track.lyrics();
            let song = Song::build(
                payload.status,
                &payload.lines,
                track.info.duration_ms as f64 / 1000.0,
            );
            assert!(song.synced);
            assert!(song.lines.len() >= 10);
            assert!(!song.interludes.is_empty(), "{}", track.info.title);
            let cover = cover(index);
            assert_eq!(cover.dimensions(), (512, 512));
        }
    }

    #[test]
    fn the_player_pauses_seeks_and_wraps() {
        let mut player = DemoPlayer::new(0);
        player.play_pause();
        assert!(!player.playing());
        player.seek(30.0);
        assert!((player.position() - 30.0).abs() < 1e-9);
        player.skip(-1);
        assert_eq!(player.index(), 1);
        player.skip(1);
        assert_eq!(player.index(), 0);
        assert!(player.playing());
    }
}
