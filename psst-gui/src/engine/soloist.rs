//! Plays through Spotify Soloist, Spotify's own headless Connect player, for accounts whose
//! audio keys Spotify refuses to Psst's player.
//!
//! Psst starts the user's `soloist` binary with their API key, reads what it logs, and drives
//! it over its local WebSocket, which also reports the exact playback position. Starting a
//! list or an album goes through the Web API's Connect endpoints.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

use super::{id_from_uri, uri, Command, EngineEvent, Notify, Repeat};
use crate::{data::Config, error::Error, webapi::WebApi};

/// The name Soloist shows in Spotify's device list.
pub const DEVICE_NAME: &str = "Psst";
const CDN: &str = "https://soloist-builds.spotifycdn.com/";
const STALE_FILES: [&str; 3] = ["ws.addr", "ws.port", "soloist.pid"];
const PREFS_MARKER: &str = ".psst-prefs";

/// What Soloist is up to, for the interface.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Starting,
    /// Soloist waits to be picked once from another Spotify app on this network.
    NeedsPairing,
    Ready,
    LoginFailed,
    Expired,
    ExpiresIn(u32, String),
    AnotherSession,
    Restarting(String),
    Exited(String),
    Quality(Quality),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Quality {
    pub codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub bitrate: Option<u32>,
}

impl Quality {
    pub fn label(&self) -> Option<String> {
        let codec = self.codec.as_deref()?;
        Some(match codec {
            "flac" => match self.sample_rate {
                Some(rate) if rate != 44100 => format!("FLAC {:.1} kHz", rate as f32 / 1000.0),
                _ => "LOSSLESS".to_string(),
            },
            other => match self.bitrate {
                Some(bits) if bits > 0 => format!("{} {}", other.to_ascii_uppercase(), bits / 1000),
                _ => other.to_ascii_uppercase(),
            },
        })
    }
}

enum Ctl {
    Run(Command),
    Prefs { enumeration: u8, normalize: bool },
    Restart,
    Shutdown,
}

#[derive(Default)]
struct Shared {
    port: Option<u16>,
    logged_in: bool,
    shutting_down: bool,
    restart: bool,
    prefs: (u8, bool),
}

pub struct Soloist {
    control: Sender<Ctl>,
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Child>>>,
}

/// The Soloist binary and API key the config asks for, once a key is set.
pub fn wanted(config: &Config) -> Option<(PathBuf, String)> {
    let key = config.soloist_key_value()?;
    let path = config
        .soloist_path
        .as_deref()
        .map(|path| path.trim().trim_matches('"'))
        .filter(|path| !path.is_empty());
    let exe = match path {
        Some(path) => PathBuf::from(path),
        None => default_binary()?,
    };
    Some((exe, key.to_string()))
}

/// `soloist.exe` next to Psst's own executable, else the one Psst downloaded.
pub fn default_binary() -> Option<PathBuf> {
    let next_to_us = std::env::current_exe().ok()?.parent()?.join(binary_name());
    if next_to_us.is_file() {
        return Some(next_to_us);
    }
    downloaded_binary().or(Some(next_to_us))
}

fn binary_name() -> &'static str {
    if cfg!(windows) {
        "soloist.exe"
    } else {
        "soloist"
    }
}

pub fn home() -> PathBuf {
    Config::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("soloist")
}

fn downloaded_binary() -> Option<PathBuf> {
    let root = home().join("bin");
    let mut builds: Vec<PathBuf> = fs::read_dir(&root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    builds.sort();
    builds
        .into_iter()
        .rev()
        .find_map(|dir| find_binary(&dir, 3))
}

impl Soloist {
    pub fn start(
        exe: PathBuf,
        key: String,
        config: &Config,
        events: Sender<EngineEvent>,
        notify: Notify,
    ) -> Result<Self, String> {
        if !exe.is_file() {
            return Err(format!(
                "Soloist isn't at {}. Download it in Settings → Playback, or set its path.",
                exe.display()
            ));
        }
        let dir = home();
        fs::create_dir_all(dir.join("data")).map_err(|err| err.to_string())?;
        fs::create_dir_all(dir.join("cache")).map_err(|err| err.to_string())?;
        let shared = Arc::new(Mutex::new(Shared {
            prefs: (config.quality.soloist_enumeration(), config.normalize),
            ..Shared::default()
        }));
        let child = Arc::new(Mutex::new(None));
        let (control, inbox) = crossbeam_channel::unbounded();
        let emit: Emit = {
            let events = events.clone();
            let notify = notify.clone();
            Arc::new(move |event| {
                let _ = events.send(event);
                notify();
            })
        };
        let plan = Plan {
            exe,
            key,
            dir: dir.clone(),
            cache_mb: config.soloist_cache_mb,
            volume: (config.volume * 100.0).round().clamp(0.0, 100.0) as u8,
        };
        {
            let shared = shared.clone();
            let child = child.clone();
            let emit = emit.clone();
            let control = control.clone();
            thread::Builder::new()
                .name("soloist-process".into())
                .spawn(move || supervise(plan, shared, child, emit, control))
                .map_err(|err| err.to_string())?;
        }
        {
            let shared = shared.clone();
            let emit = emit.clone();
            let data = dir.join("data");
            let child = child.clone();
            thread::Builder::new()
                .name("soloist-control".into())
                .spawn(move || control_loop(inbox, shared, child, emit, data))
                .map_err(|err| err.to_string())?;
        }
        Ok(Self {
            control,
            shared,
            child,
        })
    }

    pub fn run(&self, command: Command) {
        let _ = self.control.send(Ctl::Run(command));
    }

    /// Streams at `config`'s quality: Soloist reads it at start, so it restarts if needed.
    pub fn configure(&self, config: &Config) {
        let _ = self.control.send(Ctl::Prefs {
            enumeration: config.quality.soloist_enumeration(),
            normalize: config.normalize,
        });
    }

    pub fn restart(&self) {
        let _ = self.control.send(Ctl::Restart);
    }
}

impl Drop for Soloist {
    fn drop(&mut self) {
        self.shared.lock().shutting_down = true;
        let _ = self.control.send(Ctl::Shutdown);
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

type Emit = Arc<dyn Fn(EngineEvent) + Send + Sync>;

struct Plan {
    exe: PathBuf,
    key: String,
    dir: PathBuf,
    cache_mb: u32,
    volume: u8,
}

/// Starts Soloist, reads its log, and starts it again when it falls over.
fn supervise(
    plan: Plan,
    shared: Arc<Mutex<Shared>>,
    child_slot: Arc<Mutex<Option<Child>>>,
    emit: Emit,
    control: Sender<Ctl>,
) {
    let data = plan.dir.join("data");
    let mut failures: Vec<Instant> = Vec::new();
    loop {
        emit(EngineEvent::Soloist(Note::Starting));
        kill_orphan(&data);
        for name in STALE_FILES {
            let _ = fs::remove_file(data.join(name));
        }
        {
            let mut s = shared.lock();
            s.port = None;
            s.logged_in = false;
            s.restart = false;
        }
        let mut command = Process::new(&plan.exe);
        command
            .arg("-n")
            .arg(DEVICE_NAME)
            .arg("-k")
            .arg(&plan.key)
            .arg("-D")
            .arg(&data)
            .arg("-C")
            .arg(plan.dir.join("cache"))
            .arg("-z")
            .arg(plan.cache_mb.to_string())
            .arg("-i")
            .arg(plan.volume.to_string())
            .args(["-w", "127.0.0.1:0", "-v"])
            .current_dir(&plan.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        quiet(&mut command);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                emit(EngineEvent::Soloist(Note::Exited(format!(
                    "Soloist would not start from {}: {err}",
                    plan.exe.display()
                ))));
                return;
            }
        };
        log::info!(
            "soloist: started {} (pid {})",
            plan.exe.display(),
            child.id()
        );
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *child_slot.lock() = Some(child);

        let log = Arc::new(Mutex::new(File::create(plan.dir.join("soloist.log")).ok()));
        if let Some(stderr) = stderr {
            let log = log.clone();
            let key = plan.key.clone();
            let _ = thread::Builder::new()
                .name("soloist-stderr".into())
                .spawn(move || {
                    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                        write_log(&log, &line, &key);
                    }
                });
        }
        let mut quality = Quality::default();
        let mut verdict: Option<Note> = None;
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                write_log(&log, &line, &plan.key);
                let Some(event) = parse_line(&strip_ansi(&line)) else {
                    continue;
                };
                match event {
                    LogEvent::Ready => {
                        shared.lock().logged_in = true;
                        emit(EngineEvent::Soloist(Note::Ready));
                        let _ = control.send(Ctl::Prefs {
                            enumeration: shared.lock().prefs.0,
                            normalize: shared.lock().prefs.1,
                        });
                    }
                    LogEvent::WsListening(port) => {
                        shared.lock().port = Some(port);
                    }
                    LogEvent::WaitingForLogin => emit(EngineEvent::Soloist(Note::NeedsPairing)),
                    LogEvent::LoginFailed => verdict = Some(Note::LoginFailed),
                    LogEvent::Expired => verdict = Some(Note::Expired),
                    LogEvent::AnotherSession => verdict = Some(Note::AnotherSession),
                    LogEvent::ExpiresIn(count, unit) => {
                        emit(EngineEvent::Soloist(Note::ExpiresIn(count, unit)))
                    }
                    LogEvent::Codec(codec) => {
                        quality.codec = Some(codec);
                        emit(EngineEvent::Soloist(Note::Quality(quality.clone())));
                    }
                    LogEvent::SampleRate(rate) => {
                        quality.sample_rate = Some(rate);
                        emit(EngineEvent::Soloist(Note::Quality(quality.clone())));
                    }
                    LogEvent::Bitrate(bits) => {
                        quality.bitrate = Some(bits);
                        emit(EngineEvent::Soloist(Note::Quality(quality.clone())));
                    }
                }
            }
        }
        // Stdout closed: Soloist is gone or going.
        let finished = child_slot.lock().take();
        let status = finished.and_then(|mut child| child.wait().ok());
        let (stopping, restart) = {
            let s = shared.lock();
            (s.shutting_down, s.restart)
        };
        if stopping {
            return;
        }
        if restart {
            continue;
        }
        let code = status.and_then(|status| status.code());
        let note = match (verdict, code) {
            (Some(note), _) => note,
            (None, Some(10)) => Note::Expired,
            (None, code) => Note::Exited(match code {
                Some(code) => format!("Soloist stopped (exit code {code})."),
                None => "Soloist stopped.".to_string(),
            }),
        };
        let fatal = matches!(note, Note::LoginFailed | Note::Expired);
        emit(EngineEvent::Soloist(note));
        if fatal {
            return;
        }
        failures.retain(|at| at.elapsed() < Duration::from_secs(90));
        failures.push(Instant::now());
        if failures.len() > 3 {
            return;
        }
        thread::sleep(Duration::from_secs(2 * failures.len() as u64));
        if shared.lock().shutting_down {
            return;
        }
    }
}

fn write_log(log: &Mutex<Option<File>>, line: &str, key: &str) {
    if let Some(file) = log.lock().as_mut() {
        let line = if key.is_empty() {
            line.to_string()
        } else {
            line.replace(key, "***")
        };
        let _ = writeln!(file, "{line}");
    }
}

/// Talks to Soloist: WebSocket commands and events, Web API calls for loading.
fn control_loop(
    inbox: Receiver<Ctl>,
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Child>>>,
    emit: Emit,
    data: PathBuf,
) {
    let api = WebApi::global();
    let mut socket: Option<WebSocket<MaybeTlsStream<TcpStream>>> = None;
    let mut connected_port: Option<u16> = None;
    let mut device: Option<String> = None;
    let mut waiting: Vec<Command> = Vec::new();
    let mut state = Live::default();
    let mut last_connect_try = Instant::now() - Duration::from_secs(10);
    let mut told_pairing = false;
    loop {
        // Commands first, so clicks feel immediate.
        let ctl = if socket.is_some() {
            inbox.try_recv().ok()
        } else {
            match inbox.recv_timeout(Duration::from_millis(250)) {
                Ok(ctl) => Some(ctl),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        match ctl {
            Some(Ctl::Shutdown) => return,
            Some(Ctl::Restart) => {
                socket = None;
                connected_port = None;
                restart_child(&shared, &child);
            }
            Some(Ctl::Prefs {
                enumeration,
                normalize,
            }) => {
                shared.lock().prefs = (enumeration, normalize);
                if shared.lock().logged_in && apply_prefs(&data, enumeration, normalize) {
                    emit(EngineEvent::Soloist(Note::Restarting(
                        "Applying the streaming quality".into(),
                    )));
                    socket = None;
                    connected_port = None;
                    restart_child(&shared, &child);
                }
            }
            Some(Ctl::Run(command)) => waiting.push(command),
            None => {}
        }

        // Connect once Soloist says where it listens.
        let port = shared.lock().port.or_else(|| {
            fs::read_to_string(data.join("ws.port"))
                .ok()
                .and_then(|port| port.trim().parse().ok())
        });
        if port != connected_port {
            socket = None;
            connected_port = None;
        }
        if let Some(port) = port
            .filter(|_| socket.is_none() && last_connect_try.elapsed() > Duration::from_millis(400))
        {
            last_connect_try = Instant::now();
            match tungstenite::connect(format!("ws://127.0.0.1:{port}")) {
                Ok((ws, _)) => {
                    if let MaybeTlsStream::Plain(stream) = ws.get_ref() {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(40)));
                        let _ = stream.set_nodelay(true);
                    }
                    log::info!("soloist: connected to its WebSocket on port {port}");
                    socket = Some(ws);
                    connected_port = Some(port);
                }
                Err(err) => log::debug!("soloist: WebSocket not ready: {err}"),
            }
        }

        // Run what waits.
        if !waiting.is_empty() {
            let mut keep = Vec::new();
            for command in waiting.drain(..) {
                match run(&api, &mut socket, &mut device, &command) {
                    Ok(()) => {}
                    Err(RunError::NoDevice) => keep.push(command),
                    Err(RunError::Failed(message)) => {
                        log::warn!("soloist: {message}");
                        emit(EngineEvent::Failed {
                            item: None,
                            message,
                            unplayable: false,
                        });
                    }
                }
            }
            if !keep.is_empty() {
                // Keep only the newest load and what came after it.
                if let Some(last) = keep.iter().rposition(|c| matches!(c, Command::Load { .. })) {
                    keep.drain(..last);
                }
                if !told_pairing && !shared.lock().logged_in {
                    told_pairing = true;
                    emit(EngineEvent::Soloist(Note::NeedsPairing));
                }
                waiting = keep;
            } else {
                told_pairing = false;
            }
        }

        // Events.
        if let Some(ws) = socket.as_mut() {
            match ws.read() {
                Ok(Message::Text(text)) => {
                    for event in state.apply(text.as_str()) {
                        emit(event);
                    }
                }
                Ok(Message::Ping(payload)) => {
                    let _ = ws.send(Message::Pong(payload));
                }
                Ok(Message::Close(_)) => {
                    socket = None;
                    connected_port = None;
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(err))
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(err) => {
                    log::info!("soloist: WebSocket closed: {err}");
                    socket = None;
                    connected_port = None;
                }
            }
        } else if !waiting.is_empty() {
            thread::sleep(Duration::from_millis(250));
        }
    }
}

/// Stops Soloist; the process thread sees its stdout close and starts it again.
fn restart_child(shared: &Arc<Mutex<Shared>>, child: &Arc<Mutex<Option<Child>>>) {
    shared.lock().restart = true;
    if let Some(child) = child.lock().as_mut() {
        let _ = child.kill();
    }
}

/// What the WebSocket has said so far.
#[derive(Default)]
struct Live {
    uri: Option<String>,
    playing: bool,
    position_ms: u64,
    stamp_ms: i64,
    speed: f64,
}

impl Live {
    fn position(&self) -> Duration {
        let now = epoch_ms();
        let elapsed = if self.playing {
            ((now - self.stamp_ms).max(0) as f64 * self.speed.max(0.0)) as u64
        } else {
            0
        };
        Duration::from_millis(self.position_ms + elapsed)
    }

    fn anchor(&mut self, value: &Value) -> bool {
        let (Some(position), Some(stamp)) = (
            value["position_ms"].as_u64(),
            value["timestamp_ms"].as_i64(),
        ) else {
            return false;
        };
        self.position_ms = position;
        self.stamp_ms = stamp;
        self.speed = value["speed"].as_f64().unwrap_or(1.0);
        true
    }

    fn state_event(&self) -> EngineEvent {
        EngineEvent::State {
            position: self.position(),
            at: Instant::now(),
            playing: self.playing,
        }
    }

    fn track(&mut self, uri: Option<&str>, out: &mut Vec<EngineEvent>) {
        let Some(uri) = uri else { return };
        if self.uri.as_deref() == Some(uri) {
            return;
        }
        self.uri = Some(uri.to_string());
        if let Some(id) = id_from_uri(uri) {
            out.push(EngineEvent::Track(id));
        }
    }

    fn apply(&mut self, text: &str) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return out;
        };
        match value["type"].as_str().unwrap_or_default() {
            "playback_state" => {
                self.track(value["item"]["uri"].as_str(), &mut out);
                self.playing = matches!(value["status"].as_str(), Some("playing" | "buffering"));
                self.anchor(&value["position"]);
                out.push(self.state_event());
                if let Some(volume) = value["volume"].as_u64() {
                    out.push(EngineEvent::Volume(volume.min(100) as f64 / 100.0));
                }
                out.push(options(&value["options"]));
            }
            "track_changed" => self.track(value["item"]["uri"].as_str(), &mut out),
            "playback_changed" => {
                if let Some(status) = value["status"].as_str() {
                    let now_playing = matches!(status, "playing" | "buffering");
                    if now_playing != self.playing {
                        // Freeze or restart the anchor at the change.
                        let position = self.position();
                        self.position_ms = position.as_millis() as u64;
                        self.stamp_ms = epoch_ms();
                        self.playing = now_playing;
                    }
                    if status == "idle" {
                        out.push(EngineEvent::Stopped);
                    } else {
                        out.push(self.state_event());
                    }
                }
            }
            "position_sync" => {
                if self.anchor(&value["position"]) {
                    out.push(self.state_event());
                }
            }
            "volume_changed" => {
                if let Some(volume) = value["volume"].as_u64() {
                    out.push(EngineEvent::Volume(volume.min(100) as f64 / 100.0));
                }
            }
            "options_changed" => out.push(options(&value["options"])),
            "auth_state" => {
                if value["logged_in"].as_bool() == Some(true) {
                    out.push(EngineEvent::Soloist(Note::Ready));
                }
            }
            "error" => {
                let message = value["message"].as_str().unwrap_or_default();
                if !message.is_empty() {
                    out.push(EngineEvent::Failed {
                        item: None,
                        message: format!("Soloist: {message}"),
                        unplayable: false,
                    });
                }
            }
            _ => {}
        }
        out
    }
}

fn options(value: &Value) -> EngineEvent {
    EngineEvent::Options {
        shuffle: value["shuffle"].as_bool(),
        repeat: value["repeat"].as_str().map(|repeat| match repeat {
            "context" => Repeat::All,
            "track" => Repeat::One,
            _ => Repeat::Off,
        }),
    }
}

fn epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

enum RunError {
    NoDevice,
    Failed(String),
}

fn ws_command(
    socket: &mut Option<WebSocket<MaybeTlsStream<TcpStream>>>,
    name: &str,
    field: Option<(&str, Value)>,
) -> bool {
    let Some(ws) = socket.as_mut() else {
        return false;
    };
    let mut message = json!({ "type": "command", "command": name });
    if let Some((key, value)) = field {
        message[key] = value;
    }
    match ws.send(Message::text(message.to_string())) {
        Ok(()) => true,
        Err(err) => {
            log::info!("soloist: cannot send {name}: {err}");
            *socket = None;
            false
        }
    }
}

fn run(
    api: &WebApi,
    socket: &mut Option<WebSocket<MaybeTlsStream<TcpStream>>>,
    device: &mut Option<String>,
    command: &Command,
) -> Result<(), RunError> {
    // Transport goes over the WebSocket when it is up.
    let sent = match command {
        Command::Pause => ws_command(socket, "pause", None),
        Command::Resume => ws_command(socket, "play", None),
        Command::Next => ws_command(socket, "skip_next", None),
        Command::Previous => ws_command(socket, "skip_prev", None),
        Command::Seek(at) => ws_command(
            socket,
            "seek",
            Some(("position_ms", json!(at.as_millis() as u64))),
        ),
        Command::Volume(volume) => ws_command(
            socket,
            "set_volume",
            Some((
                "volume",
                json!((volume * 100.0).round().clamp(0.0, 100.0) as u8),
            )),
        ),
        Command::Shuffle(on) => ws_command(socket, "set_shuffle", Some(("enabled", json!(on)))),
        Command::Repeat(repeat) => {
            let (context, track) = match repeat {
                Repeat::Off => (false, false),
                Repeat::All => (true, false),
                Repeat::One => (false, true),
            };
            // Turn one off before turning the other on.
            if track {
                ws_command(
                    socket,
                    "set_repeat_context",
                    Some(("enabled", json!(false))),
                ) && ws_command(socket, "set_repeat_track", Some(("enabled", json!(true))))
            } else {
                ws_command(socket, "set_repeat_track", Some(("enabled", json!(false))))
                    && ws_command(
                        socket,
                        "set_repeat_context",
                        Some(("enabled", json!(context))),
                    )
            }
        }
        _ => false,
    };
    if sent {
        return Ok(());
    }
    // Everything else, or no WebSocket yet: the Web API, aimed at Soloist's device.
    if device.is_none() {
        *device = find_device(api);
    }
    let Some(id) = device.clone() else {
        return Err(RunError::NoDevice);
    };
    let on = format!("device_id={id}");
    let (method, path, body) = match command {
        Command::Load {
            items,
            position,
            context,
            start,
            ..
        } => {
            let position_ms = start.as_millis() as u64;
            let body = match (context, items.get(*position).and_then(|id| uri(*id))) {
                (Some(context), Some(first)) => json!({
                    "context_uri": context,
                    "offset": { "uri": first },
                    "position_ms": position_ms,
                }),
                _ => {
                    let from = position.saturating_sub(100);
                    let uris: Vec<String> = items
                        .iter()
                        .skip(from)
                        .take(500)
                        .filter_map(|id| uri(*id))
                        .collect();
                    if uris.is_empty() {
                        return Ok(());
                    }
                    let offset = (position - from).min(uris.len() - 1);
                    json!({ "uris": uris, "offset": { "position": offset }, "position_ms": position_ms })
                }
            };
            ("PUT", format!("/play?{on}"), Some(body))
        }
        Command::Pause => ("PUT", format!("/pause?{on}"), None),
        Command::Resume => ("PUT", format!("/play?{on}"), None),
        Command::Next => ("POST", format!("/next?{on}"), None),
        Command::Previous => ("POST", format!("/previous?{on}"), None),
        Command::Seek(at) => (
            "PUT",
            format!("/seek?position_ms={}&{on}", at.as_millis()),
            None,
        ),
        Command::Volume(volume) => (
            "PUT",
            format!(
                "/volume?volume_percent={}&{on}",
                (volume * 100.0).round().clamp(0.0, 100.0) as u8
            ),
            None,
        ),
        Command::Shuffle(on_) => ("PUT", format!("/shuffle?state={on_}&{on}"), None),
        Command::Repeat(repeat) => (
            "PUT",
            format!(
                "/repeat?state={}&{on}",
                match repeat {
                    Repeat::Off => "off",
                    Repeat::All => "context",
                    Repeat::One => "track",
                }
            ),
            None,
        ),
        Command::AddToQueue(item) => {
            let Some(item) = uri(*item) else {
                return Ok(());
            };
            (
                "POST",
                format!("/queue?uri={}&{on}", urlencoding::encode(&item)),
                None,
            )
        }
    };
    match api.player_request(method, &path, body) {
        Ok(_) => Ok(()),
        Err(Error::WebApiStatus(404)) => {
            *device = None;
            Err(RunError::NoDevice)
        }
        Err(err) => Err(RunError::Failed(err.to_string())),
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

/// Writes the quality keys into every account's prefs. True when a file changed and Soloist
/// must start again to read it.
fn apply_prefs(data: &Path, enumeration: u8, normalize: bool) -> bool {
    let users_dir = data.join("settings").join("Users");
    let Ok(entries) = fs::read_dir(&users_dir) else {
        return false;
    };
    let users: BTreeSet<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join("prefs"))
        .filter(|path| path.is_file())
        .collect();
    let wanted = format!("{enumeration} {normalize}");
    let marker = data.join(PREFS_MARKER);
    let mut changed = false;
    for path in &users {
        let Ok(existing) = fs::read_to_string(path) else {
            continue;
        };
        let merged = merge_prefs(&existing, enumeration, normalize);
        if merged != existing {
            let tmp = path.with_extension("psst-tmp");
            if fs::write(&tmp, merged.as_bytes()).is_ok() && fs::rename(&tmp, path).is_ok() {
                changed = true;
            }
        }
    }
    let _ = fs::write(&marker, wanted);
    changed
}

/// `existing` with the playback keys set, every other line kept, LF line endings.
pub fn merge_prefs(existing: &str, enumeration: u8, normalize: bool) -> String {
    let wanted = [
        ("audio.play_bitrate_enumeration", enumeration.to_string()),
        (
            "audio.play_bitrate_non_metered_enumeration",
            enumeration.to_string(),
        ),
        (
            "audio.play_bitrate_non_metered_migrated",
            "true".to_string(),
        ),
        ("audio.normalize_v2", normalize.to_string()),
    ];
    let mut lines: Vec<String> = existing
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty())
        .filter(|line| {
            let key = line.split('=').next().unwrap_or_default();
            !wanted.iter().any(|(wanted, _)| *wanted == key)
        })
        .map(str::to_string)
        .collect();
    lines.extend(wanted.iter().map(|(key, value)| format!("{key}={value}")));
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Stops a Soloist that a Psst which did not quit cleanly left running.
fn kill_orphan(data: &Path) {
    let Some(pid) = fs::read_to_string(data.join("soloist.pid"))
        .ok()
        .and_then(|pid| pid.trim().parse::<u32>().ok())
    else {
        return;
    };
    #[cfg(windows)]
    {
        let mut kill = Process::new("taskkill");
        kill.args([
            "/F",
            "/PID",
            &pid.to_string(),
            "/FI",
            "IMAGENAME eq soloist.exe",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        quiet(&mut kill);
        let _ = kill.status();
    }
    #[cfg(unix)]
    {
        // Only if it is still a soloist.
        let exe = fs::read_link(format!("/proc/{pid}/exe")).ok();
        if exe.is_some_and(|exe| exe.file_name().is_some_and(|name| name == "soloist")) {
            let _ = Process::new("kill").arg(pid.to_string()).status();
            thread::sleep(Duration::from_millis(300));
        }
    }
    #[cfg(not(any(windows, unix)))]
    let _ = pid;
}

/// No console window for a child on Windows.
fn quiet(command: &mut Process) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = command;
}

#[derive(Debug, PartialEq)]
enum LogEvent {
    Ready,
    WsListening(u16),
    WaitingForLogin,
    LoginFailed,
    ExpiresIn(u32, String),
    Expired,
    AnotherSession,
    Codec(String),
    SampleRate(u32),
    Bitrate(u32),
}

/// The message part of a line, after the time, level and source field.
fn message(line: &str) -> &str {
    match line.find("] ") {
        Some(end) if line[..end].contains('[') => &line[end + 2..],
        _ => line,
    }
}

fn number_after<'a>(text: &'a str, marker: &str) -> Option<(&'a str, &'a str)> {
    let start = text.find(marker)? + marker.len();
    let rest = text[start..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    (end > 0).then(|| rest.split_at(end))
}

fn parse_line(line: &str) -> Option<LogEvent> {
    let text = message(line);
    let trimmed = text.trim();
    if text.contains("ready, device_name=") {
        return Some(LogEvent::Ready);
    }
    if let Some(start) = text.find("websocket server listening on ") {
        let address = text[start + "websocket server listening on ".len()..].trim();
        return address
            .rsplit(':')
            .next()?
            .parse()
            .ok()
            .map(LogEvent::WsListening);
    }
    if text.contains("waiting for login") {
        return Some(LogEvent::WaitingForLogin);
    }
    if text.contains("login failed") {
        return Some(LogEvent::LoginFailed);
    }
    if let Some((count, after)) = number_after(text, "client expires in ") {
        return Some(LogEvent::ExpiresIn(
            count.parse().ok()?,
            after
                .split_whitespace()
                .next()
                .unwrap_or("days")
                .to_string(),
        ));
    }
    if text.contains("client expired") || text.contains("build expired") {
        return Some(LogEvent::Expired);
    }
    if text.contains("another session is running") {
        return Some(LogEvent::AnotherSession);
    }
    if let Some(codec) = trimmed.strip_prefix("codec: ") {
        return Some(LogEvent::Codec(codec.trim().to_ascii_lowercase()));
    }
    if trimmed.starts_with("sample rate: ") {
        return number_after(trimmed, "sample rate: ")?
            .0
            .parse()
            .ok()
            .map(LogEvent::SampleRate);
    }
    if let Some((bitrate, _)) = number_after(text, "FileStreamer file average bitrate: ") {
        return bitrate.parse().ok().map(LogEvent::Bitrate);
    }
    None
}

fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The archive Spotify publishes for this system.
pub fn archive_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("soloist_release_x86_64.tar.gz"),
        ("linux", "aarch64") => Some("soloist_release_arm64.tar.gz"),
        ("linux", "arm") => Some("soloist_release_arm32.tar.gz"),
        ("macos", "aarch64") => Some("soloist_release_osx_arm64.tar.gz"),
        ("windows", "x86_64") => Some("soloist_release_windows_x86_64.zip"),
        _ => None,
    }
}

/// Downloads the official Soloist build from Spotify's CDN into Psst's folder and returns the
/// binary. Psst never ships Soloist itself.
pub fn download(progress: impl Fn(u8)) -> Result<PathBuf, String> {
    const MAX: u64 = 512 * 1024 * 1024;
    let name = archive_name().ok_or("Spotify publishes no Soloist build for this system")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = home().join("bin").join(stamp.to_string());
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let archive = dir.join(format!(".{name}"));
    let result = (|| -> Result<PathBuf, String> {
        let response = ureq::get(&format!("{CDN}{name}"))
            .call()
            .map_err(|err| format!("download failed: {err}"))?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let mut reader = response.into_body().into_reader();
        let mut file = File::create(&archive).map_err(|err| err.to_string())?;
        let mut received = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        let mut shown = 0u8;
        loop {
            let n = reader.read(&mut buf).map_err(|err| err.to_string())?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > MAX {
                return Err("the download is far larger than Soloist should be".into());
            }
            file.write_all(&buf[..n]).map_err(|err| err.to_string())?;
            if let Some(total) = total.filter(|t| *t > 0) {
                let pct = (received.min(total) * 100 / total) as u8;
                if pct != shown {
                    shown = pct;
                    progress(pct);
                }
            }
        }
        drop(file);
        extract(&archive, &dir)?;
        let binary =
            find_binary(&dir, 3).ok_or_else(|| format!("no {} in {name}", binary_name()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&binary, fs::Permissions::from_mode(0o755));
        }
        Ok(binary)
    })();
    let _ = fs::remove_file(&archive);
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

fn extract(archive: &Path, into: &Path) -> Result<(), String> {
    // Windows 10 and later ship a tar that reads zip; a GNU tar on PATH would not.
    #[cfg(windows)]
    let program = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join("System32").join("tar.exe"))
        .unwrap_or_else(|| PathBuf::from("tar"));
    #[cfg(not(windows))]
    let program = ["/usr/bin/tar", "/bin/tar"]
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("tar"));
    let mut command = Process::new(program);
    command
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .stdin(Stdio::null());
    quiet(&mut command);
    let output = command
        .output()
        .map_err(|err| format!("cannot unpack: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "cannot unpack: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn find_binary(dir: &Path, depth: u8) -> Option<PathBuf> {
    let entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().collect();
    if let Some(entry) = entries
        .iter()
        .find(|entry| entry.file_name() == binary_name() && entry.path().is_file())
    {
        return Some(entry.path());
    }
    if depth == 0 {
        return None;
    }
    entries
        .iter()
        .filter(|entry| entry.path().is_dir())
        .find_map(|entry| find_binary(&entry.path(), depth - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_log_lines_it_needs() {
        assert_eq!(
            parse_line("09:50:11.277 I [/f:462   ] ready, device_name=Psst device_id=abc"),
            Some(LogEvent::Ready)
        );
        assert_eq!(
            parse_line("09:50:11 I [x] api: websocket server listening on 127.0.0.1:51234"),
            Some(LogEvent::WsListening(51234))
        );
        assert_eq!(
            parse_line("I [x] client expires in 42 days"),
            Some(LogEvent::ExpiresIn(42, "days".into()))
        );
        assert_eq!(
            parse_line("I [x] codec: FLAC"),
            Some(LogEvent::Codec("flac".into()))
        );
        assert_eq!(
            parse_line("I [x] sample rate: 44100 Hz"),
            Some(LogEvent::SampleRate(44100))
        );
    }

    #[test]
    fn merges_prefs_keeping_other_lines() {
        let merged = merge_prefs("a=1\r\naudio.normalize_v2=true\n", 5, false);
        assert!(merged.starts_with("a=1\n"));
        assert!(merged.contains("audio.play_bitrate_enumeration=5\n"));
        assert!(merged.contains("audio.normalize_v2=false\n"));
        assert_eq!(merged.matches("audio.normalize_v2").count(), 1);
    }

    #[test]
    fn follows_the_position_anchor() {
        let mut live = Live::default();
        let now = epoch_ms();
        let events = live.apply(&format!(
            r#"{{"type":"playback_state","status":"playing","item":{{"uri":"spotify:track:4uLU6hMCjMI75M1A2tKUQC"}},"position":{{"position_ms":1000,"timestamp_ms":{now},"speed":1.0}},"volume":50,"options":{{"shuffle":false,"repeat":"off"}}}}"#
        ));
        assert!(matches!(events[0], EngineEvent::Track(_)));
        assert!(live.playing);
        assert!(live.position() >= Duration::from_millis(1000));
    }
}
