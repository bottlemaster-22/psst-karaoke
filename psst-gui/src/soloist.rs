//! Plays through Spotify Soloist, Spotify's own headless Connect player, for accounts whose
//! audio keys Spotify refuses to Psst's player. Psst starts the user's `soloist` binary with
//! their API key and drives it through the Web API's Connect player endpoints.

use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use druid::{im::Vector, ExtEventSink, Target, WidgetId};
use psst_core::item_id::{ItemId, ItemIdType};
use serde_json::json;

use crate::{
    cmd,
    data::{Config, QueueEntry},
    error::Error,
    webapi::WebApi,
};

/// The name Soloist shows in Spotify's device list.
pub const DEVICE_NAME: &str = "Psst";

pub enum Remote {
    Play { uris: Vec<String>, offset: usize },
    Pause,
    Resume,
    Toggle,
    Next,
    Previous,
    Seek(u64),
    Volume(u8),
}

pub struct Soloist {
    child: Child,
    pid_file: PathBuf,
    remote: Sender<Remote>,
}

/// The Soloist binary and API key the config asks for, once a key is set.
pub fn wanted(config: &Config) -> Option<(String, String)> {
    let key = config.soloist_key.as_deref().map(str::trim).filter(|key| !key.is_empty())?;
    let path = config
        .soloist_path
        .as_deref()
        .map(|path| path.trim().trim_matches('"'))
        .filter(|path| !path.is_empty());
    let exe = match path {
        Some(path) => path.to_string(),
        None => default_binary()?.to_string_lossy().into_owned(),
    };
    Some((exe, key.to_string()))
}

/// `soloist.exe` (or `soloist`) next to Psst's own executable.
fn default_binary() -> Option<PathBuf> {
    let name = if cfg!(windows) { "soloist.exe" } else { "soloist" };
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

impl Soloist {
    pub fn start(exe: &str, key: &str, sink: ExtEventSink, widget: WidgetId) -> io::Result<Self> {
        let dir = Config::config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("soloist");
        fs::create_dir_all(dir.join("data"))?;
        fs::create_dir_all(dir.join("cache"))?;
        let pid_file = dir.join("psst-soloist.pid");
        kill_orphan(&pid_file, exe);

        let log = File::create(dir.join("soloist.log"))?;
        let mut command = Command::new(exe);
        command
            .arg("-n")
            .arg(DEVICE_NAME)
            .arg("-k")
            .arg(key)
            .arg("-D")
            .arg(dir.join("data"))
            .arg("-C")
            .arg(dir.join("cache"))
            .args(["-z", "2048"])
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        quiet(&mut command);
        let child = command.spawn()?;
        let _ = fs::write(&pid_file, child.id().to_string());
        log::info!("soloist: started {exe} (pid {})", child.id());

        let (remote, inbox) = crossbeam_channel::unbounded();
        let log_path = dir.join("soloist.log");
        thread::Builder::new()
            .name("soloist-remote".into())
            .spawn(move || remote_loop(inbox, sink, widget, log_path))?;
        Ok(Self {
            child,
            pid_file,
            remote,
        })
    }

    pub fn send(&self, remote: Remote) {
        let _ = self.remote.send(remote);
    }

    pub fn play(&self, items: &Vector<QueueEntry>, position: usize) {
        let mut uris = Vec::new();
        let mut offset = 0;
        let start = position.saturating_sub(50);
        for (index, entry) in items.iter().enumerate().skip(start).take(300) {
            let id = entry.item.id();
            let kind = match id.id_type {
                ItemIdType::Track => "track",
                ItemIdType::Podcast => "episode",
                _ => continue,
            };
            if index == position {
                offset = uris.len();
            }
            uris.push(format!("spotify:{kind}:{}", id.to_base62()));
        }
        if !uris.is_empty() {
            self.send(Remote::Play { uris, offset });
        }
    }
}

impl Drop for Soloist {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_file(&self.pid_file);
    }
}

/// Stops a Soloist that a Psst which did not quit cleanly left running.
fn kill_orphan(pid_file: &Path, exe: &str) {
    let Some(pid) = fs::read_to_string(pid_file)
        .ok()
        .and_then(|pid| pid.trim().parse::<u32>().ok())
    else {
        return;
    };
    let _ = fs::remove_file(pid_file);
    #[cfg(windows)]
    {
        let image = Path::new(exe)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "soloist.exe".into());
        let mut kill = Command::new("taskkill");
        kill.args(["/F", "/PID", &pid.to_string(), "/FI"])
            .arg(format!("IMAGENAME eq {image}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        quiet(&mut kill);
        let _ = kill.status();
    }
    #[cfg(not(windows))]
    let _ = (pid, exe);
}

/// No console window for a child on Windows.
fn quiet(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn remote_loop(inbox: Receiver<Remote>, sink: ExtEventSink, widget: WidgetId, log_path: PathBuf) {
    let api = WebApi::global();
    let submit = |selector, payload| {
        let _ = sink.submit_command(selector, payload, Target::Widget(widget));
    };
    let mut device: Option<String> = None;
    let mut queue: Vec<Remote> = Vec::new();
    let mut shown: Option<(ItemId, bool)> = None;
    let mut told = false;
    let mut wait = Duration::from_secs(1);
    loop {
        match inbox.recv_timeout(wait) {
            Ok(remote) => {
                queue.push(remote);
                queue.extend(inbox.try_iter());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if device.is_none() {
            if queue.is_empty() {
                continue;
            }
            device = find_device(&api);
            if device.is_none() {
                if !told {
                    told = true;
                    let _ = sink.submit_command(
                        cmd::PLAYBACK_LOAD_FAILED,
                        format!(
                            "Soloist isn't in your Spotify devices yet. First time: open Spotify on \
                             your phone or another computer on this network, open the device list and \
                             pick \"{DEVICE_NAME}\" once. Still missing? See {}",
                            log_path.display()
                        ),
                        Target::Widget(widget),
                    );
                }
                // Keep the newest play and what came after it for when Soloist shows up.
                if let Some(last) = queue.iter().rposition(|r| matches!(r, Remote::Play { .. })) {
                    queue.drain(..last);
                }
                wait = Duration::from_secs(2);
                continue;
            }
            told = false;
        }
        let id = device.clone().unwrap_or_default();
        let playing = shown.is_some_and(|(_, playing)| playing);
        for remote in queue.drain(..) {
            if let Err(err) = run(&api, &id, remote, playing) {
                log::warn!("soloist: command failed: {err}");
                if matches!(err, Error::WebApiStatus(404)) {
                    device = None;
                }
            }
        }
        match poll(&api, &id) {
            Ok(Some((item, progress, playing))) => {
                let progress = Duration::from_millis(progress);
                match shown {
                    Some((shown_item, was_playing)) if shown_item == item => {
                        if playing != was_playing {
                            let selector = if playing {
                                cmd::PLAYBACK_RESUMING
                            } else {
                                cmd::PLAYBACK_PAUSING
                            };
                            submit(selector, ());
                        }
                    }
                    _ => {
                        let _ = sink.submit_command(
                            cmd::PLAYBACK_PLAYING,
                            (item, progress),
                            Target::Widget(widget),
                        );
                        if !playing {
                            submit(cmd::PLAYBACK_PAUSING, ());
                        }
                    }
                }
                let _ = sink.submit_command(cmd::PLAYBACK_PROGRESS, progress, Target::Widget(widget));
                shown = Some((item, playing));
                wait = Duration::from_millis(if playing { 1000 } else { 3000 });
            }
            Ok(None) => {
                if let Some((item, true)) = shown {
                    submit(cmd::PLAYBACK_PAUSING, ());
                    shown = Some((item, false));
                }
                wait = Duration::from_secs(3);
            }
            Err(err) => {
                log::warn!("soloist: cannot read playback: {err}");
                wait = Duration::from_secs(3);
            }
        }
    }
}

fn find_device(api: &WebApi) -> Option<String> {
    let devices = api.player_request("GET", "/devices", None).ok()??;
    let device = devices["devices"].as_array()?.iter().find(|device| {
        device["name"]
            .as_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(DEVICE_NAME))
    })?;
    device["id"].as_str().map(String::from)
}

fn run(api: &WebApi, device: &str, remote: Remote, playing: bool) -> Result<(), Error> {
    let on = format!("device_id={device}");
    let (method, path, body) = match remote {
        Remote::Play { uris, offset } => (
            "PUT",
            format!("/play?{on}"),
            Some(json!({ "uris": uris, "offset": { "position": offset } })),
        ),
        Remote::Pause => ("PUT", format!("/pause?{on}"), None),
        Remote::Toggle if playing => ("PUT", format!("/pause?{on}"), None),
        Remote::Resume | Remote::Toggle => ("PUT", format!("/play?{on}"), None),
        Remote::Next => ("POST", format!("/next?{on}"), None),
        Remote::Previous => ("POST", format!("/previous?{on}"), None),
        Remote::Seek(ms) => ("PUT", format!("/seek?position_ms={ms}&{on}"), None),
        Remote::Volume(percent) => ("PUT", format!("/volume?volume_percent={percent}&{on}"), None),
    };
    api.player_request(method, &path, body).map(drop)
}

/// What Soloist plays: the item, where in it, and whether it is playing.
fn poll(api: &WebApi, device: &str) -> Result<Option<(ItemId, u64, bool)>, Error> {
    let Some(state) = api.player_request("GET", "?additional_types=episode", None)? else {
        return Ok(None);
    };
    if state["device"]["id"].as_str() != Some(device) {
        return Ok(None);
    }
    let item = &state["item"];
    let id_type = if item["type"] == "episode" {
        ItemIdType::Podcast
    } else {
        ItemIdType::Track
    };
    let Some(id) = item["id"]
        .as_str()
        .and_then(|id| ItemId::from_base62(id, id_type))
    else {
        return Ok(None);
    };
    Ok(Some((
        id,
        state["progress_ms"].as_u64().unwrap_or(0),
        state["is_playing"].as_bool().unwrap_or(false),
    )))
}
