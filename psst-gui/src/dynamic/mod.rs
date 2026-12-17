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

/// What a lyrics view needs to play a film.
pub struct Loaded {
    pub film: Arc<Film>,
    pub cover: Option<Vec<u8>>,
}

pub struct Dynamic {
    dir: PathBuf,
    index: Index,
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
            queue: VecDeque::new(),
            queued: HashSet::new(),
            busy: false,
            batch: (0, 0),
            cancelled: false,
        };
        dynamic.reconcile();
        dynamic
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

    pub fn has(&self, id: &TrackId) -> bool {
        self.index
            .tracks
            .get(&id.0.to_base62())
            .is_some_and(|r| r.film)
    }

    pub fn count(&self) -> usize {
        self.index.tracks.values().filter(|r| r.film).count()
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

    pub fn set_offset(&mut self, id: &TrackId, offset_ms: i32) {
        let record = self.index.tracks.entry(id.0.to_base62()).or_default();
        record.offset_ms = offset_ms.clamp(-10_000, 10_000);
        self.save();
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
        Some(Loaded {
            film: Arc::new(film),
            cover: fs::read(folder.join("cover.jpg")).ok(),
        })
    }

    pub fn remove(&mut self, id: &TrackId) {
        let key = id.0.to_base62();
        let _ = fs::remove_dir_all(self.dir.join(&key));
        if let Some(record) = self.index.tracks.get_mut(&key) {
            record.film = false;
            if record.offset_ms == 0 {
                self.index.tracks.remove(&key);
            }
        }
        self.save();
    }

    pub fn clear_all(&mut self) {
        let keys: Vec<String> = self.index.tracks.keys().cloned().collect();
        for key in keys {
            let _ = fs::remove_dir_all(self.dir.join(&key));
        }
        self.index.tracks.retain(|_, r| r.offset_ms != 0);
        for record in self.index.tracks.values_mut() {
            record.film = false;
        }
        self.save();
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
                self.save();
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
    let payload = lyrics_payload(&id, api.get_track_lyrics(id.clone()).ok());
    let cover_url = track
        .album
        .as_ref()
        .and_then(|a| a.image(640.0, 640.0))
        .map(|i| i.url.clone());
    let cover_bytes = cover_url.and_then(|url| api.get_image_bytes(url).ok());
    let cover = cover_bytes.as_deref().map(psst_lyrics::decode_cover);

    let film = kinetic::direct(&kinetic::FilmInput {
        track_id: &id,
        title: &track.name,
        artist: &track.artist_names(),
        album: &track.album_name(),
        duration: track.duration.as_secs_f32(),
        lyrics: &payload,
        cover: cover.as_ref(),
    });

    let folder = dir.join(&id);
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
    })
}

/// Spotify's lyrics as the lyrics view takes them.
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
