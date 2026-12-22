//! Everything loaded from Spotify, kept per page so going back is instant.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use super::{jobs::Jobs, App, Route};
use crate::{
    data::{
        Album, Artist, ArtistAlbums, ArtistOverview, MixedView, Playlist, PlaylistLink,
        SearchResults, SearchTopic, Track, TrackId, UserProfile,
    },
    error::Error,
    webapi::WebApi,
};

pub type Tracks = Arc<Vec<Arc<Track>>>;

/// Something that comes from the network.
#[derive(Clone, Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }

    fn error(&self) -> Option<&str> {
        match self {
            Load::Failed(why) => Some(why),
            _ => None,
        }
    }

    /// Worth asking for: never asked, or failed.
    fn wanted(&self) -> bool {
        matches!(self, Load::Idle | Load::Failed(_))
    }

    /// Asked for, perhaps again: what is there stays until the answer comes.
    fn ask(&mut self) {
        if self.ready().is_none() {
            *self = Load::Loading;
        }
    }

    /// Takes the answer. When asking again failed, what is there stays too, and the reason
    /// comes back.
    fn answer(&mut self, result: Result<T, Error>) -> Option<String> {
        match result {
            Ok(value) => *self = Load::Ready(value),
            Err(err) if self.ready().is_some() => return Some(describe(&err)),
            Err(err) => *self = Load::Failed(describe(&err)),
        }
        None
    }
}

/// Puts an answer where it belongs, and says so when asking again failed.
fn settle<T>(
    app: &mut App,
    result: Result<T, Error>,
    place: impl FnOnce(&mut Library) -> &mut Load<T>,
) {
    if let Some(err) = place(&mut app.lib).answer(result) {
        app.toast_error(format!("Couldn't refresh. {err}"));
    }
}

pub fn describe(err: &Error) -> String {
    let text = err.to_string();
    if text.contains("401") || text.to_lowercase().contains("unauthorized") {
        "Spotify didn't accept the login. Try signing in again.".into()
    } else if text.contains("429") {
        "Spotify is rate limiting requests. Give it a minute.".into()
    } else if text.to_lowercase().contains("dns") || text.to_lowercase().contains("connect") {
        "Can't reach Spotify. Check your connection.".into()
    } else {
        text
    }
}

/// Songs past a search's first page, asked for a page at a time.
#[derive(Clone, Default)]
pub struct MoreSongs {
    pub tracks: Vec<Arc<Track>>,
    pub loading: bool,
    /// Spotify has no more, or the list is as long as it gets.
    pub done: bool,
    pub error: Option<String>,
}

/// The most songs a search lists.
const SEARCH_SONGS_CAP: usize = 100;

#[derive(Clone, Default)]
pub struct PlaylistPage {
    pub info: Load<Arc<Playlist>>,
    pub tracks: Load<Tracks>,
}

#[derive(Clone, Default)]
pub struct ArtistPage {
    pub artist: Load<Arc<Artist>>,
    pub overview: Load<Arc<ArtistOverview>>,
    pub albums: Load<Arc<ArtistAlbums>>,
}

pub const SHELVES: [(&str, &str); 5] = [
    ("Jump back in", "spotify:section:0JQ5DAIiKWzVFULQfUm85X"),
    ("Made for you", "spotify:section:0JQ5DAUnp4wcj0bCb3wh3S"),
    ("Your top mixes", "spotify:section:0JQ5DAnM3wGh0gz1MXnu89"),
    ("Best of artists", "spotify:section:0JQ5DAnM3wGh0gz1MXnu3n"),
    (
        "Recommended stations",
        "spotify:section:0JQ5DAnM3wGh0gz1MXnu3R",
    ),
];

#[derive(Default)]
pub struct Library {
    pub profile: Load<Arc<UserProfile>>,
    pub playlists: Load<Arc<Vec<Playlist>>>,
    pub albums: Load<Arc<Vec<Arc<Album>>>>,
    pub artists: Load<Arc<Vec<Artist>>>,
    pub liked: Load<Tracks>,
    pub liked_ids: HashSet<TrackId>,
    pub saved_albums: HashSet<Arc<str>>,
    pub top_tracks: Load<Tracks>,
    pub shelves: Vec<Load<Arc<MixedView>>>,
    pub playlist_pages: HashMap<Arc<str>, PlaylistPage>,
    pub album_pages: HashMap<Arc<str>, Load<Arc<Album>>>,
    pub artist_pages: HashMap<Arc<str>, ArtistPage>,
    pub searches: HashMap<String, Load<Arc<SearchResults>>>,
    pub more_songs: HashMap<String, MoreSongs>,
}

impl Library {
    /// Why nothing of yours is here, when Spotify gave none of it.
    pub fn trouble(&self) -> Option<&str> {
        self.playlists.error()?;
        self.top_tracks.error()?;
        self.liked.error()
    }

    /// Ends every load still waiting, after a job that should have finished one broke.
    /// Loads that do finish later still land.
    pub fn unstick(&mut self) {
        fn fail<T>(load: &mut Load<T>) {
            if load.is_loading() {
                *load = Load::Failed("Something went wrong loading this. Try again.".into());
            }
        }
        fail(&mut self.profile);
        fail(&mut self.playlists);
        fail(&mut self.albums);
        fail(&mut self.artists);
        fail(&mut self.liked);
        fail(&mut self.top_tracks);
        self.shelves.iter_mut().for_each(fail);
        for page in self.playlist_pages.values_mut() {
            fail(&mut page.info);
            fail(&mut page.tracks);
        }
        self.album_pages.values_mut().for_each(fail);
        for page in self.artist_pages.values_mut() {
            fail(&mut page.artist);
            fail(&mut page.overview);
            fail(&mut page.albums);
        }
        self.searches.values_mut().for_each(fail);
    }

    /// The things every page leans on.
    pub fn load_all(&mut self, jobs: &Jobs) {
        self.load_profile(jobs);
        self.load_playlists(jobs);
        self.load_liked(jobs);
        self.load_albums(jobs);
        self.load_artists(jobs);
        self.load_home(false, jobs);
    }

    pub fn load_route(&mut self, route: &Route, jobs: &Jobs) {
        match route {
            Route::Home => self.load_home(false, jobs),
            Route::Search(query) => self.search(query, jobs),
            Route::Library(_) => {
                if self.playlists.wanted() {
                    self.load_playlists(jobs);
                }
                if self.albums.wanted() {
                    self.load_albums(jobs);
                }
                if self.artists.wanted() {
                    self.load_artists(jobs);
                }
            }
            Route::Liked => {
                if self.liked.wanted() {
                    self.load_liked(jobs);
                }
            }
            Route::Playlist(link) => self.load_playlist(&link.id, false, jobs),
            Route::Album(link) => self.load_album(&link.id, false, jobs),
            Route::Artist(link) => self.load_artist(&link.id, false, jobs),
            Route::Queue | Route::Settings(_) => {}
        }
    }

    /// Asks again for what `route` shows.
    pub fn refresh(&mut self, route: &Route, jobs: &Jobs) {
        match route {
            Route::Home => self.load_home(true, jobs),
            Route::Library(_) => {
                self.load_playlists(jobs);
                self.load_albums(jobs);
                self.load_artists(jobs);
            }
            Route::Liked => self.load_liked(jobs),
            Route::Playlist(link) => self.load_playlist(&link.id, true, jobs),
            Route::Album(link) => self.load_album(&link.id, true, jobs),
            Route::Artist(link) => self.load_artist(&link.id, true, jobs),
            Route::Search(query) => {
                self.searches.remove(query.trim());
                self.more_songs.remove(query.trim());
                self.search(query, jobs);
            }
            Route::Queue | Route::Settings(_) => {}
        }
    }

    fn load_profile(&mut self, jobs: &Jobs) {
        self.profile.ask();
        jobs.spawn(|| {
            let result = WebApi::global().get_user_profile().map(Arc::new);
            Box::new(move |app: &mut App| settle(app, result, |lib| &mut lib.profile))
        });
    }

    pub fn load_playlists(&mut self, jobs: &Jobs) {
        self.playlists.ask();
        jobs.spawn(|| {
            let result = WebApi::global()
                .get_playlists()
                .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
            Box::new(move |app: &mut App| settle(app, result, |lib| &mut lib.playlists))
        });
    }

    pub fn load_liked(&mut self, jobs: &Jobs) {
        self.liked.ask();
        jobs.spawn(|| {
            let result = WebApi::global()
                .get_saved_tracks()
                .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
            Box::new(move |app: &mut App| {
                if let Ok(tracks) = &result {
                    app.lib.liked_ids = tracks.iter().map(|t| t.id).collect();
                }
                settle(app, result, |lib| &mut lib.liked);
            })
        });
    }

    pub fn load_albums(&mut self, jobs: &Jobs) {
        self.albums.ask();
        jobs.spawn(|| {
            let result = WebApi::global()
                .get_saved_albums()
                .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
            Box::new(move |app: &mut App| {
                if let Ok(albums) = &result {
                    app.lib.saved_albums = albums.iter().map(|a| a.id.clone()).collect();
                }
                settle(app, result, |lib| &mut lib.albums);
            })
        });
    }

    pub fn load_artists(&mut self, jobs: &Jobs) {
        self.artists.ask();
        jobs.spawn(|| {
            let result = WebApi::global()
                .get_user_top_artist()
                .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
            Box::new(move |app: &mut App| settle(app, result, |lib| &mut lib.artists))
        });
    }

    fn load_home(&mut self, force: bool, jobs: &Jobs) {
        if force || self.top_tracks.wanted() {
            self.top_tracks.ask();
            jobs.spawn(|| {
                let result = WebApi::global()
                    .get_user_top_tracks()
                    .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
                Box::new(move |app: &mut App| settle(app, result, |lib| &mut lib.top_tracks))
            });
        }
        if self.shelves.len() != SHELVES.len() {
            self.shelves = vec![Load::Idle; SHELVES.len()];
        }
        for (i, (_, uri)) in SHELVES.iter().enumerate() {
            if !(force || self.shelves[i].wanted()) {
                continue;
            }
            self.shelves[i].ask();
            jobs.spawn(move || {
                let result = WebApi::global().get_section(uri).map(Arc::new);
                Box::new(move |app: &mut App| {
                    if i < app.lib.shelves.len() {
                        settle(app, result, |lib| &mut lib.shelves[i]);
                    }
                })
            });
        }
    }

    pub fn load_playlist(&mut self, id: &Arc<str>, force: bool, jobs: &Jobs) {
        let page = self.playlist_pages.entry(id.clone()).or_default();
        if force || page.info.wanted() {
            page.info.ask();
            let id = id.clone();
            jobs.spawn(move || {
                let result = WebApi::global().get_playlist(&id).map(Arc::new);
                Box::new(move |app: &mut App| {
                    settle(app, result, |lib| &mut lib.playlist_pages.entry(id).or_default().info);
                })
            });
        }
        if force || page.tracks.wanted() {
            page.tracks.ask();
            let id = id.clone();
            jobs.spawn(move || {
                let result = WebApi::global()
                    .get_playlist_tracks(&id)
                    .map(|list| Arc::new(list.into_iter().collect::<Vec<_>>()));
                Box::new(move |app: &mut App| {
                    settle(app, result, |lib| &mut lib.playlist_pages.entry(id).or_default().tracks);
                })
            });
        }
    }

    pub fn load_album(&mut self, id: &Arc<str>, force: bool, jobs: &Jobs) {
        let slot = self.album_pages.entry(id.clone()).or_default();
        if !(force || slot.wanted()) {
            return;
        }
        slot.ask();
        let id = id.clone();
        jobs.spawn(move || {
            let result = WebApi::global().get_album(&id).map(|cached| cached.data);
            Box::new(move |app: &mut App| {
                settle(app, result, |lib| lib.album_pages.entry(id).or_default());
            })
        });
    }

    pub fn load_artist(&mut self, id: &Arc<str>, force: bool, jobs: &Jobs) {
        let page = self.artist_pages.entry(id.clone()).or_default();
        if force || page.artist.wanted() {
            page.artist.ask();
            let id = id.clone();
            jobs.spawn(move || {
                let result = WebApi::global().get_artist(&id).map(Arc::new);
                Box::new(move |app: &mut App| {
                    settle(app, result, |lib| &mut lib.artist_pages.entry(id).or_default().artist);
                })
            });
        }
        if force || page.overview.wanted() {
            page.overview.ask();
            let id = id.clone();
            jobs.spawn(move || {
                let result = WebApi::global()
                    .get_artist_overview(&id)
                    .map(|cached| Arc::new(cached.data));
                Box::new(move |app: &mut App| {
                    settle(app, result, |lib| &mut lib.artist_pages.entry(id).or_default().overview);
                })
            });
        }
        if force || page.albums.wanted() {
            page.albums.ask();
            let id = id.clone();
            jobs.spawn(move || {
                let result = WebApi::global().get_artist_albums(&id).map(Arc::new);
                Box::new(move |app: &mut App| {
                    settle(app, result, |lib| &mut lib.artist_pages.entry(id).or_default().albums);
                })
            });
        }
    }

    /// Asks for the next page of songs for a search whose first page held `first`.
    pub fn more_songs(&mut self, query: &str, first: &[Arc<Track>], jobs: &Jobs) {
        let query = query.trim().to_string();
        let more = self.more_songs.entry(query.clone()).or_default();
        if more.loading || more.done {
            return;
        }
        more.loading = true;
        more.error = None;
        let offset = first.len() + more.tracks.len();
        let mut seen: HashSet<TrackId> = first.iter().map(|t| t.id).collect();
        seen.extend(more.tracks.iter().map(|t| t.id));
        jobs.spawn(move || {
            let result = WebApi::global().search_more_tracks(&query, offset);
            Box::new(move |app: &mut App| {
                let more = app.lib.more_songs.entry(query).or_default();
                more.loading = false;
                match result {
                    Ok(page) => {
                        let got = page.len();
                        more.tracks
                            .extend(page.into_iter().filter(|t| seen.insert(t.id)));
                        more.done = got < 5 || offset + got >= SEARCH_SONGS_CAP;
                    }
                    Err(err) => more.error = Some(describe(&err)),
                }
            })
        });
    }

    pub fn search(&mut self, query: &str, jobs: &Jobs) {
        let query = query.trim().to_string();
        if query.is_empty() {
            return;
        }
        if self.searches.get(&query).is_some_and(|s| !s.wanted()) {
            return;
        }
        if self.searches.len() > 24 {
            self.searches.clear();
            self.more_songs.clear();
        }
        self.searches.insert(query.clone(), Load::Loading);
        jobs.spawn(move || {
            let result = WebApi::global()
                .search(
                    &query,
                    &[
                        SearchTopic::Track,
                        SearchTopic::Artist,
                        SearchTopic::Album,
                        SearchTopic::Playlist,
                    ],
                    crate::webapi::SEARCH_LIMIT,
                )
                .map(Arc::new);
            Box::new(move |app: &mut App| {
                settle(app, result, |lib| lib.searches.entry(query).or_default());
            })
        });
    }

    // Changes to the library.

    pub fn is_liked(&self, id: &TrackId) -> bool {
        self.liked_ids.contains(id)
    }

    /// Likes or unlikes `tracks` together: all liked when any isn't yet.
    pub fn toggle_like(&mut self, tracks: &[Arc<Track>], jobs: &Jobs) {
        let like = tracks.iter().any(|t| !self.liked_ids.contains(&t.id));
        for track in tracks {
            if like {
                if self.liked_ids.insert(track.id) {
                    if let Load::Ready(list) = &mut self.liked {
                        Arc::make_mut(list).insert(0, track.clone());
                    }
                }
            } else if self.liked_ids.remove(&track.id) {
                if let Load::Ready(list) = &mut self.liked {
                    Arc::make_mut(list).retain(|t| t.id != track.id);
                }
            }
        }
        let ids: Vec<String> = tracks.iter().map(|t| t.id.0.to_base62()).collect();
        let count = ids.len();
        jobs.spawn(move || {
            let api = WebApi::global();
            let mut failed = 0;
            let mut reason = None;
            for id in &ids {
                let result = if like {
                    api.save_track(id)
                } else {
                    api.unsave_track(id)
                };
                if let Err(err) = result {
                    failed += 1;
                    reason.get_or_insert_with(|| err.to_string());
                }
            }
            Box::new(move |app: &mut App| {
                if failed > 0 {
                    let why = reason.map(|r| format!(" ({r})")).unwrap_or_default();
                    app.toast_error(format!("Spotify didn't save that change{why}. Refreshing Liked Songs."));
                    app.lib.load_liked(&app.jobs);
                } else if count > 1 {
                    let verb = if like { "Liked" } else { "Removed" };
                    app.toast(format!("{verb} {count} songs"));
                }
            })
        });
    }

    pub fn is_album_saved(&self, id: &str) -> bool {
        self.saved_albums.contains(id)
    }

    pub fn toggle_album(&mut self, album: &Arc<Album>, jobs: &Jobs) {
        let save = !self.saved_albums.contains(&album.id);
        if save {
            self.saved_albums.insert(album.id.clone());
            if let Load::Ready(list) = &mut self.albums {
                Arc::make_mut(list).insert(0, album.clone());
            }
        } else {
            self.saved_albums.remove(&album.id);
            if let Load::Ready(list) = &mut self.albums {
                Arc::make_mut(list).retain(|a| a.id != album.id);
            }
        }
        let id = album.id.clone();
        jobs.spawn(move || {
            let api = WebApi::global();
            let result = if save {
                api.save_album(&id)
            } else {
                api.unsave_album(&id)
            };
            Box::new(move |app: &mut App| {
                if result.is_err() {
                    app.toast_error("Spotify didn't save that change.");
                }
            })
        });
    }

    /// The tracks a playlist page shows, once loaded.
    pub fn playlist_tracks(&self, id: &str) -> Option<Tracks> {
        self.playlist_pages
            .get(id)
            .and_then(|p| p.tracks.ready().cloned())
    }

    pub fn find_playlist(&self, id: &str) -> Option<Playlist> {
        self.playlists
            .ready()
            .and_then(|list| list.iter().find(|p| &*p.id == id).cloned())
            .or_else(|| {
                self.playlist_pages
                    .get(id)
                    .and_then(|page| page.info.ready())
                    .map(|p| p.as_ref().clone())
            })
    }

    /// Whether this playlist is yours.
    pub fn is_mine(&self, playlist: &Playlist) -> bool {
        self.profile
            .ready()
            .is_some_and(|me| me.id == playlist.owner.id)
    }

    /// Whether you can add songs to this playlist or take them out.
    pub fn can_edit(&self, playlist: &Playlist) -> bool {
        playlist.collaborative || self.is_mine(playlist)
    }

    /// The playlists "Add to playlist" offers, in your library's order.
    pub fn editable_playlists(&self) -> Vec<Playlist> {
        self.playlists
            .ready()
            .map(|list| list.iter().filter(|p| self.can_edit(p)).cloned().collect())
            .unwrap_or_default()
    }

    pub fn is_playlist_saved(&self, id: &str) -> bool {
        self.playlists
            .ready()
            .is_some_and(|list| list.iter().any(|p| &*p.id == id))
    }

    /// Follows someone else's playlist, or stops following it.
    pub fn toggle_playlist(&mut self, playlist: &Playlist, jobs: &Jobs) {
        let save = !self.is_playlist_saved(&playlist.id);
        if let Load::Ready(list) = &mut self.playlists {
            let list = Arc::make_mut(list);
            if save {
                list.insert(0, playlist.clone());
            } else {
                list.retain(|p| p.id != playlist.id);
            }
        }
        let id = playlist.id.clone();
        jobs.spawn(move || {
            let api = WebApi::global();
            let result = if save {
                api.follow_playlist(&id)
            } else {
                api.unfollow_playlist(&id)
            };
            Box::new(move |app: &mut App| match result {
                Ok(()) => app.toast(if save {
                    "Saved to your library"
                } else {
                    "Removed from your library"
                }),
                Err(err) => {
                    app.toast_error(format!(
                        "Spotify didn't save that change. {}",
                        describe(&err)
                    ));
                    app.lib.load_playlists(&app.jobs);
                }
            })
        });
    }

    /// Adds songs to the end of a playlist, leaving out ones it already has.
    pub fn add_to_playlist(&mut self, link: &PlaylistLink, tracks: &[Arc<Track>], jobs: &Jobs) {
        let present: HashSet<TrackId> = self
            .playlist_tracks(&link.id)
            .map(|list| list.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        let fresh: Vec<Arc<Track>> = tracks
            .iter()
            .filter(|t| !t.is_local && !present.contains(&t.id))
            .cloned()
            .collect();
        let name = link.name.clone();
        if fresh.is_empty() {
            jobs.send(Box::new(move |app: &mut App| {
                app.toast(format!("Already in {name}"));
            }));
            return;
        }
        let uris: Vec<String> = fresh
            .iter()
            .map(|t| format!("spotify:track:{}", t.id.0.to_base62()))
            .collect();
        let id = link.id.clone();
        let count = fresh.len();
        jobs.spawn(move || {
            let result = WebApi::global().add_to_playlist(&id, &uris);
            Box::new(move |app: &mut App| match result {
                Ok(()) => {
                    if let Some(page) = app.lib.playlist_pages.get_mut(&id) {
                        if let Load::Ready(list) = &mut page.tracks {
                            Arc::make_mut(list).extend(fresh);
                        }
                    }
                    app.toast(if count == 1 {
                        format!("Added to {name}")
                    } else {
                        format!("Added {count} songs to {name}")
                    });
                }
                Err(err) => app.toast_error(format!("Couldn't add to {name}. {}", describe(&err))),
            })
        });
    }

    /// Takes songs out of a playlist, every copy of each.
    pub fn remove_from_playlist(
        &mut self,
        link: &PlaylistLink,
        tracks: &[Arc<Track>],
        jobs: &Jobs,
    ) {
        let gone: HashSet<TrackId> = tracks
            .iter()
            .filter(|t| !t.is_local)
            .map(|t| t.id)
            .collect();
        if gone.is_empty() {
            return;
        }
        if let Some(page) = self.playlist_pages.get_mut(&link.id) {
            if let Load::Ready(list) = &mut page.tracks {
                Arc::make_mut(list).retain(|t| !gone.contains(&t.id));
            }
        }
        let uris: Vec<String> = gone
            .iter()
            .map(|id| format!("spotify:track:{}", id.0.to_base62()))
            .collect();
        let id = link.id.clone();
        let name = link.name.clone();
        jobs.spawn(move || {
            let result = WebApi::global().remove_from_playlist(&id, &uris);
            Box::new(move |app: &mut App| match result {
                Ok(()) => app.toast(format!("Removed from {name}")),
                Err(err) => {
                    app.toast_error(format!("Couldn't change {name}. {}", describe(&err)));
                    app.lib.load_playlist(&id, true, &app.jobs);
                }
            })
        });
    }
}
