//! A made-up library for screenshots and for trying the interface without an account.
//!
//! Built only with the `demo` feature and used only when `PSST_DEMO` is set. Everything here is
//! invented: the artists, the songs, the lyrics and the cover art, which is drawn from a seed.
//! `PSST_DEMO_ROUTE` picks the first page, `PSST_DEMO_AT` the song position in seconds, and
//! `PSST_DEMO_PAUSED` freezes playback there. `PSST_DEMO_SONG` picks the song by its place in the
//! queue: the first has lyrics with times, the second plain ones, the others none, and
//! `PSST_DEMO_TITLE` calls it something else.

use std::{
    collections::HashSet,
    io::Cursor,
    sync::{Arc, OnceLock},
    time::Duration,
};

use im::Vector;
use psst_core::item_id::{ItemId, ItemIdType};

use crate::{
    app::{
        library::{ArtistPage, Load, PlaylistPage, SHELVES},
        App, LibraryTab, Route, SettingsTab,
    },
    data::{
        config::{LyricsMode, Pin, PinKind},
        Album, AlbumLink, AlbumType, Artist, ArtistAlbums, ArtistInfo, ArtistLink, ArtistOverview,
        ArtistStats, Copyright, DatePrecision, Image, MixedView, Playlist, PlaylistLink,
        PublicUser, SearchResults, Track, TrackId, TrackLines, TrackLyrics, UserProfile,
    },
    error::Barred,
    webapi::WebApi,
};

pub fn active() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("PSST_DEMO").is_ok_and(|v| !v.is_empty() && v != "0"))
}

const ME: &str = "demo-listener";

const ARTISTS: [&str; 8] = [
    "Lowtide Royals",
    "Mara Okonkwo",
    "The Paper Suns",
    "Glasshouse Kid",
    "Velvet Arcade",
    "Nico Brandt",
    "Saint Cassette",
    "Juniper Holloway",
];

/// Title, artist, year, and the songs.
const ALBUMS: [(&str, usize, i32, [&str; 8]); 8] = [
    (
        "Neon in the Rearview",
        0,
        2025,
        [
            "Neon in the Rearview",
            "Gasoline Halo",
            "Overpass",
            "Velvet Hours",
            "Static Bloom",
            "Sodium Lights",
            "Last Call Sunrise",
            "Drive Slow",
        ],
    ),
    (
        "Salt & Satellites",
        1,
        2024,
        [
            "Satellite Heart",
            "Saltwater Gospel",
            "Lagos in July",
            "Small Hours",
            "Golden Thread",
            "Nobody Knows Me Here",
            "Tidal",
            "Hold the Light",
        ],
    ),
    (
        "Cheap Fireworks",
        2,
        2023,
        [
            "Cheap Fireworks",
            "Sunburnt Radio",
            "Kids in the Parking Lot",
            "Polaroid",
            "Summer Never Called Back",
            "Bike Spokes",
            "Lemonade Stand",
            "Fireflies on Fifth",
        ],
    ),
    (
        "Bedroom Weather",
        3,
        2025,
        [
            "Bedroom Weather",
            "Ceiling Stars",
            "Overthinking (Again)",
            "Glass Half Something",
            "Window Seat",
            "Paper Walls",
            "Soft Reset",
            "Goodnight, Static",
        ],
    ),
    (
        "Night Bus Hymns",
        4,
        2022,
        [
            "Night Bus Hymn",
            "Arcade Saints",
            "Velvet Underpass",
            "2 A.M. Choir",
            "Chrome Rosary",
            "Last Stop, Heaven",
            "Flicker",
            "Morning Shift",
        ],
    ),
    (
        "Concrete Garden",
        5,
        2024,
        [
            "Concrete Garden",
            "Dandelion Rebel",
            "Rooftop Season",
            "Brick by Brick",
            "Sidewalk Bloom",
            "Rain on Rebar",
            "Greenhouse",
            "Weeds Grow Tall",
        ],
    ),
    (
        "Tape Hiss Forever",
        6,
        2021,
        [
            "Tape Hiss Forever",
            "Rewind",
            "Side B",
            "Dust on the Needle",
            "Mixtape for Nobody",
            "Warped",
            "Auto-Reverse",
            "Play It Again",
        ],
    ),
    (
        "Wildflower Static",
        7,
        2025,
        [
            "Wildflower Static",
            "Honey & Smoke",
            "Fieldnotes",
            "Barn Dance Ghosts",
            "Pollen",
            "County Line",
            "Bluebonnet",
            "Slow Burn Summer",
        ],
    ),
];

/// The playlists, made of songs picked by step from the whole library.
const PLAYLISTS: [(&str, &str, usize, usize); 10] = [
    (
        "Late Night Drive",
        "Headlights, empty roads, no plans.",
        3,
        0,
    ),
    ("Gym Rat", "Heavy on the low end.", 5, 1),
    ("Sunday Reset", "Coffee, laundry, windows open.", 7, 2),
    (
        "Main Character",
        "For walking like it's a music video.",
        2,
        3,
    ),
    ("Rainy Bus Window", "", 9, 4),
    (
        "Focus Mode",
        "Nothing with words you'll sing along to.",
        4,
        5,
    ),
    ("Summer '25", "", 6, 6),
    ("Throwbacks", "Songs that know too much about you.", 11, 7),
    ("Cooking With Friends", "", 3, 8),
    ("Sad but Make It Danceable", "Cry on the dance floor.", 5, 9),
];

fn id(kind: char, n: usize) -> String {
    // 22 base-62 characters like Spotify's own ids, starting with 0 to stay within 128 bits.
    format!("0{kind}demo{n:016}")
}

fn image(kind: &str, seed: usize) -> Vector<Image> {
    Vector::unit(Image {
        url: format!("demo://{kind}/{seed}").into(),
        width: Some(640),
        height: Some(640),
    })
}

struct World {
    artists: Vec<Artist>,
    albums: Vec<Arc<Album>>,
    tracks: Vec<Arc<Track>>,
    playlists: Vec<Playlist>,
    playlist_tracks: Vec<Vec<Arc<Track>>>,
}

fn world() -> World {
    let artists: Vec<Artist> = ARTISTS
        .iter()
        .enumerate()
        .map(|(i, name)| Artist {
            id: id('a', i).into(),
            name: (*name).into(),
            images: image("face", i),
        })
        .collect();
    let mut tracks = Vec::new();
    let mut albums = Vec::new();
    for (a, (title, artist, year, songs)) in ALBUMS.iter().enumerate() {
        let link = AlbumLink {
            id: id('b', a).into(),
            name: (*title).into(),
            images: image("art", a),
        };
        let mut album_tracks = Vector::new();
        for (s, song) in songs.iter().enumerate() {
            let n = a * 8 + s;
            let mut artists_of = Vector::unit(artists[*artist].link());
            if s == 3 {
                // A feature now and then.
                artists_of.push_back(artists[(artist + 3) % ARTISTS.len()].link());
            }
            let seconds = if n == 0 {
                178
            } else {
                150 + (n * 37 % 110) as u64
            };
            let track = Arc::new(Track {
                id: TrackId(
                    ItemId::from_base62(&id('t', n), ItemIdType::Track).unwrap_or_default(),
                ),
                name: (*song).into(),
                album: Some(link.clone()),
                artists: artists_of,
                duration: Duration::from_secs(seconds),
                track_number: s + 1,
                explicit: n % 5 == 2,
                is_local: false,
                local_path: None,
                is_playable: Some(true),
                track_pos: s,
            });
            album_tracks.push_back(track.clone());
            tracks.push(track);
        }
        albums.push(Arc::new(Album {
            id: link.id.clone(),
            name: link.name.clone(),
            album_type: if a == 6 {
                AlbumType::Single
            } else {
                AlbumType::Album
            },
            images: link.images.clone(),
            artists: Vector::unit(artists[*artist].link()),
            copyrights: Vector::unit(Copyright {
                text: format!("℗ {year} {} under exclusive license", ARTISTS[*artist]).into(),
            }),
            tracks: album_tracks,
            release_date: time::Date::from_calendar_date(*year, time::Month::March, 14).ok(),
            release_date_precision: Some(DatePrecision::Day),
        }));
    }
    let mut playlists = Vec::new();
    let mut playlist_tracks = Vec::new();
    for (p, (name, description, step, start)) in PLAYLISTS.iter().enumerate() {
        let list: Vec<Arc<Track>> = (0..(18 + p * 7))
            .map(|k| tracks[(start + k * step) % tracks.len()].clone())
            .collect();
        playlists.push(Playlist {
            id: id('p', p).into(),
            name: (*name).into(),
            images: Some(image("art", 100 + p)),
            description: (*description).into(),
            track_count: Some(list.len()),
            owner: PublicUser {
                display_name: if p == 7 { "Mara".into() } else { "You".into() },
                id: if p == 7 {
                    "someone-else".into()
                } else {
                    ME.into()
                },
            },
            collaborative: p == 8,
        });
        playlist_tracks.push(list);
    }
    World {
        artists,
        albums,
        tracks,
        playlists,
        playlist_tracks,
    }
}

/// Fills the library and starts a song, instead of signing in.
pub fn fill(app: &mut App) {
    let w = world();
    let lib = &mut app.lib;
    lib.profile = Load::Ready(Arc::new(UserProfile {
        display_name: "Sam".into(),
        email: "".into(),
        id: ME.into(),
    }));
    lib.playlists = Load::Ready(Arc::new(w.playlists.clone()));
    lib.albums = Load::Ready(Arc::new(w.albums.iter().take(6).cloned().collect()));
    lib.saved_albums = w.albums.iter().take(6).map(|a| a.id.clone()).collect();
    lib.artists = Load::Ready(Arc::new(w.artists.clone()));
    let mut liked: Vec<Arc<Track>> = w.tracks.iter().step_by(2).cloned().collect();
    // PSST_DEMO_BIG=1 makes Liked Songs ten thousand long, to check long lists stay quick.
    if std::env::var_os("PSST_DEMO_BIG").is_some() {
        liked = (0..10_000)
            .map(|i| w.tracks[i % w.tracks.len()].clone())
            .collect();
    }
    lib.liked_ids = liked.iter().map(|t| t.id).collect::<HashSet<_>>();
    lib.liked = Load::Ready(Arc::new(liked));
    lib.top_tracks = Load::Ready(Arc::new(
        w.tracks.iter().step_by(3).take(12).cloned().collect(),
    ));
    lib.shelves = (0..SHELVES.len())
        .map(|i| {
            let view = MixedView {
                title: "".into(),
                playlists: match i {
                    1 | 4 => w.playlists.iter().skip(i).take(8).cloned().collect(),
                    _ => Vector::new(),
                },
                artists: match i {
                    3 => w.artists.iter().cloned().collect(),
                    _ => Vector::new(),
                },
                albums: match i {
                    0 | 2 => w.albums.iter().skip(i).cloned().collect(),
                    _ => Vector::new(),
                },
            };
            Load::Ready(Arc::new(view))
        })
        .collect();
    for (p, playlist) in w.playlists.iter().enumerate() {
        lib.playlist_pages.insert(
            playlist.id.clone(),
            PlaylistPage {
                info: Load::Ready(Arc::new(playlist.clone())),
                tracks: Load::Ready(Arc::new(w.playlist_tracks[p].clone())),
            },
        );
    }
    for album in &w.albums {
        lib.album_pages
            .insert(album.id.clone(), Load::Ready(album.clone()));
    }
    for (a, artist) in w.artists.iter().enumerate() {
        let own: Vec<Arc<Album>> = w
            .albums
            .iter()
            .filter(|al| al.artists.iter().any(|l| l.id == artist.id))
            .cloned()
            .collect();
        let top: Vector<Arc<Track>> = w
            .tracks
            .iter()
            .filter(|t| t.artists.iter().any(|l| l.id == artist.id))
            .take(10)
            .cloned()
            .collect();
        lib.artist_pages.insert(
            artist.id.clone(),
            ArtistPage {
                artist: Load::Ready(Arc::new(artist.clone())),
                overview: Load::Ready(Arc::new(ArtistOverview {
                    top_tracks: top,
                    info: ArtistInfo {
                        main_image: format!("demo://face/{a}").into(),
                        stats: ArtistStats {
                            followers: 182_000 + a as i64 * 91_337,
                            monthly_listeners: 2_400_000 + a as i64 * 731_113,
                            world_rank: 0,
                        },
                        bio: format!(
                            "{} makes records about leaving and coming back. The new album was \
                             written over one winter in a borrowed apartment above a laundromat, \
                             and you can hear the dryers on two of the songs.",
                            artist.name
                        ),
                    },
                    related: w
                        .artists
                        .iter()
                        .filter(|o| o.id != artist.id)
                        .cloned()
                        .collect(),
                })),
                albums: Load::Ready(Arc::new(ArtistAlbums {
                    albums: own.iter().cloned().collect(),
                    singles: w.albums.iter().skip(6).take(1).cloned().collect(),
                    compilations: Vector::new(),
                    appears_on: w.albums.iter().skip(2).take(2).cloned().collect(),
                })),
            },
        );
    }
    let query = "neon".to_string();
    lib.searches.insert(
        query.clone(),
        Load::Ready(Arc::new(SearchResults {
            query: query.as_str().into(),
            artists: w.artists.iter().take(5).cloned().collect(),
            albums: w.albums.iter().cloned().collect(),
            tracks: w.tracks.iter().take(12).cloned().collect(),
            playlists: w.playlists.iter().take(6).cloned().collect(),
        })),
    );

    app.config.recent_searches = [
        query.as_str(),
        "glass weather",
        "rooftop static",
        "songs for a very long night bus home through the rain with nobody else on it",
        "tin radio",
        "paper lanterns",
        "violet hour",
        "slow comet",
        "harbour lights",
    ]
    .map(String::from)
    .to_vec();
    app.config.pinned = vec![
        Pin {
            kind: PinKind::Playlist,
            id: w.playlists[0].id.to_string(),
            name: w.playlists[0].name.to_string(),
            image: Some("demo://art/100".into()),
        },
        Pin {
            kind: PinKind::Album,
            id: w.albums[1].id.to_string(),
            name: w.albums[1].name.to_string(),
            image: Some("demo://art/1".into()),
        },
        Pin {
            kind: PinKind::Artist,
            id: w.artists[3].id.to_string(),
            name: w.artists[3].name.to_string(),
            image: Some("demo://face/3".into()),
        },
        Pin {
            kind: PinKind::Playlist,
            id: w.playlists[2].id.to_string(),
            name: w.playlists[2].name.to_string(),
            image: Some("demo://art/102".into()),
        },
        Pin {
            kind: PinKind::Album,
            id: w.albums[4].id.to_string(),
            name: w.albums[4].name.to_string(),
            image: Some("demo://art/4".into()),
        },
        Pin {
            kind: PinKind::Playlist,
            id: w.playlists[5].id.to_string(),
            name: w.playlists[5].name.to_string(),
            image: Some("demo://art/105".into()),
        },
        Pin {
            kind: PinKind::Artist,
            id: w.artists[1].id.to_string(),
            name: w.artists[1].name.to_string(),
            image: Some("demo://face/1".into()),
        },
    ];

    // The first song plays, from a few songs into the album's queue.
    let at: f64 = std::env::var("PSST_DEMO_AT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(41.0);
    let paused = std::env::var_os("PSST_DEMO_PAUSED").is_some();
    let mut queue: Vec<Arc<Track>> = w.tracks.iter().take(8).cloned().collect();
    let song = std::env::var("PSST_DEMO_SONG")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(0, |n: usize| n.min(queue.len() - 1));
    if let Ok(title) = std::env::var("PSST_DEMO_TITLE") {
        Arc::make_mut(&mut queue[song]).name = title.into();
    }
    app.player
        .demo(queue.clone(), song, Duration::from_secs_f64(at), !paused);
    app.player.added = vec![w.tracks[17].clone(), w.tracks[33].clone()];

    let route = std::env::var("PSST_DEMO_ROUTE").unwrap_or_default();
    let mut lyrics = None;
    let target = match route.as_str() {
        // What a new listener sees, and what there is when something is missing.
        "login" => {
            app.signed_in = false;
            Route::Home
        }
        "idle" | "idle-queue" | "new" => {
            app.player = super::app::playback::Player::new(&app.config);
            if route == "new" {
                app.lib = Default::default();
                app.config.pinned.clear();
                app.lib.playlists = Load::Ready(Default::default());
                app.lib.albums = Load::Ready(Default::default());
                app.lib.artists = Load::Ready(Default::default());
                app.lib.liked = Load::Ready(Default::default());
            }
            if route == "idle-queue" { Route::Queue } else { Route::Home }
        }
        // Spotify can't be reached.
        "offline" | "offline-paused" | "offline-library" | "offline-album" => {
            let why = || "Can't reach Spotify. Check your connection.".to_string();
            app.lib = Default::default();
            app.lib.playlists = Load::Failed(why());
            app.lib.albums = Load::Failed(why());
            app.lib.artists = Load::Failed(why());
            app.lib.liked = Load::Failed(why());
            app.lib.top_tracks = Load::Failed(why());
            app.lib.shelves = super::app::library::SHELVES.iter().map(|_| Load::Failed(why())).collect();
            if route != "offline-paused" {
                app.player = super::app::playback::Player::new(&app.config);
            }
            match route.as_str() {
                "offline-library" => Route::Library(super::app::LibraryTab::Albums),
                "offline-album" => Route::Album(w.albums[1].link()),
                _ => Route::Home,
            }
        }
        // Spotify turns the account away.
        "barred" | "barred-owner" | "barred-account" => {
            let barred = if route == "barred-owner" { Barred::OwnerWithoutPremium } else { Barred::NotListed };
            WebApi::global().set_barred(Some(barred));
            let why = || barred.why().to_string();
            app.lib.profile = Load::Failed(why());
            app.lib.playlists = Load::Failed(why());
            app.lib.liked = Load::Failed(why());
            app.lib.top_tracks = Load::Failed(why());
            if route == "barred-account" { Route::Settings(SettingsTab::Account) } else { Route::Home }
        }
        "search-none" => {
            let query = "qwertyuiop".to_string();
            let nothing = SearchResults {
                query: query.as_str().into(),
                artists: Vector::new(),
                albums: Vector::new(),
                tracks: Vector::new(),
                playlists: Vector::new(),
            };
            app.lib.searches.insert(query.clone(), Load::Ready(Arc::new(nothing)));
            app.search_input = query.clone();
            Route::Search(query)
        }
        "failed" => {
            let failed = Load::Failed("Spotify didn't answer in time.".into());
            app.lib.searches.insert("lost".into(), failed);
            Route::Search("lost".into())
        }
        "search" => {
            app.search_input = query.clone();
            Route::Search(query)
        }
        "library" => Route::Library(LibraryTab::Playlists),
        "library-albums" => Route::Library(LibraryTab::Albums),
        "library-artists" => Route::Library(LibraryTab::Artists),
        "liked" => Route::Liked,
        "playlist" => Route::Playlist(PlaylistLink {
            id: w.playlists[0].id.clone(),
            name: w.playlists[0].name.clone(),
        }),
        "album" => Route::Album(AlbumLink {
            id: w.albums[0].id.clone(),
            name: w.albums[0].name.clone(),
            images: w.albums[0].images.clone(),
        }),
        "artist" => Route::Artist(ArtistLink {
            id: w.artists[0].id.clone(),
            name: w.artists[0].name.clone(),
        }),
        "queue" => Route::Queue,
        "settings" | "settings-playback" => Route::Settings(SettingsTab::Playback),
        "settings-lyrics" => Route::Settings(SettingsTab::Lyrics),
        "settings-dynamic" => Route::Settings(SettingsTab::Dynamic),
        "settings-appearance" => Route::Settings(SettingsTab::Appearance),
        "settings-performance" => Route::Settings(SettingsTab::Performance),
        "settings-storage" => Route::Settings(SettingsTab::Storage),
        "settings-about" => Route::Settings(SettingsTab::About),
        "lyrics-simple" => {
            lyrics = Some(LyricsMode::Simple);
            Route::Home
        }
        "lyrics-dynamic" => {
            lyrics = Some(LyricsMode::Dynamic);
            Route::Home
        }
        _ => Route::Home,
    };
    // Every demo song gets Dynamic Lyrics made the real way, from the demo lyrics and art.
    if route.starts_with("settings") || lyrics == Some(LyricsMode::Dynamic) {
        let batch: Vec<Arc<Track>> = queue.iter().take(4).cloned().collect();
        app.dynamic.enqueue_forced(batch, &app.jobs, &app.config);
    }
    if target != Route::Home {
        app.navigate(target);
    }
    if let Some(mode) = lyrics {
        app.config.lyrics_mode = mode;
        app.open_lyrics();
    }
}

/// More songs for the demo's search, a page at a time, running out after a few pages.
pub fn more_tracks(offset: usize) -> Vector<Arc<Track>> {
    if offset >= 40 {
        return Vector::new();
    }
    let w = world();
    let n = w.tracks.len().max(1);
    (0..10)
        .map(|i| w.tracks[(offset + i * 7) % n].clone())
        .collect()
}

/// Lyrics for the first demo song, and plain ones for the second; the others have none.
pub fn lyrics(track_id: &str) -> Option<TrackLyrics> {
    if track_id == id('t', 1) {
        return Some(plain_lyrics());
    }
    if track_id != id('t', 0) {
        return None;
    }
    const LINES: &[(f32, &str)] = &[
        (12.0, "Woke up with the city humming in my chest"),
        (16.0, "Every streetlight blinking like it needs a rest"),
        (20.0, "Pocket full of maybes and a borrowed coat"),
        (24.0, "Singing every chorus that we never wrote"),
        (28.5, "And the radio is fading out"),
        (31.5, "But I can hear you loud"),
        (34.5, "Neon in the rearview, gold across the sky"),
        (38.5, "We were never meant to stay, we were built to fly"),
        (42.5, "Turn it up, turn it up, let the engine sing"),
        (46.5, "Neon in the rearview, we don't need a thing"),
        (56.0, "Gas station coffee and a paper crown"),
        (
            60.0,
            "You said this town was never big enough to hold us down",
        ),
        (64.0, "Mile markers counting all the things we left"),
        (68.0, "Every little promise that we never kept"),
        (72.5, "And the radio is fading out"),
        (75.5, "But I can hear you loud"),
        (78.5, "Neon in the rearview, gold across the sky"),
        (82.5, "We were never meant to stay, we were built to fly"),
        (86.5, "Turn it up, turn it up, let the engine sing"),
        (90.5, "Neon in the rearview, we don't need a thing"),
        (100.0, "Oh, hold on tight"),
        (104.0, "Headlights cutting through the night"),
        (108.0, "If we crash, we crash in color"),
        (112.0, "Brighter than we ever were"),
        (118.0, "Neon in the rearview, gold across the sky"),
        (122.0, "We were never meant to stay, we were built to fly"),
        (126.0, "Turn it up, turn it up, let the engine sing"),
        (130.0, "Neon in the rearview, we don't need a thing"),
        (134.5, "We don't need a thing"),
    ];
    let lines = LINES
        .iter()
        .enumerate()
        .map(|(i, (at, words))| {
            let end = LINES
                .get(i + 1)
                .map(|n| n.0)
                .unwrap_or(at + 4.0)
                .min(at + 4.5);
            TrackLines {
                start_time_ms: ((at * 1000.0) as u64).to_string(),
                words: (*words).to_string(),
                end_time_ms: ((end * 1000.0) as u64).to_string(),
            }
        })
        .collect();
    Some(TrackLyrics {
        lines,
        sync_type: "LINE_SYNCED".into(),
    })
}

/// Cover art and artist photos, drawn from the number in the address.
pub fn image_bytes(uri: &str) -> Option<Vec<u8>> {
    let rest = uri.strip_prefix("demo://")?;
    let (kind, seed) = rest.split_once('/')?;
    let seed: u64 = seed.parse().ok()?;
    let picture = match kind {
        "face" => face(seed),
        _ => art(seed),
    };
    let mut bytes = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .ok()?;
    Some(bytes)
}

const SIZE: u32 = 600;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i as i32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn paint(f: impl Fn(f32, f32) -> [f32; 3]) -> image::RgbImage {
    image::RgbImage::from_fn(SIZE, SIZE, |x, y| {
        let c = f(x as f32 / SIZE as f32, y as f32 / SIZE as f32);
        image::Rgb([
            (c[0].clamp(0.0, 1.0) * 255.0) as u8,
            (c[1].clamp(0.0, 1.0) * 255.0) as u8,
            (c[2].clamp(0.0, 1.0) * 255.0) as u8,
        ])
    })
}

fn grain(x: f32, y: f32, seed: u64) -> f32 {
    let n = ((x * 9341.0 + y * 7193.0 + seed as f32 * 0.37).sin() * 43758.547).fract();
    (n - 0.5) * 0.05
}

/// Album art in one of a few looks.
fn art(seed: u64) -> image::RgbImage {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        rng.next();
    }
    let hue = rng.next();
    let a = hsv(hue, 0.75, 0.95);
    let b = hsv(hue + 0.33 + rng.next() * 0.3, 0.7, 0.85);
    let dark = hsv(hue + 0.55, 0.6, 0.12);
    let cream = [0.95, 0.92, 0.84];
    let cx = 0.3 + rng.next() * 0.4;
    let cy = 0.3 + rng.next() * 0.3;
    // The first album gets the sunset, which suits its song.
    let look = if seed == 0 { 0 } else { (seed % 5) as u8 };
    match look {
        0 => paint(|x, y| {
            let sky = mix(hsv(0.78, 0.8, 0.18), hsv(0.93, 0.85, 0.95), y * 1.3);
            let d = ((x - 0.5).powi(2) + (y - 0.52).powi(2)).sqrt();
            let sun_color = mix(hsv(0.13, 0.9, 1.0), hsv(0.95, 0.85, 1.0), (y - 0.3) * 3.0);
            let cut = y > 0.5 && ((y - 0.5) * 60.0).sin() > 0.4;
            let mut c = if d < 0.24 && !cut { sun_color } else { sky };
            if y > 0.68 {
                let depth = (y - 0.68) / 0.32;
                let gx = ((x - 0.5) / (0.05 + depth)).fract().abs();
                let gy = (1.0 / (depth + 0.05)).fract();
                let line = gx < 0.06 || gy < 0.08;
                c = if line {
                    hsv(0.52, 0.8, 0.9)
                } else {
                    hsv(0.77, 0.7, 0.1 + depth * 0.1)
                };
            }
            let g = grain(x, y, seed);
            [c[0] + g, c[1] + g, c[2] + g]
        }),
        1 => paint(|x, y| {
            let mut c = cream;
            if ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() < 0.28 {
                c = a;
            }
            if x > 0.55 && y > 0.45 {
                c = b;
            }
            if (x - 0.2).abs() < 0.06 && y > 0.5 {
                c = dark;
            }
            if y > 0.86 && x < 0.7 {
                c = mix(a, dark, 0.5);
            }
            let g = grain(x, y, seed);
            [c[0] + g, c[1] + g, c[2] + g]
        }),
        2 => paint(|x, y| {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let ring = (d * 18.0).floor() as i32;
            let c = match ring % 3 {
                0 => a,
                1 => b,
                _ => dark,
            };
            let fade = smooth(0.9, 0.2, d);
            let c = mix(dark, c, fade);
            let g = grain(x, y, seed);
            [c[0] + g, c[1] + g, c[2] + g]
        }),
        3 => paint(|x, y| {
            let blob =
                |px: f32, py: f32, r: f32| (-((x - px).powi(2) + (y - py).powi(2)) / r).exp();
            let k1 = blob(cx, cy, 0.05);
            let k2 = blob(1.0 - cx, 0.8 - cy * 0.5, 0.07);
            let k3 = blob(0.5, 0.95, 0.04);
            let mut c = dark;
            c = mix(c, a, k1);
            c = mix(c, b, k2);
            c = mix(c, cream, k3 * 0.6);
            let g = grain(x, y, seed) * 2.0;
            [c[0] + g, c[1] + g, c[2] + g]
        }),
        _ => paint(|x, y| {
            let stripe = (((x + y) * 9.0).floor() as i32).rem_euclid(2) == 0;
            let base = if stripe { a } else { b };
            let shade = mix(base, dark, smooth(0.2, 1.1, y));
            let frame = !(0.08..=0.92).contains(&x) || !(0.08..=0.92).contains(&y);
            let c = if frame { cream } else { shade };
            let g = grain(x, y, seed);
            [c[0] + g, c[1] + g, c[2] + g]
        }),
    }
}

/// A portrait: a figure against a coloured wall, lit from one side.
fn face(seed: u64) -> image::RgbImage {
    let mut rng = Rng((seed + 77).wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    for _ in 0..4 {
        rng.next();
    }
    let wall = hsv(rng.next(), 0.45, 0.55);
    let wall_dark = mix(wall, [0.02, 0.02, 0.03], 0.75);
    let skin = hsv(0.07, 0.35 + rng.next() * 0.3, 0.35 + rng.next() * 0.45);
    let shirt = hsv(rng.next(), 0.5, 0.3);
    let light = 0.25 + rng.next() * 0.5;
    paint(|x, y| {
        let mut c = mix(
            wall,
            wall_dark,
            ((x - light).abs() * 1.4 + y * 0.4).min(1.0),
        );
        let head = ((x - 0.5) / 0.15).powi(2) + ((y - 0.4) / 0.19).powi(2);
        let neck = (x - 0.5).abs() < 0.07 && y > 0.5 && y < 0.66;
        let shoulders = y > 0.64 && ((x - 0.5) / 0.38).powi(2) + ((y - 1.05) / 0.42).powi(2) < 1.0;
        if shoulders {
            c = mix(shirt, [0.0, 0.0, 0.0], (x - light).abs() * 0.8);
        }
        if head < 1.0 || neck {
            let lit = 1.0 - ((x - light).abs() * 1.6).min(0.8);
            c = mix([0.03, 0.02, 0.02], skin, lit);
        }
        let g = grain(x, y, seed);
        [c[0] + g, c[1] + g, c[2] + g]
    })
}

/// Words that nobody has given times to.
fn plain_lyrics() -> TrackLyrics {
    const VERSE: [&str; 9] = [
        "Tape hiss and a window down",
        "Salt on the dash, the long way round",
        "You keep the time on the steering wheel",
        "I keep the change for the Ferris wheel",
        "",
        "Oh, gasoline halo",
        "Rainbow around every light that I know",
        "Oh, gasoline halo",
        "Burning on slow",
    ];
    let line = |words: &&str| TrackLines {
        start_time_ms: "0".into(),
        words: words.to_string(),
        end_time_ms: "0".into(),
    };
    TrackLyrics {
        lines: VERSE.iter().chain(&[""]).chain(&VERSE).chain(&[""]).chain(&VERSE[5..]).map(line).collect(),
        sync_type: "UNSYNCED".into(),
    }
}
