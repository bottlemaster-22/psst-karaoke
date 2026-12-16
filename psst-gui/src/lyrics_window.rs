//! The karaoke lyrics window.
//!
//! `psst-lyrics` draws it on the GPU in a second process of this executable, started with
//! [`psst_lyrics::WINDOW_FLAG`], so its event loop and renderer never run on the UI thread here.
//! The two processes exchange JSON lines over the child's stdin and stdout. Psst closing the
//! pipe, by quitting or crashing, closes the window.

use std::{
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
    thread,
};

use crossbeam_channel::{Receiver, Sender};
use druid::{ExtEventSink, Selector, Target, WidgetId};
use psst_core::item_id::{ItemId, ItemIdType};
use psst_lyrics::ipc::{
    self, FromWindow, LyricLine, LyricsPayload, LyricsStatus, ToWindow, TrackInfo,
};

use crate::{
    data::{NowPlaying, Playable, Playback, PlaybackState, TrackLyrics},
    webapi::WebApi,
};

/// Something a lyrics window did, sent to the widget that opened it. The number names the
/// window, so news from a closing window is not taken for one opened after it.
pub const LYRICS_WINDOW_EVENT: Selector<(u64, WindowEvent)> =
    Selector::new("app.lyrics-window-event");

/// Cover art is asked for at least this size, in pixels.
const COVER_SIZE: f64 = 600.0;

#[derive(Debug, Clone)]
pub enum WindowEvent {
    Message(FromWindow),
    /// The window process is gone.
    Exited,
}

/// What the window was last told is playing.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Unknown,
    Nothing,
    Item(ItemId),
}

pub struct LyricsWindow {
    id: u64,
    messages: Sender<ToWindow>,
    loads: Sender<Load>,
    /// The window said it is up; nothing is sent before that.
    ready: bool,
    shown: Shown,
}

/// Lyrics and cover art for the window to show.
struct Load {
    item: ItemId,
    cover_url: Option<String>,
}

impl LyricsWindow {
    /// Starts the window process. Its events arrive at `widget` as [`LYRICS_WINDOW_EVENT`].
    pub fn open(id: u64, sink: ExtEventSink, widget: WidgetId) -> io::Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg(psst_lyrics::WINDOW_FLAG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");

        let (messages, outbox) = crossbeam_channel::unbounded::<ToWindow>();
        thread::Builder::new()
            .name("lyrics-window-send".into())
            .spawn(move || {
                // Ends when every sender is gone; dropping stdin then closes the window.
                for message in outbox {
                    let line = ipc::encode(&message);
                    if let Err(err) = stdin
                        .write_all(line.as_bytes())
                        .and_then(|()| stdin.flush())
                    {
                        // The window closed; its exit is reported by the receiving side.
                        log::debug!("lyrics window: cannot send: {err}");
                        break;
                    }
                }
            })?;

        thread::Builder::new()
            .name("lyrics-window-receive".into())
            .spawn(move || {
                let notify = |event: WindowEvent| {
                    sink.submit_command(LYRICS_WINDOW_EVENT, (id, event), Target::Widget(widget))
                        .is_ok()
                };
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if let Some(message) = ipc::decode::<FromWindow>(&line) {
                        if !notify(WindowEvent::Message(message)) {
                            break;
                        }
                    }
                }
                match child.wait() {
                    Ok(status) if !status.success() => {
                        log::warn!("lyrics window: exited with {status}")
                    }
                    Err(err) => log::warn!("lyrics window: {err}"),
                    Ok(_) => {}
                }
                notify(WindowEvent::Exited);
            })?;

        let (loads, queue) = crossbeam_channel::unbounded::<Load>();
        let to_window = messages.clone();
        thread::Builder::new()
            .name("lyrics-window-load".into())
            .spawn(move || load_loop(queue, to_window))?;

        Ok(Self {
            id,
            messages,
            loads,
            ready: false,
            shown: Shown::Unknown,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// The window is up: tell it everything.
    pub fn ready(&mut self, playback: &Playback) {
        self.ready = true;
        self.shown = Shown::Unknown;
        self.update(playback);
    }

    /// Brings the window to the front.
    pub fn focus(&self) {
        if self.ready {
            self.send(ToWindow::Focus);
        }
    }

    /// Tells the window what is playing and where.
    pub fn update(&mut self, playback: &Playback) {
        if !self.ready {
            return;
        }
        let Some(now_playing) = &playback.now_playing else {
            if self.shown != Shown::Nothing {
                self.shown = Shown::Nothing;
                self.send(ToWindow::Stopped);
            }
            return;
        };
        let item = now_playing.item.id();
        if self.shown != Shown::Item(item) {
            self.shown = Shown::Item(item);
            self.send(ToWindow::Track(track_info(now_playing)));
            let cover_url = now_playing
                .cover_image_url(COVER_SIZE, COVER_SIZE)
                .map(String::from);
            let _ = self.loads.send(Load { item, cover_url });
        }
        self.send(ToWindow::Playback {
            position_ms: now_playing.progress.as_millis() as u64,
            playing: playback.state == PlaybackState::Playing,
        });
    }

    fn send(&self, message: ToWindow) {
        // Fails only once the window is gone, which its exit event reports.
        let _ = self.messages.send(message);
    }
}

fn track_info(now_playing: &NowPlaying) -> TrackInfo {
    let (artist, album) = match &now_playing.item {
        Playable::Track(track) => (
            track.artist_names(),
            track
                .album
                .as_ref()
                .map(|album| album.name.to_string())
                .unwrap_or_default(),
        ),
        Playable::Episode(episode) => (episode.show.name.to_string(), String::new()),
    };
    TrackInfo {
        id: now_playing.item.id().to_base62(),
        title: now_playing.item.name().to_string(),
        artist,
        album,
        duration_ms: now_playing.item.duration().as_millis() as u64,
    }
}

/// Loads lyrics and covers off the UI thread, one item at a time.
fn load_loop(queue: Receiver<Load>, window: Sender<ToWindow>) {
    while let Ok(mut load) = queue.recv() {
        // Skipping through tracks queues several; only the newest still matters.
        while let Ok(newer) = queue.try_recv() {
            load = newer;
        }
        let track_id = load.item.to_base62();

        let lyrics = if load.item.id_type == ItemIdType::Track {
            match WebApi::global().get_track_lyrics(track_id.clone()) {
                Ok(lyrics) => lyrics_payload(track_id.clone(), &lyrics),
                Err(err) => {
                    log::info!("lyrics window: no lyrics for {track_id}: {err}");
                    missing(track_id.clone())
                }
            }
        } else {
            missing(track_id.clone())
        };
        if window.send(ToWindow::Lyrics(lyrics)).is_err() {
            return;
        }
        if !queue.is_empty() {
            continue;
        }

        let cover = match load.cover_url {
            Some(url) => match WebApi::global().get_image_bytes(url.into()) {
                Ok(bytes) => ToWindow::cover(track_id, &bytes),
                Err(err) => {
                    log::warn!("lyrics window: no cover for {track_id}: {err}");
                    ToWindow::cover(track_id, &[])
                }
            },
            None => ToWindow::cover(track_id, &[]),
        };
        if window.send(cover).is_err() {
            return;
        }
    }
}

fn missing(track_id: String) -> LyricsPayload {
    LyricsPayload {
        track_id,
        status: LyricsStatus::Missing,
        lines: Vec::new(),
    }
}

fn lyrics_payload(track_id: String, lyrics: &TrackLyrics) -> LyricsPayload {
    let millis = |text: &str| text.trim().parse::<u64>().unwrap_or(0);
    let lines: Vec<LyricLine> = lyrics
        .lines
        .iter()
        .map(|line| LyricLine {
            start_ms: millis(&line.start_time_ms),
            end_ms: millis(&line.end_time_ms),
            text: line.words.clone(),
        })
        .collect();
    let status = if lines.is_empty() {
        LyricsStatus::Missing
    } else if lyrics.is_synced() {
        LyricsStatus::Synced
    } else {
        LyricsStatus::Unsynced
    };
    LyricsPayload {
        track_id,
        status,
        lines,
    }
}

#[cfg(test)]
mod tests {
    use druid::im::Vector;

    use super::*;
    use crate::data::TrackLines;

    fn line(start: &str, words: &str) -> TrackLines {
        TrackLines {
            start_time_ms: start.into(),
            words: words.into(),
            end_time_ms: "0".into(),
        }
    }

    #[test]
    fn lyrics_keep_their_kind() {
        let synced = TrackLyrics {
            lines: Vector::from(vec![line("1200", "One"), line("3400", "Two")]),
            sync_type: "LINE_SYNCED".into(),
        };
        let payload = lyrics_payload("x".into(), &synced);
        assert_eq!(payload.status, LyricsStatus::Synced);
        assert_eq!(payload.lines[1].start_ms, 3400);
        assert_eq!(payload.lines[1].text, "Two");

        let unsynced = TrackLyrics {
            lines: Vector::from(vec![line("0", "One"), line("0", "Two")]),
            sync_type: "UNSYNCED".into(),
        };
        assert_eq!(
            lyrics_payload("x".into(), &unsynced).status,
            LyricsStatus::Unsynced
        );

        // An unknown kind is judged by its times.
        let unknown = TrackLyrics {
            lines: Vector::from(vec![line("0", "One"), line("2000", "Two")]),
            sync_type: String::new(),
        };
        assert_eq!(
            lyrics_payload("x".into(), &unknown).status,
            LyricsStatus::Synced
        );

        let empty = TrackLyrics::default();
        assert_eq!(
            lyrics_payload("x".into(), &empty).status,
            LyricsStatus::Missing
        );
    }
}
