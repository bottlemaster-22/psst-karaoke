//! Spotify's catalogue as the Web API describes it.

mod album;
mod artist;
pub mod config;
mod id;
mod nav;
mod playback;
mod playlist;
mod search;
mod track;
mod user;
pub mod utils;

use std::sync::Arc;

use im::Vector;

pub use crate::data::{
    album::{Album, AlbumLink, AlbumType, DatePrecision},
    artist::{Artist, ArtistAlbums, ArtistInfo, ArtistLink, ArtistOverview, ArtistStats},
    config::{AudioQuality, Config},
    nav::SpotifyUrl,
    playback::QueueBehavior,
    playlist::{Playlist, PlaylistLink},
    search::{SearchResults, SearchTopic},
    track::{Track, TrackId, TrackLyrics},
    user::{PublicUser, UserProfile},
    utils::{Cached, Image, Page},
};

#[cfg(feature = "demo")]
pub use crate::data::{album::Copyright, track::TrackLines};

/// A shelf of the home page: a titled mix of playlists, artists and albums.
#[derive(Clone)]
pub struct MixedView {
    pub title: Arc<str>,
    pub playlists: Vector<Playlist>,
    pub artists: Vector<Artist>,
    pub albums: Vector<Arc<Album>>,
}
