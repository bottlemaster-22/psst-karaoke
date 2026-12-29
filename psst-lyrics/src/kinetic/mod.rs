//! Dynamic Lyrics: a film planned once per song by the [`director`] and played back on the GPU,
//! frame by frame from the song time, inside Psst's own window.

pub mod art;
pub mod director;
pub mod film;
pub mod genre;
pub mod hearing;
pub(crate) mod lexicon;
pub mod music;
pub mod palette;
mod show;
pub mod theme;
pub mod voices;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub use director::{direct, FilmInput, PictureInput};
pub use film::*;
pub use genre::About;
pub(crate) use show::crew::lineup;
pub(crate) use show::singers::alone;
pub use show::{current_shot, wake, Options, Pace};

use crate::{
    clock::Clock,
    cover::Photo,
    space::{Engine, Governor},
    text::TextEngine,
};

/// What every film needs before the first frame: the shaders, the faces, the solids. Making it
/// takes a moment, so make it off the interface's thread and keep it.
pub struct Backstage {
    engine: Engine,
    show: show::Show,
    text: TextEngine,
}

impl Backstage {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let started = Instant::now();
        let (mut engine, text) = std::thread::scope(|scope| {
            let text = scope.spawn(|| TextEngine::with_fonts(&FONT_FILES));
            (Engine::new(device, queue, format), text.join().unwrap_or_else(|_| TextEngine::with_fonts(&FONT_FILES)))
        });
        let show = show::Show::new(&mut engine);
        log::info!("Dynamic Lyrics: stage built in {:.0} ms", started.elapsed().as_secs_f32() * 1e3);
        Self { show, engine, text }
    }
}

pub struct Kinetic {
    engine: Engine,
    show: show::Show,
    text: TextEngine,
    clock: Clock,
    film: Option<Arc<Film>>,
    /// The same as it is shown: without its singers where they are not wanted.
    shown: Option<Arc<Film>>,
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
    /// Keeps what it costs near a set share of the graphics card.
    governor: Option<Governor>,
}

impl Kinetic {
    pub fn new(stage: Backstage, width: u32, height: u32) -> Self {
        let Backstage { engine, show, text } = stage;
        Self {
            show,
            engine,
            text,
            clock: Clock::new(),
            film: None,
            shown: None,
            options: Options::default(),
            width: width.max(1),
            height: height.max(1),
            last_render: None,
            last_t: 0.0,
            pending_seek: None,
            dirty: true,
            governor: None,
        }
    }

    /// From here on it watches what its frames cost and draws more coarsely when that is too
    /// much for the card. `step` holds it at one of the steps instead, 0 the finest.
    pub fn guard(&mut self, step: Option<usize>) {
        let governor = self
            .governor
            .get_or_insert_with(|| Governor::new(self.engine.queue()));
        governor.pin(step);
    }

    /// GPU milliseconds of frames that were timed with a timer from outside.
    pub fn timed(&mut self, frames: &[f32]) {
        if let Some(governor) = &mut self.governor {
            governor.note(frames);
        }
    }

    /// Draws at one step without anybody watching the cost.
    pub(crate) fn set_step(&mut self, step: usize) {
        self.engine.set_step(step);
    }

    /// The step it draws at just now, 0 the finest.
    pub fn step(&self) -> usize {
        self.engine.step()
    }

    /// Gives back what the next film can use, and frees the rest.
    pub fn into_backstage(mut self) -> Backstage {
        self.show.set_film(None, &mut self.engine);
        self.engine.rest();
        Backstage {
            engine: self.engine,
            show: self.show,
            text: self.text,
        }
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
            self.engine.set_photos(&[crate::cover::placeholder().photo()]);
        } else {
            self.engine.set_photos(photos);
        }
        self.film = film;
        self.stage();
    }

    /// Hands the show the film as the listener wants it.
    fn stage(&mut self) {
        self.shown = self.film.as_ref().map(|film| as_wanted(film, &self.options));
        self.show.set_film(self.shown.as_deref(), &mut self.engine);
        self.dirty = true;
    }

    /// Waits until everything the film shows is there, for whoever takes pictures of it: while it
    /// plays, singers come in as soon as they are ready.
    pub fn gather(&mut self) {
        self.engine.has_dolls(true);
        self.dirty = true;
    }

    /// Which singers are in the frame laid out last, and where their joints are.
    pub fn joints(&self) -> Vec<(usize, Vec<glam::Vec3>)> {
        self.show.joints()
    }

    /// Whether the camera of the frame laid out last is somewhere else all of a sudden.
    pub fn cut(&self) -> bool {
        self.show.cut()
    }

    /// Plays every film from here on in one world or one staging, by name, to look at it.
    pub fn rehearse(&mut self, world: &str, staging: &str) {
        self.show.rehearse(world, staging);
    }

    /// Which world and staging play at `t`.
    pub fn describe(&self, t: f32) -> String {
        self.shown.as_ref().map_or(String::new(), |f| self.show.describe(f, t))
    }

    /// Which words of the film cannot be read as they are sung.
    pub fn audit(&mut self) -> Vec<String> {
        let Some(film) = self.shown.clone() else { return Vec::new() };
        let size = [self.width as f32, self.height as f32];
        self.show.audit(&film, &mut self.text, &mut self.engine, size, &self.options)
    }

    /// How many bodies the last frame drew beside its set.
    pub fn bodies(&self) -> usize {
        self.show.bodies()
    }

    /// How much the last frame drew into the shadows, the mirror and the picture.
    pub(crate) fn tally(&self) -> [crate::space::Tally; 3] {
        self.show.tally(&self.engine, (self.width, self.height))
    }

    pub fn film(&self) -> Option<&Arc<Film>> {
        self.film.as_ref()
    }

    pub fn track_id(&self) -> Option<&str> {
        self.film.as_ref().map(|f| f.track_id.as_str())
    }

    pub fn set_options(&mut self, options: Options) {
        if options != self.options {
            let restage = options.singers != self.options.singers && self.film.as_ref().is_some_and(|f| !f.voices.is_empty());
            self.options = options;
            self.dirty = true;
            if restage {
                self.stage();
            }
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
        if (offset - self.clock.offset).abs() > 1e-6 || shift != self.show.music_shift {
            self.clock.offset = offset;
            self.show.music_shift = shift;
            self.dirty = true;
        }
    }

    /// The beat heard live while the song plays, for a film made without hearing it.
    pub fn set_live_music(&mut self, music: Option<Arc<music::Music>>) {
        let same = match (&self.show.live, &music) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.show.set_live(music);
            self.dirty = true;
        }
    }

    pub fn song_time(&self) -> f64 {
        self.clock.now()
    }

    pub fn position(&self) -> f64 {
        self.clock.position()
    }

    /// Draws the frame for the current song time into `target`, clearing it, as it looks while
    /// the song plays.
    pub fn render(&mut self, target: &wgpu::TextureView) {
        let mut encoder = self.engine.device().create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("lyrics stage"),
        });
        self.show.held = false;
        self.build_frame();
        self.draw_frame(&mut encoder, target, None);
        self.engine.queue().submit(Some(encoder.finish()));
    }

    /// Records with `encoder` what draws the frame for the current song time into `target`,
    /// clearing it. Paused in the middle of a fast move it is sharp, not a smear. `timer` times
    /// its passes on the GPU.
    pub fn record(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, timer: Option<&crate::GpuTimer>) {
        let mut governor = self.governor.take();
        if let Some(governor) = &mut governor {
            let step = governor.step(self.engine.device());
            self.engine.set_step(step);
        }
        self.show.held = !self.clock.playing();
        self.build_frame();
        match (timer, &mut governor) {
            (None, Some(governor)) => {
                let device = self.engine.device().clone();
                self.draw_frame(encoder, target, governor.timer(&device));
                governor.resolve(encoder);
            }
            _ => self.draw_frame(encoder, target, timer),
        }
        self.governor = governor;
    }

    /// The CPU half of a frame: puts everything in its place at the clock's time.
    pub(crate) fn build_frame(&mut self) {
        self.last_render = Some(Instant::now());
        self.dirty = false;
        let t = self.clock.now() as f32;
        self.last_t = t;
        if let Some(film) = self.shown.clone() {
            let size = [self.width as f32, self.height as f32];
            self.show.compose(&film, &mut self.text, &mut self.engine, t, size, &self.options);
        }
    }

    /// The GPU half: records what is uploaded and the passes.
    pub(crate) fn draw_frame(&mut self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, timer: Option<&crate::GpuTimer>) {
        let screen = (self.width, self.height);
        if self.film.is_none() || !self.show.draw(&mut self.engine, encoder, target, screen, timer) {
            self.engine.blank(encoder, target, [0.0037, 0.0037, 0.004]);
        }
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
        let cap = cap_hz.min(refresh_hz).min(self.engine.detail().fps).max(1.0);
        // A whole number of display refreshes per frame keeps the motion even.
        let every = |fps: f64| (refresh_hz / fps.min(cap)).round().max(1.0) / refresh_hz;
        let t = self.clock.now() as f32;
        let pace = self.show.pace;
        let drift = (pace.drift > 0.0).then(|| every(pace.drift as f64) as f32);
        let due = next_due(pace, t, self.last_t, every(cap) as f32, drift);
        let last = self.last_render.unwrap_or(now);
        let soonest = last + Duration::from_secs_f64(every(cap));
        Some((now + Duration::from_secs_f32((due - t).clamp(0.0, 30.0))).max(soonest))
    }

    /// How soon the picture last drawn changes.
    pub fn pace(&self) -> Pace {
        self.show.pace
    }
}

/// The film as the listener wants it. Without its singers it is the film that anybody else's
/// song would have.
fn as_wanted(film: &Arc<Film>, options: &Options) -> Arc<Film> {
    if options.singers || film.voices.is_empty() {
        return film.clone();
    }
    Arc::new(Film { voices: Vec::new(), ..Film::clone(film) })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{LyricLine, LyricsPayload, LyricsStatus};

    #[test]
    fn without_its_singers_a_film_is_the_same_otherwise() {
        // Words of mine, no song's.
        let lines = [(8_000, "paper satellites over the harbour"), (12_000, "wave until the morning"), (16_000, "every window is a star")];
        let lines = lines.map(|(start_ms, text)| LyricLine { start_ms, end_ms: 0, text: text.to_string(), words: Vec::new() });
        let lyrics = LyricsPayload { track_id: "x".into(), status: LyricsStatus::Synced, lines: lines.to_vec() };
        let film = Arc::new(direct(&FilmInput {
            track_id: "abc",
            title: "Paper Satellite",
            artist: "Somebody, Hatsune Miku",
            album: "",
            duration: 40.0,
            lyrics: &lyrics,
            cover: None,
            analysis: None,
            hearing: None,
            genres: &[],
            about: &genre::NOBODY,
            pictures: &[],
            look: None,
            explicit: false,
        }));
        assert_eq!(film.voices, [voices::Singer::Miku]);
        let (on, off) = (Options::default(), Options { singers: false, ..Options::default() });
        assert!(Arc::ptr_eq(&as_wanted(&film, &on), &film));
        let shown = as_wanted(&film, &off);
        assert!(shown.voices.is_empty());
        let rest = |f: &Film| serde_json::to_string(&Film { voices: Vec::new(), ..f.clone() }).unwrap();
        assert_eq!(rest(&shown), rest(&film));
        // With nobody to leave out it is the film itself.
        assert!(Arc::ptr_eq(&as_wanted(&shown, &off), &shown));
    }
}
