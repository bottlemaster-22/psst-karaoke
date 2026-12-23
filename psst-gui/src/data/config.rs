use std::{
    env::{self, VarError},
    fs::{self, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(target_family = "unix")]
use std::os::unix::fs::OpenOptionsExt;

use platform_dirs::AppDirs;
use psst_core::{
    connection::Credentials,
    oauth::WebApiToken,
    player::PlaybackConfig,
    session::{SessionConfig, SessionConnection},
};
use serde::{Deserialize, Serialize};

use super::{QueueBehavior, TrackId};

const APP_NAME: &str = "Psst";
const CONFIG_FILENAME: &str = "config.json";
const PROXY_ENV_VAR: &str = "SOCKS_PROXY";

/// The one-time changes made to settings from older builds; see [`Config::migrate`].
const SETTINGS_REV: u32 = 2;

/// How many recent searches are kept.
const RECENT_SEARCHES: usize = 20;

/// The most songs loaded for one playlist or for Liked Songs.
pub const DEFAULT_LIST_CAP: usize = 10_000;

/// Everything Psst remembers between runs.  Unknown or missing fields fall
/// back to their defaults, so configs from older builds keep working.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    credentials: Option<Credentials>,
    /// Cached Web API OAuth token (access + refresh + expiry).
    webapi_token: Option<WebApiToken>,
    /// User-provided Spotify Developer Client ID for Web API calls.
    pub webapi_client_id: Option<String>,

    // Playback
    pub engine: Engine,
    #[serde(alias = "audio_quality", deserialize_with = "lenient")]
    pub quality: AudioQuality,
    pub normalize: bool,
    pub volume: f64,
    #[serde(deserialize_with = "lenient")]
    pub queue_behavior: QueueBehavior,
    pub seek_step_secs: u32,
    pub resume_on_start: bool,
    pub last_track: Option<TrackId>,
    pub last_position: Duration,
    /// Spotify Soloist API key; once set, songs can play through Soloist.
    pub soloist_key: Option<String>,
    /// Path to the `soloist` binary; empty means next to Psst's own executable.
    pub soloist_path: Option<String>,
    pub soloist_cache_mb: u32,

    // Lyrics
    pub lyrics_mode: LyricsMode,
    pub lyrics_offset_ms: i32,
    pub lyrics_size: LyricsSize,
    pub lyrics_align_left: bool,
    pub lyrics_open_on_play: bool,
    pub lyrics_hide_controls_secs: u32,

    // Dynamic Lyrics
    pub dynamic_intensity: Intensity,
    pub dynamic_reduce_motion: bool,
    pub dynamic_no_flashes: bool,
    pub dynamic_auto_process: bool,
    pub dynamic_dir: Option<PathBuf>,
    pub dynamic_grain: bool,
    /// Songs heard through have every word timed from their vocals.
    pub dynamic_voice_timing: bool,

    // Appearance
    /// The pages are near-black instead of lit by the artwork. The lyrics are not a page.
    pub dark: bool,
    pub accent: Accent,
    pub ui_scale: f32,
    pub show_track_covers: bool,
    pub compact_rows: bool,
    pub animations: bool,
    pub pinned: Vec<Pin>,
    pub home_shelves: bool,
    /// What was searched for, the newest first.
    pub recent_searches: Vec<String>,

    // Performance
    pub fps_cap: FpsCap,
    /// The lyrics' frame rate while another window has the focus, such as a game.
    pub unfocused_fps: Unfocused,
    pub gpu_power: GpuPower,
    pub pause_when_covered: bool,
    /// Shows what drawing costs, over the window.
    pub show_frame_cost: bool,
    pub low_priority: bool,
    /// Which one-time changes have been made to these settings. Missing from older
    /// configs, which read as 0.
    #[serde(default)]
    settings_rev: u32,

    // Integrations
    pub media_keys: bool,
    pub lastfm_session_key: Option<String>,
    pub lastfm_api_key: Option<String>,
    pub lastfm_api_secret: Option<String>,
    pub lastfm_enable: bool,

    // Advanced
    pub proxy: Option<String>,
    pub paginated_limit: usize,
    pub window: Option<[f32; 4]>,
    pub maximized: bool,
}

/// A value an older build wrote differently falls back to the default
/// instead of making the whole config unreadable.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl Default for Config {
    fn default() -> Self {
        Self {
            credentials: None,
            webapi_token: None,
            webapi_client_id: None,
            engine: Engine::Auto,
            quality: AudioQuality::High,
            normalize: true,
            volume: 0.8,
            queue_behavior: QueueBehavior::Sequential,
            seek_step_secs: 10,
            resume_on_start: true,
            last_track: None,
            last_position: Duration::ZERO,
            soloist_key: None,
            soloist_path: None,
            soloist_cache_mb: 2048,
            lyrics_mode: LyricsMode::Auto,
            lyrics_offset_ms: 0,
            lyrics_size: LyricsSize::Medium,
            lyrics_align_left: true,
            lyrics_open_on_play: false,
            lyrics_hide_controls_secs: 3,
            dynamic_intensity: Intensity::Balanced,
            dynamic_reduce_motion: false,
            dynamic_no_flashes: false,
            dynamic_auto_process: false,
            dynamic_dir: None,
            dynamic_grain: true,
            dynamic_voice_timing: true,
            dark: false,
            accent: Accent::FromArtwork,
            ui_scale: 1.0,
            show_track_covers: true,
            compact_rows: false,
            animations: true,
            pinned: Vec::new(),
            home_shelves: true,
            recent_searches: Vec::new(),
            fps_cap: FpsCap::Fps60,
            unfocused_fps: Unfocused::Fps30,
            gpu_power: GpuPower::LowPower,
            pause_when_covered: true,
            show_frame_cost: false,
            low_priority: true,
            settings_rev: SETTINGS_REV,
            media_keys: true,
            lastfm_session_key: None,
            lastfm_api_key: None,
            lastfm_api_secret: None,
            lastfm_enable: false,
            proxy: None,
            paginated_limit: DEFAULT_LIST_CAP,
            window: None,
            maximized: false,
        }
    }
}

impl Config {
    fn app_dirs() -> Option<AppDirs> {
        const USE_XDG_ON_MACOS: bool = false;
        AppDirs::new(Some(APP_NAME), USE_XDG_ON_MACOS)
    }

    pub fn spotify_local_files_file(username: &str) -> Option<PathBuf> {
        AppDirs::new(Some("spotify"), false).map(|dir| {
            let path = format!("Users/{username}-user/local-files.bnk");
            dir.config_dir.join(path)
        })
    }

    pub fn cache_dir() -> Option<PathBuf> {
        Self::app_dirs().map(|dirs| dirs.cache_dir)
    }

    pub fn config_dir() -> Option<PathBuf> {
        Self::app_dirs().map(|dirs| dirs.config_dir)
    }

    fn config_path() -> Option<PathBuf> {
        Self::config_dir().map(|dir| dir.join(CONFIG_FILENAME))
    }

    /// The saved config, or the defaults when there is none or it cannot be read.
    pub fn load() -> Config {
        let Some(path) = Self::config_path() else {
            return Config::default();
        };
        let Ok(text) = fs::read_to_string(&path) else {
            return Config::default();
        };
        log::info!("loading config: {path:?}");
        match serde_json::from_str::<Config>(&text) {
            Ok(mut config) => {
                config.migrate();
                config.sanitize();
                config
            }
            Err(err) => {
                log::error!("config is unreadable, starting fresh: {err}");
                let _ = fs::copy(&path, path.with_extension("json.broken"));
                Config::default()
            }
        }
    }

    /// Moves settings from older builds onto better defaults, once.
    fn migrate(&mut self) {
        if self.settings_rev < 1 && self.fps_cap == FpsCap::Display {
            // Drawing at a 144 Hz display's full rate cost a lot of GPU for little gain.
            self.fps_cap = FpsCap::Fps60;
        }
        if self.settings_rev < 2 {
            // This was shown as "songs per request", but it cut every list short
            // at that many songs, so long playlists and Liked Songs lost the rest.
            self.paginated_limit = DEFAULT_LIST_CAP;
        }
        self.settings_rev = SETTINGS_REV;
    }

    fn sanitize(&mut self) {
        self.ui_scale = self.ui_scale.clamp(0.75, 1.75);
        self.volume = self.volume.clamp(0.0, 1.0);
        self.seek_step_secs = self.seek_step_secs.clamp(1, 60);
        self.lyrics_offset_ms = self.lyrics_offset_ms.clamp(-5000, 5000);
        self.soloist_cache_mb = self.soloist_cache_mb.clamp(256, 32768);
        self.paginated_limit = self.paginated_limit.clamp(1000, 20_000);
        self.lyrics_hide_controls_secs = self.lyrics_hide_controls_secs.clamp(1, 30);
    }

    /// Writes the config atomically, so a crash mid-write cannot lose it.
    pub fn save(&self) {
        let (Some(dir), Some(path)) = (Self::config_dir(), Self::config_path()) else {
            return;
        };
        if let Err(err) = fs::create_dir_all(&dir) {
            log::error!("cannot create the config folder: {err}");
            return;
        }
        let tmp = path.with_extension("json.tmp");
        let result = (|| -> std::io::Result<()> {
            let mut options = OpenOptions::new();
            options.write(true).create(true).truncate(true);
            #[cfg(target_family = "unix")]
            options.mode(0o600);
            let file = options.open(&tmp)?;
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, self)?;
            writer.flush()?;
            drop(writer);
            fs::rename(&tmp, &path)
        })();
        match result {
            Ok(()) => log::info!("saved config: {path:?}"),
            Err(err) => log::error!("cannot save the config: {err}"),
        }
    }

    /// A cheap way to tell whether anything changed between two moments.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(self)
            .unwrap_or_default()
            .hash(&mut hasher);
        hasher.finish()
    }

    /// Every setting back to its default, keeping the login, pins and recent searches.
    pub fn reset_keeping_login(&mut self) {
        let fresh = Config {
            credentials: self.credentials.take(),
            webapi_token: self.webapi_token.take(),
            webapi_client_id: self.webapi_client_id.take(),
            soloist_key: self.soloist_key.take(),
            soloist_path: self.soloist_path.take(),
            lastfm_session_key: self.lastfm_session_key.take(),
            lastfm_api_key: self.lastfm_api_key.take(),
            lastfm_api_secret: self.lastfm_api_secret.take(),
            pinned: std::mem::take(&mut self.pinned),
            recent_searches: std::mem::take(&mut self.recent_searches),
            window: self.window,
            maximized: self.maximized,
            last_track: self.last_track,
            last_position: self.last_position,
            ..Config::default()
        };
        *self = fresh;
    }

    /// Puts `query` on top of the recent searches. `half` is what was remembered while it was
    /// still being typed, which it takes the place of.
    pub fn remember_search(&mut self, query: &str, half: Option<&str>) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let low = query.to_lowercase();
        let half = half.map(str::to_lowercase).filter(|h| low.starts_with(h.as_str()));
        self.recent_searches.retain(|q| {
            let q = q.to_lowercase();
            q != low && Some(&q) != half.as_ref()
        });
        self.recent_searches.insert(0, query.to_string());
        self.recent_searches.truncate(RECENT_SEARCHES);
    }

    pub fn has_credentials(&self) -> bool {
        self.credentials.is_some()
    }

    pub fn store_credentials(&mut self, credentials: Credentials) {
        self.credentials = Some(credentials);
    }

    pub fn clear_credentials(&mut self) {
        self.credentials = None;
    }

    pub fn username(&self) -> Option<&str> {
        self.credentials
            .as_ref()
            .and_then(|c| c.username.as_deref())
    }

    pub fn session(&self) -> Option<SessionConfig> {
        Some(SessionConfig {
            login_creds: self.credentials.clone()?,
            proxy_url: self.proxy_url(),
        })
    }

    pub fn webapi_client_id_value(&self) -> Option<&str> {
        self.webapi_client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn webapi_token_value(&self) -> Option<&WebApiToken> {
        self.webapi_token.as_ref()
    }

    pub fn store_webapi_token(&mut self, token: WebApiToken) {
        self.webapi_token = Some(token);
    }

    pub fn clear_webapi_token(&mut self) {
        self.webapi_token = None;
    }

    pub fn soloist_key_value(&self) -> Option<&str> {
        self.soloist_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Whether songs go through Soloist rather than the built-in player.
    pub fn uses_soloist(&self) -> bool {
        match self.engine {
            Engine::Builtin => false,
            Engine::Soloist => true,
            Engine::Auto => self.soloist_key_value().is_some(),
        }
    }

    pub fn playback(&self) -> PlaybackConfig {
        PlaybackConfig {
            bitrate: self.quality.builtin_bitrate(),
            ..PlaybackConfig::default()
        }
    }

    /// The SOCKS proxy: the environment wins over the setting.
    pub fn proxy_url(&self) -> Option<String> {
        Self::proxy().or_else(|| {
            self.proxy
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
    }

    pub fn proxy() -> Option<String> {
        env::var(PROXY_ENV_VAR).map_or_else(
            |err| match err {
                VarError::NotPresent => None,
                VarError::NotUnicode(_) => {
                    log::error!("proxy URL is not a valid unicode");
                    None
                }
            },
            Some,
        )
    }

    /// Where Dynamic Lyrics are kept: the chosen folder, else the user's Music folder.
    pub fn dynamic_lyrics_dir(&self) -> PathBuf {
        match self.dynamic_dir.as_ref() {
            Some(dir) if !dir.as_os_str().is_empty() => dir.clone(),
            _ => default_dynamic_dir(),
        }
    }
}

pub fn default_dynamic_dir() -> PathBuf {
    let dirs = directories::UserDirs::new();
    dirs.as_ref()
        .and_then(|dirs| dirs.audio_dir().map(Path::to_path_buf))
        .or_else(|| dirs.as_ref().map(|dirs| dirs.home_dir().join("Music")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Psst")
        .join("Dynamic Lyrics")
}

pub fn authenticate_and_get_credentials(config: SessionConfig) -> Result<Credentials, String> {
    let connection = SessionConnection::open(config).map_err(|err| err.to_string())?;
    Ok(connection.credentials)
}

/// Total bytes under `path`, or zero when it does not exist.
pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(_) => entry.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum Engine {
    /// Soloist when a key is set, otherwise the built-in player.
    #[default]
    Auto,
    Soloist,
    Builtin,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum AudioQuality {
    Low,
    Normal,
    #[default]
    High,
    VeryHigh,
    Lossless,
}

impl AudioQuality {
    pub const ALL: [AudioQuality; 5] = [
        AudioQuality::Low,
        AudioQuality::Normal,
        AudioQuality::High,
        AudioQuality::VeryHigh,
        AudioQuality::Lossless,
    ];

    /// The built-in player tops out at 320 kbit/s Vorbis.
    pub fn builtin_bitrate(self) -> usize {
        match self {
            AudioQuality::Low => 96,
            AudioQuality::Normal => 160,
            _ => 320,
        }
    }

    /// Soloist's `audio.play_bitrate_enumeration` value.
    pub fn soloist_enumeration(self) -> u8 {
        match self {
            AudioQuality::Low => 1,
            AudioQuality::Normal => 2,
            AudioQuality::High => 3,
            AudioQuality::VeryHigh => 4,
            AudioQuality::Lossless => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AudioQuality::Low => "Low",
            AudioQuality::Normal => "Normal",
            AudioQuality::High => "High",
            AudioQuality::VeryHigh => "Very high",
            AudioQuality::Lossless => "Lossless",
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum LyricsMode {
    /// Dynamic when the song has been processed, Simple otherwise.
    #[default]
    Auto,
    Simple,
    Dynamic,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum LyricsSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl LyricsSize {
    pub fn scale(self) -> f32 {
        match self {
            LyricsSize::Small => 0.82,
            LyricsSize::Medium => 1.0,
            LyricsSize::Large => 1.22,
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum Intensity {
    Calm,
    #[default]
    Balanced,
    Wild,
}

impl Intensity {
    pub fn factor(self) -> f32 {
        match self {
            Intensity::Calm => 0.55,
            Intensity::Balanced => 1.0,
            Intensity::Wild => 1.45,
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum Accent {
    #[default]
    FromArtwork,
    Ember,
    Lagoon,
    Moss,
    Iris,
    Bone,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum FpsCap {
    Fps30,
    #[default]
    Fps60,
    Display,
}

impl FpsCap {
    pub fn hz(self, display_hz: f64) -> f64 {
        match self {
            FpsCap::Fps30 => 30.0_f64.min(display_hz),
            FpsCap::Fps60 => 60.0_f64.min(display_hz),
            FpsCap::Display => display_hz,
        }
    }
}

/// The lyrics' frame rate while Psst is in the background.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum Unfocused {
    Fps15,
    #[default]
    Fps30,
    /// The same rate as in the foreground.
    Same,
}

impl Unfocused {
    pub fn hz(self, focused_hz: f64) -> f64 {
        match self {
            Unfocused::Fps15 => 15.0_f64.min(focused_hz),
            Unfocused::Fps30 => 30.0_f64.min(focused_hz),
            Unfocused::Same => focused_hz,
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
pub enum GpuPower {
    #[default]
    LowPower,
    HighPerformance,
}

/// A playlist, album or artist kept in the library strip.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub kind: PinKind,
    pub id: String,
    pub name: String,
    pub image: Option<String>,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PinKind {
    Playlist,
    Album,
    Artist,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_searches_keep_whole_words_once() {
        let mut config = Config::default();
        let mut half: Option<String> = None;
        for typed in ["pap", "paper la", "paper lanterns"] {
            config.remember_search(typed, half.as_deref());
            half = Some(typed.into());
        }
        assert_eq!(config.recent_searches, ["paper lanterns"]);
        // Another time, a longer name does not push out the shorter one.
        config.remember_search("Paper", None);
        config.remember_search("Paper Lanterns", None);
        config.remember_search("  ", None);
        assert_eq!(config.recent_searches, ["Paper Lanterns", "Paper"]);
        for i in 0..40 {
            config.remember_search(&format!("song {i}"), None);
        }
        assert_eq!((config.recent_searches.len(), config.recent_searches[0].as_str()), (RECENT_SEARCHES, "song 39"));
        // Resetting the settings is not about them.
        config.reset_keeping_login();
        assert_eq!(config.recent_searches.len(), RECENT_SEARCHES);
    }

    /// A config as the druid builds wrote it: signing in and the Soloist key must survive.
    #[test]
    fn reads_configs_from_older_builds() {
        let old = r#"{
            "credentials": {"username": "someone", "auth_data": "token", "auth_type": 1},
            "audio_quality": "High",
            "theme": "Dark",
            "volume": 0.6,
            "last_route": {"PlaylistDetail": {"id": "x", "name": "y"}},
            "last_track": "4uLU6hMCjMI75M1A2tKUQC",
            "last_episode": null,
            "last_position": {"secs": 12, "nanos": 0},
            "queue_behavior": "Random",
            "show_track_cover": true,
            "window_size": {"width": 1200.0, "height": 800.0},
            "slider_scroll_scale": {"scale": 1.0},
            "sort_order": "Ascending",
            "sort_criteria": "DateAdded",
            "paginated_limit": 500,
            "seek_duration": 10,
            "lastfm_session_key": null,
            "lastfm_api_key": null,
            "lastfm_api_secret": null,
            "lastfm_enable": false,
            "webapi_client_id": "client",
            "soloist_key": "key",
            "soloist_path": null,
            "webapi_token": {"access_token": "a", "refresh_token": "r", "expires_at": 1}
        }"#;
        let mut config: Config = serde_json::from_str(old).expect("old config parses");
        assert_eq!(config.settings_rev, 0);
        config.migrate();
        assert_eq!(config.fps_cap, FpsCap::Fps60);
        assert_eq!(config.unfocused_fps, Unfocused::Fps30);
        assert_eq!(config.settings_rev, SETTINGS_REV);
        assert_eq!(config.paginated_limit, DEFAULT_LIST_CAP);
        assert!(config.has_credentials());
        assert_eq!(config.soloist_key_value(), Some("key"));
        assert_eq!(config.webapi_client_id.as_deref(), Some("client"));
        assert!(config.webapi_token_value().is_some());
        assert_eq!(config.quality, AudioQuality::High);
        assert_eq!(config.queue_behavior, QueueBehavior::Random);
        assert!((config.volume - 0.6).abs() < 1e-9);
    }
}
