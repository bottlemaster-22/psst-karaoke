//! A GPU-drawn karaoke lyrics window for Psst.
//!
//! Psst starts it as a child process and talks to it over stdin and stdout (see [`ipc`]). The
//! window draws everything on the GPU and paces its frames so it costs almost no CPU, even next
//! to a game.

mod app;
mod atlas;
mod clock;
mod cover;
mod demo;
mod gpu;
pub mod ipc;
mod model;
mod platform;
mod scene;
mod sdf;
mod settings;
mod shot;
mod spring;
mod text;

pub use app::{run, Mode, Options};

/// The argument Psst starts its own executable with to run the lyrics window.
pub const WINDOW_FLAG: &str = "--lyrics-window";
pub use shot::{bench, screenshot, Shot};
