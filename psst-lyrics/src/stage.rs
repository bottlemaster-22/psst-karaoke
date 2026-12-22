//! The lyrics view as a piece of another window: Psst draws it into its own surface, under
//! its own interface, and feeds it the playback state directly.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    clock::Clock,
    cover::Cover,
    gpu::{Frame, Renderer},
    ipc::{LyricsPayload, TrackInfo},
    kinetic::music::Music,
    light::Light,
    scene::{Action, Need, Scene},
    text::TextEngine,
};

/// Frames per second when only the ambient backdrop moves.
const AMBIENT_FPS: f64 = 30.0;

pub struct Stage {
    renderer: Renderer,
    scene: Scene,
    text: TextEngine,
    clock: Clock,
    start: Instant,
    last_render: Option<Instant>,
    /// A seek we asked for: reports from before it landed are ignored for a moment.
    pending_seek: Option<(f64, Instant)>,
    width: u32,
    height: u32,
}

/// What a stage needs before its first frame: the shaders and the faces. Making them takes a
/// moment, so make them off the interface's thread.
pub struct StageParts {
    renderer: Renderer,
    text: TextEngine,
}

impl StageParts {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: Renderer::new(device, queue, format, 1, 1),
            text: TextEngine::new(),
        }
    }
}

impl Stage {
    pub fn new(parts: StageParts, width: u32, height: u32, scale: f32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let StageParts { mut renderer, text } = parts;
        renderer.resize(width, height);
        Self {
            renderer,
            scene: Scene::new(width as f32, height as f32, scale),
            text,
            clock: Clock::new(),
            start: Instant::now(),
            last_render: None,
            pending_seek: None,
            width,
            height,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) != (self.width, self.height) {
            self.renderer.resize(width, height);
            self.width = width;
            self.height = height;
        }
        self.scene.resize(width as f32, height as f32, scale);
    }

    /// What the window draws over the foot of the stage: the words keep clear of it.
    pub fn set_foot(&mut self, foot: Foot) {
        self.scene.set_foot(foot);
    }

    /// Lyrics text size (1 is the default) and whether lines are centred.
    pub fn set_text_style(&mut self, scale: f32, center: bool) {
        self.scene.set_text_style(scale, center);
    }

    pub fn set_track(&mut self, info: Option<TrackInfo>) {
        if info.is_none() {
            self.clock.sync(0.0, false);
            self.scene.set_playing(false);
        }
        self.scene.set_track(info);
    }

    pub fn track_id(&self) -> Option<&str> {
        self.scene.track_id()
    }

    pub fn set_lyrics(&mut self, payload: &LyricsPayload) {
        self.scene.set_lyrics(payload);
    }

    /// Cover art for `track_id`, decoded off the UI thread with [`decode_cover`].
    pub fn set_cover(&mut self, track_id: &str, cover: &Cover) {
        if self.scene.track_id() != Some(track_id) {
            return;
        }
        self.scene.set_art(cover.light);
        self.renderer.set_art(cover);
    }

    /// The light the rest of the window has, in place of the cover's own.
    pub fn set_light(&mut self, light: Light) {
        self.scene.set_light(light);
    }

    /// The song's shape from end to end, 0..1 each; empty while nothing is known.
    pub fn set_contour(&mut self, contour: &Arc<Vec<f32>>) {
        self.scene.set_contour(contour);
    }

    /// The beat as it was heard, running `shift` seconds later than the words.
    pub fn set_music(&mut self, music: Option<Arc<Music>>, shift: f32) {
        self.scene.set_music(music, shift);
    }

    /// Whether the song is in the listener's library; `None` hides the heart.
    pub fn set_liked(&mut self, liked: Option<bool>) {
        self.scene.set_liked(liked);
    }

    /// The view was just opened: everything comes in.
    pub fn enter(&mut self) {
        self.scene.enter();
    }

    /// The player's position in seconds.
    pub fn sync(&mut self, position: f64, playing: bool) {
        if let Some((target, at)) = self.pending_seek {
            if at.elapsed() < Duration::from_millis(1500) && (position - target).abs() > 1.5 {
                return;
            }
            self.pending_seek = None;
        }
        self.clock.sync(position, playing);
        self.scene.set_playing(playing);
    }

    /// Psst was just asked to seek to `position`.
    pub fn seeked(&mut self, position: f64) {
        self.pending_seek = Some((position, Instant::now()));
        self.clock.jump(position);
    }

    /// Psst was just asked to play or pause: answer at once, the report confirms it later.
    pub fn toggled(&mut self) {
        let playing = !self.clock.playing();
        self.clock.sync(self.clock.position(), playing);
        self.scene.set_playing(playing);
    }

    /// Shows lyrics `ms` milliseconds later (positive) or earlier (negative).
    pub fn set_offset_ms(&mut self, ms: i32) {
        self.clock.offset = -(ms as f64) / 1000.0;
    }

    /// The song time the lyrics are drawn at, offset included.
    pub fn song_time(&self) -> f64 {
        self.clock.now()
    }

    /// Where the offset-free audio is, in seconds.
    pub fn position(&self) -> f64 {
        self.clock.position()
    }

    pub fn offset(&self) -> f64 {
        self.clock.offset
    }

    pub fn duration(&self) -> f64 {
        self.scene.duration()
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.scene.pointer_moved(x, y);
    }

    pub fn pointer_left(&mut self) {
        self.scene.pointer_left();
    }

    pub fn hovering_clickable(&self) -> bool {
        self.scene.hovering_clickable()
    }

    pub fn click(&mut self, x: f32, y: f32) -> Option<Action> {
        self.scene.click(x, y)
    }

    pub fn scroll(&mut self, pixels: f32) {
        self.scene.scroll(pixels);
    }

    pub fn set_controls_visible(&mut self, visible: bool) {
        self.scene.set_controls_visible(visible);
    }

    /// The start of the line `step` lines from the current one.
    pub fn line_start_from(&self, step: i32) -> Option<f64> {
        self.scene.line_start_from(self.clock.now(), step)
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.scene.toast(text);
    }

    /// Advances the animation and records with `encoder` what draws a frame into `target`,
    /// clearing it. `timer` times its passes on the GPU.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, timer: Option<&crate::GpuTimer>) {
        let now = Instant::now();
        let dt = self
            .last_render
            .map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.last_render = Some(now);
        let wall = now.duration_since(self.start).as_secs_f64();
        let song_t = self.clock.now();
        self.scene.update(&mut self.text, wall, song_t, dt);
        self.renderer.sync_atlas(&mut self.text.atlas);
        if self.scene.lyrics_changed {
            self.renderer.set_lyric_glyphs(self.scene.lyric_glyphs());
            self.scene.lyrics_changed = false;
        }
        if self.scene.labels_changed {
            self.renderer.set_label_glyphs(self.scene.label_glyphs());
            self.scene.labels_changed = false;
        }
        let frame = Frame {
            globals: self.scene.globals(song_t),
            lines: self.scene.line_states(),
            shapes: self.scene.shapes(),
            overlay_from: self.scene.overlay_from(),
            redraw_backdrop: self.scene.backdrop_moved(),
        };
        self.renderer.record(encoder, target, &frame, timer);
    }

    /// When the next frame is due, given the last one and the display: `None` while nothing
    /// moves and nothing is scheduled.
    pub fn next_frame(&self, refresh_hz: f64, cap_hz: f64) -> Option<Instant> {
        let need = self.scene.need(self.clock.now());
        let now = Instant::now();
        let mut due = match need {
            Need::Idle => None,
            Need::Ambient | Need::Full => {
                let cap = if need == Need::Ambient {
                    AMBIENT_FPS.min(cap_hz)
                } else {
                    cap_hz
                }
                .min(refresh_hz)
                .max(1.0);
                // A whole number of display refreshes per frame keeps the motion even.
                let refreshes = (refresh_hz / cap).round().max(1.0);
                let interval = Duration::from_secs_f64(refreshes / refresh_hz);
                Some(self.last_render.map_or(now, |last| last + interval))
            }
        };
        if let Some(at) = self.scene.wake_at() {
            let at = self.start + Duration::from_secs_f64(at.max(0.0));
            due = Some(due.map_or(at, |due: Instant| due.min(at)));
        }
        due
    }
}

/// Decodes cover art for [`Stage::set_cover`]; slow enough to keep off the UI thread.
pub fn decode_cover(bytes: &[u8]) -> Cover {
    crate::cover::decode(bytes).unwrap_or_else(crate::cover::placeholder)
}

pub use crate::scene::{wide, Action as StageAction, Foot};
