//! A GPU-drawn karaoke lyrics window for Psst.
//!
//! Psst starts it as a child process and talks to it over stdin and stdout (see [`ipc`]). The
//! window draws everything on the GPU and paces its frames so it costs almost no CPU, even next
//! to a game.

pub mod align;
mod app;
mod atlas;
mod clock;
mod contour;
mod cover;
mod demo;
mod gpu;
pub mod ipc;
pub mod kinetic;
pub mod light;
mod model;
mod platform;
mod scene;
mod sdf;
mod settings;
mod shaders;
mod shot;
pub mod space;
mod spring;
mod stage;
mod text;
mod timer;
pub mod tongue;
mod upload;

pub use app::{run, Mode, Options};

/// The argument Psst starts its own executable with to run the lyrics window.
pub const WINDOW_FLAG: &str = "--lyrics-window";
pub use contour::{contour, CONTOUR};
pub use cover::{decode_photo, keep_photo, placeholder as placeholder_cover, Cover, KeptPhoto, Photo};
pub use ipc::{LyricLine, LyricsPayload, LyricsStatus, TrackInfo};
pub use kinetic::Kinetic;
pub use model::{Focus, Song};
pub use shot::{bench, crew_sheet, singer_sheet, film_audit, film_bench, film_cost, film_load, film_sheet, screenshot, FilmShot, Shot};
pub use stage::{decode_cover, wide, Foot, Stage, StageAction, StageParts};
pub use text::{TextEngine, DISPLAY_FACE, POSTER_FACE};
pub use timer::GpuTimer;
