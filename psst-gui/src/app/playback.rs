//! What is playing: the list it came from, the clock, the engine that plays it, the media keys
//! and Last.fm.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crossbeam_channel::{Receiver, Sender};
use psst_core::{item_id::ItemId, lastfm::LastFmClient, session::SessionService};
use winit::window::Window;

use super::{jobs::Jobs, App};
use crate::{
    data::{AlbumLink, ArtistLink, Config, PlaylistLink, QueueBehavior, Track, TrackId},
    engine::{
        builtin::Builtin,
        soloist::{self, Note, Soloist},
        Command, EngineEvent, Notify, Repeat,
    },
    webapi::WebApi,
};

/// Where the list that is playing came from.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Origin {
    #[default]
    None,
    Liked,
    Playlist(PlaylistLink),
    Album(AlbumLink),
    Artist(ArtistLink),
    Search(String),
    /// Song radio, named after the song it started from.
    Radio(Arc<str>),
}

impl Origin {
    /// The Spotify context, so Soloist can let Spotify run the queue.
    pub fn context(&self) -> Option<String> {
        match self {
            Origin::Playlist(link) => Some(format!("spotify:playlist:{}", link.id)),
            Origin::Album(link) => Some(format!("spotify:album:{}", link.id)),
            _ => None,
        }
    }

    pub fn label(&self) -> Option<String> {
        match self {
            Origin::None => None,
            Origin::Liked => Some("Liked Songs".into()),
            Origin::Playlist(link) => Some(link.name.to_string()),
            Origin::Album(link) => Some(link.name.to_string()),
            Origin::Artist(link) => Some(link.name.to_string()),
            Origin::Search(query) => Some(format!("“{query}”")),
            Origin::Radio(seed) => Some(format!("{seed} Radio")),
        }
    }
}

/// A new song is current.
#[derive(Clone, Debug)]
pub struct TrackChange {
    /// Brought back from the last session rather than started.
    pub restored: bool,
}

enum Engine {
    Builtin(Builtin),
    Soloist(Soloist),
}

impl Engine {
    fn run(&mut self, command: Command) {
        match self {
            Engine::Builtin(engine) => engine.run(command),
            Engine::Soloist(engine) => engine.run(command),
        }
    }
}

/// Starts Soloist when the config asks for it, else (or if it cannot start, unless only
/// Soloist will do) the built-in player. Slow: run it off the interface thread.
fn start_engine(
    session: &SessionService,
    config: &Config,
    events: Sender<EngineEvent>,
    notify: Notify,
) -> (Option<Engine>, Option<String>) {
    let mut error = None;
    if config.uses_soloist() {
        match soloist::wanted(config) {
            Some((exe, key)) => {
                match Soloist::start(exe, key, config, events.clone(), notify.clone()) {
                    Ok(engine) => return (Some(Engine::Soloist(engine)), None),
                    Err(err) => error = Some(err),
                }
            }
            None => {
                error = Some("Soloist needs its API key. Add it in Settings → Playback.".into())
            }
        }
    }
    if config.engine == crate::data::config::Engine::Soloist {
        return (None, error);
    }
    match Builtin::start(session.clone(), config, events, notify) {
        Ok(engine) => (Some(Engine::Builtin(engine)), None),
        Err(err) => (
            None,
            Some(match error {
                Some(first) => format!("{first} The built-in player failed too: {err}"),
                None => err,
            }),
        ),
    }
}

/// Stops an engine on a thread of its own: Soloist's process is waited for.
fn retire(engine: Engine) {
    // Should the thread not start, the engine stops here, as the closure is dropped.
    let spawned = std::thread::Builder::new()
        .name("player-stop".into())
        .spawn(move || drop(engine));
    if let Err(err) = spawned {
        log::warn!("stopped the player on the interface thread: {err}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Builtin,
    Soloist,
}

/// What Soloist last said, for the player bar and Settings.
#[derive(Clone, Debug, Default)]
pub struct SoloistState {
    pub note: Option<Note>,
    pub quality: Option<String>,
    pub expires: Option<String>,
}

/// Something was changed here a moment ago. The player says every change back, late: taken as
/// it comes, that would pull a slider from under the hand that still moves it, or a song back
/// to where it was before the last of a few quick jumps. What disagrees waits until the hand
/// has rested, and stands if nothing newer comes.
struct Steered<T> {
    at: Option<Instant>,
    said: Option<T>,
}

impl<T> Default for Steered<T> {
    fn default() -> Self {
        Self { at: None, said: None }
    }
}

impl<T> Steered<T> {
    const REST: Duration = Duration::from_millis(900);

    fn touch(&mut self) {
        self.at = Some(Instant::now());
        self.said = None;
    }

    fn fresh(&self) -> bool {
        self.at.is_some_and(|at| at.elapsed() < Self::REST)
    }

    /// When what was said has to be taken after all.
    fn due(&self) -> Option<Instant> {
        self.said.as_ref()?;
        self.at.map(|at| at + Self::REST)
    }

    fn settle(&mut self) -> Option<T> {
        if self.fresh() {
            return None;
        }
        self.said.take()
    }
}

/// Where the song was at that moment, and whether it played.
type Report = (Duration, Instant, bool);

enum Media {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Seek(Duration),
}

pub struct Player {
    engine: Option<Engine>,
    /// Counts the engines asked for, so one that starts after another was asked for is
    /// dropped.
    generation: u64,
    starting: bool,
    /// Play on once the engine has started, as a song played before the switch.
    resume_after_start: bool,
    /// Commands given while the engine starts.
    waiting: Vec<Command>,
    pub kind: Option<EngineKind>,
    pub engine_error: Option<String>,
    events: Receiver<EngineEvent>,
    media_tx: Sender<Media>,
    media_rx: Receiver<Media>,
    media: Option<souvlaki::MediaControls>,
    media_pushed: (Option<TrackId>, Option<bool>),

    /// The list that is playing and where in it.
    pub queue: Vec<Arc<Track>>,
    pub index: usize,
    pub origin: Origin,
    /// Songs added with "Add to queue", played after the current one.
    pub added: Vec<Arc<Track>>,

    now_id: Option<ItemId>,
    now: Option<Arc<Track>>,
    pub loading: bool,
    playing: bool,
    anchor: (Duration, Instant),
    steered: Steered<Report>,
    /// The song from last time, shown paused until played, or one that would not start.
    restored: Option<Duration>,
    /// Where the song last started was to begin.
    began: Duration,
    /// When the song before was asked for, until the engine says which that is.
    back: Option<Instant>,

    pub volume: f64,
    turned: Steered<f64>,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub soloist: SoloistState,

    change: Option<TrackChange>,
    messages: Vec<(String, bool)>,
    scrobbled: bool,
    lastfm: Option<(String, String, String)>,
}

impl Player {
    pub fn new(config: &Config) -> Self {
        let (_, events) = crossbeam_channel::unbounded();
        let (media_tx, media_rx) = crossbeam_channel::unbounded();
        let (shuffle, repeat) = match config.queue_behavior {
            QueueBehavior::Sequential => (false, Repeat::Off),
            QueueBehavior::Random => (true, Repeat::Off),
            QueueBehavior::LoopTrack => (false, Repeat::One),
            QueueBehavior::LoopAll => (false, Repeat::All),
        };
        Self {
            engine: None,
            generation: 0,
            starting: false,
            resume_after_start: false,
            waiting: Vec::new(),
            kind: None,
            engine_error: None,
            events,
            media_tx,
            media_rx,
            media: None,
            media_pushed: (None, None),
            queue: Vec::new(),
            index: 0,
            origin: Origin::None,
            added: Vec::new(),
            now_id: None,
            now: None,
            loading: false,
            playing: false,
            anchor: (Duration::ZERO, Instant::now()),
            steered: Steered::default(),
            restored: None,
            began: Duration::ZERO,
            back: None,
            volume: config.volume.clamp(0.0, 1.0),
            turned: Steered::default(),
            shuffle,
            repeat,
            soloist: SoloistState::default(),
            change: None,
            messages: Vec::new(),
            scrobbled: false,
            lastfm: None,
        }
    }

    /// Starts the engine the config asks for, and the media keys. The engine starts off the
    /// interface thread: opening the sound device can take seconds on Windows, and stopping
    /// Soloist waits for its process. What is asked of it meanwhile waits for it.
    pub fn attach(
        &mut self,
        session: &SessionService,
        config: &Config,
        jobs: &Jobs,
        window: &Window,
    ) {
        if let Some(old) = self.engine.take() {
            retire(old);
        }
        self.kind = None;
        self.engine_error = None;
        self.soloist = SoloistState::default();
        self.generation += 1;
        self.starting = true;
        let generation = self.generation;
        let ctx = jobs.ctx().clone();
        let notify: Notify = Arc::new(move || ctx.request_repaint());
        let session = session.clone();
        let config_now = config.clone();
        // Each engine talks on a channel of its own, so one stopping can't be taken for
        // the one that follows.
        let (events, events_rx) = crossbeam_channel::unbounded();
        self.events = events_rx;
        jobs.spawn_thread("player-start", move || {
            let started = start_engine(&session, &config_now, events, notify);
            Box::new(move |app: &mut App| app.player.started(generation, started, &app.config))
        });
        self.configure_lastfm(config);
        if config.media_keys && self.media.is_none() {
            self.media = media_controls(window, self.media_tx.clone(), jobs.ctx().clone());
        } else if !config.media_keys {
            self.media = None;
        }
    }

    /// The engine that `attach` started, unless another was asked for since.
    fn started(
        &mut self,
        generation: u64,
        (engine, error): (Option<Engine>, Option<String>),
        config: &Config,
    ) {
        if generation != self.generation {
            if let Some(engine) = engine {
                retire(engine);
            }
            return;
        }
        self.starting = false;
        self.kind = engine.as_ref().map(|engine| match engine {
            Engine::Builtin(_) => EngineKind::Builtin,
            Engine::Soloist(_) => EngineKind::Soloist,
        });
        if self.kind == Some(EngineKind::Soloist) && self.soloist.note.is_none() {
            self.soloist.note = Some(Note::Starting);
        }
        self.engine_error = error;
        if let Some(err) = &self.engine_error {
            self.messages.push((err.clone(), true));
        }
        self.engine = engine;
        let waiting = std::mem::take(&mut self.waiting);
        if let Some(engine) = &mut self.engine {
            engine.run(Command::Volume(self.volume));
            engine.run(Command::Shuffle(self.shuffle));
            engine.run(Command::Repeat(self.repeat));
            for command in waiting {
                engine.run(command);
            }
        }
        // A switch of player while a song played: carry on where it was.
        if std::mem::take(&mut self.resume_after_start) && self.engine.is_some() {
            self.resume(config);
        }
    }

    /// Whether an engine is on its way.
    pub fn is_starting(&self) -> bool {
        self.starting
    }

    /// Restarts the engine, after the engine or its key changed in Settings.
    pub fn reattach(
        &mut self,
        session: &SessionService,
        config: &Config,
        jobs: &Jobs,
        window: &Window,
    ) {
        let position = self.position();
        let was_playing = self.playing;
        self.playing = false;
        self.attach(session, config, jobs, window);
        // Pick the song back up where it was, playing on if it played.
        if self.now.is_some() {
            self.restored = Some(position);
            self.anchor = (position, Instant::now());
            self.resume_after_start = was_playing;
        }
    }

    /// Passes changed quality and normalization to the engine.
    pub fn configure(&mut self, config: &Config) {
        match &mut self.engine {
            Some(Engine::Builtin(engine)) => engine.configure(config),
            Some(Engine::Soloist(engine)) => engine.configure(config),
            None => {}
        }
        self.configure_lastfm(config);
    }

    pub fn configure_lastfm(&mut self, config: &Config) {
        self.lastfm = match (
            config.lastfm_enable,
            &config.lastfm_api_key,
            &config.lastfm_api_secret,
            &config.lastfm_session_key,
        ) {
            (true, Some(key), Some(secret), Some(session)) => {
                Some((key.clone(), secret.clone(), session.clone()))
            }
            _ => None,
        };
    }

    pub fn restart_soloist(&mut self) {
        if let Some(Engine::Soloist(engine)) = &self.engine {
            engine.restart();
        }
    }

    /// Has Soloist empty its cache, restarting it. False when Soloist isn't running, so the
    /// cache can be emptied right away.
    pub fn clear_soloist_cache(&mut self) -> bool {
        match &self.engine {
            Some(Engine::Soloist(engine)) => {
                engine.clear_cache();
                true
            }
            _ => false,
        }
    }

    /// Shows the song from last time, paused where it was left.
    pub fn restore(&mut self, config: &Config, jobs: &Jobs) {
        if !config.resume_on_start || self.now.is_some() {
            return;
        }
        let Some(id) = config.last_track else {
            return;
        };
        let position = config.last_position;
        jobs.spawn(move || {
            let track = WebApi::global().get_track(&id.0.to_base62());
            Box::new(move |app: &mut App| {
                if let Ok(track) = track {
                    let player = &mut app.player;
                    if player.now.is_none() && player.now_id.is_none() {
                        player.now_id = Some(track.id.0);
                        player.queue = vec![track.clone()];
                        player.index = 0;
                        player.restored = Some(position.min(track.duration));
                        player.anchor = (position.min(track.duration), Instant::now());
                        player.now = Some(track.clone());
                        player.change = Some(TrackChange { restored: true });
                    }
                }
            })
        });
    }

    /// Stops the engine without waiting for it, as when signing out.
    pub fn shutdown(&mut self) {
        if let Some(old) = self.engine.take() {
            retire(old);
        }
        self.forget_engine();
    }

    /// Stops the engine and waits until it has, as Psst closes: Soloist must not outlive it.
    pub fn stop_now(&mut self) {
        self.engine = None;
        self.forget_engine();
    }

    fn forget_engine(&mut self) {
        self.generation += 1;
        self.starting = false;
        self.resume_after_start = false;
        self.waiting.clear();
        self.kind = None;
        self.media = None;
        self.playing = false;
    }

    pub fn has_engine(&self) -> bool {
        self.engine.is_some()
    }

    fn run(&mut self, command: Command) {
        match &mut self.engine {
            Some(engine) => engine.run(command),
            None if self.starting => self.waiting.push(command),
            None => {
                let message = self
                    .engine_error
                    .clone()
                    .unwrap_or_else(|| "Nothing can play right now.".into());
                self.messages.push((message, true));
            }
        }
    }

    /// Takes in what the engine and the media keys sent. True when anything changed.
    pub fn pump(&mut self, jobs: &Jobs, config: &Config) -> bool {
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            self.apply(event, jobs);
            changed = true;
        }
        changed |= self.settle();
        while let Ok(media) = self.media_rx.try_recv() {
            match media {
                Media::Play => self.resume(config),
                Media::Pause => self.pause(),
                Media::Toggle => self.toggle(config),
                Media::Next => self.next(),
                Media::Previous => self.previous(),
                Media::Seek(at) => self.seek(at),
            }
            changed = true;
        }
        self.scrobble(jobs);
        self.push_media();
        changed
    }

    fn apply(&mut self, event: EngineEvent, jobs: &Jobs) {
        match event {
            EngineEvent::Loading(id) => {
                self.loading = true;
                self.set_now(id, jobs);
            }
            EngineEvent::Track(id) => {
                self.loading = false;
                self.set_now(id, jobs);
            }
            EngineEvent::State {
                position,
                at,
                playing,
            } => self.hear((position, at, playing)),
            EngineEvent::Stopped => {
                self.playing = false;
                self.loading = false;
                self.anchor = (Duration::ZERO, Instant::now());
            }
            EngineEvent::NotStarted => self.not_started(),
            EngineEvent::Failed {
                item,
                message,
                unplayable,
            } => {
                self.loading = false;
                if unplayable {
                    let name = item.and_then(|id| {
                        self.queue
                            .iter()
                            .chain(self.added.iter())
                            .find(|t| t.id.0 == id)
                            .map(|t| t.name.clone())
                    });
                    let text = match name {
                        Some(name) => format!("Skipped “{name}”: {message}"),
                        None => format!("Skipped a song that can't play: {message}"),
                    };
                    self.messages.push((text, true));
                } else {
                    self.messages.push((message, true));
                }
            }
            EngineEvent::Volume(volume) => self.hear_volume(volume.clamp(0.0, 1.0)),
            EngineEvent::Options { shuffle, repeat } => {
                if let Some(shuffle) = shuffle {
                    self.shuffle = shuffle;
                }
                if let Some(repeat) = repeat {
                    self.repeat = repeat;
                }
            }
            EngineEvent::Soloist(note) => self.soloist_note(note),
        }
    }

    /// What was to play does not: no clock runs for it, and playing tries again from there.
    fn not_started(&mut self) {
        if !self.playing {
            return;
        }
        let at = if self.loading { self.began } else { self.position() };
        self.playing = false;
        self.loading = false;
        self.anchor = (at, Instant::now());
        self.steered = Steered::default();
        self.restored = (!self.queue.is_empty()).then_some(at);
    }

    fn hear(&mut self, report: Report) {
        let (position, at, playing) = report;
        let off = position.abs_diff(self.position_at(at));
        let agrees = playing == self.playing && off < Duration::from_millis(1500);
        if self.steered.fresh() && !agrees {
            self.steered.said = Some(report);
            return;
        }
        self.steered.said = None;
        self.follow(report);
    }

    fn follow(&mut self, (position, at, playing): Report) {
        self.anchor = (position, at);
        self.playing = playing;
        if playing {
            self.loading = false;
            self.restored = None;
        }
    }

    fn hear_volume(&mut self, volume: f64) {
        if self.turned.fresh() {
            // It counts in hundredths.
            let agrees = (volume - self.volume).abs() < 0.011;
            self.turned.said = (!agrees).then_some(volume);
        } else {
            self.volume = volume;
        }
    }

    /// Takes in what had to wait. True when anything did.
    fn settle(&mut self) -> bool {
        let report = self.steered.settle();
        let volume = self.turned.settle();
        let changed = report.is_some() || volume.is_some();
        if let Some(report) = report {
            self.follow(report);
        }
        if let Some(volume) = volume {
            self.volume = volume;
        }
        changed
    }

    /// When something that waits has to be taken in.
    pub fn due(&self) -> Option<Instant> {
        self.steered.due().into_iter().chain(self.turned.due()).min()
    }

    fn soloist_note(&mut self, note: Note) {
        // Nothing plays until someone has signed Soloist in. What was asked for waits there.
        if matches!(note, Note::NeedsPairing | Note::LoginFailed) {
            self.not_started();
        }
        match &note {
            Note::Quality(quality) => {
                self.soloist.quality = quality.label();
                return;
            }
            Note::ExpiresIn(days, _) => {
                self.soloist.expires = Some(format!("{days} days"));
                if *days <= 7 {
                    self.messages.push((
                        format!(
                            "Your Soloist build expires in {days} days. Download a fresh one in Settings → Playback."
                        ),
                        true,
                    ));
                }
                return;
            }
            Note::NeedsPairing => self.messages.push((
                "Open Spotify on your phone or computer, tap the devices icon and pick “Psst” once."
                    .into(),
                false,
            )),
            Note::LoginFailed => self.messages.push((
                "Spotify refused to sign Soloist in. In Settings → Playback, use a key from the \
                 Soloist API key page, made by the Premium account you play with."
                    .into(),
                true,
            )),
            Note::Expired => self.messages.push((
                "This Soloist build expired. Download the latest one in Settings → Playback."
                    .into(),
                true,
            )),
            Note::AnotherSession => self.messages.push((
                "Another Soloist is already running with this key.".into(),
                true,
            )),
            Note::Exited(why) => self
                .messages
                .push((format!("Soloist stopped: {why}"), true)),
            Note::Starting | Note::Ready | Note::Restarting(_) => {}
        }
        self.soloist.note = Some(note);
    }

    /// The engine moved to `id`: find its track here, or ask Spotify for it.
    fn set_now(&mut self, id: ItemId, jobs: &Jobs) {
        if self.now_id == Some(id) && self.now.is_some() {
            return;
        }
        self.now_id = Some(id);
        self.restored = None;
        self.scrobbled = false;
        // What was done in the last song says nothing about where this one is.
        self.steered.at = None;
        if let Some(track) = self.move_to(id) {
            self.became_current(track);
            return;
        }
        self.now = None;
        jobs.spawn(move || {
            let track = WebApi::global().get_track(&id.to_base62());
            Box::new(move |app: &mut App| {
                if let Ok(track) = track {
                    if app.player.now_id == Some(id) {
                        app.player.became_current(track);
                    }
                }
            })
        });
    }

    /// Goes along to `id`, among the songs added and those of the list; `None` when it is in
    /// neither. Songs added play before the list goes on, whichever of them it holds as well.
    fn move_to(&mut self, id: ItemId) -> Option<Arc<Track>> {
        let back = self.back.take();
        let back = back.is_some_and(|at| at.elapsed() < Duration::from_secs(5));
        if !back {
            if let Some(i) = self.added.iter().position(|t| t.id.0 == id) {
                // The ones before it were skipped.
                return self.added.drain(..=i).next_back();
            }
        }
        // The nearest the way it went, for a list with a song in it twice.
        let n = self.queue.len();
        let steps = (1..=n).map(|k| (self.index + if back { n - k } else { k }) % n);
        let index = { steps }.find(|&i| self.queue[i].id.0 == id)?;
        if !back && index == self.index + 1 && !self.shuffle {
            // The list went on, so none of those added is still to come.
            self.added.clear();
        }
        self.index = index;
        Some(self.queue[index].clone())
    }

    fn became_current(&mut self, track: Arc<Track>) {
        self.now = Some(track);
        self.change = Some(TrackChange { restored: false });
        self.now_playing_lastfm();
    }

    pub fn take_track_change(&mut self) -> Option<TrackChange> {
        self.change.take()
    }

    pub fn take_messages(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.messages)
    }

    pub fn now_track(&self) -> Option<Arc<Track>> {
        self.now.clone()
    }

    pub fn now(&self) -> Option<&Arc<Track>> {
        self.now.as_ref()
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn is_current(&self, id: &TrackId) -> bool {
        self.now_id == Some(id.0)
    }

    pub fn duration(&self) -> Duration {
        self.now.as_ref().map_or(Duration::ZERO, |t| t.duration)
    }

    /// Where the song is now, between engine reports.
    pub fn position(&self) -> Duration {
        self.position_at(Instant::now())
    }

    fn position_at(&self, then: Instant) -> Duration {
        let (at, since) = self.anchor;
        let position = if self.playing {
            at + then.saturating_duration_since(since)
        } else {
            at
        };
        let duration = self.duration();
        if duration > Duration::ZERO {
            position.min(duration)
        } else {
            position
        }
    }

    /// Where the song is, with the instant that reading belongs to (for the lyrics clock).
    pub fn anchor(&self) -> (Duration, Instant) {
        self.anchor
    }

    // Control.

    /// Plays `tracks` from `index`.
    pub fn play(&mut self, tracks: Vec<Arc<Track>>, index: usize, origin: Origin, config: &Config) {
        self.play_from(tracks, index, origin, Duration::ZERO, config);
    }

    fn play_from(
        &mut self,
        tracks: Vec<Arc<Track>>,
        index: usize,
        origin: Origin,
        start: Duration,
        _config: &Config,
    ) {
        // Local files and songs Spotify can't play here would only fail.
        let playable: Vec<Arc<Track>> = tracks
            .iter()
            .filter(|t| !t.is_local && !t.is_unavailable())
            .cloned()
            .collect();
        let wanted = tracks.get(index).map(|t| t.id);
        let position = wanted
            .and_then(|id| playable.iter().position(|t| t.id == id))
            .unwrap_or(0);
        if playable.is_empty() {
            self.messages
                .push(("None of these songs can play here.".into(), true));
            return;
        }
        let items = playable.iter().map(|t| t.id.0).collect();
        let normalize_album = matches!(origin, Origin::Album(_));
        let context = origin.context();
        self.queue = playable;
        self.index = position;
        self.origin = origin;
        let track = self.queue[position].clone();
        self.now_id = Some(track.id.0);
        self.restored = None;
        self.scrobbled = false;
        self.loading = true;
        self.playing = true;
        self.began = start;
        self.anchor = (start, Instant::now());
        self.steered.touch();
        self.became_current(track);
        self.run(Command::Load {
            items,
            position,
            context,
            start,
            paused: false,
            normalize_album,
        });
    }

    /// Plays a Spotify playlist or album that has no list of songs to hand, such as the DJ:
    /// Soloist asks Spotify to run it, and each song shows up as Spotify plays it.
    pub fn play_context(&mut self, origin: Origin) {
        let Some(context) = origin.context() else {
            return;
        };
        if !matches!(self.engine, Some(Engine::Soloist(_))) && !self.starting {
            self.messages.push((
                "Only Soloist can play this. Turn it on in Settings → Playback.".into(),
                true,
            ));
            return;
        }
        self.queue = Vec::new();
        self.index = 0;
        self.origin = origin;
        self.now = None;
        self.now_id = None;
        self.restored = None;
        self.scrobbled = false;
        self.loading = true;
        self.playing = true;
        self.began = Duration::ZERO;
        self.anchor = (Duration::ZERO, Instant::now());
        self.run(Command::Load {
            items: Vec::new(),
            position: 0,
            context: Some(context),
            start: Duration::ZERO,
            paused: false,
            normalize_album: false,
        });
    }

    /// Shows `queue[index]` as playing from `at`, with no engine behind it.
    #[cfg(feature = "demo")]
    pub fn demo(&mut self, queue: Vec<Arc<Track>>, index: usize, at: Duration, playing: bool) {
        let track = queue[index].clone();
        self.queue = queue;
        self.index = index;
        self.now_id = Some(track.id.0);
        self.playing = playing;
        self.loading = false;
        self.anchor = (at, Instant::now());
        self.became_current(track);
    }

    pub fn toggle(&mut self, config: &Config) {
        if self.playing {
            self.pause();
        } else {
            self.resume(config);
        }
    }

    pub fn resume(&mut self, config: &Config) {
        if let Some(start) = self.restored.take() {
            // Nothing is loaded yet: start last time's song where it was left.
            let queue = std::mem::take(&mut self.queue);
            let index = self.index;
            let origin = std::mem::take(&mut self.origin);
            if !queue.is_empty() {
                self.play_from(queue, index, origin, start, config);
            }
            return;
        }
        if self.now.is_none() {
            return;
        }
        self.anchor = (self.position(), Instant::now());
        self.playing = true;
        self.steered.touch();
        self.run(Command::Resume);
    }

    pub fn pause(&mut self) {
        if self.restored.is_some() {
            return;
        }
        self.anchor = (self.position(), Instant::now());
        self.playing = false;
        self.steered.touch();
        self.run(Command::Pause);
    }

    pub fn next(&mut self) {
        if self.now.is_none() || self.restored.is_some() {
            return;
        }
        self.loading = true;
        self.run(Command::Next);
    }

    pub fn previous(&mut self) {
        if self.now.is_none() || self.restored.is_some() {
            return;
        }
        if self.position() > Duration::from_secs(3) {
            self.seek(Duration::ZERO);
        } else {
            self.loading = true;
            self.back = Some(Instant::now());
            self.run(Command::Previous);
        }
    }

    pub fn seek(&mut self, position: Duration) {
        if self.now.is_none() {
            return;
        }
        // Never past the end: Spotify takes a seek beyond the song as a skip to the next one.
        let duration = self.duration();
        let position = if duration > Duration::from_secs(3) {
            position.min(duration - Duration::from_millis(1500))
        } else {
            position.min(duration)
        };
        self.anchor = (position, Instant::now());
        if let Some(restored) = &mut self.restored {
            *restored = position;
            return;
        }
        self.steered.touch();
        self.run(Command::Seek(position));
    }

    pub fn seek_by(&mut self, secs: f64) {
        let now = self.position().as_secs_f64();
        let to = (now + secs).max(0.0);
        self.seek(Duration::from_secs_f64(to));
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 1.0);
        self.turned.touch();
        if let Some(engine) = &mut self.engine {
            engine.run(Command::Volume(self.volume));
        }
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        self.shuffle = shuffle;
        if let Some(engine) = &mut self.engine {
            engine.run(Command::Shuffle(shuffle));
        }
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        if let Some(engine) = &mut self.engine {
            engine.run(Command::Repeat(self.repeat));
        }
    }

    pub fn add_to_queue(&mut self, tracks: Vec<Arc<Track>>) {
        for track in tracks {
            if track.is_local || track.is_unavailable() {
                continue;
            }
            self.run(Command::AddToQueue(track.id.0));
            self.added.push(track);
        }
    }

    /// Plays the `i`th song of the current list.
    pub fn jump_to(&mut self, i: usize, config: &Config) {
        if i < self.queue.len() {
            let queue = self.queue.clone();
            let origin = self.origin.clone();
            self.play(queue, i, origin, config);
        }
    }

    /// Plays the `i`th of the songs added. They come before the rest of the list, in order, so
    /// it takes a skip for each on the way, and the list goes on after them.
    pub fn jump_to_added(&mut self, i: usize, config: &Config) {
        if self.now.is_none() || self.restored.is_some() {
            // Nothing plays that they could come after.
            let added = std::mem::take(&mut self.added);
            if !added.is_empty() {
                self.play(added, i, Origin::None, config);
            }
            return;
        }
        for _ in 0..(i + 1).min(self.added.len()) {
            self.next();
        }
    }

    /// Plays the current song from its start.
    pub fn start_over(&mut self, config: &Config) {
        self.seek(Duration::ZERO);
        if !self.playing {
            self.resume(config);
        }
    }

    /// Writes what to bring back next time into the config.
    pub fn remember(&self, config: &mut Config) {
        config.last_track = self.now.as_ref().map(|t| t.id);
        config.last_position = self.position();
        config.volume = self.volume;
        config.queue_behavior = match (self.shuffle, self.repeat) {
            (_, Repeat::One) => QueueBehavior::LoopTrack,
            (_, Repeat::All) => QueueBehavior::LoopAll,
            (true, Repeat::Off) => QueueBehavior::Random,
            (false, Repeat::Off) => QueueBehavior::Sequential,
        };
    }

    // Last.fm.

    fn now_playing_lastfm(&mut self) {
        let (Some((key, secret, session)), Some(track)) = (self.lastfm.clone(), self.now.clone())
        else {
            return;
        };
        std::thread::spawn(move || {
            if let Ok(scrobbler) =
                LastFmClient::create_scrobbler(Some(&key), Some(&secret), Some(&session))
            {
                let artist = track.artist_name();
                let album = track.album_name();
                if let Err(err) =
                    LastFmClient::now_playing_song(&scrobbler, &artist, &track.name, Some(&album))
                {
                    log::warn!("Last.fm now playing failed: {err}");
                }
            }
        });
    }

    fn scrobble(&mut self, jobs: &Jobs) {
        if self.scrobbled || !self.playing {
            return;
        }
        let (Some((key, secret, session)), Some(track)) = (self.lastfm.clone(), self.now.clone())
        else {
            return;
        };
        // Last.fm's rule: half the song, or four minutes.
        let due = (track.duration / 2).min(Duration::from_secs(240));
        if track.duration < Duration::from_secs(30) || self.position() < due {
            return;
        }
        self.scrobbled = true;
        jobs.spawn(move || {
            let result = LastFmClient::create_scrobbler(Some(&key), Some(&secret), Some(&session))
                .and_then(|scrobbler| {
                    LastFmClient::scrobble_song(
                        &scrobbler,
                        &track.artist_name(),
                        &track.name,
                        Some(&track.album_name()),
                    )
                });
            Box::new(move |_: &mut App| {
                if let Err(err) = result {
                    log::warn!("scrobble failed: {err}");
                }
            })
        });
    }

    // Media keys and the system's now-playing panel.

    fn push_media(&mut self) {
        let position = self.position();
        let Some(media) = &mut self.media else {
            return;
        };
        let id = self.now.as_ref().map(|t| t.id);
        if self.media_pushed.0 != id {
            self.media_pushed.0 = id;
            if let Some(track) = &self.now {
                let artist = track.artist_names();
                let album = track.album_name();
                let cover = track
                    .album
                    .as_ref()
                    .and_then(|a| a.image(512.0, 512.0))
                    .map(|i| i.url.to_string());
                let _ = media.set_metadata(souvlaki::MediaMetadata {
                    title: Some(&track.name),
                    album: Some(&album),
                    artist: Some(&artist),
                    cover_url: cover.as_deref(),
                    duration: Some(track.duration),
                });
            }
        }
        let state = self.now.as_ref().map(|_| self.playing);
        if self.media_pushed.1 != state {
            self.media_pushed.1 = state;
            let progress = Some(souvlaki::MediaPosition(position));
            let playback = match state {
                None => souvlaki::MediaPlayback::Stopped,
                Some(true) => souvlaki::MediaPlayback::Playing { progress },
                Some(false) => souvlaki::MediaPlayback::Paused { progress },
            };
            let _ = media.set_playback(playback);
        }
    }
}

fn media_controls(
    window: &Window,
    sender: Sender<Media>,
    ctx: egui::Context,
) -> Option<souvlaki::MediaControls> {
    #[cfg(target_os = "windows")]
    let hwnd = {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
            _ => None,
        }
    };
    #[cfg(not(target_os = "windows"))]
    let hwnd = {
        let _ = window;
        None
    };
    let dbus_name = format!("com.psst.karaoke.p{}", std::process::id());
    let mut controls = match souvlaki::MediaControls::new(souvlaki::PlatformConfig {
        display_name: "Psst",
        dbus_name: &dbus_name,
        hwnd,
    }) {
        Ok(controls) => controls,
        Err(err) => {
            log::info!("media keys unavailable: {err:?}");
            return None;
        }
    };
    let attached = controls.attach(move |event| {
        use souvlaki::MediaControlEvent as E;
        let media = match event {
            E::Play => Media::Play,
            E::Pause => Media::Pause,
            E::Toggle => Media::Toggle,
            E::Next => Media::Next,
            E::Previous => Media::Previous,
            E::SetPosition(souvlaki::MediaPosition(at)) => Media::Seek(at),
            _ => return,
        };
        let _ = sender.send(media);
        ctx.request_repaint();
    });
    match attached {
        Ok(()) => Some(controls),
        Err(err) => {
            log::info!("media keys unavailable: {err:?}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(secs: u64) -> Player {
        let mut player = Player::new(&Config::default());
        let song = serde_json::json!({
            "id": "4uLU6hMCjMI75M1A2tKUQC", "name": "A song", "album": null, "artists": [],
            "duration_ms": 200_000, "track_number": 1, "explicit": false, "is_local": false,
            "is_playable": true,
        });
        player.now = Some(Arc::new(serde_json::from_value(song).unwrap()));
        player.playing = true;
        player.anchor = (Duration::from_secs(secs), Instant::now());
        player
    }

    fn jobs() -> Jobs {
        Jobs::new(egui::Context::default()).0
    }

    /// Spotify refuses the song: no clock runs for it, and the next click asks for it again.
    #[test]
    fn a_refused_start_is_not_playing() {
        let mut player = listening(&[1, 2, 3]);
        let queue = player.queue.clone();
        let from = Duration::from_secs(42);
        player.play_from(queue, 1, Origin::None, from, &Config::default());
        assert!(player.is_playing());
        // It took a while to say no.
        player.anchor.1 -= Duration::from_secs(4);
        assert!(player.position() > from);
        player.apply(EngineEvent::NotStarted, &jobs());
        assert!(!player.is_playing() && !player.loading);
        assert_eq!(player.position(), from);
        assert_eq!((player.index, player.queue.len()), (1, 3));
        player.resume(&Config::default());
        assert!(player.is_playing() && player.loading, "it is asked for again");
        assert_eq!(player.anchor.0, from);
        // A song that plays goes on when no one is asked to sign in.
        player.follow((from, Instant::now(), true));
        player.apply(EngineEvent::Soloist(Note::Ready), &jobs());
        assert!(player.is_playing());
    }

    /// As if the hand had rested for a second.
    fn rest(player: &mut Player) {
        let second = Duration::from_secs(1);
        for at in [&mut player.steered.at, &mut player.turned.at].into_iter().flatten() {
            *at -= second;
        }
    }

    /// A list of songs named by their ids, with the first one playing.
    fn listening(ids: &[u8]) -> Player {
        let mut player = playing(0);
        player.queue = ids.iter().map(|&n| song(n)).collect();
        player
    }

    fn song(n: u8) -> Arc<Track> {
        let mut track = Track::clone(playing(0).now().unwrap());
        track.id = TrackId(id(n));
        Arc::new(track)
    }

    fn id(n: u8) -> ItemId {
        let id_type = psst_core::item_id::ItemIdType::Track;
        ItemId { id: n.into(), id_type }
    }

    #[test]
    fn songs_added_play_before_the_list_goes_on() {
        let mut player = listening(&[1, 2, 3, 4]);
        // One that is in the list as well, and two that are not.
        player.added = vec![song(3), song(8), song(9)];
        assert!(player.move_to(id(3)).is_some());
        assert_eq!((player.index, player.added.len()), (0, 2), "the list waits");
        // Past one of them.
        assert!(player.move_to(id(9)).is_some());
        assert_eq!((player.index, player.added.len()), (0, 0));
        assert!(player.move_to(id(2)).is_some());
        assert_eq!(player.index, 1);
        assert!(player.move_to(id(77)).is_none(), "not one of ours");
        assert_eq!(player.index, 1);
    }

    #[test]
    fn the_list_going_on_says_nothing_added_is_left() {
        let mut player = listening(&[1, 2, 3]);
        // One that Spotify never took.
        player.added = vec![song(9)];
        player.move_to(id(2));
        assert!(player.added.is_empty());
    }

    #[test]
    fn going_back_leaves_what_was_added() {
        let mut player = listening(&[1, 2, 3]);
        player.index = 2;
        player.added = vec![song(2), song(9)];
        player.back = Some(Instant::now());
        player.move_to(id(2));
        assert_eq!((player.index, player.added.len()), (1, 2));
    }

    #[test]
    fn a_song_twice_in_a_list_is_the_nearest_one() {
        let mut player = listening(&[1, 5, 2, 5, 3, 5]);
        player.index = 2;
        player.move_to(id(5));
        assert_eq!(player.index, 3);
        player.index = 4;
        player.move_to(id(5));
        assert_eq!(player.index, 5);
        player.index = 2;
        player.back = Some(Instant::now());
        player.move_to(id(5));
        assert_eq!(player.index, 1);
    }

    #[test]
    fn the_volume_stays_under_the_hand() {
        let mut player = playing(0);
        player.set_volume(0.4);
        player.set_volume(0.8);
        player.hear_volume(0.4);
        assert_eq!(player.volume, 0.8, "the answer to the change before");
        assert!(player.due().is_some());
        player.hear_volume(0.8);
        assert_eq!(player.due(), None, "and the one to the last");
        rest(&mut player);
        assert!(!player.settle());
        assert_eq!(player.volume, 0.8);
        // Turned on another device.
        player.hear_volume(0.3);
        assert_eq!(player.volume, 0.3);
    }

    #[test]
    fn a_volume_that_was_not_taken_shows_after_a_moment() {
        let mut player = playing(0);
        player.set_volume(0.8);
        player.hear_volume(0.5);
        assert_eq!(player.volume, 0.8);
        rest(&mut player);
        assert!(player.settle());
        assert_eq!(player.volume, 0.5);
        assert_eq!(player.due(), None);
    }

    #[test]
    fn quick_jumps_add_up() {
        let mut player = playing(30);
        player.seek_by(10.0);
        player.seek_by(10.0);
        // Only now does it say that the first is done.
        player.hear((Duration::from_secs(40), Instant::now(), true));
        player.seek_by(10.0);
        assert_eq!(player.position().as_secs(), 60);
        // The answer to the last is taken at once: it knows best where the song is.
        player.hear((Duration::from_millis(59_700), Instant::now(), true));
        assert_eq!(player.position().as_secs(), 59);
    }

    #[test]
    fn a_pause_holds_against_what_was_said_before_it() {
        let mut player = playing(30);
        player.pause();
        player.hear((Duration::from_secs(30), Instant::now(), true));
        assert!(!player.is_playing());
        player.hear((Duration::from_secs(30), Instant::now(), false));
        assert_eq!(player.due(), None);
        // Played on from a phone a while later.
        rest(&mut player);
        player.hear((Duration::from_secs(30), Instant::now(), true));
        assert!(player.is_playing());
    }
}
