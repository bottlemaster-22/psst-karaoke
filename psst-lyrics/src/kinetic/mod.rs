//! Dynamic Lyrics: a film planned once per song by the [`director`] and played back on the GPU,
//! frame by frame from the song time, inside Psst's own window.

mod compose;
pub mod director;
pub mod film;
mod render;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub use compose::Options;
pub use director::{direct, FilmInput};
pub use film::*;

use crate::{clock::Clock, cover::Cover, text::TextEngine};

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

    /// The film to play and the cover it was made from.
    pub fn set_film(&mut self, film: Option<Arc<Film>>, cover: Option<&Cover>) {
        let same = match (&self.film, &film) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        match cover {
            Some(cover) => self.renderer.set_cover(cover),
            None => self.renderer.set_cover(&crate::cover::placeholder()),
        }
        self.film = film;
        self.dirty = true;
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
        let offset = -(ms as f64) / 1000.0;
        if (offset - self.clock.offset).abs() > 1e-6 {
            self.clock.offset = offset;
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
        self.last_render = Some(Instant::now());
        self.dirty = false;
        let size = [self.width as f32, self.height as f32];
        let t = self.clock.now() as f32;
        let Some(film) = self.film.clone() else {
            self.renderer
                .render(target, size, t, [0.047, 0.047, 0.051], &[], timer);
            return;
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
        self.renderer.sync_atlas(&mut self.text.atlas);
        self.renderer
            .render(target, size, t, clear, &self.composer.instances, timer);
    }

    /// When the next frame is due: at the frame cap while playing, otherwise only after a
    /// change. `None` means nothing needs drawing.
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
        let refreshes = (refresh_hz / cap).round().max(1.0);
        let interval = Duration::from_secs_f64(refreshes / refresh_hz);
        Some(self.last_render.map_or(now, |last| last + interval))
    }
}
