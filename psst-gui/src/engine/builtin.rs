//! psst-core's own player: decodes and plays Vorbis from Spotify's CDN itself.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;

use crossbeam_channel::Sender;
use psst_core::{
    audio::{
        normalize::NormalizationLevel,
        output::{AudioOutput, AudioSink, DefaultAudioOutput},
    },
    cache::Cache,
    cdn::Cdn,
    error::Error,
    item_id::ItemId,
    player::{item::PlaybackItem, queue, PlaybackConfig, Player, PlayerCommand, PlayerEvent},
    session::SessionService,
};

use super::{Command, EngineEvent, Notify, Repeat};
use crate::data::Config;

pub struct Builtin {
    sender: Sender<PlayerEvent>,
    /// Set as the engine is dropped: its thread then stops the player, closes the sound
    /// device and ends, instead of waiting for commands forever.
    retired: Arc<AtomicBool>,
    normalize: bool,
    shuffle: bool,
    repeat: Repeat,
    /// Where to start the next loaded item, and whether to hold it paused.
    pending: Arc<Mutex<Option<(ItemId, Duration, bool)>>>,
}

impl Builtin {
    pub fn start(
        session: SessionService,
        config: &Config,
        events: Sender<EngineEvent>,
        notify: Notify,
    ) -> Result<Self, String> {
        let output = DefaultAudioOutput::open()
            .map_err(|err| format!("cannot open the audio device: {err}"))?;
        let cache_dir = Config::cache_dir().ok_or("no cache folder")?;
        let proxy = config.proxy_url();
        let cdn = Cdn::new(session.clone(), proxy.as_deref())
            .map_err(|err| format!("cannot reach Spotify's CDN: {err}"))?;
        let cache = Cache::new(cache_dir).map_err(|err| format!("cannot open the cache: {err}"))?;
        let player = Player::new(session, cdn, cache, config.playback(), &output);
        let sender = player.sender();
        let pending = Arc::new(Mutex::new(None));
        let control = sender.clone();
        let wanted = pending.clone();
        let retired = Arc::new(AtomicBool::new(false));
        let done = retired.clone();
        thread::Builder::new()
            .name("player-events".into())
            .spawn(move || {
                service(player, control, wanted, events, notify, &done);
                // The player is gone: nothing writes to the device any more.
                output.sink().close();
            })
            .map_err(|err| err.to_string())?;
        let engine = Self {
            sender,
            retired,
            normalize: config.normalize,
            shuffle: false,
            repeat: Repeat::Off,
            pending,
        };
        engine.send(PlayerCommand::SetVolume {
            volume: config.volume,
        });
        Ok(engine)
    }

    fn send(&self, command: PlayerCommand) {
        let _ = self.sender.send(PlayerEvent::Command(command));
    }

    pub fn configure(&mut self, config: &Config) {
        self.normalize = config.normalize;
        self.send(PlayerCommand::Configure {
            config: PlaybackConfig {
                bitrate: config.quality.builtin_bitrate(),
                ..PlaybackConfig::default()
            },
        });
    }

    pub fn run(&mut self, command: Command) {
        match command {
            Command::Load {
                items,
                position,
                start,
                paused,
                normalize_album,
                ..
            } => {
                let level = if !self.normalize {
                    NormalizationLevel::None
                } else if normalize_album {
                    NormalizationLevel::Album
                } else {
                    NormalizationLevel::Track
                };
                let items: Vec<PlaybackItem> = items
                    .into_iter()
                    .map(|item_id| PlaybackItem {
                        item_id,
                        norm_level: level,
                    })
                    .collect();
                if items.is_empty() {
                    return;
                }
                let position = position.min(items.len() - 1);
                *self.pending.lock() = (!start.is_zero() || paused).then_some((
                    items[position].item_id,
                    start,
                    paused,
                ));
                self.send(PlayerCommand::LoadQueue { items, position });
            }
            Command::Pause => self.send(PlayerCommand::Pause),
            Command::Resume => self.send(PlayerCommand::Resume),
            Command::Next => self.send(PlayerCommand::Next),
            Command::Previous => self.send(PlayerCommand::Previous),
            Command::Seek(position) => self.send(PlayerCommand::Seek { position }),
            Command::Volume(volume) => self.send(PlayerCommand::SetVolume { volume }),
            Command::Shuffle(on) => {
                self.shuffle = on;
                self.apply_behavior();
            }
            Command::Repeat(repeat) => {
                self.repeat = repeat;
                self.apply_behavior();
            }
            Command::AddToQueue(item_id) => self.send(PlayerCommand::AddToQueue {
                item: PlaybackItem {
                    item_id,
                    norm_level: if self.normalize {
                        NormalizationLevel::Track
                    } else {
                        NormalizationLevel::None
                    },
                },
            }),
        }
    }

    fn apply_behavior(&self) {
        let behavior = match (self.repeat, self.shuffle) {
            (Repeat::One, _) => queue::QueueBehavior::LoopTrack,
            (Repeat::All, false) => queue::QueueBehavior::LoopAll,
            (_, true) => queue::QueueBehavior::Random,
            (Repeat::Off, false) => queue::QueueBehavior::Sequential,
        };
        self.send(PlayerCommand::SetQueueBehavior { behavior });
    }
}

impl Drop for Builtin {
    fn drop(&mut self) {
        self.retired.store(true, Ordering::Release);
        // Wakes the thread, which stops the player and ends.
        self.send(PlayerCommand::Stop);
    }
}

fn service(
    mut player: Player,
    control: Sender<PlayerEvent>,
    pending: Arc<Mutex<Option<(ItemId, Duration, bool)>>>,
    events: Sender<EngineEvent>,
    notify: Notify,
    retired: &AtomicBool,
) {
    let mut last_position: Option<Instant> = None;
    let send = |event: EngineEvent| {
        let _ = events.send(event);
        notify();
    };
    for event in player.receiver() {
        match &event {
            PlayerEvent::Loading { item } => send(EngineEvent::Loading(item.item_id)),
            PlayerEvent::Playing { path, position } => {
                let start = {
                    let mut pending = pending.lock();
                    match *pending {
                        Some((item, at, paused)) if item == path.item_id => {
                            *pending = None;
                            Some((at, paused))
                        }
                        _ => None,
                    }
                };
                if let Some((at, paused)) = start {
                    if !at.is_zero() {
                        let _ = control
                            .send(PlayerEvent::Command(PlayerCommand::Seek { position: at }));
                    }
                    if paused {
                        let _ = control.send(PlayerEvent::Command(PlayerCommand::Pause));
                    }
                }
                send(EngineEvent::Track(path.item_id));
                send(EngineEvent::State {
                    position: *position,
                    at: Instant::now(),
                    playing: true,
                });
                last_position = Some(Instant::now());
            }
            PlayerEvent::Pausing { position, .. } => send(EngineEvent::State {
                position: *position,
                at: Instant::now(),
                playing: false,
            }),
            PlayerEvent::Resuming { position, .. } => {
                send(EngineEvent::State {
                    position: *position,
                    at: Instant::now(),
                    playing: true,
                });
                last_position = Some(Instant::now());
            }
            PlayerEvent::Position { position, .. } => {
                // The interface carries the position forward itself; a report a second
                // keeps it honest without waking it all the time.
                if last_position.is_none_or(|at| at.elapsed() >= Duration::from_millis(1000)) {
                    last_position = Some(Instant::now());
                    send(EngineEvent::State {
                        position: *position,
                        at: Instant::now(),
                        playing: true,
                    });
                }
            }
            PlayerEvent::Blocked { position, .. } => send(EngineEvent::State {
                position: *position,
                at: Instant::now(),
                playing: false,
            }),
            PlayerEvent::Stopped => send(EngineEvent::Stopped),
            PlayerEvent::Loaded {
                item,
                result: Err(err),
            } => send(EngineEvent::Failed {
                item: Some(item.item_id),
                unplayable: matches!(err, Error::MediaFileNotFound),
                message: describe(err),
            }),
            _ => {}
        }
        player.handle(event);
        if retired.load(Ordering::Acquire) {
            player.handle(PlayerEvent::Command(PlayerCommand::Stop));
            break;
        }
    }
}

fn describe(err: &Error) -> String {
    let text = err.to_string();
    if text.to_ascii_lowercase().contains("audio key") {
        "Spotify refused the audio key for this track. Psst can play through Spotify Soloist \
         instead: add your Soloist key in Settings → Playback."
            .to_string()
    } else {
        text
    }
}

#[allow(dead_code)]
pub fn item(id: ItemId) -> PlaybackItem {
    PlaybackItem {
        item_id: id,
        norm_level: NormalizationLevel::Track,
    }
}
