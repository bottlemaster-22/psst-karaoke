//! Keeps the stage from taking more of the graphics card than it is worth: measures what its
//! frames cost on the card it runs on, at the clocks that card has just then, and draws it
//! more coarsely, or finer again, to stay near a set share.

use std::{
    collections::VecDeque,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use super::engine::DETAILS;
use crate::GpuTimer;

/// The share of the card's time to stay near, and the most before something is done.
const AIM: f32 = 0.09;
const MOST: f32 = 0.125;
/// What a decision looks back over.
const WINDOW: Duration = Duration::from_millis(1500);
/// How long to wait before trying a finer step again, at first and at most.
const PATIENCE: Duration = Duration::from_secs(12);
const LONGEST: Duration = Duration::from_secs(600);

/// The step the last stage ended on, for the next one to start with.
static LAST: AtomicUsize = AtomicUsize::new(0);

/// What frames have cost lately, and what follows from it.
#[derive(Debug)]
struct Load {
    log: VecDeque<(Instant, f32)>,
    step: usize,
    since: Instant,
    patience: Duration,
    /// The last change was to a finer step.
    raised: bool,
}

impl Load {
    fn new(step: usize, now: Instant) -> Self {
        Self {
            log: VecDeque::new(),
            step: step.min(DETAILS.len() - 1),
            since: now,
            patience: PATIENCE,
            raised: false,
        }
    }

    /// A frame took the card `ms`.
    fn note(&mut self, now: Instant, ms: f32) {
        self.log.push_back((now, ms));
        while self.log.front().is_some_and(|(at, _)| now.duration_since(*at) > WINDOW) {
            self.log.pop_front();
        }
    }

    /// The share of the card's time the frames of the last moments took, once there are
    /// enough of them to tell.
    fn busy(&self, now: Instant) -> Option<f32> {
        let frames = self.log.iter().filter(|(at, _)| now.duration_since(*at) <= WINDOW);
        let (n, ms) = frames.fold((0, 0.0), |(n, sum), (_, ms)| (n + 1, sum + ms));
        (n >= 15).then(|| ms / 1000.0 / WINDOW.as_secs_f32())
    }

    /// The step to draw at from now on.
    fn decide(&mut self, now: Instant) -> usize {
        let held = now.duration_since(self.since);
        if held < WINDOW {
            return self.step;
        }
        let Some(busy) = self.busy(now) else { return self.step };
        let last = DETAILS.len() - 1;
        let to = if busy > MOST && self.step < last {
            // Straight to the first step that should do.
            let own = DETAILS[self.step].cost;
            (self.step + 1..last).find(|&s| busy * DETAILS[s].cost / own < MOST * 0.9).unwrap_or(last)
        } else if self.step > 0 && held > self.patience && busy * DETAILS[self.step - 1].cost / DETAILS[self.step].cost < AIM {
            self.step - 1
        } else {
            return self.step;
        };
        if to > self.step && self.raised {
            // The finer step was too much after all: not again so soon.
            self.patience = (self.patience * 3).min(LONGEST);
        }
        self.raised = to < self.step;
        self.step = to;
        self.since = now;
        self.log.clear();
        to
    }
}

/// Watches over one stage.
pub struct Governor {
    /// Its own, made once nobody else times the frames.
    timer: Option<GpuTimer>,
    queue: wgpu::Queue,
    load: Load,
    /// Held at one step, whatever it costs.
    pinned: Option<usize>,
}

impl Governor {
    /// `PSST_DETAIL` holds it at one step: 0 is the finest.
    pub fn new(queue: &wgpu::Queue) -> Self {
        let pinned = std::env::var("PSST_DETAIL").ok().and_then(|v| v.parse::<usize>().ok());
        Self {
            timer: None,
            queue: queue.clone(),
            load: Load::new(LAST.load(Ordering::Relaxed), Instant::now()),
            pinned: pinned.map(|s| s.min(DETAILS.len() - 1)),
        }
    }

    /// Holds it at `step`, or lets it find its own again.
    pub fn pin(&mut self, step: Option<usize>) {
        if std::env::var_os("PSST_DETAIL").is_none() {
            self.pinned = step.map(|s| s.min(DETAILS.len() - 1));
        }
    }

    /// The step to draw the next frame at.
    pub fn step(&mut self, device: &wgpu::Device) -> usize {
        if let Some(step) = self.pinned {
            return step;
        }
        let now = Instant::now();
        if let Some(timer) = &mut self.timer {
            for ms in timer.collect(device) {
                self.load.note(now, ms);
            }
        }
        let was = self.load.step;
        let step = self.load.decide(now);
        if step != was {
            log::info!("Dynamic Lyrics: drawing at step {step} of {}, was {was}", DETAILS.len() - 1);
        }
        LAST.store(step, Ordering::Relaxed);
        step
    }

    /// What somebody else's timer measured, while that one is used.
    pub fn note(&mut self, frames: &[f32]) {
        let now = Instant::now();
        for ms in frames {
            self.load.note(now, *ms);
        }
    }

    /// The timer to time the next frame with, when nobody else does.
    pub fn timer(&mut self, device: &wgpu::Device) -> Option<&GpuTimer> {
        if self.pinned.is_some() {
            return None;
        }
        if self.timer.is_none() {
            self.timer = GpuTimer::new(device, &self.queue);
        }
        self.timer.as_ref()
    }

    /// The frame timed with [`Self::timer`] is recorded.
    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if let (Some(timer), None) = (&mut self.timer, self.pinned) {
            timer.resolve(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays `seconds` at 60 frames a second on a card that needs `full` ms for a frame at
    /// the finest step, and says how often the step changed.
    fn play(load: &mut Load, from: &mut Instant, seconds: f32, full: f32) -> usize {
        let mut changes = 0;
        for _ in 0..(seconds * 60.0) as usize {
            *from += Duration::from_micros(16_667);
            load.note(*from, full * DETAILS[load.step].cost);
            let was = load.step;
            changes += usize::from(load.decide(*from) != was);
        }
        changes
    }

    #[test]
    fn a_strong_card_draws_the_finest() {
        let mut now = Instant::now();
        let mut load = Load::new(0, now);
        assert_eq!(play(&mut load, &mut now, 60.0, 1.2), 0);
        assert_eq!(load.step, 0);
    }

    #[test]
    fn a_weak_card_settles_on_what_it_can_do() {
        let mut now = Instant::now();
        let mut load = Load::new(0, now);
        play(&mut load, &mut now, 8.0, 4.0);
        assert!(load.step > 0);
        let share = 4.0 * DETAILS[load.step].cost * 60.0 / 1000.0;
        assert!(share <= MOST || load.step == DETAILS.len() - 1, "{share}");
        // And stays there rather than going back and forth.
        assert!(play(&mut load, &mut now, 300.0, 4.0) <= 6);
    }

    #[test]
    fn it_comes_back_when_the_card_wakes_up() {
        let mut now = Instant::now();
        let mut load = Load::new(0, now);
        play(&mut load, &mut now, 10.0, 6.0);
        let low = load.step;
        assert!(low > 1);
        play(&mut load, &mut now, 200.0, 1.0);
        assert_eq!(load.step, 0);
    }

    #[test]
    fn a_pause_changes_nothing() {
        let mut now = Instant::now();
        let mut load = Load::new(2, now);
        play(&mut load, &mut now, 1.0, 1.0);
        now += Duration::from_secs(100);
        assert_eq!(load.decide(now), 2);
    }
}
