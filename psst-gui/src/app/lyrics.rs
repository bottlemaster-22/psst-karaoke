//! The lyrics take the whole window over. Simple lyrics are the karaoke stage; Dynamic Lyrics
//! play the film the director made for the song. Both draw on the GPU under the interface,
//! and only the controls on top are egui.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use crossbeam_channel::Sender;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Key, PointerButton, Rect, Sense,
    Shape, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand,
};
use psst_lyrics::{
    kinetic::{
        self,
        music::{Music, Source},
        Backstage, Film, Kinetic,
    },
    Cover, LyricsPayload, Photo, Song, Stage, StageAction, StageParts, TrackInfo,
};

use super::{chrome, jobs::Jobs, playback::Player, player_bar, widgets, App};
use crate::{
    data::{config::LyricsMode, Config, Track},
    dynamic::{self, Dynamic},
    icons::Icon,
    shell::{Canvas, Gpu},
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
    parts: Option<StageParts>,
    backstage: Option<Backstage>,
    /// Set while `parts` are made; a word on it makes that start at once.
    warming_simple: Option<Sender<()>>,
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
            parts: None,
            backstage: None,
            warming_simple: None,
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

    /// Gets the shaders and the faces of Simple lyrics ready off the interface thread, so that
    /// opening them is instant. It is done `after` a while, or at once when asked for again
    /// without one.
    pub fn warm_up(&mut self, jobs: &Jobs, after: Duration) {
        if self.parts.is_some() || self.stage.is_some() {
            return;
        }
        if let Some(hurry) = &self.warming_simple {
            if after.is_zero() {
                let _ = hurry.try_send(());
            }
            return;
        }
        let (hurry, hurried) = crossbeam_channel::bounded(1);
        self.warming_simple = Some(hurry);
        let (device, queue, format) = (self.gpu.device.clone(), self.gpu.queue.clone(), self.gpu.format);
        jobs.spawn_thread("lyrics", move || {
            let _ = hurried.recv_timeout(after);
            let started = Instant::now();
            let parts = StageParts::new(device, queue, format);
            log::info!("Simple lyrics: stage built in {:.0} ms", started.elapsed().as_secs_f32() * 1e3);
            Box::new(move |app: &mut App| {
                app.lyrics.warming_simple = None;
                app.lyrics.parts = Some(parts);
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
        self.give_heard();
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

    /// The song's shape from start to end, 0..1 each: how loud it is where Psst has heard it,
    /// and how much is sung elsewhere. Empty when nothing is known.
    pub fn contour(&self) -> &Arc<Vec<f32>> {
        &self.contour
    }

    fn shape(&mut self) {
        let duration = self.track.as_ref().map_or(0.0, |t| t.duration.as_secs_f32());
        self.contour = Arc::new(psst_lyrics::contour(
            duration,
            self.heard().filter(|m| !m.energy.is_empty()),
            self.song.as_deref(),
        ));
        self.give_heard();
    }

    /// The song as Psst has heard it: while it plays now, or when its film was made.
    fn heard(&self) -> Option<&Music> {
        let live = match (&self.live, &self.key) {
            (Some((key, music)), Some(own)) if key == own => Some(music.as_ref()),
            _ => None,
        };
        live.or(match &self.film {
            FilmState::Ready(film, _) if film.music.source == Source::Audio => Some(&film.music),
            _ => None,
        })
    }

    /// Gives Simple lyrics the song's shape and its beat.
    fn give_heard(&mut self) {
        if self.stage.is_none() {
            return;
        }
        let music = match (&self.live, &self.key) {
            (Some((key, music)), Some(own)) if key == own => Some(music.clone()),
            _ => self.heard().map(|m| Arc::new(m.clone())),
        };
        // The song's own offset moves its words and not its beat.
        let shift = self.song_offset_ms as f32 / 1000.0;
        if let Some(stage) = &mut self.stage {
            stage.set_contour(&self.contour);
            stage.set_music(music, shift);
        }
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
        let before = self.effective();
        self.view = Some(view);
        if self.effective() != before {
            if let Some(stage) = &mut self.stage {
                stage.enter();
            }
        }
        self.active_at = Instant::now();
        self.synced = None;
        self.warm_up(jobs, Duration::ZERO);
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
                None => self.parts.as_ref().map(|_| Instant::now()),
            },
            LyricsView::Dynamic => match &self.kinetic {
                Some(kinetic) => kinetic.next_frame(refresh_hz, cap_hz),
                None => self.backstage.as_ref().map(|_| Instant::now()),
            },
        }
    }

    /// Records what draws the lyrics into the window. False when there is nothing to draw yet.
    pub fn record(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        player: &Player,
        timer: Option<&psst_lyrics::GpuTimer>,
    ) -> bool {
        let Some(effective) = self.effective() else {
            return false;
        };
        let Canvas { view, size: [w, h], scale } = *canvas;
        match effective {
            LyricsView::Simple => {
                if self.stage.is_none() {
                    let Some(parts) = self.parts.take() else {
                        return false;
                    };
                    let mut stage = Stage::new(parts, w, h, scale);
                    stage.set_text_style(self.text_scale, self.center);
                    stage.set_offset_ms(self.offset_ms);
                    stage.set_track(self.info());
                    if let Some(payload) = &self.payload {
                        stage.set_lyrics(payload);
                    }
                    if let (Some(cover), Some(key)) = (&self.cover, &self.key) {
                        stage.set_cover(key, cover);
                    }
                    stage.enter();
                    self.stage = Some(stage);
                    self.give_heard();
                    self.synced = None;
                }
                self.sync(player, false);
                let stage = self.stage.as_mut().unwrap();
                stage.resize(w, h, scale);
                stage.record(encoder, view, timer);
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
                self.kinetic.as_mut().unwrap().record(encoder, view, timer);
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
        stage.set_light(app.playing_look.light());
        let track = app.player.now_track();
        stage.set_liked(track.map(|track| app.lib.is_liked(&track.id)));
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
        let mut over = ui.new_child(UiBuilder::new().max_rect(screen));
        over.set_opacity(shown);
        top_bar(app, &mut over, screen, fullscreen);
        if effective == LyricsView::Dynamic {
            transport(app, &mut over, screen);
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
        StageAction::Like => {
            if let Some(track) = app.player.now_track() {
                app.lib.toggle_like(std::slice::from_ref(&track), &app.jobs);
            }
        }
    }
}

fn top_bar(app: &mut App, ui: &mut Ui, screen: Rect, fullscreen: bool) {
    let bar = Rect::from_min_size(screen.min, vec2(screen.width(), BAR_H));
    // A soft shade so the controls read over any frame.
    ui.painter().add(super::pages::gradient(
        Rect::from_min_size(screen.min, vec2(screen.width(), BAR_H + 64.0)),
        Color32::from_black_alpha(140),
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
        Rect::from_center_size(pos2(screen.left() + 30.0, bar.center().y), vec2(38.0, 38.0));
    let response = ui.interact(close, Id::unique("lyrics-close"), Sense::click());
    widgets::paint_icon_button(ui, close, &response, Icon::ChevronDown, Some(theme::TEXT), true);
    if response
        .on_hover_text("Close lyrics  (Esc)")
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
    {
        if fullscreen {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        app.close_lyrics();
        return;
    }

    // Simple and Dynamic, in the middle, as the sections are in the title bar.
    let chosen = app.lyrics.view.unwrap_or(LyricsView::Simple);
    let tabs = [(LyricsView::Simple, "Simple"), (LyricsView::Dynamic, "Dynamic")];
    let gap = 4.0;
    let width = gap + tabs.iter().map(|(_, label)| widgets::nav_tab_width(ui, label)).sum::<f32>();
    let mut nav = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_center_size(bar.center(), vec2(width, bar.height())))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    nav.spacing_mut().item_spacing.x = gap;
    for (view, label) in tabs {
        let on = chosen == view;
        if widgets::nav_tab(&mut nav, label, on, app.accent).clicked() && !on {
            switch(app, view);
        }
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

/// Dynamic Lyrics' own transport: the film has none of its own. It is laid out as the player is.
fn transport(app: &mut App, ui: &mut Ui, screen: Rect) {
    let margin = 32.0;
    let foot = Rect::from_min_max(
        pos2(screen.left() + margin, screen.bottom() - 124.0),
        pos2(screen.right() - margin, screen.bottom() - 20.0),
    );
    ui.painter().add(super::pages::gradient(
        Rect::from_min_max(pos2(screen.left(), foot.top() - 90.0), screen.max),
        Color32::TRANSPARENT,
        Color32::from_black_alpha(205),
    ));

    // The song, along the bottom.
    let line = Rect::from_min_max(pos2(foot.left(), foot.bottom() - 32.0), foot.max);
    if let Some(at) = player_bar::seek_line(app, ui, line, Color32::from_white_alpha(66)) {
        app.lyrics.seeked(at.as_secs_f64());
    }

    let row = Rect::from_min_max(foot.min, pos2(foot.right(), line.top() - 14.0));
    let mid = row.center().y;
    let clear = 96.0;
    if let Some(track) = app.player.now_track() {
        // Its cover, name and artists, and the heart.
        let art = Rect::from_min_size(row.min, vec2(row.height(), row.height()));
        let url = track
            .album
            .as_ref()
            .and_then(|a| a.image(128.0, 128.0))
            .map(|i| i.url.to_string());
        widgets::paint_cover(app, ui, art, url.as_deref(), 8.0);
        let x = art.right() + 14.0;
        let width = (screen.center().x - clear - x - 44.0).max(60.0);
        let title = widgets::poster_clipped(
            ui.painter(),
            pos2(x, mid - 11.0),
            egui::Align::Min,
            &track.name.to_uppercase(),
            25.0,
            width,
            theme::TEXT,
        );
        let artist = widgets::text_clipped(
            ui,
            pos2(x, mid + 5.0),
            &track.artist_names(),
            theme::medium(13.0),
            theme::TEXT_DIM,
            width,
        );
        let heart = Rect::from_center_size(
            pos2(title.right().max(artist.right()) + 26.0, mid),
            vec2(34.0, 34.0),
        );
        let liked = app.lib.is_liked(&track.id);
        let response = ui.interact(heart, Id::unique("lyrics-heart"), Sense::click());
        widgets::paint_heart(ui, heart, &response, liked, app.accent);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            app.lib.toggle_like(std::slice::from_ref(&track), &app.jobs);
        }
    }

    // Previous, play, next, in the middle.
    let centre = pos2(screen.center().x, mid);
    for (icon, dx, tip) in [(Icon::Previous, -54.0, "Previous"), (Icon::Next, 54.0, "Next")] {
        let rect = Rect::from_center_size(centre + vec2(dx, 0.0), vec2(42.0, 42.0));
        let response = ui.interact(rect, Id::unique(("lyrics-transport", tip)), Sense::click());
        widgets::paint_icon_button(ui, rect, &response, icon, Some(theme::TEXT), true);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            match icon {
                Icon::Previous => app.player.previous(),
                _ => app.player.next(),
            }
        }
    }
    let disc = Rect::from_center_size(centre, vec2(50.0, 50.0));
    let response = ui.interact(disc, Id::unique("lyrics-play"), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(response.id.with("h"), response.hovered());
    let press = if response.is_pointer_button_down_on() { 0.93 } else { 1.0 };
    let size = disc.width() * (1.0 + 0.06 * hover) * press;
    widgets::play_disc(ui, centre, size, app.player.is_playing(), theme::TEXT, 1.0);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.player.toggle(&app.config);
        app.lyrics.toggled();
    }

    // Timing, at the right: the song's own lyric offset.
    let own = app.player.now().map_or(0, |t| app.dynamic.offset(&t.id));
    let label = match own {
        0 => "Timing".to_string(),
        ms => format!("{:+.1} s", ms as f32 / 1000.0),
    };
    let font = theme::medium(12.5);
    let later = Rect::from_center_size(pos2(row.right() - 15.0, mid), vec2(30.0, 30.0));
    let text_w = widgets::measure(ui, &label, font.clone()).x.max(44.0);
    let earlier = Rect::from_center_size(pos2(later.left() - text_w - 31.0, mid), vec2(30.0, 30.0));
    ui.painter().text(
        pos2((earlier.right() + later.left()) * 0.5, mid),
        Align2::CENTER_CENTER,
        &label,
        font,
        theme::TEXT_DIM,
    );
    for (rect, delta, tip) in [
        (earlier, -100, "Lyrics earlier  ( [ )"),
        (later, 100, "Lyrics later  ( ] )"),
    ] {
        let response = ui
            .interact(rect, Id::unique(("lyrics-timing", delta)), Sense::click())
            .on_hover_text(tip)
            .on_hover_cursor(CursorIcon::PointingHand);
        let hover = ui
            .ctx()
            .animate_bool(response.id.with("h"), response.hovered());
        let c = rect.center();
        let painter = ui.painter();
        painter.circle_filled(c, 15.0, theme::mix(theme::SURFACE_HI, theme::BORDER, hover));
        let stroke = Stroke::new(1.6, theme::TEXT);
        painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
        if delta > 0 {
            painter.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], stroke);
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
