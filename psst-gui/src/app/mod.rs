//! The interface: one window with a page across all of it, the title bar and the player over
//! that, or the lyrics taking the whole window over. The window is lit by the artwork of the
//! page on screen, or of what plays.

mod chrome;
mod deck;
pub mod images;
pub mod jobs;
pub(crate) mod library;
mod login;
mod lyrics;
mod pages;
pub mod playback;
mod player_bar;
mod room;
mod search_bar;
mod tracks;
pub mod widgets;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crossbeam_channel::Receiver;
use egui::{Color32, Ui};
use psst_core::session::SessionService;
use winit::window::Window;

use crate::{
    data::{config::Accent, AlbumLink, ArtistLink, Config, PlaylistLink, SpotifyUrl, Track},
    dynamic::Dynamic,
    error::{Barred, Error},
    shell::{Canvas, Gpu},
    theme::{self, Look},
    webapi::WebApi,
};

pub use library::Library;
pub use pages::SettingsTab;

use jobs::{Apply, Jobs};

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Home,
    Search(String),
    Library(LibraryTab),
    Liked,
    Playlist(PlaylistLink),
    Album(AlbumLink),
    Artist(ArtistLink),
    Queue,
    Settings(SettingsTab),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LibraryTab {
    #[default]
    Playlists,
    Albums,
    Artists,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: Instant,
    pub until: Instant,
    /// Dismissed with a click: fading out, and no longer held by the pointer.
    pub closing: bool,
}

/// How long a toast takes to fade out at the end of its time.
pub const TOAST_FADE: Duration = Duration::from_millis(240);

pub struct App {
    /// The last second of drawing, measured while Settings asks to show it.
    pub perf: Option<crate::perf::Report>,
    pub ctx: egui::Context,
    pub gpu: Gpu,
    pub window: Arc<Window>,
    pub config: Config,
    save_at: Option<Instant>,
    pub jobs: Jobs,
    rx: Receiver<Apply>,
    pub session: SessionService,
    pub signed_in: bool,
    pub login: login::Login,
    pub images: images::Images,
    pub route: Route,
    back: Vec<Route>,
    forward: Vec<Route>,
    pub search_input: String,
    pub focus_search: bool,
    recent: search_bar::Recent,
    pub lib: Library,
    /// Why Spotify turns this account away, while it does.
    pub barred: Option<Barred>,
    /// Spotify is being asked whether it still does.
    pub checking: bool,
    /// When everything was last asked for again because it no longer did.
    let_in: Option<Instant>,
    pub player: playback::Player,
    pub lyrics: lyrics::Lyrics,
    pub dynamic: Dynamic,
    /// Hears what plays, so Dynamic Lyrics follow the real beat.
    listener: crate::listen::Listener,
    voice: crate::voice::Voice,
    /// This build and this PC can time words from the vocals.
    pub voice_timing: bool,
    listen_song: Option<crate::listen::Song>,
    live_generation: u64,
    pub toasts: Vec<Toast>,
    /// The colours of what is being drawn: the page's, or for the player the song's.
    pub look: Look,
    /// The look's accent.
    pub accent: Color32,
    playing_look: Look,
    page_look: Look,
    /// What menus and tooltips wear.
    styled: Look,
    /// The light the window stands in.
    pub room: room::Room,
    /// The playing song's cover, whose colours the window takes.
    artwork_url: Option<String>,
    pub page: pages::PageState,
    pub home: pages::HomeState,
    /// The player's seek line.
    wave: player_bar::Wave,
    /// When the listener last changed the volume, but by muting; and what it was before that.
    volume_at: Option<Instant>,
    before_mute: f64,
    /// When the lyrics were last opened or closed from the player.
    lyrics_turned: Option<Instant>,
    /// How many more frames hold that moment up; see [`App::framed`].
    turning: u8,
    /// A menu was open as this frame began. It takes the keys, and a click beside it closes it
    /// and should do nothing that cannot be taken back.
    pub menu: bool,
    pub select: tracks::Selection,
    pub settings: pages::SettingsUi,
    pub scroll_to_top: bool,
}

impl App {
    pub fn new(ctx: egui::Context, gpu: Gpu, window: Arc<Window>, config: Config) -> Self {
        let (jobs, rx) = Jobs::new(ctx.clone());
        WebApi::new(
            config.proxy_url().as_deref(),
            Config::cache_dir(),
            config.paginated_limit,
        )
        .install_as_global();
        let session = SessionService::empty();
        WebApi::global().set_session(session.clone());
        WebApi::global().set_webapi_credentials(
            config.webapi_client_id_value().map(String::from),
            config.webapi_token_value().cloned(),
        );
        {
            // Refreshed Web API tokens go back into the config.
            let sender = jobs.sender();
            let ctx = ctx.clone();
            WebApi::global().set_token_sink(Box::new(move |token| {
                let _ = sender.send(Box::new(move |app: &mut App| app.store_token(token)));
                ctx.request_repaint();
            }));
        }
        if config.low_priority {
            crate::platform::lower_priority();
        }
        let dynamic = Dynamic::open(config.dynamic_lyrics_dir());
        let voice = crate::voice::Voice::start(
            Config::cache_dir().map(|dir| dir.join("speech")),
            config.proxy_url(),
        );
        let mut app = Self {
            ctx,
            player: playback::Player::new(&config),
            lyrics: lyrics::Lyrics::new(&config, gpu.clone()),
            room: room::Room::new(config.dark),
            config,
            save_at: None,
            jobs,
            rx,
            session,
            signed_in: false,
            login: login::Login::default(),
            images: images::Images::new(),
            route: Route::Home,
            back: Vec::new(),
            forward: Vec::new(),
            search_input: String::new(),
            focus_search: false,
            recent: search_bar::Recent::default(),
            lib: Library::default(),
            barred: None,
            checking: false,
            let_in: None,
            dynamic,
            listener: crate::listen::Listener::start(),
            voice,
            voice_timing: crate::voice::Voice::supported(),
            listen_song: None,
            live_generation: 0,
            toasts: Vec::new(),
            look: Look::default(),
            accent: Look::default().accent,
            playing_look: Look::default(),
            page_look: Look::default(),
            styled: Look::default(),
            artwork_url: None,
            page: pages::PageState::default(),
            home: pages::HomeState::default(),
            wave: player_bar::Wave::default(),
            volume_at: None,
            before_mute: 0.6,
            lyrics_turned: None,
            turning: 0,
            menu: false,
            select: tracks::Selection::default(),
            settings: pages::SettingsUi::default(),
            perf: None,
            scroll_to_top: false,
            gpu,
            window,
        };
        app.apply_accent();
        // The start belongs to the window.
        app.lyrics.warm_up(&app.jobs, Duration::from_millis(1500));
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            app.signed_in = true;
            crate::demo::fill(&mut app);
            return app;
        }
        if app.config.has_credentials() && app.config.webapi_token_value().is_some() {
            app.sign_in();
        }
        app
    }

    /// Everything that needs a signed-in session: the core connection, the library, playback.
    pub fn sign_in(&mut self) {
        let Some(session_config) = self.config.session() else {
            return;
        };
        self.signed_in = true;
        self.session.update_config(session_config);
        WebApi::global().set_webapi_credentials(
            self.config.webapi_client_id_value().map(String::from),
            self.config.webapi_token_value().cloned(),
        );
        self.barred = None;
        if let Some(username) = self.config.username().map(String::from) {
            self.jobs.spawn(move || {
                WebApi::global().load_local_tracks(&username);
                Box::new(|_: &mut App| {})
            });
        }
        self.lib.load_all(&self.jobs);
        self.player
            .attach(&self.session, &self.config, &self.jobs, &self.window);
        self.player.restore(&self.config, &self.jobs);
    }

    /// Asks Spotify whether it lets this account in by now.
    pub fn check_access(&mut self) {
        if std::mem::replace(&mut self.checking, true) {
            return;
        }
        self.jobs.spawn(move || {
            let answer = WebApi::global().get_user_profile();
            Box::new(move |app: &mut App| {
                app.checking = false;
                match answer {
                    Ok(_) => app.toast("Spotify lets this account in"),
                    Err(Error::Barred(_)) => app.toast_error(
                        "Spotify still turns this account away. After it was added that can take \
                         a while.",
                    ),
                    Err(err) => app.toast_error(library::describe(&err)),
                }
            })
        });
    }

    /// Follows whether Spotify turns the account away. True when that changed.
    fn follow_access(&mut self) -> bool {
        let barred = WebApi::global().barred();
        if self.barred == barred {
            return false;
        }
        self.barred = barred;
        // Let in: what it would not give before is asked for again. Not over and over, should
        // Spotify be in two minds for a while.
        let lately = self.let_in.is_some_and(|at| at.elapsed() < Duration::from_secs(60));
        if barred.is_none() && self.signed_in && !lately {
            self.let_in = Some(Instant::now());
            self.lib.load_all(&self.jobs);
        }
        true
    }

    pub fn sign_out(&mut self) {
        self.player.shutdown();
        self.config.clear_credentials();
        self.config.clear_webapi_token();
        self.config.recent_searches.clear();
        WebApi::global().set_webapi_credentials(None, None);
        self.session.shutdown();
        self.signed_in = false;
        self.lib = Library::default();
        self.save_now();
    }

    fn store_token(&mut self, token: Option<psst_core::oauth::WebApiToken>) {
        match token {
            Some(token) => self.config.store_webapi_token(token),
            None => {
                self.config.clear_webapi_token();
                self.toast_error("Spotify signed Psst out. Log in again to continue.");
                self.signed_in = false;
            }
        }
        self.save_soon();
    }

    /// Takes in what background work finished. True when anything changed.
    pub fn pump(&mut self) -> bool {
        let mut changed = false;
        for _ in 0..256 {
            match self.rx.try_recv() {
                Ok(apply) => {
                    apply(self);
                    changed = true;
                }
                Err(_) => break,
            }
        }
        changed |= self.follow_access();
        changed |= self.player.pump(&self.jobs, &self.config);
        for (text, error) in self.player.take_messages() {
            self.push_toast(text, error);
            changed = true;
        }
        if let Some(event) = self.player.take_track_change() {
            self.on_track_change(event);
            changed = true;
        }
        self.listen();
        let now = Instant::now();
        if self.save_at.is_some_and(|at| now >= at) {
            self.save_now();
        }
        // Here and not only while drawing: a hidden window would otherwise be woken for an
        // expired toast over and over.
        if self.toasts.iter().any(|t| t.until <= now) {
            self.toasts.retain(|t| t.until > now);
            changed = true;
        }
        changed
    }

    fn on_track_change(&mut self, event: playback::TrackChange) {
        let track = self.player.now_track();
        self.lyrics
            .track_changed(track.clone(), &self.jobs, &self.dynamic);
        let own = track.as_ref().map_or(0, |t| self.dynamic.offset(&t.id));
        self.lyrics.set_offset(self.config.lyrics_offset_ms, own);
        self.listen_song = track.as_ref().filter(|t| !t.is_local).map(|t| {
            let key = t.id.0.to_base62();
            crate::listen::Song {
                folder: self.dynamic.dir().join(&key),
                key,
                track: t.clone(),
                duration: t.duration.as_secs_f32(),
            }
        });
        let cover = track
            .as_ref()
            .and_then(|t| t.album.as_ref())
            .and_then(|a| a.image(64.0, 64.0))
            .map(|i| i.url.to_string());
        self.artwork_url = cover;
        if let Some(track) = &track {
            let wanted = self.config.dynamic_auto_process || self.dynamic.outdated(&track.id);
            if wanted && !self.dynamic.has(&track.id) && !self.dynamic.is_queued(&track.id) {
                self.dynamic
                    .enqueue(vec![track.clone()], &self.jobs, &self.config);
            }
            if self.config.lyrics_open_on_play && self.lyrics.view.is_none() && !event.restored {
                self.open_lyrics();
            }
        }
        self.player.remember(&mut self.config);
        self.save_soon();
    }

    /// Keeps the listener up with the player, hands the beat it hears to the lyrics, and has
    /// songs heard through made again from what was heard.
    fn listen(&mut self) {
        self.listener.update(
            self.listen_song.as_ref(),
            self.player.anchor(),
            self.player.is_playing(),
        );
        self.listener.follow_live(self.lyrics.view.is_some());
        if let Some(song) = &self.listen_song {
            let (generation, music) = self.listener.live(&song.key);
            if generation != self.live_generation {
                self.live_generation = generation;
                self.lyrics.set_live_music(&song.key, music);
            }
        }
        for heard in self.listener.take_heard() {
            log::info!(
                "listening: heard enough of {} ({:.0}%), making its film again",
                heard.track.name,
                heard.coverage * 100.0
            );
            if self.config.dynamic_auto_process {
                self.dynamic
                    .heard_through(heard.track, &self.jobs, &self.config);
            }
        }
        // Songs heard through have their words timed from the vocals, then are made again.
        self.listener
            .keep_tapes(self.voice_timing && self.config.dynamic_voice_timing);
        for job in self.listener.take_tapes() {
            if self.config.dynamic_voice_timing {
                log::info!("voice: timing the words of {}", job.track.name);
                self.voice.send(job);
            }
        }
        for track in self.voice.take_done() {
            self.dynamic
                .enqueue_forced(vec![track], &self.jobs, &self.config);
        }
    }

    /// When the app needs to look at something again without input.
    pub fn next_tick(&self) -> Option<Instant> {
        let mut at = self.save_at;
        // A toast starts fading out a little before it goes.
        if let Some(t) = self.toasts.iter().map(|t| t.until - TOAST_FADE).min() {
            at = Some(at.map_or(t, |a: Instant| a.min(t)));
        }
        if let Some(t) = self.player.due() {
            at = Some(at.map_or(t, |a| a.min(t)));
        }
        at
    }

    /// What is on screen, for the log: the kind of page and nothing of what is on it.
    pub fn place(&self) -> &'static str {
        match self.lyrics.effective() {
            Some(lyrics::LyricsView::Simple) => return "Simple lyrics",
            Some(lyrics::LyricsView::Dynamic) => return "Dynamic lyrics",
            None => {}
        }
        match &self.route {
            Route::Home => "Home",
            Route::Search(_) => "Search",
            Route::Library(_) => "Library",
            Route::Liked => "Liked Songs",
            Route::Playlist(_) => "a playlist",
            Route::Album(_) => "an album",
            Route::Artist(_) => "an artist",
            Route::Queue => "Queue",
            Route::Settings(_) => "Settings",
        }
    }

    /// The most frames a second the lyrics draw at; fewer while another window, such as a
    /// game, has the focus.
    pub fn fps_cap(&self, display_hz: f64, focused: bool) -> f64 {
        let hz = self.config.fps_cap.hz(display_hz);
        if focused {
            hz
        } else {
            self.config.unfocused_fps.hz(hz)
        }
    }

    pub fn stage_next_frame(&self, refresh_hz: f64, cap_hz: f64) -> Option<Instant> {
        self.lyrics.next_frame(refresh_hz, cap_hz)
    }

    /// Draws the lyrics under the interface when they have the window. True when it drew.
    pub fn record_stage(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &Canvas,
        timer: Option<&psst_lyrics::GpuTimer>,
    ) -> bool {
        self.lyrics
            .record(encoder, canvas, &self.player, timer)
    }

    pub fn exiting(&mut self, window: &Window) {
        if let (Ok(position), size) = (window.outer_position(), window.inner_size()) {
            let scale = window.scale_factor();
            if !window.is_maximized() && size.width > 0 {
                self.config.window = Some([
                    position.x as f32,
                    position.y as f32,
                    (size.width as f64 / scale) as f32,
                    (size.height as f64 / scale) as f32,
                ]);
            }
            self.config.maximized = window.is_maximized();
        }
        self.player.remember(&mut self.config);
        self.save_now();
        self.player.stop_now();
        self.voice.stop();
    }

    pub fn save_soon(&mut self) {
        if self.save_at.is_none() {
            self.save_at = Some(Instant::now() + Duration::from_millis(800));
        }
    }

    pub fn save_now(&mut self) {
        self.save_at = None;
        self.config.save();
    }

    /// Plays a radio made from one song, starting with that song.
    pub fn start_radio(&mut self, seed: Arc<Track>) {
        self.toast(format!("Starting radio for “{}”", seed.name));
        self.jobs.spawn(move || {
            let result = WebApi::global().song_radio(seed.id);
            Box::new(move |app: &mut App| match result {
                Ok(tracks) if !tracks.is_empty() => {
                    let mut list = vec![seed.clone()];
                    list.extend(tracks.into_iter().filter(|t| t.id != seed.id));
                    let origin = playback::Origin::Radio(seed.name.clone());
                    app.player.play(list, 0, origin, &app.config);
                }
                Ok(_) => app.toast_error("Spotify has no radio for that song"),
                Err(err) => app.toast_error(format!(
                    "Couldn't start the radio. {}",
                    library::describe(&err)
                )),
            })
        });
    }

    /// Opens what a pasted Spotify link points at.
    pub fn open_link(&mut self, link: SpotifyUrl) {
        self.jobs.spawn(move || {
            let result = WebApi::global().resolve_link(&link);
            Box::new(move |app: &mut App| match result {
                Ok(route) => app.navigate(route),
                Err(err) => app.toast_error(format!(
                    "Couldn't open that link. {}",
                    library::describe(&err)
                )),
            })
        });
    }

    /// A background job panicked; nothing it would have finished will arrive.
    pub fn job_failed(&mut self) {
        self.lib.unstick();
        self.lyrics.unstick();
        self.checking = false;
        self.toast_error("Something went wrong in the background. Try that again.");
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.push_toast(text.into(), false);
    }

    pub fn toast_error(&mut self, text: impl Into<String>) {
        self.push_toast(text.into(), true);
    }

    fn push_toast(&mut self, text: String, error: bool) {
        let now = Instant::now();
        // The same message again only renews the one on screen.
        let born = self
            .toasts
            .iter()
            .find(|t| t.text == text)
            .map_or(now, |t| t.born);
        self.toasts.retain(|t| t.text != text);
        let secs = if error { 7 } else { 3 };
        self.toasts.push(Toast {
            text,
            error,
            born,
            until: now + Duration::from_secs(secs),
            closing: false,
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn navigate(&mut self, route: Route) {
        self.close_lyrics();
        if self.route == route {
            self.scroll_to_top = true;
            return;
        }
        let previous = std::mem::replace(&mut self.route, route);
        self.back.push(previous);
        if self.back.len() > 64 {
            self.back.remove(0);
        }
        self.forward.clear();
        self.select.clear();
        self.scroll_to_top = true;
        self.load_route();
    }

    pub fn go_back(&mut self) {
        if self.lyrics.view.is_some() {
            self.close_lyrics();
            return;
        }
        if let Some(route) = self.back.pop() {
            let current = std::mem::replace(&mut self.route, route);
            self.forward.push(current);
            self.select.clear();
            self.load_route();
        }
    }

    pub fn go_forward(&mut self) {
        if self.lyrics.view.is_some() {
            return;
        }
        if let Some(route) = self.forward.pop() {
            let current = std::mem::replace(&mut self.route, route);
            self.back.push(current);
            self.select.clear();
            self.load_route();
        }
    }

    fn load_route(&mut self) {
        let route = self.route.clone();
        self.lib.load_route(&route, &self.jobs);
        if let Route::Settings(_) = route {
            self.settings.measure(&self.jobs, &self.dynamic);
        }
    }

    pub fn open_lyrics(&mut self) {
        let mode = self.lyrics.preferred_mode(&self.config, &self.dynamic);
        self.lyrics
            .open(mode, &self.player, &self.dynamic, &self.jobs);
    }

    pub fn close_lyrics(&mut self) {
        if self.lyrics.view.is_none() {
            return;
        }
        if self.lyrics.tapped.is_some() {
            self.player.toggle(&self.config);
        }
        self.lyrics.close();
        // Only the lyrics fill the screen: the rest of Psst has no way out of it.
        if self.fullscreen() {
            self.fill_screen(false);
        }
    }

    fn fullscreen(&self) -> bool {
        self.ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
    }

    fn fill_screen(&self, on: bool) {
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// Opens the lyrics, or closes them: the same button, cover and keys do both.
    pub fn toggle_lyrics(&mut self) {
        if self.lyrics_just_turned() {
            return;
        }
        self.lyrics_turned = Some(Instant::now());
        self.turning = 2;
        if self.lyrics.view.is_some() {
            self.close_lyrics();
        } else {
            self.open_lyrics();
        }
    }

    /// The lyrics were opened or closed a moment ago: a click now is the second half of a
    /// double click, and means nothing more.
    fn lyrics_just_turned(&self) -> bool {
        self.lyrics_turned
            .is_some_and(|at| at.elapsed() < Duration::from_millis(350))
    }

    /// A frame was drawn and took this long. The first ones after the lyrics open have much to
    /// get ready, and a click made meanwhile only arrives after them: their time does not count.
    pub fn framed(&mut self, took: Duration) {
        if let (Some(at), 1..) = (&mut self.lyrics_turned, self.turning) {
            *at += took;
            self.turning -= 1;
        }
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.player.set_volume(volume);
        self.volume_at = Some(Instant::now());
        self.save_soon();
    }

    /// Turns the volume by what the wheel moved, in points: a notch is a twentieth of it all.
    pub fn scroll_volume(&mut self, points: f32) {
        if points != 0.0 {
            let notch = self.ctx.options(|o| o.input_options.line_scroll_speed);
            self.set_volume(self.player.volume + 0.05 * (points / notch.max(1.0)) as f64);
        }
    }

    pub fn toggle_mute(&mut self) {
        let volume = self.player.volume;
        if volume > 0.001 {
            self.before_mute = volume;
            self.player.set_volume(0.0);
        } else {
            self.player.set_volume(self.before_mute);
        }
        // The speaker says it, and no number over it.
        self.volume_at = None;
        self.save_soon();
    }

    /// Takes up the colours and the animation setting, after either was changed in Settings.
    pub fn apply_accent(&mut self) {
        let mut style = theme::style(self.styled);
        if !self.config.animations {
            style.animation_time = 0.0;
        }
        self.ctx.set_global_style(style);
    }

    /// The colours around the accent chosen in Settings, when it is not the artwork's.
    fn chosen_look(&self) -> Option<Look> {
        Some(Look::around(match self.config.accent {
            Accent::FromArtwork => return None,
            Accent::Ember => theme::EMBER,
            Accent::Lagoon => theme::LAGOON,
            Accent::Moss => theme::MOSS,
            Accent::Iris => theme::IRIS,
            Accent::Bone => theme::BONE,
        }))
    }

    /// Lights the window: by the picture of the page on screen when it has one, else by the
    /// cover of what plays, else by the cover on Home.
    fn light(&mut self) {
        let animate = self.config.animations;
        if let Some(look) = self.chosen_look() {
            self.playing_look = look;
            self.room.light_plain(&self.ctx, look, animate);
            self.page_look = look;
            return;
        }
        let playing = self.artwork_url.clone().or_else(|| {
            let top = self.lib.top_tracks.ready()?;
            let album = top.first()?.album.as_ref()?;
            Some(album.image(64.0, 64.0)?.url.to_string())
        });
        // Ask for the small cover so its colours are known; it is cached either way.
        let lit = playing.and_then(|url| {
            let _ = self.images.get(&self.jobs, &url, 64.0);
            Some((self.images.impression(&url)?, url))
        });
        if let Some((impression, _)) = &lit {
            self.playing_look = impression.look;
        }
        let lit = match pages::light(self) {
            pages::Light::Playing => lit,
            // Its picture is on the way: the light stays as it is until then.
            pages::Light::Waiting => return,
            pages::Light::Own(url) => match self.images.impression(&url) {
                Some(impression) => Some((impression, url)),
                None => return,
            },
        };
        match lit {
            Some((impression, url)) => {
                self.room.light(
                    &self.ctx,
                    &url,
                    impression.look,
                    Some(&impression.thumb),
                    animate,
                );
                self.page_look = impression.look;
            }
            None => {
                self.room
                    .light_plain(&self.ctx, self.playing_look, animate);
                self.page_look = self.playing_look;
            }
        }
    }

    /// Puts the lights out in dark mode. The lyrics are not a page: they come on for them.
    fn dim(&mut self) {
        let out = self.config.dark && self.lyrics.view.is_none();
        if self.room.dim(&self.ctx, out, self.config.animations) {
            self.ctx.request_repaint();
        }
    }

    pub fn set_dark(&mut self, dark: bool) {
        self.config.dark = dark;
        self.save_soon();
    }

    /// A look as pages wear it now, with the lights on or out.
    fn dimmed(&self, look: Look) -> Look {
        look.dimmed(self.room.dark())
    }

    /// The look of a picture as pages wear it, once its colours are known.
    pub fn look_of(&self, url: Option<&str>) -> Option<Look> {
        Some(self.dimmed(self.images.impression(url?)?.look))
    }

    /// Puts on the colours for what is drawn next.
    fn wear(&mut self, look: Look) {
        self.look = look;
        self.accent = look.accent;
    }

    /// Puts them on, on menus and tooltips as well.
    fn dress(&mut self, look: Look) {
        self.wear(look);
        if self.styled != look {
            self.styled = look;
            self.apply_accent();
        }
    }

    /// The whole interface for one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.pump();
        self.light();
        self.dim();
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
        self.menu = egui::Popup::is_any_open(&self.ctx);
        self.keyboard(ui);

        let lyrics = self.lyrics.effective();
        // The window is cleared to the background before the interface is drawn.
        let whole = egui::CentralPanel::default().frame(egui::Frame::NONE);
        if !self.signed_in {
            self.dress(self.dimmed(self.page_look));
            whole.show(ui, |ui| {
                self.room.paint(ui.painter());
                login::page(self, ui);
            });
            chrome::title_bar(self, ui, false);
        } else if self.lyrics.view.is_some() {
            self.dress(self.playing_look);
            lyrics::takeover(self, ui);
        } else {
            self.dress(self.dimmed(self.page_look));
            whole.show(ui, |ui| {
                self.room.paint(ui.painter());
                pages::page(self, ui);
            });
            chrome::title_bar(self, ui, true);
            self.wear(self.dimmed(self.playing_look));
            player_bar::dock(self, ui);
        }
        chrome::window_edges(self, ui);
        widgets::toasts(self, ui);
        widgets::frame_cost(self, ui);
        self.images.end_frame();
        // The lyrics opened, closed or turned to their other side while this was drawn, which
        // no longer goes with the picture under it: it is drawn anew before anyone sees it.
        if self.lyrics.effective() != lyrics {
            ui.ctx().request_discard("the lyrics opened or closed");
        }
    }

    fn keyboard(&mut self, ui: &mut Ui) {
        use egui::{Event, PointerButton};
        let typing = ui.ctx().egui_wants_keyboard_input();
        // Every press comes with what was held down with it: a quick tap of two keys is all
        // over by the time it is looked at.
        let (keys, back, forward) = ui.input(|i| {
            let keys: Vec<_> = i
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                        Some((*key, *modifiers, *repeat))
                    }
                    _ => None,
                })
                .collect();
            let side = |button| i.pointer.button_pressed(button);
            (keys, side(PointerButton::Extra1), side(PointerButton::Extra2))
        });
        if back {
            self.go_back();
        }
        if forward {
            self.go_forward();
        }
        if self.menu {
            return;
        }
        for (key, mods, held) in keys {
            self.key(key, mods, held, typing);
        }
    }

    /// One press of a key, `held` when it only repeats, and `typing` when it goes into a field.
    fn key(&mut self, key: egui::Key, mods: egui::Modifiers, held: bool, typing: bool) {
        use egui::Key;
        let ctrl = mods.command;
        let lyrics = self.lyrics.view.is_some();
        match key {
            Key::F | Key::K if ctrl => {
                self.close_lyrics();
                self.focus_search = true;
            }
            Key::L if ctrl => {
                if !held {
                    self.toggle_lyrics();
                }
            }
            Key::F5 | Key::R if ctrl || key == Key::F5 => {
                if !held && !lyrics {
                    let route = self.route.clone();
                    self.lib.refresh(&route, &self.jobs);
                    self.toast("Refreshing");
                }
            }
            Key::ArrowLeft if mods.alt => self.go_back(),
            Key::ArrowRight if mods.alt => self.go_forward(),
            _ if typing || mods.alt => {}
            Key::Space if !held => self.player.toggle(&self.config),
            // Out of the full screen first, as everywhere else.
            Key::Escape if lyrics && self.fullscreen() => self.fill_screen(false),
            Key::Escape if lyrics => self.close_lyrics(),
            Key::F | Key::F11 if lyrics && !held && !mods.any() => {
                self.fill_screen(!self.fullscreen());
            }
            Key::M if !held && !mods.any() => {
                self.toggle_mute();
                self.lyrics.wake();
            }
            // The volume and the next song, as in Spotify.
            Key::ArrowUp | Key::ArrowDown if ctrl => {
                let step = if key == Key::ArrowUp { 0.05 } else { -0.05 };
                self.set_volume(((self.player.volume + step) * 100.0).round() / 100.0);
                self.lyrics.wake();
            }
            Key::ArrowLeft if ctrl || mods.shift => self.player.previous(),
            Key::ArrowRight if ctrl || mods.shift => self.player.next(),
            Key::ArrowLeft => self.player.seek_by(-(self.config.seek_step_secs as f64)),
            Key::ArrowRight => self.player.seek_by(self.config.seek_step_secs as f64),
            Key::ArrowUp if lyrics => self.lyrics.jump_line(-1, &mut self.player),
            Key::ArrowDown if lyrics => self.lyrics.jump_line(1, &mut self.player),
            Key::OpenBracket if lyrics => self.nudge_lyrics(-100),
            Key::CloseBracket if lyrics => self.nudge_lyrics(100),
            _ => {}
        }
    }

    /// Moves the lyrics of the current song earlier or later, remembered per song.
    pub fn nudge_lyrics(&mut self, delta_ms: i32) {
        let Some(track) = self.player.now_track() else {
            return;
        };
        let offset = self.dynamic.offset(&track.id) + delta_ms;
        self.dynamic.set_offset(&track.id, offset);
        self.lyrics.set_offset(self.config.lyrics_offset_ms, offset);
        let text = match offset {
            0 => "Lyrics timing reset for this song".to_string(),
            o if o > 0 => format!("Lyrics {:.1} s later for this song", o as f32 / 1000.0),
            o => format!("Lyrics {:.1} s earlier for this song", -o as f32 / 1000.0),
        };
        self.toast(text);
    }
}
