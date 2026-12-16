//! The song position, carried forward between Psst's reports (which come about once a second).

use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Clock {
    position: f64,
    at: Instant,
    playing: bool,
    /// Added to the reported position, so lyrics can be nudged earlier or later.
    pub offset: f64,
}

impl Clock {
    pub fn new() -> Self {
        Self {
            position: 0.0,
            at: Instant::now(),
            playing: false,
            offset: 0.0,
        }
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The song position in seconds, with the offset applied.
    pub fn now(&self) -> f64 {
        self.at_instant(Instant::now()) + self.offset
    }

    /// The audio position in seconds, without the offset.
    pub fn position(&self) -> f64 {
        self.at_instant(Instant::now())
    }

    fn at_instant(&self, now: Instant) -> f64 {
        if self.playing {
            self.position + now.saturating_duration_since(self.at).as_secs_f64()
        } else {
            self.position
        }
    }

    /// Takes a reported position. Small drift is eased out so the motion stays smooth; anything
    /// larger (a seek, a pause) is taken as is.
    pub fn sync(&mut self, position: f64, playing: bool) {
        self.sync_at(position, playing, Instant::now());
    }

    pub fn sync_at(&mut self, position: f64, playing: bool, now: Instant) {
        let predicted = self.at_instant(now);
        let error = position - predicted;
        self.position = if playing && self.playing && error.abs() < 0.25 {
            predicted + error * 0.35
        } else {
            position
        };
        self.at = now;
        self.playing = playing;
    }

    /// Moves at once, e.g. right after asking Psst to seek.
    pub fn jump(&mut self, position: f64) {
        self.position = position.max(0.0);
        self.at = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn runs_while_playing_and_holds_while_paused() {
        let start = Instant::now();
        let mut clock = Clock::new();
        clock.sync_at(10.0, true, start);
        let later = start + Duration::from_millis(500);
        assert!((clock.at_instant(later) - 10.5).abs() < 1e-6);
        clock.sync_at(10.5, false, later);
        assert!((clock.at_instant(later + Duration::from_secs(3)) - 10.5).abs() < 1e-6);
    }

    #[test]
    fn small_drift_is_eased_and_seeks_jump() {
        let start = Instant::now();
        let mut clock = Clock::new();
        clock.sync_at(10.0, true, start);
        let later = start + Duration::from_secs(1);
        // Predicted 11.0, reported 11.1: moves part of the way.
        clock.sync_at(11.1, true, later);
        let eased = clock.at_instant(later);
        assert!(eased > 11.0 && eased < 11.1, "{eased}");
        // A seek lands exactly.
        clock.sync_at(42.0, true, later);
        assert!((clock.at_instant(later) - 42.0).abs() < 1e-9);
    }
}
