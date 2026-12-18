//! Dynamic Lyrics on disk: one folder per processed song holding its film, cover and lyrics,
//! plus an index with titles, sizes and per-song lyric timing. Processing runs one song at a
//! time on the background pool.

use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use psst_lyrics::{
    kinetic::{self, Film},
    LyricLine, LyricsPayload, LyricsStatus,
};
use serde::{Deserialize, Serialize};

use crate::{
    app::{jobs::Jobs, App},
    data::{Config, Track, TrackId},
    webapi::WebApi,
};

const INDEX: &str = "index.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    title: String,
    artist: String,
    album: String,
    /// A film is saved for the song.
    film: bool,
    /// Seconds since 1970 when it was processed.
    processed: u64,
    version: u32,
    /// The song's own lyric timing, on top of the global offset.
    offset_ms: i32,
    /// The film was made from the song as Psst heard it play.
    heard: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Index {
    tracks: BTreeMap<String, Record>,
}

/// A processed song, for Settings → Storage.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: TrackId,
    pub title: String,
    pub artist: String,
    pub processed: u64,
    pub size: u64,
}

/// What a lyrics view needs to play a film: the film, its cover, and the files of the other
/// pictures it shows, in the film's order (`None` where one has gone missing).
pub struct Loaded {
    pub film: Arc<Film>,
    pub cover: Option<Vec<u8>>,
    pub pictures: Vec<Option<Vec<u8>>>,
}

/// Where the pictures of the artists are kept, shared by all their songs.
const ARTISTS: &str = "artists";

/// Pictures kept of one artist, with what the director needs to know of each.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    photos: Vec<KeptEntry>,
    /// Seconds since 1970 when they were fetched.
    fetched: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct KeptEntry {
    file: String,
    luma: f32,
    aspect: f32,
}

pub struct Dynamic {
    dir: PathBuf,
    index: Index,
    /// The songs with a current film, so asking costs no allocation; kept in step
    /// with `index` by `changed`.
    ready: HashSet<TrackId>,
    queue: VecDeque<Arc<Track>>,
    queued: HashSet<TrackId>,
    busy: bool,
    batch: (usize, usize),
    cancelled: bool,
}

impl Dynamic {
    pub fn open(dir: PathBuf) -> Self {
        let index = fs::read(dir.join(INDEX))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Index>(&bytes).ok())
            .unwrap_or_default();
        let mut dynamic = Self {
            dir,
            index,
            ready: HashSet::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            busy: false,
            batch: (0, 0),
            cancelled: false,
        };
        dynamic.reconcile();
        dynamic.rebuild_ready();
        dynamic
    }

    fn rebuild_ready(&mut self) {
        self.ready = self
            .index
            .tracks
            .iter()
            .filter(|(_, r)| r.film && r.version == kinetic::FILM_VERSION)
            .filter_map(|(key, _)| TrackId::try_from(key.clone()).ok())
            .collect();
    }

    /// Saves the index after a change, and brings `ready` up to date.
    fn changed(&mut self) {
        self.rebuild_ready();
        self.save();
    }

    /// Drops index entries whose folders were deleted by hand.
    fn reconcile(&mut self) {
        let dir = self.dir.clone();
        let mut changed = false;
        for (id, record) in self.index.tracks.iter_mut() {
            if record.film && !dir.join(id).join("film.json").is_file() {
                record.film = false;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn save(&self) {
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let Ok(json) = serde_json::to_vec_pretty(&self.index) else {
            return;
        };
        let tmp = self.dir.join("index.json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, self.dir.join(INDEX));
        }
    }

    /// A film made by this version of the director is saved for the song. Films from an
    /// older one count as missing, so they are made again.
    pub fn has(&self, id: &TrackId) -> bool {
        self.ready.contains(id)
    }

    /// A film was made for the song by an older version of the director: it is made again
    /// when the song plays, without asking.
    pub fn outdated(&self, id: &TrackId) -> bool {
        self.index
            .tracks
            .get(&id.0.to_base62())
            .is_some_and(|r| r.film && r.version != kinetic::FILM_VERSION)
    }

    pub fn count(&self) -> usize {
        self.index
            .tracks
            .values()
            .filter(|r| r.film && r.version == kinetic::FILM_VERSION)
            .count()
    }

    pub fn is_queued(&self, id: &TrackId) -> bool {
        self.queued.contains(id)
    }

    /// Songs done and songs asked for, in the current batch.
    pub fn progress(&self) -> (usize, usize) {
        self.batch
    }

    pub fn offset(&self, id: &TrackId) -> i32 {
        self.index
            .tracks
            .get(&id.0.to_base62())
            .map_or(0, |r| r.offset_ms)
    }

    /// A song was heard through: make its film again from what was heard, unless it already
    /// was.
    pub fn heard_through(&mut self, track: Arc<Track>, jobs: &Jobs, config: &Config) {
        let made_from_it = self
            .index
            .tracks
            .get(&track.id.0.to_base62())
            .is_some_and(|r| r.film && r.heard && r.version == kinetic::FILM_VERSION);
        if !made_from_it {
            self.enqueue_forced(vec![track], jobs, config);
        }
    }

    pub fn set_offset(&mut self, id: &TrackId, offset_ms: i32) {
        let record = self.index.tracks.entry(id.0.to_base62()).or_default();
        record.offset_ms = offset_ms.clamp(-10_000, 10_000);
        self.changed();
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.index
            .tracks
            .iter()
            .filter(|(_, r)| r.film)
            .filter_map(|(id, r)| {
                Some(Entry {
                    id: TrackId(psst_core::item_id::ItemId::from_base62(
                        id,
                        psst_core::item_id::ItemIdType::Track,
                    )?),
                    title: r.title.clone(),
                    artist: r.artist.clone(),
                    processed: r.processed,
                    size: 0,
                })
            })
            .collect()
    }

    /// Reads a saved film without the index, for loading off the interface thread.
    pub fn load_from(dir: &Path, key: &str) -> Option<Loaded> {
        let folder = dir.join(key);
        let bytes = fs::read(folder.join("film.json")).ok()?;
        let film: Film = serde_json::from_slice(&bytes).ok()?;
        if film.version != kinetic::FILM_VERSION {
            return None;
        }
        let pictures = film
            .pictures
            .iter()
            .map(|p| safe_path(dir, &p.file).and_then(|path| fs::read(path).ok()))
            .collect();
        Some(Loaded {
            film: Arc::new(film),
            cover: fs::read(folder.join("cover.jpg")).ok(),
            pictures,
        })
    }

    /// Forgets a song's film at once; its folder is deleted on a thread of its own.
    pub fn remove(&mut self, id: &TrackId, jobs: &Jobs) {
        let key = id.0.to_base62();
        delete_later(vec![self.dir.join(&key)], jobs);
        if let Some(record) = self.index.tracks.get_mut(&key) {
            record.film = false;
            if record.offset_ms == 0 {
                self.index.tracks.remove(&key);
            }
        }
        self.changed();
    }

    /// Forgets every film at once; their folders are deleted on a thread of their own.
    pub fn clear_all(&mut self, jobs: &Jobs) {
        let mut folders: Vec<PathBuf> = self
            .index
            .tracks
            .keys()
            .map(|key| self.dir.join(key))
            .collect();
        folders.push(self.dir.join(ARTISTS));
        delete_later(folders, jobs);
        self.index.tracks.retain(|_, r| r.offset_ms != 0);
        for record in self.index.tracks.values_mut() {
            record.film = false;
        }
        self.changed();
    }

    pub fn cancel(&mut self) {
        for track in self.queue.drain(..) {
            self.queued.remove(&track.id);
        }
        self.cancelled = true;
        self.batch = (0, 0);
    }

    /// Queues songs that have no film yet.
    pub fn enqueue(&mut self, tracks: Vec<Arc<Track>>, jobs: &Jobs, config: &Config) {
        let fresh: Vec<Arc<Track>> = tracks.into_iter().filter(|t| !self.has(&t.id)).collect();
        self.enqueue_forced(fresh, jobs, config);
    }

    /// Queues songs whether or not they have a film, to build them again.
    pub fn enqueue_forced(&mut self, tracks: Vec<Arc<Track>>, jobs: &Jobs, _config: &Config) {
        if self.batch.0 >= self.batch.1 {
            self.batch = (0, 0);
        }
        for track in tracks {
            if track.is_local || !self.queued.insert(track.id) {
                continue;
            }
            self.queue.push_back(track);
            self.batch.1 += 1;
        }
        self.cancelled = false;
        self.next(jobs);
    }

    fn next(&mut self, jobs: &Jobs) {
        if self.busy {
            return;
        }
        let Some(track) = self.queue.pop_front() else {
            return;
        };
        self.busy = true;
        let dir = self.dir.clone();
        jobs.spawn_background(move || {
            let result = process(&dir, &track);
            Box::new(move |app: &mut App| {
                let key = track.id.0.to_base62();
                let made = result.is_ok();
                app.dynamic.finished(track, result, &app.jobs.clone());
                if made {
                    app.lyrics.film_made(&key, &app.jobs, &app.dynamic);
                }
            })
        });
    }

    fn finished(&mut self, track: Arc<Track>, result: Result<Record, String>, jobs: &Jobs) {
        self.busy = false;
        self.queued.remove(&track.id);
        if !self.cancelled {
            self.batch.0 += 1;
        }
        match result {
            Ok(mut record) => {
                let key = track.id.0.to_base62();
                record.offset_ms = self.index.tracks.get(&key).map_or(0, |r| r.offset_ms);
                self.index.tracks.insert(key, record);
                self.changed();
            }
            Err(err) => log::warn!("dynamic lyrics for {} failed: {err}", track.name),
        }
        if self.batch.0 >= self.batch.1 {
            self.batch = (0, 0);
        }
        self.next(jobs);
    }
}

/// Builds and saves the film for one song. Runs on the background pool.
fn process(dir: &Path, track: &Track) -> Result<Record, String> {
    let id = track.id.0.to_base62();
    let api = WebApi::global();
    let folder = dir.join(&id);
    let mut payload = lyrics_payload(&id, api.get_track_lyrics(id.clone()).ok());
    // Timed from the song's vocals once it was heard through.
    if crate::voice::apply_timing(&folder, &mut payload) {
        log::info!("dynamic lyrics: {} has its words timed from the vocals", track.name);
    }
    let cover_url = track
        .album
        .as_ref()
        .and_then(|a| a.image(640.0, 640.0))
        .map(|i| i.url.clone());
    let cover_bytes = cover_url.and_then(|url| api.get_image_bytes(url).ok());
    let cover = cover_bytes.as_deref().map(psst_lyrics::decode_cover);

    // The artists' genres and pictures: several of the main artist, one of each other.
    let mut genres: Vec<String> = Vec::new();
    let mut pictures: Vec<kinetic::PictureInput> = Vec::new();
    for (n, artist) in track.artists.iter().take(3).enumerate() {
        match api.get_artist_genres(&artist.id) {
            Ok(found) => {
                for genre in found {
                    if !genres.contains(&genre) {
                        genres.push(genre);
                    }
                }
            }
            Err(err) => log::info!("dynamic lyrics: no genres for {}: {err}", artist.name),
        }
        let wanted = if n == 0 { 4 } else { 1 };
        for (k, kept) in artist_pictures(dir, &api, &artist.id, wanted)
            .into_iter()
            .enumerate()
        {
            pictures.push(kinetic::PictureInput {
                kind: if n == 0 && k > 0 {
                    kinetic::PictureKind::Gallery
                } else {
                    kinetic::PictureKind::Artist
                },
                file: kept.file,
                luma: kept.luma,
                aspect: kept.aspect,
            });
        }
    }
    // The recording's beats, bars and loudness, when Spotify will give them.
    let analysis = match api.get_audio_analysis(&id) {
        Ok(bytes) => kinetic::music::Analysis::from_json(&bytes),
        Err(err) => {
            log::info!(
                "dynamic lyrics: no audio analysis for {}: {err}",
                track.name
            );
            None
        }
    };

    // What Psst heard of the song as it played.
    let hearing = fs::read(folder.join(crate::listen::HEARD_FILE))
        .ok()
        .and_then(|bytes| kinetic::hearing::Heard::load(&mut bytes.as_slice()).ok())
        .and_then(|heard| heard.hear(track.duration.as_secs_f32()));
    if let Some(h) = &hearing {
        log::info!(
            "dynamic lyrics: heard {:.0}% of {}: {:.1} bpm, beat clarity {:.2}, key {}",
            h.coverage * 100.0,
            track.name,
            h.music.tempo,
            h.clarity,
            h.key.map_or("unknown".into(), |k| k.name())
        );
    }

    let film = kinetic::direct(&kinetic::FilmInput {
        track_id: &id,
        title: &track.name,
        artist: &track.artist_names(),
        album: &track.album_name(),
        duration: track.duration.as_secs_f32(),
        lyrics: &payload,
        cover: cover.as_ref(),
        analysis: analysis.as_ref(),
        hearing: hearing.as_ref(),
        genres: &genres,
        pictures: &pictures,
        look: None,
    });

    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(&film).map_err(|e| e.to_string())?;
    fs::write(folder.join("film.json"), json).map_err(|e| e.to_string())?;
    fs::write(
        folder.join("lyrics.json"),
        serde_json::to_vec(&payload).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if let Some(bytes) = &cover_bytes {
        fs::write(folder.join("cover.jpg"), bytes).map_err(|e| e.to_string())?;
    }
    Ok(Record {
        title: track.name.to_string(),
        artist: track.artist_names(),
        album: track.album_name().to_string(),
        film: true,
        processed: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        version: kinetic::FILM_VERSION,
        offset_ms: 0,
        heard: hearing.is_some_and(|h| h.coverage >= 0.85),
    })
}

/// Up to `wanted` pictures of an artist, fetched once and kept under `artists/<id>/` as small
/// JPEGs; paths are relative to the Dynamic Lyrics folder.
fn artist_pictures(dir: &Path, api: &WebApi, artist_id: &str, wanted: usize) -> Vec<KeptEntry> {
    if artist_id.is_empty() || !artist_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Vec::new();
    }
    let folder = dir.join(ARTISTS).join(artist_id);
    let list = folder.join("pictures.json");
    let mut kept: Kept = fs::read(&list)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    kept.photos
        .retain(|p| safe_path(dir, &p.file).is_some_and(|path| path.is_file()));
    // Each fetch keeps up to four, so what was fetched in the last month is all there is.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fresh = kept.fetched > 0 && now.saturating_sub(kept.fetched) < 30 * 24 * 3600;
    if fresh || kept.photos.len() >= wanted {
        kept.photos.truncate(wanted);
        return kept.photos;
    }
    let urls = match api.get_artist_photos(artist_id) {
        Ok(urls) => urls,
        Err(err) => {
            log::info!("dynamic lyrics: no pictures of artist {artist_id}: {err}");
            kept.photos.truncate(wanted);
            return kept.photos;
        }
    };
    if fs::create_dir_all(&folder).is_err() {
        return Vec::new();
    }
    let mut photos = Vec::new();
    for (k, url) in urls.into_iter().enumerate() {
        if photos.len() >= wanted.max(4) {
            break;
        }
        let Ok(bytes) = api.get_image_bytes(url) else {
            continue;
        };
        let Some(photo) = psst_lyrics::keep_photo(&bytes) else {
            continue;
        };
        let name = format!("{k}.jpg");
        if fs::write(folder.join(&name), &photo.jpeg).is_err() {
            continue;
        }
        photos.push(KeptEntry {
            file: format!("{ARTISTS}/{artist_id}/{name}"),
            luma: photo.luma,
            aspect: photo.aspect,
        });
    }
    let record = Kept {
        photos: photos.clone(),
        fetched: now,
    };
    if let Ok(json) = serde_json::to_vec_pretty(&record) {
        let _ = fs::write(&list, json);
    }
    photos.truncate(wanted);
    photos
}

/// A kept file's path, if `file` stays inside the Dynamic Lyrics folder.
fn safe_path(dir: &Path, file: &str) -> Option<PathBuf> {
    let relative = Path::new(file);
    let plain = relative
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    plain.then(|| dir.join(relative))
}

/// Spotify's lyrics as the lyrics view takes them.
/// Deletes folders off the interface thread: a few thousand files take a while on Windows.
/// Settings measures the disk again once they are gone.
fn delete_later(folders: Vec<PathBuf>, jobs: &Jobs) {
    jobs.spawn_thread("delete-films", move || {
        for folder in folders {
            if let Err(err) = fs::remove_dir_all(&folder) {
                if err.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("cannot delete {}: {err}", folder.display());
                }
            }
        }
        Box::new(|app: &mut crate::app::App| app.settings.disk_changed(&app.jobs, &app.dynamic))
    });
}

pub fn lyrics_payload(track_id: &str, lyrics: Option<crate::data::TrackLyrics>) -> LyricsPayload {
    let Some(lyrics) = lyrics.filter(|l| !l.lines.is_empty()) else {
        return LyricsPayload {
            track_id: track_id.to_string(),
            status: LyricsStatus::Missing,
            lines: Vec::new(),
        };
    };
    let synced = lyrics.is_synced();
    let lines = lyrics
        .lines
        .iter()
        .map(|line| LyricLine {
            start_ms: line.start_time_ms.trim().parse().unwrap_or(0),
            end_ms: line.end_time_ms.trim().parse().unwrap_or(0),
            text: line.words.trim().to_string(),
            words: Vec::new(),
        })
        .collect();
    LyricsPayload {
        track_id: track_id.to_string(),
        status: if synced {
            LyricsStatus::Synced
        } else {
            LyricsStatus::Unsynced
        },
        lines,
    }
}
