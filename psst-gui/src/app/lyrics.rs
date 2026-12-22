//! The lyrics take the whole window over. Simple lyrics are the karaoke stage; Dynamic Lyrics
//! play the film the director made for the song. Both draw on the GPU under the interface,
//! and only the controls on top are egui.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Key, PointerButton, Rect, Sense,
    Shape, Stroke, StrokeKind, Ui, ViewportCommand,
};
use psst_lyrics::{
    kinetic::{
        self,
        music::{Music, Source, ENERGY_STEP},
        Backstage, Film, Kinetic,
    },
    Cover, LyricsPayload, Photo, Song, Stage, StageAction, TextEngine, TrackInfo,
};

use super::{chrome, jobs::Jobs, playback::Player, widgets, App};
use crate::{
    data::{config::LyricsMode, Config, Track},
    dynamic::{self, Dynamic},
    icons::{self, Icon},
    shell::Gpu,
    theme,
    webapi::WebApi,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsView {
    Simple,
    Dynamic,
}

/// The film for the song on screen.
enum FilmState {
    None,
    Loading,
    /// The film and its pictures for the GPU, the cover first.
    Ready(Arc<Film>, Arc<Vec<Photo>>),
}

pub struct Lyrics {
    gpu: Gpu,
    /// The view the listener chose; `None` while the lyrics are closed.
    pub view: Option<LyricsView>,
    stage: Option<Stage>,
    kinetic: Option<Kinetic>,
    simple_text: Option<TextEngine>,
    backstage: Option<Backstage>,
    warming_simple: bool,
    warming_kinetic: bool,
    track: Option<Arc<Track>>,
    key: Option<String>,
    /// Bumped on every song change, so late answers for an earlier song are dropped.
    generation: u64,
    payload: Option<LyricsPayload>,
    /// The words with their times, for the parts of the interface that follow the song.
    song: Option<Arc<Song>>,
    /// The song's shape along its length, for the player's seek line.
    contour: Arc<Vec<f32>>,
    cover: Option<Arc<Cover>>,
    film: FilmState,
    offset_ms: i32,
    song_offset_ms: i32,
    /// The beat heard live, with the song it belongs to.
    live: Option<(String, Arc<Music>)>,
    text_scale: f32,
    center: bool,
    options: kinetic::Options,
    hide_after: Option<Duration>,
    active_at: Instant,
    /// The player reading the clocks were last given.
    synced: Option<(Duration, Instant, bool)>,
}

impl Lyrics {
    /// Stops waiting for a film whose job broke.
    pub fn unstick(&mut self) {
        if matches!(self.film, FilmState::Loading) {
            self.film = FilmState::None;
        }
    }

    pub fn new(config: &Config, gpu: Gpu) -> Self {
        let mut lyrics = Self {
            gpu,
            view: None,
            stage: None,
            kinetic: None,
            simple_text: None,
            backstage: None,
            warming_simple: false,
            warming_kinetic: false,
            track: None,
            key: None,
            generation: 0,
            payload: None,
            song: None,
            contour: Arc::default(),
            cover: None,
            film: FilmState::None,
            offset_ms: config.lyrics_offset_ms,
            song_offset_ms: 0,
            live: None,
            text_scale: 1.0,
            center: true,
            options: kinetic::Options::default(),
            hide_after: None,
            active_at: Instant::now(),
            synced: None,
        };
        lyrics.apply_config(config);
        lyrics
    }

    /// Builds the text engine for Simple lyrics off the interface thread, so opening them is
    /// instant.
    pub fn warm_up(&mut self, jobs: &Jobs) {
        if self.simple_text.is_some() || self.stage.is_some() || self.warming_simple {
            return;
        }
        self.warming_simple = true;
        jobs.spawn(|| {
            let text = TextEngine::new();
            Box::new(move |app: &mut App| {
                app.lyrics.warming_simple = false;
                app.lyrics.simple_text = Some(text);
            })
        });
    }

    /// Compiles the shaders and loads the faces of Dynamic Lyrics off the interface thread.
    fn warm_up_kinetic(&mut self, jobs: &Jobs) {
        if self.backstage.is_some() || self.kinetic.is_some() || self.warming_kinetic {
            return;
        }
        self.warming_kinetic = true;
        let (device, queue, format) = (self.gpu.device.clone(), self.gpu.queue.clone(), self.gpu.format);
        jobs.spawn(move || {
            let backstage = Backstage::new(device, queue, format);
            Box::new(move |app: &mut App| {
                app.lyrics.warming_kinetic = false;
                app.lyrics.backstage = Some(backstage);
            })
        });
    }

    pub fn apply_config(&mut self, config: &Config) {
        self.text_scale = config.lyrics_size.scale();
        self.center = !config.lyrics_align_left;
        self.hide_after = match config.lyrics_hide_controls_secs {
            0 => None,
            secs => Some(Duration::from_secs(secs as u64)),
        };
        self.options = kinetic::Options {
            intensity: config.dynamic_intensity.factor(),
            reduce_motion: config.dynamic_reduce_motion,
            no_flashes: config.dynamic_no_flashes,
            grain: config.dynamic_grain,
        };
        if let Some(stage) = &mut self.stage {
            stage.set_text_style(self.text_scale, self.center);
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.set_options(self.options);
        }
    }

    /// Lyrics `ms` milliseconds later (positive) or earlier: the global offset plus the song's.
    /// The lyric timing: `global_ms` for every song, plus `song_ms` for this one. The beat
    /// moves with the global part alone.
    pub fn set_offset(&mut self, global_ms: i32, song_ms: i32) {
        self.offset_ms = global_ms + song_ms;
        self.song_offset_ms = song_ms;
        if let Some(stage) = &mut self.stage {
            stage.set_offset_ms(self.offset_ms);
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.set_offsets_ms(self.offset_ms, song_ms);
        }
    }

    /// The beat heard live of song `key`.
    pub fn set_live_music(&mut self, key: &str, music: Option<Arc<Music>>) {
        self.live = music.map(|m| (key.to_string(), m));
        self.give_live();
        self.shape();
    }

    /// The words of the song that plays, once Spotify has given them with their times.
    pub fn song(&self) -> Option<&Arc<Song>> {
        self.song.as_ref().filter(|song| song.synced)
    }

    /// Seconds the words run ahead of the music, from the listener's own timing.
    pub fn song_time(&self, position: Duration) -> f64 {
        position.as_secs_f64() - self.offset_ms as f64 / 1000.0
    }

    /// The song from start to end in [`CONTOUR`] steps, 0..1 each: how loud it is where Psst
    /// has heard it, and how much is sung elsewhere. Empty when nothing is known.
    pub fn contour(&self) -> &Arc<Vec<f32>> {
        &self.contour
    }

    fn shape(&mut self) {
        let duration = self.track.as_ref().map_or(0.0, |t| t.duration.as_secs_f32());
        let live = match (&self.live, &self.key) {
            (Some((key, music)), Some(own)) if key == own => Some(music.as_ref()),
            _ => None,
        };
        let filmed = match &self.film {
            FilmState::Ready(film, _) if film.music.source == Source::Audio => Some(&film.music),
            _ => None,
        };
        self.contour = Arc::new(contour(
            duration,
            live.or(filmed).filter(|m| !m.energy.is_empty()),
            self.song.as_deref(),
        ));
    }

    fn give_live(&mut self) {
        let Some(kinetic) = &mut self.kinetic else {
            return;
        };
        let music = match (&self.live, kinetic.track_id()) {
            (Some((key, music)), Some(id)) if key == id => Some(music.clone()),
            _ => None,
        };
        kinetic.set_live_music(music);
    }

    fn info(&self) -> Option<TrackInfo> {
        let track = self.track.as_ref()?;
        Some(TrackInfo {
            id: self.key.clone().unwrap_or_default(),
            title: track.name.to_string(),
            artist: track.artist_names(),
            album: track.album_name().to_string(),
            duration_ms: track.duration.as_millis() as u64,
        })
    }

    /// A new song: fetch its lyrics and cover, and its film when it has one.
    pub fn track_changed(&mut self, track: Option<Arc<Track>>, jobs: &Jobs, dynamic: &Dynamic) {
        let key = track.as_ref().map(|t| t.id.0.to_base62());
        if key == self.key && key.is_some() {
            return;
        }
        self.generation += 1;
        self.track = track.clone();
        self.key = key.clone();
        self.payload = None;
        self.song = None;
        self.cover = None;
        self.film = FilmState::None;
        self.synced = None;
        self.shape();
        let info = self.info();
        if let Some(stage) = &mut self.stage {
            stage.set_track(info);
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.set_film(None, &[]);
        }
        let (Some(track), Some(key)) = (track, key) else {
            return;
        };
        let generation = self.generation;

        // Lyrics.
        {
            let key = key.clone();
            jobs.spawn(move || {
                let lyrics = WebApi::global().get_track_lyrics(key.clone()).ok();
                let payload = dynamic::lyrics_payload(&key, lyrics);
                Box::new(move |app: &mut App| app.lyrics.got_lyrics(generation, payload))
            });
        }
        // Cover, decoded for the GPU.
        let url = track
            .album
            .as_ref()
            .and_then(|album| album.image(640.0, 640.0))
            .map(|image| image.url.clone());
        if let Some(url) = url {
            jobs.spawn_image(move || {
                let cover = WebApi::global()
                    .get_image_bytes(url)
                    .ok()
                    .map(|bytes| Arc::new(psst_lyrics::decode_cover(&bytes)));
                Box::new(move |app: &mut App| app.lyrics.got_cover(generation, cover))
            });
        }
        if dynamic.has(&track.id) {
            self.load_film(dynamic.dir().to_path_buf(), key, jobs);
        }
    }

    fn load_film(&mut self, dir: PathBuf, key: String, jobs: &Jobs) {
        self.film = FilmState::Loading;
        let generation = self.generation;
        jobs.spawn(move || {
            // The cover and the film's other pictures, decoded for the GPU in the film's
            // order; a picture that has gone missing is stood in for by the cover.
            let loaded = Dynamic::load_from(&dir, &key).map(|loaded| {
                let cover = loaded
                    .cover
                    .as_deref()
                    .map(psst_lyrics::decode_cover)
                    .unwrap_or_else(psst_lyrics::placeholder_cover)
                    .photo();
                let mut photos = Vec::with_capacity(loaded.pictures.len() + 1);
                photos.push(cover.clone());
                for bytes in &loaded.pictures {
                    let photo = bytes.as_deref().and_then(psst_lyrics::decode_photo);
                    photos.push(photo.unwrap_or_else(|| cover.clone()));
                }
                (loaded.film, Arc::new(photos))
            });
            Box::new(move |app: &mut App| {
                if app.lyrics.generation != generation {
                    return;
                }
                app.lyrics.film = match loaded {
                    Some((film, cover)) => FilmState::Ready(film, cover),
                    None => FilmState::None,
                };
                app.lyrics.shape();
            })
        });
        if self.view.is_some() {
            self.warm_up_kinetic(jobs);
        }
    }

    /// A film finished processing: show it if it is for the song on screen.
    pub fn film_made(&mut self, key: &str, jobs: &Jobs, dynamic: &Dynamic) {
        if self.key.as_deref() == Some(key) {
            self.load_film(dynamic.dir().to_path_buf(), key.to_string(), jobs);
        }
    }

    /// The film for the song on screen was deleted.
    pub fn film_removed(&mut self, key: &str) {
        if self.key.as_deref() == Some(key) {
            self.film = FilmState::None;
            self.shape();
            if let Some(kinetic) = &mut self.kinetic {
                kinetic.set_film(None, &[]);
            }
        }
    }

    fn got_lyrics(&mut self, generation: u64, payload: LyricsPayload) {
        if generation != self.generation {
            return;
        }
        if let Some(stage) = &mut self.stage {
            stage.set_lyrics(&payload);
        }
        let duration = self.track.as_ref().map_or(0.0, |t| t.duration.as_secs_f64());
        self.song = Some(Arc::new(Song::build(payload.status, &payload.lines, duration)));
        self.payload = Some(payload);
        self.shape();
    }

    fn got_cover(&mut self, generation: u64, cover: Option<Arc<Cover>>) {
        if generation != self.generation {
            return;
        }
        if let (Some(stage), Some(cover), Some(key)) = (&mut self.stage, &cover, &self.key) {
            stage.set_cover(key, cover);
        }
        self.cover = cover;
    }

    /// The view to open with: Dynamic when the song has a film (or the listener always wants
    /// it), Simple otherwise.
    pub fn preferred_mode(&self, config: &Config, dynamic: &Dynamic) -> LyricsView {
        match config.lyrics_mode {
            LyricsMode::Simple => LyricsView::Simple,
            LyricsMode::Dynamic => LyricsView::Dynamic,
            LyricsMode::Auto => {
                let has = self.track.as_ref().is_some_and(|t| dynamic.has(&t.id));
                if has || matches!(self.film, FilmState::Ready(..)) {
                    LyricsView::Dynamic
                } else {
                    LyricsView::Simple
                }
            }
        }
    }

    pub fn open(&mut self, view: LyricsView, _player: &Player, _dynamic: &Dynamic, jobs: &Jobs) {
        self.view = Some(view);
        self.active_at = Instant::now();
        self.synced = None;
        self.warm_up(jobs);
        if view == LyricsView::Dynamic || !matches!(self.film, FilmState::None) {
            self.warm_up_kinetic(jobs);
        }
    }

    pub fn close(&mut self) {
        self.view = None;
        // The film's atlas and textures are large: give them back until next time.
        if let Some(kinetic) = self.kinetic.take() {
            self.backstage = Some(kinetic.into_backstage());
        }
        if let Some(stage) = &mut self.stage {
            stage.pointer_left();
        }
    }

    /// What is actually on screen: Dynamic only once its film is ready.
    pub fn effective(&self) -> Option<LyricsView> {
        match self.view? {
            LyricsView::Dynamic if matches!(self.film, FilmState::Ready(..)) => {
                Some(LyricsView::Dynamic)
            }
            _ => Some(LyricsView::Simple),
        }
    }

    fn film_ready(&self) -> bool {
        matches!(self.film, FilmState::Ready(..))
    }

    /// Gives the clock of whatever is on screen the player's latest reading.
    fn sync(&mut self, player: &Player, force: bool) {
        let (at, since) = player.anchor();
        let playing = player.is_playing();
        let reading = (at, since, playing);
        if !force && self.synced == Some(reading) {
            return;
        }
        self.synced = Some(reading);
        let position = if playing {
            (at + since.elapsed()).as_secs_f64()
        } else {
            at.as_secs_f64()
        };
        if let Some(stage) = &mut self.stage {
            stage.sync(position, playing);
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.sync(position, playing);
        }
    }

    /// GPU milliseconds of whole frames, measured by the shell while it shows what frames cost.
    pub fn timed(&mut self, frames: &[f32]) {
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.timed(frames);
        }
    }

    /// When the lyrics need their next frame; `None` when nothing moves.
    pub fn next_frame(&self, refresh_hz: f64, cap_hz: f64) -> Option<Instant> {
        match self.effective()? {
            LyricsView::Simple => match &self.stage {
                Some(stage) => stage.next_frame(refresh_hz, cap_hz),
                None => self.simple_text.as_ref().map(|_| Instant::now()),
            },
            LyricsView::Dynamic => match &self.kinetic {
                Some(kinetic) => kinetic.next_frame(refresh_hz, cap_hz),
                None => self.backstage.as_ref().map(|_| Instant::now()),
            },
        }
    }

    /// Draws the lyrics into the window. False when there is nothing to draw yet.
    pub fn render(
        &mut self,
        gpu: &Gpu,
        view: &wgpu::TextureView,
        size: [u32; 2],
        scale: f32,
        player: &Player,
        timer: Option<&psst_lyrics::GpuTimer>,
    ) -> bool {
        let Some(effective) = self.effective() else {
            return false;
        };
        let [w, h] = size;
        match effective {
            LyricsView::Simple => {
                if self.stage.is_none() {
                    let Some(text) = self.simple_text.take() else {
                        return false;
                    };
                    let mut stage = Stage::new(
                        gpu.device.clone(),
                        gpu.queue.clone(),
                        gpu.format,
                        w,
                        h,
                        scale,
                        text,
                    );
                    stage.set_text_style(self.text_scale, self.center);
                    stage.set_offset_ms(self.offset_ms);
                    stage.set_track(self.info());
                    if let Some(payload) = &self.payload {
                        stage.set_lyrics(payload);
                    }
                    if let (Some(cover), Some(key)) = (&self.cover, &self.key) {
                        stage.set_cover(key, cover);
                    }
                    self.stage = Some(stage);
                    self.synced = None;
                }
                self.sync(player, false);
                let stage = self.stage.as_mut().unwrap();
                stage.resize(w, h, scale);
                stage.render_timed(view, timer);
                true
            }
            LyricsView::Dynamic => {
                let FilmState::Ready(film, photos) = &self.film else {
                    return false;
                };
                let (film, photos) = (film.clone(), photos.clone());
                if self.kinetic.is_none() {
                    let Some(backstage) = self.backstage.take() else {
                        return false;
                    };
                    let mut kinetic = Kinetic::new(backstage, w, h);
                    kinetic.guard(None);
                    kinetic.set_options(self.options);
                    kinetic.set_offsets_ms(self.offset_ms, self.song_offset_ms);
                    self.kinetic = Some(kinetic);
                    self.synced = None;
                }
                let kinetic = self.kinetic.as_mut().unwrap();
                kinetic.set_film(Some(film), &photos);
                kinetic.resize(w, h);
                self.give_live();
                self.sync(player, false);
                self.kinetic.as_mut().unwrap().render_timed(view, timer);
                true
            }
        }
    }

    /// Moves `step` lines (or shots) on from the current one.
    pub fn jump_line(&mut self, step: i32, player: &mut Player) {
        match self.effective() {
            Some(LyricsView::Simple) => {
                let Some(stage) = &mut self.stage else { return };
                if let Some(start) = stage.line_start_from(step) {
                    let audio = (start - stage.offset()).max(0.0);
                    player.seek(Duration::from_secs_f64(audio));
                    stage.seeked(audio);
                }
            }
            Some(LyricsView::Dynamic) => {
                let (Some(kinetic), FilmState::Ready(film, _)) = (&mut self.kinetic, &self.film)
                else {
                    return;
                };
                let now = kinetic.song_time() as f32;
                let starts: Vec<f32> = film
                    .shots
                    .iter()
                    .filter(|s| !s.words.is_empty())
                    .map(|s| s.start)
                    .collect();
                if starts.is_empty() {
                    return;
                }
                let current = starts.partition_point(|&s| s <= now + 0.05) as i64 - 1;
                let target = (current + step as i64).clamp(0, starts.len() as i64 - 1) as usize;
                let offset = kinetic.song_time() - kinetic.position();
                let audio = (starts[target] as f64 - offset).max(0.0);
                player.seek(Duration::from_secs_f64(audio));
                kinetic.seeked(audio);
            }
            None => {}
        }
    }

    fn seeked(&mut self, seconds: f64) {
        if let Some(stage) = &mut self.stage {
            stage.seeked(seconds);
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.seeked(seconds);
        }
    }

    fn toggled(&mut self) {
        if let Some(stage) = &mut self.stage {
            stage.toggled();
        }
        if let Some(kinetic) = &mut self.kinetic {
            kinetic.toggled();
        }
    }
}

/// How many steps [`Lyrics::contour`] has.
pub const CONTOUR: usize = 256;

fn contour(duration: f32, heard: Option<&Music>, song: Option<&Song>) -> Vec<f32> {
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

const BAR_H: f32 = 56.0;

/// The lyrics view and its controls, over the whole window.
pub fn takeover(app: &mut App, ui: &mut Ui) {
    let screen = ui.ctx().content_rect();
    let ppp = ui.ctx().pixels_per_point();
    let now = Instant::now();
    let effective = app.lyrics.effective().unwrap_or(LyricsView::Simple);

    // Controls show while the mouse moves and while paused, then fade away.
    let (pointer, moved, scroll, fullscreen_key) = ui.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed(),
            i.smooth_scroll_delta.y,
            i.key_pressed(Key::F) && !i.modifiers.any(),
        )
    });
    if moved || scroll != 0.0 {
        app.lyrics.active_at = now;
    }
    let paused = !app.player.is_playing();
    let idle_for = now.duration_since(app.lyrics.active_at);
    let active = paused || app.lyrics.hide_after.is_none_or(|limit| idle_for < limit);
    if let (true, Some(limit)) = (active && !paused, app.lyrics.hide_after) {
        ui.ctx()
            .request_repaint_after(limit.saturating_sub(idle_for) + Duration::from_millis(20));
    }
    let shown = ui.ctx().animate_bool_with_time(
        Id::unique("lyrics-controls"),
        active,
        if active { 0.14 } else { 0.7 },
    );
    if shown < 0.01 && pointer.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
    let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
    if fullscreen_key && !ui.ctx().egui_wants_keyboard_input() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
    }

    // The lyrics themselves take clicks, hovers and the wheel where no control sits.
    let background = ui.interact(screen, Id::unique("lyrics-bg"), Sense::click());
    if let Some(stage) = &mut app.lyrics.stage {
        stage.set_controls_visible(active && effective == LyricsView::Simple);
    }
    match effective {
        LyricsView::Simple => simple_input(app, ui, &background, pointer, scroll, ppp),
        LyricsView::Dynamic => {
            if background.clicked() {
                app.player.toggle(&app.config);
                app.lyrics.toggled();
            }
        }
    }
    if background.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
    }

    // Nothing drawn yet: a quiet placeholder rather than a black window.
    let drawing = match effective {
        LyricsView::Simple => app.lyrics.stage.is_some(),
        LyricsView::Dynamic => app.lyrics.kinetic.is_some(),
    };
    if !drawing {
        let painter = ui.painter();
        painter.rect_filled(screen, CornerRadius::ZERO, theme::BG);
        widgets::paint_cover(
            app,
            ui,
            Rect::from_center_size(screen.center() - vec2(0.0, 24.0), vec2(180.0, 180.0)),
            app.player
                .now()
                .and_then(|t| t.album.as_ref())
                .and_then(|a| a.image(300.0, 300.0))
                .map(|i| i.url.to_string())
                .as_deref(),
            8.0,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    if shown > 0.01 {
        top_bar(app, ui, screen, shown, fullscreen);
        if effective == LyricsView::Dynamic {
            transport(app, ui, screen, shown);
        }
    }
    if app.lyrics.view == Some(LyricsView::Dynamic) && !app.lyrics.film_ready() {
        unavailable(app, ui, screen, shown.max(0.0));
    }
}

/// Hands the pointer to the Simple stage, which draws its own buttons and progress bar.
fn simple_input(
    app: &mut App,
    ui: &mut Ui,
    background: &egui::Response,
    pointer: Option<egui::Pos2>,
    scroll: f32,
    ppp: f32,
) {
    let Some(stage) = &mut app.lyrics.stage else {
        return;
    };
    match pointer {
        Some(at) if background.hovered() => {
            stage.pointer_moved(at.x * ppp, at.y * ppp);
            if stage.hovering_clickable() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if scroll != 0.0 {
                stage.scroll(scroll * ppp);
            }
        }
        _ => stage.pointer_left(),
    }
    if !background.clicked_by(PointerButton::Primary) {
        return;
    }
    let Some(at) = background.interact_pointer_pos() else {
        return;
    };
    let Some(action) = stage.click(at.x * ppp, at.y * ppp) else {
        return;
    };
    match action {
        StageAction::Seek(seconds) => {
            app.player.seek(Duration::from_secs_f64(seconds.max(0.0)));
            app.lyrics.seeked(seconds);
        }
        StageAction::SeekLyric(seconds) => {
            let offset = app.lyrics.stage.as_ref().map_or(0.0, |s| s.offset());
            let audio = (seconds - offset).max(0.0);
            app.player.seek(Duration::from_secs_f64(audio));
            app.lyrics.seeked(audio);
        }
        StageAction::PlayPause => {
            app.player.toggle(&app.config);
            app.lyrics.toggled();
        }
        StageAction::Next => app.player.next(),
        StageAction::Previous => app.player.previous(),
    }
}

fn top_bar(app: &mut App, ui: &mut Ui, screen: Rect, shown: f32, fullscreen: bool) {
    let bar = Rect::from_min_size(screen.min, vec2(screen.width(), BAR_H));
    let painter = ui.painter().clone();
    // A soft shade so the controls read over any frame.
    painter.add(super::pages::gradient(
        Rect::from_min_size(screen.min, vec2(screen.width(), BAR_H + 56.0)),
        Color32::from_black_alpha((120.0 * shown) as u8),
        Color32::TRANSPARENT,
    ));

    // The empty bar moves the window.
    if !fullscreen {
        let drag = ui.interact(bar, Id::unique("lyrics-drag"), Sense::click_and_drag());
        if drag.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
    }

    // Close, at the left.
    let close =
        Rect::from_center_size(pos2(screen.left() + 30.0, bar.center().y), vec2(36.0, 36.0));
    let response = ui
        .interact(close, Id::unique("lyrics-close"), Sense::click())
        .on_hover_text("Close lyrics  (Esc)");
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.1);
    painter.circle_filled(
        close.center(),
        18.0,
        Color32::from_white_alpha(((14.0 + 22.0 * hover) * shown) as u8),
    );
    icons::paint(
        &painter,
        Rect::from_center_size(close.center(), vec2(18.0, 18.0)),
        Icon::ChevronDown,
        Color32::WHITE.gamma_multiply(shown),
    );
    if response.clicked() {
        if fullscreen {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        app.close_lyrics();
        return;
    }

    // Simple · Dynamic, in the middle.
    let chosen = app.lyrics.view.unwrap_or(LyricsView::Simple);
    let font = theme::semibold(12.5);
    let labels = [
        (LyricsView::Simple, "Simple"),
        (LyricsView::Dynamic, "Dynamic"),
    ];
    let widths: Vec<f32> = labels
        .iter()
        .map(|(_, label)| widgets::measure(ui, label, font.clone()).x + 28.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let pill = Rect::from_center_size(pos2(screen.center().x, bar.center().y), vec2(total, 32.0));
    painter.rect(
        pill,
        CornerRadius::same(16),
        Color32::from_black_alpha((110.0 * shown) as u8),
        Stroke::new(1.0, Color32::from_white_alpha((26.0 * shown) as u8)),
        StrokeKind::Inside,
    );
    let mut x = pill.left() + 3.0;
    for ((view, label), width) in labels.iter().zip(widths) {
        let rect = Rect::from_min_size(pos2(x, pill.top() + 3.0), vec2(width, pill.height() - 6.0));
        let response = ui.interact(rect, Id::unique(("lyrics-mode", label)), Sense::click());
        let on = chosen == *view;
        if on {
            painter.rect_filled(
                rect,
                CornerRadius::same(13),
                Color32::WHITE.gamma_multiply(shown),
            );
        } else if response.hovered() {
            painter.rect_filled(
                rect,
                CornerRadius::same(13),
                Color32::from_white_alpha((20.0 * shown) as u8),
            );
        }
        let color = if on {
            Color32::from_rgb(0x10, 0x10, 0x12)
        } else {
            Color32::WHITE
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            color.gamma_multiply(shown),
        );
        if response.clicked() && !on {
            switch(app, *view);
        }
        x += width;
    }

    // Window buttons, at the right.
    let mut right = screen.right();
    let mut slot = || {
        let rect = Rect::from_min_max(
            pos2(right - 46.0, screen.top()),
            pos2(right, screen.top() + 40.0),
        );
        right -= 46.0;
        rect
    };
    let (close_rect, max_rect, min_rect) = (slot(), slot(), slot());
    if chrome::window_button(ui, close_rect, Icon::Close, "lyrics-close-window", true) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let icon = if fullscreen {
        Icon::Shrink
    } else {
        Icon::Maximize
    };
    if chrome::window_button(ui, max_rect, icon, "lyrics-full", false) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
    }
    if chrome::window_button(ui, min_rect, Icon::Minimize, "lyrics-min", false) {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

fn switch(app: &mut App, view: LyricsView) {
    app.lyrics.open(view, &app.player, &app.dynamic, &app.jobs);
    app.config.lyrics_mode = match view {
        LyricsView::Simple => LyricsMode::Simple,
        LyricsView::Dynamic => LyricsMode::Dynamic,
    };
    app.save_soon();
}

/// Dynamic Lyrics' own transport: the film has none of its own.
fn transport(app: &mut App, ui: &mut Ui, screen: Rect, shown: f32) {
    let height = 104.0;
    let area = Rect::from_min_max(pos2(screen.left(), screen.bottom() - height), screen.max);
    let painter = ui.painter().clone();
    painter.add(super::pages::gradient(
        Rect::from_min_max(pos2(screen.left(), area.top() - 60.0), screen.max),
        Color32::TRANSPARENT,
        Color32::from_black_alpha((170.0 * shown) as u8),
    ));
    let white = Color32::WHITE.gamma_multiply(shown);
    let dim = Color32::from_white_alpha((170.0 * shown) as u8);

    // Progress, along the bottom.
    let margin = 32.0;
    let line_y = area.bottom() - 30.0;
    let track = Rect::from_min_max(
        pos2(area.left() + margin, line_y - 8.0),
        pos2(area.right() - margin, line_y + 8.0),
    );
    let response = ui.interact(
        track,
        Id::unique("lyrics-progress"),
        Sense::click_and_drag(),
    );
    let duration = app.player.duration().as_secs_f64();
    let mut position = app.player.position().as_secs_f64();
    if let (Some(at), true) = (
        response.interact_pointer_pos(),
        response.is_pointer_button_down_on(),
    ) {
        let fraction = ((at.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
        position = fraction * duration;
        ui.data_mut(|d| d.insert_temp(Id::unique("lyrics-scrub"), position));
    }
    if response.drag_stopped() || response.clicked() {
        if let Some(target) = ui.data_mut(|d| d.remove_temp::<f64>(Id::unique("lyrics-scrub"))) {
            app.player.seek(Duration::from_secs_f64(target));
            app.lyrics.seeked(target);
        }
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("h"),
        response.hovered() || response.dragged(),
        0.1,
    );
    let thickness = 3.0 + 2.0 * hover;
    if app.player.is_playing() && shown > 0.0 && !response.dragged() {
        widgets::repaint_progress(ui, position, duration, track.width());
    }
    let fraction = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let rail = Rect::from_min_max(
        pos2(track.left(), line_y - thickness * 0.5),
        pos2(track.right(), line_y + thickness * 0.5),
    );
    painter.rect_filled(
        rail,
        CornerRadius::same(3),
        Color32::from_white_alpha((50.0 * shown) as u8),
    );
    let filled = Rect::from_min_max(
        rail.min,
        pos2(
            rail.left() + widgets::progress_fill(ui, rail.width(), fraction),
            rail.bottom(),
        ),
    );
    painter.rect_filled(filled, CornerRadius::same(3), white);
    if hover > 0.0 {
        painter.circle_filled(pos2(filled.right(), line_y), 6.0 * hover, white);
    }
    let time_font = theme::medium(11.5);
    painter.text(
        pos2(track.left(), line_y + 16.0),
        Align2::LEFT_CENTER,
        widgets::duration(Duration::from_secs_f64(position)),
        time_font.clone(),
        dim,
    );
    painter.text(
        pos2(track.right(), line_y + 16.0),
        Align2::RIGHT_CENTER,
        format!(
            "-{}",
            widgets::duration(Duration::from_secs_f64((duration - position).max(0.0)))
        ),
        time_font,
        dim,
    );

    // The song, at the left.
    let row_y = line_y - 34.0;
    if let Some(track_now) = app.player.now_track() {
        let art =
            Rect::from_center_size(pos2(area.left() + margin + 22.0, row_y), vec2(44.0, 44.0));
        let url = track_now
            .album
            .as_ref()
            .and_then(|a| a.image(88.0, 88.0))
            .map(|i| i.url.to_string());
        widgets::paint_cover(app, ui, art, url.as_deref(), 4.0);
        if shown < 1.0 {
            // Fade the artwork with the rest.
            painter.rect_filled(
                art,
                CornerRadius::same(4),
                Color32::from_black_alpha(((1.0 - shown) * 255.0) as u8),
            );
        }
        let text_x = art.right() + 12.0;
        let width = (screen.width() * 0.3).max(160.0);
        widgets::text_clipped(
            ui,
            pos2(text_x, row_y - 18.0),
            &track_now.name,
            theme::semibold(14.0),
            white,
            width,
        );
        widgets::text_clipped(
            ui,
            pos2(text_x, row_y + 2.0),
            &track_now.artist_names(),
            theme::body(12.5),
            dim,
            width,
        );
    }

    // Previous, play, next, in the middle.
    let centre = pos2(screen.center().x, row_y);
    let buttons = [
        (Icon::Previous, centre.x - 52.0, 18.0, "previous"),
        (
            if app.player.is_playing() {
                Icon::Pause
            } else {
                Icon::Play
            },
            centre.x,
            22.0,
            "play",
        ),
        (Icon::Next, centre.x + 52.0, 18.0, "next"),
    ];
    for (icon, x, size, id) in buttons {
        let rect = Rect::from_center_size(pos2(x, centre.y), vec2(44.0, 44.0));
        let response = ui.interact(rect, Id::unique(("lyrics-transport", id)), Sense::click());
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.1);
        if id == "play" {
            painter.circle_filled(rect.center(), 22.0, white);
            icons::paint(
                &painter,
                Rect::from_center_size(rect.center(), vec2(size, size)),
                icon,
                Color32::from_rgb(0x10, 0x10, 0x12).gamma_multiply(shown),
            );
        } else {
            if hover > 0.0 {
                painter.circle_filled(
                    rect.center(),
                    20.0,
                    Color32::from_white_alpha((24.0 * hover * shown) as u8),
                );
            }
            icons::paint(
                &painter,
                Rect::from_center_size(rect.center(), vec2(size, size)),
                icon,
                white,
            );
        }
        if response.clicked() {
            match id {
                "previous" => app.player.previous(),
                "next" => app.player.next(),
                _ => {
                    app.player.toggle(&app.config);
                    app.lyrics.toggled();
                }
            }
        }
    }

    // Timing, at the right: the song's own lyric offset.
    let own = app.player.now().map_or(0, |t| app.dynamic.offset(&t.id));
    let label = match own {
        0 => "Timing".to_string(),
        ms => format!("{:+.1} s", ms as f32 / 1000.0),
    };
    let right = area.right() - margin;
    let font = theme::medium(12.0);
    let plus = Rect::from_center_size(pos2(right - 14.0, row_y), vec2(28.0, 28.0));
    let text_w = widgets::measure(ui, &label, font.clone()).x;
    let minus = Rect::from_center_size(pos2(plus.left() - text_w - 26.0, row_y), vec2(28.0, 28.0));
    painter.text(
        pos2((minus.right() + plus.left()) * 0.5, row_y),
        Align2::CENTER_CENTER,
        &label,
        font,
        dim,
    );
    for (rect, delta, id, tip) in [
        (minus, -100, "earlier", "Lyrics earlier  ( [ )"),
        (plus, 100, "later", "Lyrics later  ( ] )"),
    ] {
        let response = ui
            .interact(rect, Id::unique(("lyrics-timing", id)), Sense::click())
            .on_hover_text(tip);
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id.with("h"), response.hovered(), 0.1);
        painter.circle_filled(
            rect.center(),
            14.0,
            Color32::from_white_alpha(((14.0 + 20.0 * hover) * shown) as u8),
        );
        let c = rect.center();
        painter.line_segment(
            [c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)],
            Stroke::new(1.6, white),
        );
        if delta > 0 {
            painter.line_segment(
                [c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)],
                Stroke::new(1.6, white),
            );
        }
        if response.clicked() {
            app.nudge_lyrics(delta);
        }
    }
}

/// Dynamic was chosen, but this song has no film yet: say so and offer to make it.
fn unavailable(app: &mut App, ui: &mut Ui, screen: Rect, shown: f32) {
    let Some(track) = app.player.now_track() else {
        return;
    };
    let alpha = shown.max(0.0);
    if alpha < 0.01 {
        return;
    }
    let painter = ui.painter().clone();
    let busy = app.dynamic.is_queued(&track.id) || matches!(app.lyrics.film, FilmState::Loading);
    let (text, action) = if busy {
        let (done, total) = app.dynamic.progress();
        let text = if total > 1 {
            format!("Making Dynamic Lyrics · {} of {}", done + 1, total)
        } else {
            "Making Dynamic Lyrics for this song".to_string()
        };
        (text, None)
    } else {
        (
            "No Dynamic Lyrics for this song yet".to_string(),
            Some("Make them"),
        )
    };
    let font = theme::medium(13.0);
    let text_w = widgets::measure(ui, &text, font.clone()).x;
    let action_w = action.map_or(0.0, |a| {
        widgets::measure(ui, a, theme::semibold(13.0)).x + 28.0
    });
    let lead = if busy { 26.0 } else { 0.0 };
    let width = 36.0
        + lead
        + text_w
        + if action.is_some() {
            action_w + 14.0
        } else {
            0.0
        };
    let rect = Rect::from_center_size(
        pos2(screen.center().x, screen.top() + BAR_H + 26.0),
        vec2(width, 40.0),
    );
    painter.rect(
        rect,
        CornerRadius::same(20),
        Color32::from_black_alpha((180.0 * alpha) as u8),
        Stroke::new(1.0, Color32::from_white_alpha((30.0 * alpha) as u8)),
        StrokeKind::Inside,
    );
    let mut x = rect.left() + 18.0;
    if busy {
        let t = widgets::ticking(ui, 30.0);
        let centre = pos2(x + 8.0, rect.center().y);
        let points: Vec<egui::Pos2> = (0..=20)
            .map(|k| {
                let a = t * 5.0 + k as f32 / 20.0 * 4.4;
                centre + vec2(a.cos(), a.sin()) * 7.0
            })
            .collect();
        painter.add(Shape::line(
            points,
            Stroke::new(2.0, app.accent.gamma_multiply(alpha)),
        ));
        x += lead;
    }
    painter.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        &text,
        font,
        Color32::WHITE.gamma_multiply(alpha),
    );
    if let Some(action) = action {
        let button = Rect::from_min_size(
            pos2(rect.right() - 6.0 - action_w, rect.top() + 5.0),
            vec2(action_w, rect.height() - 10.0),
        );
        let response = ui.interact(button, Id::unique("lyrics-make"), Sense::click());
        let fill = if response.hovered() {
            theme::mix(app.accent, Color32::WHITE, 0.15)
        } else {
            app.accent
        };
        painter.rect_filled(button, CornerRadius::same(15), fill.gamma_multiply(alpha));
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            action,
            theme::semibold(13.0),
            theme::on(app.accent).gamma_multiply(alpha),
        );
        if response.clicked() {
            app.dynamic
                .enqueue_forced(vec![track], &app.jobs, &app.config);
        }
    }
}

#[cfg(test)]
mod tests {
    use psst_lyrics::{LyricLine, LyricsStatus};

    use super::*;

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
