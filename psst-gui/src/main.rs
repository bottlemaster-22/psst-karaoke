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
mod scripts;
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

/// The log file in the settings folder, next to the one from the run before.
pub const LOG_FILE: &str = "psst.log";

/// Writes the log to the console and to the log file, so it can be read on Windows too.
struct Tee {
    file: Option<std::fs::File>,
}

impl std::io::Write for Tee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Some(file) = &mut self.file {
            if file.write_all(buf).is_err() {
                self.file = None;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stderr().flush();
        if let Some(file) = &mut self.file {
            let _ = file.flush();
        }
        Ok(())
    }
}

/// Starts this run's log file, keeping the last run's as `psst.old.log`.
fn log_file() -> Option<std::fs::File> {
    let dir = Config::config_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(LOG_FILE);
    let _ = std::fs::rename(&path, dir.join("psst.old.log"));
    std::fs::File::create(path).ok()
}

fn main() {
    Builder::from_env(
        Env::new()
            .filter_or(ENV_LOG, "info,wgpu_core=warn,wgpu_hal=warn,naga=warn")
            .write_style(ENV_LOG_STYLE),
    )
    .target(env_logger::Target::Pipe(Box::new(Tee { file: log_file() })))
    .init();
    log::info!("psst {} starting", env!("CARGO_PKG_VERSION"));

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
