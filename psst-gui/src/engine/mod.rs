//! Playback engines. The built-in one is psst-core's player; Soloist is Spotify's own
//! headless Connect player, for accounts Spotify refuses audio keys to.

pub mod builtin;
pub mod soloist;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use psst_core::item_id::ItemId;

/// Wakes the interface after an engine sent something.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// A new item started (or was loaded paused).
    Track(ItemId),
    /// A Spotify URI started that the engine could not turn into an id (Soloist only).
    Loading(ItemId),
    /// Where playback was at `at`.
    State {
        position: Duration,
        at: Instant,
        playing: bool,
    },
    Stopped,
    /// What was to play does not: the start was refused.
    NotStarted,
    Failed {
        item: Option<ItemId>,
        message: String,
        unplayable: bool,
    },
    Volume(f64),
    Options {
        shuffle: Option<bool>,
        repeat: Option<Repeat>,
    },
    Soloist(soloist::Note),
}

/// What the interface asks an engine to do.
#[derive(Debug, Clone)]
pub enum Command {
    /// Plays `items` from `position`. `context` is the Spotify URI of the album or playlist
    /// they come from, when there is one, so Soloist can let Spotify keep the queue.
    Load {
        items: Vec<ItemId>,
        position: usize,
        context: Option<String>,
        start: Duration,
        paused: bool,
        normalize_album: bool,
    },
    Pause,
    Resume,
    Next,
    Previous,
    Seek(Duration),
    Volume(f64),
    Shuffle(bool),
    Repeat(Repeat),
    AddToQueue(ItemId),
}

pub fn uri(id: ItemId) -> Option<String> {
    use psst_core::item_id::ItemIdType;
    let kind = match id.id_type {
        ItemIdType::Track => "track",
        ItemIdType::Podcast => "episode",
        _ => return None,
    };
    Some(format!("spotify:{kind}:{}", id.to_base62()))
}

pub fn id_from_uri(uri: &str) -> Option<ItemId> {
    use psst_core::item_id::ItemIdType;
    let mut parts = uri.split(':');
    if parts.next()? != "spotify" {
        return None;
    }
    let kind = match parts.next()? {
        "track" => ItemIdType::Track,
        "episode" => ItemIdType::Podcast,
        _ => return None,
    };
    ItemId::from_base62(parts.next()?, kind)
}
