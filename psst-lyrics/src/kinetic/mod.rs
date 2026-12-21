//! Dynamic Lyrics: a film planned once per song by the [`director`] and played back on the GPU,
//! frame by frame from the song time, inside Psst's own window.

pub mod art;
mod compose;
pub mod director;
pub mod film;
pub mod hearing;
mod lexicon;
pub mod music;
pub mod palette;
mod render;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub use compose::{current_shot, Options, Pace};
pub use director::{direct, FilmInput, PictureInput};
pub use film::*;

use crate::{
    clock::Clock,
    cover::Photo,
    text::TextEngine,
};

/// Time each frame may spend laying out the words of the shots ahead.
const PREFETCH_BUDGET: Duration = Duration::from_micros(1500);

pub struct Kinetic {
    renderer: render::Renderer,
    composer: compose::Composer,
    text: TextEngine,
    clock: Clock,
    film: Option<Arc<Film>>,
    options: Options,
    width: u32,
    height: u32,
    last_render: Option<Instant>,
    /// The song time of the frame last drawn.
    last_t: f32,
    /// A seek we asked for: reports from before it landed are ignored for a moment.
    pending_seek: Option<(f64, Instant)>,
    /// Something changed that a paused frame should show.
    dirty: bool,
}

impl Kinetic {
    /// `text` should come from [`TextEngine::with_fonts`] with [`FONT_FILES`]; building one
    /// takes a moment, so make it off the UI thread.
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        mut text: TextEngine,
    ) -> Self {
        let renderer = render::Renderer::new(device, queue, format);
        text.atlas.max_size = renderer.max_texture_side().min(4096);
        if text.atlas.size() < 2048 {
            text.atlas.reset(2048);
        }
        Self {
            renderer,
            composer: compose::Composer::new(),
            text,
            clock: Clock::new(),
            film: None,
            options: Options::default(),
            width: width.max(1),
            height: height.max(1),
            last_render: None,
            last_t: 0.0,
            pending_seek: None,
            dirty: true,
        }
    }

    /// Gives the text engine back with an empty atlas, freeing every GPU resource.
    pub fn into_text(mut self) -> TextEngine {
        let size = self.text.atlas.size().min(2048);
        self.text.atlas.reset(size);
        self.text
    }

    /// The text engine every Dynamic Lyrics view needs.
    pub fn text_engine() -> TextEngine {
        TextEngine::with_fonts(&FONT_FILES)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) != (self.width, self.height) {
            self.width = width;
            self.height = height;
            self.dirty = true;
        }
    }

    /// The film to play and its pictures: the cover first, then the film's own pictures in
    /// order. With none, the film runs on a placeholder cover.
    pub fn set_film(&mut self, film: Option<Arc<Film>>, photos: &[Photo]) {
        let same = match (&self.film, &film) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        if photos.is_empty() {
            self.renderer.set_photos(&[crate::cover::placeholder().photo()]);
        } else {
            self.renderer.set_photos(photos);
        }
        self.film = film;
        self.dirty = true;
    }

    /// How many quads the last frame drew.
    pub fn quads(&self) -> usize {
        self.composer.instances.len()
    }

    /// The screens' worth of pixels the last frame's quads cover, by what they paint.
    pub(crate) fn coverage_by_paint(&self) -> [f32; 20] {
        let (w, h) = (self.width as f32, self.height as f32);
        let mut out = [0.0f32; 20];
        for q in &self.composer.instances {
            let (sin, cos) = q.xform[0].sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            let hx = (cos * q.size[0] + sin * q.size[1]) * 0.5;
            let hy = (sin * q.size[0] + cos * q.size[1]) * 0.5;
            let x = ((q.center[0] + hx).min(w) - (q.center[0] - hx).max(0.0)).max(0.0);
            let y = ((q.center[1] + hy).min(h) - (q.center[1] - hy).max(0.0)).max(0.0);
            let paint = (q.xform[2] + 0.5) as usize;
            out[paint.min(19)] += x * y * (q.size[0] * q.size[1]) / (4.0 * hx * hy).max(1e-6) / (w * h).max(1.0);
        }
        out
    }

    /// The pixels the last frame's quads cover on screen, as a multiple of the screen: the
    /// fragment work it asked of the GPU.
    pub(crate) fn coverage(&self) -> f32 {
        let (w, h) = (self.width as f32, self.height as f32);
        let mut covered = 0.0;
        for q in &self.composer.instances {
            let (sin, cos) = q.xform[0].sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            let hx = (cos * q.size[0] + sin * q.size[1]) * 0.5;
            let hy = (sin * q.size[0] + cos * q.size[1]) * 0.5;
            let x = ((q.center[0] + hx).min(w) - (q.center[0] - hx).max(0.0)).max(0.0);
            let y = ((q.center[1] + hy).min(h) - (q.center[1] - hy).max(0.0)).max(0.0);
            // A turned quad fills only part of its box.
            covered += x * y * (q.size[0] * q.size[1]) / (4.0 * hx * hy).max(1e-6);
        }
        covered / (w * h).max(1.0)
    }

    pub fn film(&self) -> Option<&Arc<Film>> {
        self.film.as_ref()
    }

    pub fn track_id(&self) -> Option<&str> {
        self.film.as_ref().map(|f| f.track_id.as_str())
    }

    pub fn set_options(&mut self, options: Options) {
        if options != self.options {
            self.options = options;
            self.dirty = true;
        }
    }

    /// The player's position in seconds.
    pub fn sync(&mut self, position: f64, playing: bool) {
        if let Some((target, at)) = self.pending_seek {
            if at.elapsed() < Duration::from_millis(1500) && (position - target).abs() > 1.5 {
                return;
            }
            self.pending_seek = None;
        }
        let was = (self.clock.position(), self.clock.playing());
        self.clock.sync(position, playing);
        if !playing && (was.1 || (was.0 - position).abs() > 0.01) {
            self.dirty = true;
        }
    }

    pub fn seeked(&mut self, position: f64) {
        self.pending_seek = Some((position, Instant::now()));
        self.clock.jump(position);
        self.dirty = true;
    }

    pub fn toggled(&mut self) {
        let playing = !self.clock.playing();
        self.clock.sync(self.clock.position(), playing);
        self.dirty = true;
    }

    /// Shows the film `ms` milliseconds later (positive) or earlier (negative).
    pub fn set_offset_ms(&mut self, ms: i32) {
        self.set_offsets_ms(ms, 0);
    }

    /// Shows the film later by `all_ms` (positive) or earlier, of which `song_ms` moves only
    /// the words: the song's own lyric timing. The beat follows the rest, which makes up for
    /// the sound reaching the ears late.
    pub fn set_offsets_ms(&mut self, all_ms: i32, song_ms: i32) {
        let offset = -(all_ms as f64) / 1000.0;
        let shift = song_ms as f32 / 1000.0;
        if (offset - self.clock.offset).abs() > 1e-6 || shift != self.composer.music_shift {
            self.clock.offset = offset;
            self.composer.music_shift = shift;
            self.dirty = true;
        }
    }

    /// The beat heard live while the song plays, for a film made without hearing it.
    pub fn set_live_music(&mut self, music: Option<Arc<music::Music>>) {
        let same = match (&self.composer.live, &music) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.composer.live = music;
            self.dirty = true;
        }
    }

    pub fn song_time(&self) -> f64 {
        self.clock.now()
    }

    pub fn position(&self) -> f64 {
        self.clock.position()
    }

    /// Draws the frame for the current song time into `target`, clearing it.
    pub fn render(&mut self, target: &wgpu::TextureView) {
        self.render_timed(target, None);
    }

    /// [`Self::render`], timing its passes on the GPU with `timer`.
    pub fn render_timed(&mut self, target: &wgpu::TextureView, timer: Option<&crate::GpuTimer>) {
        let frame = self.build_frame();
        self.draw_frame(target, frame, timer);
    }

    /// The CPU half of a frame: lays out the words at the clock's time and builds the quads.
    /// Returns that time and the colour to clear to.
    pub(crate) fn build_frame(&mut self) -> (f32, [f32; 3]) {
        self.last_render = Some(Instant::now());
        self.dirty = false;
        let size = [self.width as f32, self.height as f32];
        let t = self.clock.now() as f32;
        self.last_t = t;
        let Some(film) = self.film.clone() else {
            self.composer.instances.clear();
            self.composer.runs.clear();
            return (t, [0.047, 0.047, 0.051]);
        };
        self.composer
            .prefetch(&film, &mut self.text, t, PREFETCH_BUDGET);
        let before = self.text.atlas.generation;
        let mut clear = self
            .composer
            .compose(&film, &mut self.text, t, size, &self.options);
        if self.text.atlas.generation != before {
            // The atlas started over while laying out: build the frame again on the new one.
            clear = self
                .composer
                .compose(&film, &mut self.text, t, size, &self.options);
        }
        (t, clear)
    }

    /// The GPU half: uploads what changed and records and submits the passes.
    pub(crate) fn draw_frame(
        &mut self,
        target: &wgpu::TextureView,
        (t, clear): (f32, [f32; 3]),
        timer: Option<&crate::GpuTimer>,
    ) {
        let size = [self.width as f32, self.height as f32];
        self.renderer.sync_atlas(&mut self.text.atlas);
        self.renderer.render(
            target,
            size,
            t,
            clear,
            &self.composer.instances,
            &self.composer.runs,
            self.composer.grade,
            timer,
        );
    }

    /// When the next frame is due. While words come on, the beat kicks or a cut lands, at the
    /// frame cap; while the page only drifts, at the few frames a second it needs; while
    /// nothing moves, not until
    /// the next thing does. `None` means nothing needs drawing.
    pub fn next_frame(&self, refresh_hz: f64, cap_hz: f64) -> Option<Instant> {
        let now = Instant::now();
        if self.dirty || self.last_render.is_none() {
            return Some(now);
        }
        if self.film.is_none() || !self.clock.playing() {
            return None;
        }
        let cap = cap_hz.min(refresh_hz).max(1.0);
        // A whole number of display refreshes per frame keeps the motion even.
        let every = |fps: f64| (refresh_hz / fps.min(cap)).round().max(1.0) / refresh_hz;
        let t = self.clock.now() as f32;
        let pace = self.composer.pace;
        let drift = (pace.drift > 0.0).then(|| every(pace.drift as f64) as f32);
        let due = next_due(pace, t, self.last_t, every(cap) as f32, drift);
        let last = self.last_render.unwrap_or(now);
        let soonest = last + Duration::from_secs_f64(every(cap));
        Some((now + Duration::from_secs_f32((due - t).clamp(0.0, 30.0))).max(soonest))
    }

    /// How soon the picture last drawn changes.
    pub fn pace(&self) -> Pace {
        self.composer.pace
    }
}

/// The song time of the frame after one drawn at `last`, for a page that moves as `pace` says,
/// at `now`: `fast` and `drift` are the gaps between frames at the cap and while drifting.
pub fn next_due(pace: Pace, now: f32, last: f32, fast: f32, drift: Option<f32>) -> f32 {
    let soonest = last + fast;
    if now < pace.fast_until {
        return soonest;
    }
    let mut due = pace.next.min(now + 30.0);
    if let Some(drift) = drift {
        due = due.min(last + drift);
    }
    due.max(soonest)
}
