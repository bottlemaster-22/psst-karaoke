#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(clippy::new_without_default, clippy::type_complexity)]

mod app;
mod data;
#[cfg(feature = "demo")]
mod demo;
mod dynamic;
mod engine;
mod error;
mod icons;
mod listen;
mod perf;
mod platform;
mod shell;
mod theme;
// Songs are taped only on Windows, and timed only with the `voice` feature.
#[cfg_attr(not(all(windows, feature = "voice")), allow(dead_code))]
mod voice;
mod webapi;

use env_logger::{Builder, Env};

use crate::data::Config;

const ENV_LOG: &str = "PSST_LOG";
const ENV_LOG_STYLE: &str = "PSST_LOG_STYLE";

fn main() {
    Builder::from_env(
        Env::new()
            .filter_or(ENV_LOG, "info,wgpu_core=warn,wgpu_hal=warn,naga=warn")
            .write_style(ENV_LOG_STYLE),
    )
    .init();

    let config = Config::load();
    if let Err(err) = shell::run(config) {
        log::error!("{err}");
        show_fatal(&err);
        std::process::exit(1);
    }
}

/// Psst has no console on Windows: a failure to start must still be seen.
fn show_fatal(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let text = wide(&format!("Psst could not start.\n\n{message}"));
        let title = wide("Psst");
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("Psst could not start: {message}");
}
