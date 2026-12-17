//! Spotify links pasted into search.

use std::sync::Arc;

use url::Url;

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum SpotifyUrl {
    Playlist(Arc<str>),
    Artist(Arc<str>),
    Album(Arc<str>),
    Track(Arc<str>),
}

impl SpotifyUrl {
    /// Reads `https://open.spotify.com/track/…` links (with or without a language part) and
    /// `spotify:track:…` URIs.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (kind, id) = if let Some(rest) = text.strip_prefix("spotify:") {
            let mut parts = rest.split(':');
            (parts.next()?.to_string(), parts.next()?.to_string())
        } else {
            let url = Url::parse(text).ok()?;
            if !url.host_str()?.ends_with("spotify.com") {
                return None;
            }
            let mut segments = url
                .path_segments()?
                .filter(|s| !s.is_empty() && !s.starts_with("intl-"));
            (segments.next()?.to_string(), segments.next()?.to_string())
        };
        if id.len() != 22 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let id: Arc<str> = id.into();
        match kind.as_str() {
            "playlist" => Some(Self::Playlist(id)),
            "artist" => Some(Self::Artist(id)),
            "album" => Some(Self::Album(id)),
            "track" => Some(Self::Track(id)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_links_and_uris() {
        let id = "4uLU6hMCjMI75M1A2tKUQC";
        assert_eq!(
            SpotifyUrl::parse(&format!("https://open.spotify.com/track/{id}?si=abc")),
            Some(SpotifyUrl::Track(id.into()))
        );
        assert_eq!(
            SpotifyUrl::parse(&format!("https://open.spotify.com/intl-de/album/{id}")),
            Some(SpotifyUrl::Album(id.into()))
        );
        assert_eq!(
            SpotifyUrl::parse(&format!("spotify:playlist:{id}")),
            Some(SpotifyUrl::Playlist(id.into()))
        );
        assert_eq!(SpotifyUrl::parse("never gonna give you up"), None);
        assert_eq!(
            SpotifyUrl::parse("https://example.com/track/4uLU6hMCjMI75M1A2tKUQC"),
            None
        );
    }
}
