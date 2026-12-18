//! Messages between Psst and the lyrics window.
//!
//! The window runs as a child process. Psst writes [`ToWindow`] messages to the child's
//! stdin and reads [`FromWindow`] messages from its stdout, one JSON object per line.

use serde::{Deserialize, Serialize};

/// Psst -> lyrics window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToWindow {
    /// A new item is playing. Its lyrics and cover arrive in separate messages.
    Track(TrackInfo),
    /// Lyrics for `track_id`.
    Lyrics(LyricsPayload),
    /// Cover art for `track_id`: an encoded JPEG, PNG or WebP, base64. Empty when there is none.
    Cover { track_id: String, data: String },
    /// Where playback is right now.
    Playback { position_ms: u64, playing: bool },
    /// Nothing is playing.
    Stopped,
    /// Bring the window to the front.
    Focus,
    /// Close the window.
    Quit,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LyricsStatus {
    /// Lines carry start times.
    Synced,
    /// Plain text without times.
    Unsynced,
    /// The track has no lyrics, or they could not be loaded.
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricsPayload {
    pub track_id: String,
    pub status: LyricsStatus,
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricLine {
    pub start_ms: u64,
    /// When the line's singing ends, if the provider knows it (Spotify usually sends 0).
    #[serde(default)]
    pub end_ms: u64,
    pub text: String,
    /// When each word of `text`, split at whitespace, starts to be sung, where that is known:
    /// heard in the song itself rather than guessed from the line's start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Option<u64>>,
}

/// Lyrics window -> Psst.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromWindow {
    /// The window is up and listening.
    Ready,
    Seek {
        position_ms: u64,
    },
    PlayPause,
    Next,
    Previous,
    /// The user closed the window.
    Closed,
}

impl ToWindow {
    /// Cover art for `track_id` from an encoded JPEG, PNG or WebP file.
    pub fn cover(track_id: impl Into<String>, image: &[u8]) -> Self {
        use base64::Engine;
        ToWindow::Cover {
            track_id: track_id.into(),
            data: base64::engine::general_purpose::STANDARD.encode(image),
        }
    }
}

/// One message as a line of JSON, newline included.
pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).expect("IPC messages always serialize");
    line.push('\n');
    line
}

pub fn decode<T: for<'de> Deserialize<'de>>(line: &str) -> Option<T> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    match serde_json::from_str(line) {
        Ok(message) => Some(message),
        Err(err) => {
            log::warn!("lyrics window: ignoring malformed message: {err}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_round_trip_as_single_lines() {
        let messages = vec![
            ToWindow::Track(TrackInfo {
                id: "abc".into(),
                title: "Song".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                duration_ms: 200_000,
            }),
            ToWindow::Lyrics(LyricsPayload {
                track_id: "abc".into(),
                status: LyricsStatus::Synced,
                lines: vec![LyricLine {
                    start_ms: 1200,
                    end_ms: 0,
                    text: "Hello \"there\"\nfriend".into(),
                    words: Vec::new(),
                }],
            }),
            ToWindow::Playback {
                position_ms: 5000,
                playing: true,
            },
            ToWindow::Stopped,
            ToWindow::Quit,
        ];
        for message in messages {
            let line = encode(&message);
            assert_eq!(line.matches('\n').count(), 1, "{line}");
            assert_eq!(decode::<ToWindow>(&line), Some(message));
        }
        match ToWindow::cover("abc", &[0xff, 0xd8, 0xff]) {
            ToWindow::Cover { track_id, data } => {
                assert_eq!(track_id, "abc");
                assert_eq!(data, "/9j/");
            }
            other => panic!("{other:?}"),
        }
        let back = encode(&FromWindow::Seek { position_ms: 42 });
        assert_eq!(
            decode::<FromWindow>(&back),
            Some(FromWindow::Seek { position_ms: 42 })
        );
    }

    #[test]
    fn end_time_defaults_to_zero_and_garbage_is_ignored() {
        let line = r#"{"type":"lyrics","track_id":"x","status":"synced","lines":[{"start_ms":1,"text":"a"}]}"#;
        match decode::<ToWindow>(line) {
            Some(ToWindow::Lyrics(payload)) => assert_eq!(payload.lines[0].end_ms, 0),
            other => panic!("{other:?}"),
        }
        assert_eq!(decode::<ToWindow>("not json"), None);
        assert_eq!(decode::<ToWindow>("   "), None);
    }
}
