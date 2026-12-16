//! Window preferences, kept between runs as a small JSON file.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Frame rate caps that `L` cycles through; 0 follows the display.
pub const FPS_CHOICES: [u32; 4] = [30, 60, 120, 0];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Frame rate cap while words are being sung; 0 follows the display.
    pub fps: u32,
    /// Shifts the lyrics against the audio, in milliseconds (positive shows them later).
    pub offset_ms: i32,
    pub on_top: bool,
    pub fullscreen: bool,
    pub maximized: bool,
    /// Inner size, logical pixels.
    pub width: f64,
    pub height: f64,
    /// Outer position, physical pixels.
    pub x: Option<i32>,
    pub y: Option<i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fps: 60,
            offset_ms: 0,
            on_top: false,
            fullscreen: false,
            maximized: false,
            width: 1280.0,
            height: 760.0,
            x: None,
            y: None,
        }
    }
}

impl Settings {
    pub fn load(path: Option<&Path>) -> Settings {
        let Some(path) = path else {
            return Settings::default();
        };
        let mut settings: Settings = match fs::read_to_string(path) {
            Ok(json) => serde_json::from_str(&json).unwrap_or_else(|err| {
                log::warn!("lyrics window: ignoring {}: {err}", path.display());
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        settings.sanitize();
        settings
    }

    pub fn save(&self, path: Option<&Path>) {
        let Some(path) = path else {
            return;
        };
        let result = serde_json::to_string_pretty(self)
            .map_err(std::io::Error::other)
            .and_then(|json| {
                if let Some(dir) = path.parent() {
                    fs::create_dir_all(dir)?;
                }
                // Write then rename, so a crash never leaves half a file.
                let temporary: PathBuf = path.with_extension("json.tmp");
                fs::write(&temporary, json)?;
                fs::rename(&temporary, path)
            });
        if let Err(err) = result {
            log::warn!("lyrics window: cannot save {}: {err}", path.display());
        }
    }

    fn sanitize(&mut self) {
        if !FPS_CHOICES.contains(&self.fps) {
            self.fps = 60;
        }
        self.offset_ms = self.offset_ms.clamp(-5000, 5000);
        if !(self.width.is_finite() && self.height.is_finite()) {
            self.width = 1280.0;
            self.height = 760.0;
        }
        self.width = self.width.clamp(420.0, 16384.0);
        self.height = self.height.clamp(320.0, 16384.0);
    }

    /// The next frame rate cap after the current one.
    pub fn cycle_fps(&mut self) -> u32 {
        let index = FPS_CHOICES.iter().position(|f| *f == self.fps).unwrap_or(0);
        self.fps = FPS_CHOICES[(index + 1) % FPS_CHOICES.len()];
        self.fps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_repairs_bad_values() {
        let dir = std::env::temp_dir().join(format!("psst-lyrics-test-{}", std::process::id()));
        let path = dir.join("lyrics-window.json");
        let settings = Settings {
            fps: 120,
            offset_ms: -250,
            on_top: true,
            x: Some(-1900),
            y: Some(40),
            ..Settings::default()
        };
        settings.save(Some(&path));
        assert_eq!(Settings::load(Some(&path)), settings);

        fs::write(&path, r#"{"fps": 7, "offset_ms": 999999, "width": 5}"#).unwrap();
        let repaired = Settings::load(Some(&path));
        assert_eq!(repaired.fps, 60);
        assert_eq!(repaired.offset_ms, 5000);
        assert_eq!(repaired.width, 420.0);
        assert_eq!(repaired.height, 760.0, "missing fields take defaults");

        fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(Some(&path)), Settings::default());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn frame_rate_cycles_through_the_choices() {
        let mut settings = Settings::default();
        let seen: Vec<u32> = (0..4).map(|_| settings.cycle_fps()).collect();
        assert_eq!(seen, vec![120, 0, 30, 60]);
    }
}
