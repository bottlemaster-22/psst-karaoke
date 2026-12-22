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
/// Where a Soloist API key comes from: a page of its own, apart from the Web API apps whose
/// Client ID signs Psst in.
pub const KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";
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
    Prefs {
        enumeration: u8,
        normalize: bool,
    },
    Restart,
    /// Stop Soloist, empty its cache while it is stopped, and start it again.
    ClearCache,
    Shutdown,
}

#[derive(Default)]
struct Shared {
    port: Option<u16>,
    logged_in: bool,
    /// Why nobody is signed in to it, when its log said so. It is ready to be found before.
    signed_out: Option<Note>,
    /// Soloist's Connect device id, from its ready line.
    device: Option<String>,
    shutting_down: bool,
    restart: bool,
    /// Its cache is emptied before it starts again.
    clear_cache: bool,
    prefs: (u8, bool),
    /// soloist.log, for Psst's side of the story too.
    log: Option<Arc<Mutex<Option<File>>>>,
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
                .spawn(move || control_loop(inbox, shared, child, emit, data, WebApi::global()))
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

    /// Empties Soloist's cache, which it holds open while it runs, by restarting it.
    pub fn clear_cache(&self) {
        let _ = self.control.send(Ctl::ClearCache);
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
    let mut first = true;
    loop {
        emit(EngineEvent::Soloist(Note::Starting));
        kill_orphan(&data);
        for name in STALE_FILES {
            let _ = fs::remove_file(data.join(name));
        }
        if std::mem::take(&mut shared.lock().clear_cache) {
            let cache = plan.dir.join("cache");
            if let Err(err) = fs::remove_dir_all(&cache) {
                log::warn!("soloist: cannot empty its cache: {err}");
            }
            let _ = fs::create_dir_all(&cache);
            trace(&shared, "emptied the cache");
        }
        {
            let mut s = shared.lock();
            s.port = None;
            s.logged_in = false;
            s.signed_out = None;
            s.device = None;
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
        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *child_slot.lock() = Some(child);

        let log = Arc::new(Mutex::new(open_log(&plan.dir.join("soloist.log"), first)));
        first = false;
        shared.lock().log = Some(log.clone());
        trace(
            &shared,
            &format!("started {} (pid {pid})", plan.exe.display()),
        );
        // Soloist's log may come on either stream: read both, until both close.
        let (lines, output) = crossbeam_channel::unbounded::<String>();
        let streams: [Option<Box<dyn Read + Send>>; 2] = [
            stdout.map(|out| Box::new(out) as Box<dyn Read + Send>),
            stderr.map(|err| Box::new(err) as Box<dyn Read + Send>),
        ];
        for stream in streams.into_iter().flatten() {
            let lines = lines.clone();
            let log = log.clone();
            let key = plan.key.clone();
            let _ = thread::Builder::new()
                .name("soloist-output".into())
                .spawn(move || {
                    for line in BufReader::new(stream).lines().map_while(Result::ok) {
                        write_log(&log, &line, &key);
                        if lines.send(line).is_err() {
                            break;
                        }
                    }
                });
        }
        drop(lines);
        let mut quality = Quality::default();
        let mut verdict: Option<Note> = None;
        // Whether this sign-in attempt's refusal has been told, so its two lines say it once.
        let mut told_refusal = false;
        for line in output.iter() {
            let Some(event) = parse_line(&strip_ansi(&line)) else {
                continue;
            };
            match event {
                LogEvent::Ready(id) => {
                    {
                        let mut s = shared.lock();
                        s.logged_in = true;
                        if id.is_some() {
                            s.device = id.clone();
                        }
                    }
                    trace(
                        &shared,
                        &match &id {
                            Some(id) => format!("ready as Spotify device {id}"),
                            None => "ready".to_string(),
                        },
                    );
                    emit(EngineEvent::Soloist(Note::Ready));
                    let (enumeration, normalize) = shared.lock().prefs;
                    let _ = control.send(Ctl::Prefs {
                        enumeration,
                        normalize,
                    });
                }
                LogEvent::WsListening(port) => {
                    shared.lock().port = Some(port);
                }
                LogEvent::WaitingForLogin => {
                    shared.lock().signed_out = Some(Note::NeedsPairing);
                    trace(&shared, "waiting to be picked once from a Spotify app");
                    emit(EngineEvent::Soloist(Note::NeedsPairing));
                }
                LogEvent::LoginAttempt => told_refusal = false,
                LogEvent::LoggedIn => {
                    verdict = None;
                    shared.lock().signed_out = None;
                }
                // Soloist keeps waiting after a refusal, so say so now rather than when it
                // exits: otherwise the app only shows Spotify's "Connecting…" forever.
                LogEvent::LoginFailed => {
                    verdict = Some(Note::LoginFailed);
                    shared.lock().signed_out = Some(Note::LoginFailed);
                    if !std::mem::replace(&mut told_refusal, true) {
                        trace(&shared, "Spotify refused to sign Soloist in with this key");
                        emit(EngineEvent::Soloist(Note::LoginFailed));
                    }
                }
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
        // Its output closed: Soloist is gone or going.
        let finished = child_slot.lock().take();
        let status = finished.and_then(|mut child| child.wait().ok());
        trace(
            &shared,
            &match status.and_then(|status| status.code()) {
                Some(code) => format!("Soloist exited with code {code}"),
                None => "Soloist exited".to_string(),
            },
        );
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

/// soloist.log: begun afresh when Psst starts Soloist, then kept across its restarts so the
/// log shows what led up to one, unless it has grown past a few megabytes.
fn open_log(path: &Path, fresh: bool) -> Option<File> {
    let big = fs::metadata(path).is_ok_and(|meta| meta.len() > 4 << 20);
    let mut options = fs::OpenOptions::new();
    options.create(true);
    if fresh || big {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options.open(path).ok()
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
    api: Arc<WebApi>,
) {
    let mut socket: Socket = None;
    let mut connected_port: Option<u16> = None;
    // The device id the Web API last took.
    let mut device: Option<String> = None;
    let mut waiting: Vec<Command> = Vec::new();
    // Volume, shuffle and repeat until Soloist can take them, the newest of each.
    let mut held: Vec<Command> = Vec::new();
    let mut state = Live::default();
    let mut last_connect_try = Instant::now() - Duration::from_secs(10);
    let mut told_pairing = false;
    // While Spotify can't find Soloist, the Web API is asked again only every so often.
    let mut misses = 0u32;
    let mut retry_at: Option<Instant> = None;
    loop {
        // Commands first, so clicks feel immediate; all that came, so a drag on the volume
        // slider collapses into its last value.
        let mut next = if socket.is_some() {
            inbox.try_recv().ok()
        } else {
            match inbox.recv_timeout(Duration::from_millis(250)) {
                Ok(ctl) => Some(ctl),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        while let Some(ctl) = next.take() {
            match ctl {
                Ctl::Shutdown => return,
                Ctl::Restart | Ctl::ClearCache => {
                    if matches!(ctl, Ctl::ClearCache) {
                        shared.lock().clear_cache = true;
                    }
                    socket = None;
                    connected_port = None;
                    device = None;
                    state.active = None;
                    restart_child(&shared, &child);
                }
                Ctl::Prefs {
                    enumeration,
                    normalize,
                } => {
                    shared.lock().prefs = (enumeration, normalize);
                    if settle_prefs(&shared, &child, &data, &emit) {
                        socket = None;
                        connected_port = None;
                        device = None;
                        state.active = None;
                    }
                }
                Ctl::Run(command) if is_setting(&command) => hold(&mut held, command),
                Ctl::Run(command) => waiting.push(command),
            }
            next = inbox.try_recv().ok();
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
            state.active = None;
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
                    trace(
                        &shared,
                        &format!("connected to Soloist's WebSocket on port {port}"),
                    );
                    socket = Some(ws);
                    connected_port = Some(port);
                }
                Err(err) => log::debug!("soloist: WebSocket not ready: {err}"),
            }
        }

        // Run what waits, in order.
        if !waiting.is_empty() && retry_at.is_none_or(|at| Instant::now() >= at) {
            // Every other try asks Spotify for the device by name instead, in case the id
            // Soloist gave is not one Spotify knows yet.
            let hint = if misses.is_multiple_of(2) {
                shared.lock().device.clone().or_else(|| device_file(&data))
            } else {
                None
            };
            let mut keep = Vec::new();
            for command in waiting.drain(..) {
                if !keep.is_empty() {
                    keep.push(command);
                    continue;
                }
                match run(
                    &api,
                    &mut socket,
                    &mut device,
                    hint.as_deref(),
                    &mut state,
                    &command,
                    &shared,
                ) {
                    Ok(()) => {}
                    Err(RunError::NotYet) => keep.push(command),
                    Err(RunError::Failed(message)) => {
                        trace(&shared, &message);
                        if matches!(command, Command::Load { .. } | Command::Resume) {
                            emit(EngineEvent::NotStarted);
                        }
                        emit(EngineEvent::Failed {
                            item: None,
                            message,
                            unplayable: false,
                        });
                    }
                }
            }
            if keep.is_empty() {
                misses = 0;
                retry_at = None;
                told_pairing = false;
            } else {
                // Keep only the newest load and what came after it. A seek is for the moment it
                // was asked: sent late, it could land in another song.
                if let Some(last) = keep.iter().rposition(|c| matches!(c, Command::Load { .. })) {
                    keep.drain(..last);
                }
                keep.retain(|c| !matches!(c, Command::Seek(_)));
                misses += 1;
                retry_at =
                    Some(Instant::now() + Duration::from_millis(500 * u64::from(misses.min(6))));
                let signed_out = {
                    let s = shared.lock();
                    let waits = || (!s.logged_in).then_some(Note::NeedsPairing);
                    s.signed_out.clone().or_else(waits)
                };
                let signed_in = signed_out.is_none();
                if let Some(note) = signed_out.filter(|_| !told_pairing) {
                    told_pairing = true;
                    emit(EngineEvent::Soloist(note));
                }
                if signed_in && misses == 10 {
                    trace(&shared, "Spotify still can't find Soloist's device");
                    emit(EngineEvent::Failed {
                        item: None,
                        message: "Spotify can't find Soloist yet. If nothing plays soon, restart \
                                  Soloist in Settings → Playback."
                            .into(),
                        unplayable: false,
                    });
                }
                waiting = keep;
            }
        }

        // Settings go once Soloist can take them: the volume any time, shuffle and repeat
        // while it is Spotify's active device, as they belong to what it plays. Without the
        // WebSocket they go through the Web API once Spotify has taken Soloist's device,
        // after a drag on the volume slider has settled.
        if !held.is_empty() {
            if socket.is_some() {
                held.retain(|command| {
                    if state.active == Some(false) && !matches!(command, Command::Volume(_)) {
                        return true;
                    }
                    !setting(&mut socket, command)
                });
            } else if let Some(id) = device.clone().filter(|_| inbox.is_empty()) {
                for command in held.drain(..) {
                    if let Err(err) = web_setting(&api, &id, &command) {
                        trace(&shared, &format!("couldn't {}: {err}", label(&command)));
                    }
                }
            }
        }

        // Events.
        let mut restarted = false;
        if let Some(ws) = socket.as_mut() {
            match ws.read() {
                Ok(Message::Text(text)) => {
                    let was = state.active;
                    for event in state.apply(text.as_str()) {
                        match &event {
                            // Commands sent before anyone signed Soloist in: the status line
                            // already says to pick Psst, so these stay in the log.
                            EngineEvent::Failed { message, .. }
                                if message.contains("requires authentication") =>
                            {
                                trace(&shared, message);
                                continue;
                            }
                            EngineEvent::Failed { message, .. } => trace(&shared, message),
                            // In case its log said nothing Psst could read.
                            EngineEvent::Soloist(Note::Ready) => {
                                let was_in = {
                                    let mut s = shared.lock();
                                    s.signed_out = None;
                                    std::mem::replace(&mut s.logged_in, true)
                                };
                                if !was_in {
                                    restarted = settle_prefs(&shared, &child, &data, &emit);
                                }
                            }
                            _ => {}
                        }
                        emit(event);
                    }
                    if state.active != was {
                        if let Some(active) = state.active {
                            trace(
                                &shared,
                                if active {
                                    "Soloist is Spotify's active device"
                                } else {
                                    "Soloist is no longer Spotify's active device"
                                },
                            );
                        }
                    }
                }
                Ok(Message::Ping(payload)) => {
                    let _ = ws.send(Message::Pong(payload));
                }
                Ok(Message::Close(_)) => {
                    socket = None;
                    connected_port = None;
                    state.active = None;
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(err))
                    if matches!(
                        err.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(err) => {
                    trace(&shared, &format!("WebSocket closed: {err}"));
                    socket = None;
                    connected_port = None;
                    state.active = None;
                }
            }
        }
        if restarted {
            socket = None;
            connected_port = None;
            device = None;
            state.active = None;
        }
    }
}

/// Writes the quality prefs once Soloist is logged in; true when it restarts to read them.
fn settle_prefs(
    shared: &Arc<Mutex<Shared>>,
    child: &Arc<Mutex<Option<Child>>>,
    data: &Path,
    emit: &Emit,
) -> bool {
    let (logged_in, (enumeration, normalize)) = {
        let s = shared.lock();
        (s.logged_in, s.prefs)
    };
    if !logged_in || !apply_prefs(data, enumeration, normalize) {
        return false;
    }
    trace(shared, "restarting Soloist to apply the streaming quality");
    emit(EngineEvent::Soloist(Note::Restarting(
        "Applying the streaming quality".into(),
    )));
    restart_child(shared, child);
    true
}

/// Volume, shuffle and repeat are states, not steps: only the newest of each matters.
fn is_setting(command: &Command) -> bool {
    matches!(
        command,
        Command::Volume(_) | Command::Shuffle(_) | Command::Repeat(_)
    )
}

/// Keeps `command` in place of a held one of its kind.
fn hold(held: &mut Vec<Command>, command: Command) {
    held.retain(|c| std::mem::discriminant(c) != std::mem::discriminant(&command));
    held.push(command);
}

/// The device id Soloist keeps in its data folder, for when its ready line carried none.
fn device_file(data: &Path) -> Option<String> {
    fs::read_to_string(data.join(".device_id"))
        .ok()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

/// Notes what Psst did in soloist.log, among what Soloist printed, for when playback goes
/// wrong.
fn trace(shared: &Mutex<Shared>, line: &str) {
    log::info!("soloist: {line}");
    let log = shared.lock().log.clone();
    if let Some(log) = log {
        if let Some(file) = log.lock().as_mut() {
            let _ = writeln!(file, "psst: {line}");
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
    /// Whether Soloist is Spotify's active device, once it has said. It refuses transport
    /// while it is not.
    active: Option<bool>,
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

    fn note_active(&mut self, value: &Value) {
        if let Some(active) = value["is_active"].as_bool() {
            self.active = Some(active);
        }
    }

    fn apply(&mut self, text: &str) -> Vec<EngineEvent> {
        let mut out = Vec::new();
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return out;
        };
        match value["type"].as_str().unwrap_or_default() {
            "playback_state" => {
                self.note_active(&value);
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
            "device_changed" => self.note_active(&value),
            "auth_state" => {
                self.note_active(&value);
                if value["logged_in"].as_bool() == Some(true) {
                    out.push(EngineEvent::Soloist(Note::Ready));
                }
            }
            "error" => {
                // Perhaps an activation it refused: activate again before the next command.
                if self.active == Some(true) {
                    self.active = None;
                }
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
    /// Spotify can't take it yet: try again shortly.
    NotYet,
    Failed(String),
}

type Socket = Option<WebSocket<MaybeTlsStream<TcpStream>>>;

fn ws_command(socket: &mut Socket, name: &str, field: Option<(&str, Value)>) -> bool {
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

fn percent(volume: f64) -> u8 {
    (volume * 100.0).round().clamp(0.0, 100.0) as u8
}

/// Sends a held setting over the WebSocket; false when the socket is gone.
fn setting(socket: &mut Socket, command: &Command) -> bool {
    match command {
        Command::Volume(volume) => ws_command(
            socket,
            "set_volume",
            Some(("volume", json!(percent(*volume)))),
        ),
        Command::Shuffle(on) => ws_command(socket, "set_shuffle", Some(("enabled", json!(on)))),
        Command::Repeat(repeat) => {
            // Turn one off before turning the other on.
            let [first, then] = match repeat {
                Repeat::Off => [("set_repeat_track", false), ("set_repeat_context", false)],
                Repeat::All => [("set_repeat_track", false), ("set_repeat_context", true)],
                Repeat::One => [("set_repeat_context", false), ("set_repeat_track", true)],
            };
            ws_command(socket, first.0, Some(("enabled", json!(first.1))))
                && ws_command(socket, then.0, Some(("enabled", json!(then.1))))
        }
        _ => true,
    }
}

/// A held setting through the Web API, for when the WebSocket is down.
fn web_setting(api: &WebApi, id: &str, command: &Command) -> Result<(), Error> {
    let path = match command {
        Command::Volume(volume) => format!("/volume?volume_percent={}", percent(*volume)),
        Command::Shuffle(on) => format!("/shuffle?state={on}"),
        Command::Repeat(repeat) => format!(
            "/repeat?state={}",
            match repeat {
                Repeat::Off => "off",
                Repeat::All => "context",
                Repeat::One => "track",
            }
        ),
        _ => return Ok(()),
    };
    api.player_request("PUT", &format!("{path}&device_id={id}"), None)
        .map(|_| ())
}

/// What a command is, for messages and the log.
fn label(command: &Command) -> &'static str {
    match command {
        Command::Load { .. } => "start playback",
        Command::Pause => "pause",
        Command::Resume => "resume",
        Command::Next => "skip",
        Command::Previous => "go back",
        Command::Seek(_) => "seek",
        Command::Volume(_) => "set the volume",
        Command::Shuffle(_) => "set shuffle",
        Command::Repeat(_) => "set repeat",
        Command::AddToQueue(_) => "add to the queue",
    }
}

/// How a transport command goes over the WebSocket.
#[derive(Debug, PartialEq)]
enum Wire {
    /// Nothing to do: Soloist is not Spotify's active device, so it plays nothing.
    Skip,
    /// For the device that is playing, which is not Soloist: through the Web API.
    Remote,
    Send {
        /// Make Soloist the active device first, as it refuses transport while idle.
        activate: bool,
        name: &'static str,
        field: Option<(&'static str, Value)>,
    },
}

/// `command` on the WebSocket, given whether Soloist is Spotify's active device; `None` for
/// what only the Web API does.
fn wire(command: &Command, active: Option<bool>) -> Option<Wire> {
    let (name, field) = match command {
        Command::Pause if active == Some(false) => return Some(Wire::Skip),
        Command::Pause => {
            return Some(Wire::Send {
                activate: false,
                name: "pause",
                field: None,
            })
        }
        // Another device is playing, as in a Jam someone else leads: skips and seeks are
        // for it. Taking playback over first would pull in that device's state, and a seek
        // sent after it could land partway into the next song.
        Command::Next | Command::Previous | Command::Seek(_) if active == Some(false) => {
            return Some(Wire::Remote)
        }
        Command::Resume => ("play", None),
        Command::Next => ("skip_next", None),
        Command::Previous => ("skip_prev", None),
        Command::Seek(at) => {
            // A seek never takes playback over: it is for the song playing now.
            return Some(Wire::Send {
                activate: false,
                name: "seek",
                field: Some(("position_ms", json!(at.as_millis() as u64))),
            });
        }
        _ => return None,
    };
    Some(Wire::Send {
        activate: active != Some(true),
        name,
        field,
    })
}

/// A skip or seek for the device that is playing when it is not Soloist: through the Web
/// API, aimed at no device, so Spotify sends it to the one playing.
fn remote(api: &WebApi, command: &Command, shared: &Mutex<Shared>) -> Result<(), RunError> {
    let (method, path) = match command {
        Command::Next => ("POST", "/next".to_string()),
        Command::Previous => ("POST", "/previous".to_string()),
        Command::Seek(at) => ("PUT", format!("/seek?position_ms={}", at.as_millis())),
        _ => return Ok(()),
    };
    let what = label(command);
    match api.player_request(method, &path, None) {
        Ok(_) => {
            trace(shared, &format!("asked Spotify to {what} on the device playing"));
            Ok(())
        }
        Err(err) => match err.status() {
            Some(code) if code == 429 || code >= 500 => Err(RunError::NotYet),
            Some(code) => Err(RunError::Failed(refused(what, code, &err))),
            None => Err(RunError::Failed(format!("Couldn't reach Spotify to {what}: {err}"))),
        },
    }
}

/// Runs a transport command, a load or a queue addition. `device` is the id the Web API
/// last took; `hint` the one to try when there is none.
fn run(
    api: &WebApi,
    socket: &mut Socket,
    device: &mut Option<String>,
    hint: Option<&str>,
    live: &mut Live,
    command: &Command,
    shared: &Mutex<Shared>,
) -> Result<(), RunError> {
    // Transport goes over the WebSocket when it is up.
    if socket.is_some() {
        match wire(command, live.active) {
            Some(Wire::Skip) => return Ok(()),
            Some(Wire::Remote) => return remote(api, command, shared),
            Some(Wire::Send {
                activate,
                name,
                field,
            }) => {
                if activate && ws_command(socket, "activate", None) {
                    trace(shared, &format!("activated Soloist to {}", label(command)));
                    live.active = Some(true);
                }
                if ws_command(socket, name, field) {
                    return Ok(());
                }
            }
            None => {}
        }
    }
    // Loads and queueing, or no WebSocket: the Web API, aimed at Soloist's device, which
    // also makes it the active one.
    let Some(id) = device
        .clone()
        .or_else(|| hint.map(String::from))
        .or_else(|| find_device(api, shared))
    else {
        return Err(RunError::NotYet);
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
                // A context with no list of songs to hand, such as the DJ: Spotify runs it.
                (Some(context), None) if items.is_empty() => json!({
                    "context_uri": context,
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
        // Settings wait for Soloist in the control loop.
        Command::Volume(_) | Command::Shuffle(_) | Command::Repeat(_) => return Ok(()),
    };
    let what = label(command);
    let err = match api.player_request(method, &path, body) {
        Ok(_) => {
            trace(shared, &format!("asked Spotify to {what} on device {id}"));
            *device = Some(id);
            return Ok(());
        }
        Err(err) => err,
    };
    match err.status() {
        Some(404) => {
            trace(
                shared,
                &format!("Spotify doesn't know device {id} yet ({what})"),
            );
            *device = None;
            Err(RunError::NotYet)
        }
        Some(403) if matches!(command, Command::Pause) => {
            trace(shared, "Spotify says there's nothing to pause");
            Ok(())
        }
        Some(code) if code == 429 || code >= 500 => {
            trace(
                shared,
                &format!("Spotify answered {code} to {what}; trying again"),
            );
            Err(RunError::NotYet)
        }
        Some(code) => Err(RunError::Failed(refused(what, code, &err))),
        None => Err(RunError::Failed(format!(
            "Couldn't reach Spotify to {what}: {err}"
        ))),
    }
}

/// Says why Spotify turned a command down.
fn refused(what: &str, code: u16, err: &Error) -> String {
    match err {
        // Not about this command, nor about Soloist.
        Error::Barred(barred) => barred.why().to_string(),
        err => match err.reason() {
            Some(reason) => format!("Spotify refused to {what} on Soloist: {reason}."),
            None => format!("Spotify refused to {what} on Soloist (HTTP {code}) and didn't say why."),
        },
    }
}

/// Soloist's id in Spotify's device list, found by the name Psst gives it.
fn find_device(api: &WebApi, shared: &Mutex<Shared>) -> Option<String> {
    let devices = match api.player_request("GET", "/devices", None) {
        Ok(devices) => devices?,
        Err(err) => {
            trace(shared, &format!("couldn't list Spotify devices: {err}"));
            return None;
        }
    };
    let list = devices["devices"].as_array()?;
    let found = list.iter().find(|device| {
        device["name"]
            .as_str()
            .is_some_and(|name| name.eq_ignore_ascii_case(DEVICE_NAME))
    });
    match found {
        Some(device) => device["id"].as_str().map(String::from),
        None => {
            let names: Vec<&str> = list.iter().filter_map(|d| d["name"].as_str()).collect();
            trace(
                shared,
                &format!("Spotify lists no {DEVICE_NAME} device, only: {names:?}"),
            );
            None
        }
    }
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
    /// Logged in and playable, with the Connect device id when the line gave one.
    Ready(Option<String>),
    WsListening(u16),
    WaitingForLogin,
    /// A Spotify app handed Soloist a sign-in to try.
    LoginAttempt,
    LoggedIn,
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
        let id = text.split_once("device_id=").and_then(|(_, rest)| {
            let id = rest.split_whitespace().next()?.trim_matches([',', '"']);
            (!id.is_empty()).then(|| id.to_string())
        });
        return Some(LogEvent::Ready(id));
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
    if text.contains("loginAuthToken") {
        return Some(LogEvent::LoginAttempt);
    }
    if text.contains("-> LOGGED_IN") {
        return Some(LogEvent::LoggedIn);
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
            Some(LogEvent::Ready(Some("abc".into())))
        );
        assert_eq!(
            parse_line(
                "2026-12-17 09:50:11.277: 09:50:11.277 I [/f:462        ] ready, \
                 device_name=Psst device_id=5f1c2a90-3b7e-4d21-9c4a-0e8f6b2d7a13"
            ),
            Some(LogEvent::Ready(Some(
                "5f1c2a90-3b7e-4d21-9c4a-0e8f6b2d7a13".into()
            )))
        );
        assert_eq!(
            parse_line("I [x] ready, device_name=Psst"),
            Some(LogEvent::Ready(None))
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
    fn tells_a_refused_sign_in_from_the_steps_around_it() {
        assert_eq!(
            parse_line("07:54:45.416 I [/f:376        ] loginAuthToken"),
            Some(LogEvent::LoginAttempt)
        );
        for step in ["LOGGED_OUT -> LOGGING_IN", "LOGGING_IN -> LOGGED_OUT"] {
            assert_eq!(
                parse_line(&format!(
                    "07:54:45.416 I [/f:369   ] SpeakerAuth: Login state changed: {step}"
                )),
                None
            );
        }
        assert_eq!(
            parse_line("I [/f:369 ] SpeakerAuth: Login state changed: LOGGING_IN -> LOGGED_IN"),
            Some(LogEvent::LoggedIn)
        );
        assert_eq!(
            parse_line("07:54:45.632 W [/f:571  ] login failed while API key is configured"),
            Some(LogEvent::LoginFailed)
        );
    }

    #[test]
    fn a_refusal_gives_spotifys_reason() {
        use crate::error::Barred;
        let premium = Error::Refused(403, "this Spotify account needs Premium".into());
        assert!(refused("start playback", 403, &premium).ends_with("Soloist: this Spotify account needs Premium."));
        assert!(refused("start playback", 403, &Error::WebApiStatus(403)).contains("(HTTP 403)"));
        // The account is turned away whatever it asks for: Soloist has nothing to do with it.
        let barred = refused("start playback", 403, &Error::Barred(Barred::NotListed));
        assert!(barred.contains("user list") && !barred.contains("Soloist"), "{barred}");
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
    fn activates_soloist_before_transport_it_would_refuse() {
        for (command, name) in [
            (Command::Resume, "play"),
            (Command::Next, "skip_next"),
            (Command::Previous, "skip_prev"),
        ] {
            assert_eq!(
                wire(&command, None),
                Some(Wire::Send {
                    activate: true,
                    name,
                    field: None
                })
            );
        }
        assert_eq!(
            wire(&Command::Resume, Some(false)),
            Some(Wire::Send {
                activate: true,
                name: "play",
                field: None
            })
        );
        // While another device plays, as in someone else's Jam, skips and seeks go to it and
        // never take playback over.
        for command in [Command::Next, Command::Previous, Command::Seek(Duration::from_secs(9))] {
            assert_eq!(wire(&command, Some(false)), Some(Wire::Remote));
        }
        for active in [None, Some(true)] {
            assert_eq!(
                wire(&Command::Seek(Duration::from_millis(1500)), active),
                Some(Wire::Send {
                    activate: false,
                    name: "seek",
                    field: Some(("position_ms", json!(1500)))
                })
            );
        }
        // Pausing never activates, and an idle Soloist has nothing to pause.
        assert_eq!(
            wire(&Command::Pause, None),
            Some(Wire::Send {
                activate: false,
                name: "pause",
                field: None
            })
        );
        assert_eq!(wire(&Command::Pause, Some(false)), Some(Wire::Skip));
        // Settings are held, loads go through the Web API.
        assert_eq!(wire(&Command::Volume(0.5), Some(true)), None);
    }

    #[test]
    fn tracks_whether_soloist_is_the_active_device() {
        let mut live = Live::default();
        assert_eq!(live.active, None);
        live.apply(r#"{"type":"auth_state","logged_in":true,"is_active":false}"#);
        assert_eq!(live.active, Some(false));
        live.apply(r#"{"type":"device_changed","is_active":true}"#);
        assert_eq!(live.active, Some(true));
        // A state that doesn't say leaves it be.
        live.apply(r#"{"type":"playback_state","status":"paused"}"#);
        assert_eq!(live.active, Some(true));
        // A refusal makes the next command activate again.
        live.apply(r#"{"type":"error","message":"not active"}"#);
        assert_eq!(live.active, None);
    }

    #[test]
    fn holds_only_the_newest_setting_of_each_kind() {
        let mut held = Vec::new();
        hold(&mut held, Command::Volume(0.2));
        hold(&mut held, Command::Shuffle(true));
        hold(&mut held, Command::Volume(0.7));
        assert_eq!(held.len(), 2);
        assert!(matches!(held[0], Command::Shuffle(true)));
        assert!(matches!(held[1], Command::Volume(v) if (v - 0.7).abs() < 1e-9));
    }

    /// A stand-in Soloist: what Psst sends it, in order, as `command` or `command=value`.
    fn sent(ws: &mut WebSocket<TcpStream>, count: usize) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < count {
            let Message::Text(text) = ws.read().expect("Psst stopped sending") else {
                continue;
            };
            let value: Value = serde_json::from_str(text.as_str()).unwrap();
            let name = value["command"].as_str().unwrap().to_string();
            out.push(
                match ["volume", "enabled", "position_ms"]
                    .iter()
                    .find_map(|key| value.get(*key))
                {
                    Some(field) => format!("{name}={field}"),
                    None => name,
                },
            );
        }
        out
    }

    #[test]
    fn drives_soloist_over_its_websocket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let shared = Arc::new(Mutex::new(Shared {
            port: Some(listener.local_addr().unwrap().port()),
            logged_in: true,
            ..Default::default()
        }));
        let (control, inbox) = crossbeam_channel::unbounded();
        let events = Arc::new(Mutex::new(Vec::new()));
        let emit: Emit = {
            let events = events.clone();
            Arc::new(move |event| events.lock().push(event))
        };
        let looping = {
            let shared = shared.clone();
            let data = std::env::temp_dir().join("psst-soloist-test");
            let api = Arc::new(WebApi::new(None, None, 50));
            thread::spawn(move || control_loop(inbox, shared, Arc::default(), emit, data, api))
        };
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut ws = tungstenite::accept(stream).unwrap();
        let wait_for = |what: &dyn Fn(&EngineEvent) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !events.lock().iter().any(what) {
                assert!(Instant::now() < deadline, "Psst never read Soloist's event");
                thread::sleep(Duration::from_millis(5));
            }
        };

        // Restored, logged in, not Spotify's active device.
        ws.send(Message::text(
            r#"{"type":"auth_state","logged_in":true,"is_active":false}"#,
        ))
        .unwrap();
        wait_for(&|event| matches!(event, EngineEvent::Soloist(Note::Ready)));
        for command in [
            Command::Pause,
            Command::Volume(0.3),
            Command::Shuffle(true),
            Command::Resume,
        ] {
            control.send(Ctl::Run(command)).unwrap();
        }
        // Nothing to pause, play activates Soloist first, and shuffle waits until it is the
        // active device. When the volume goes depends on how the loop takes the batch.
        let got = sent(&mut ws, 4);
        let play = got.iter().position(|c| c == "play").expect("no play");
        assert!(play > 0 && got[play - 1] == "activate", "{got:?}");
        let shuffle = got.iter().position(|c| c == "set_shuffle=true");
        assert!(shuffle.is_some_and(|at| at > play), "{got:?}");
        assert!(got.iter().any(|c| c == "set_volume=30"), "{got:?}");

        // Active and playing: transport goes straight through.
        ws.send(Message::text(
            r#"{"type":"playback_state","status":"playing","is_active":true}"#,
        ))
        .unwrap();
        wait_for(&|event| matches!(event, EngineEvent::State { playing: true, .. }));
        control.send(Ctl::Run(Command::Next)).unwrap();
        control
            .send(Ctl::Run(Command::Seek(Duration::from_millis(1500))))
            .unwrap();
        control
            .send(Ctl::Run(Command::Repeat(Repeat::One)))
            .unwrap();
        assert_eq!(
            sent(&mut ws, 4),
            [
                "skip_next",
                "seek=1500",
                "set_repeat_context=false",
                "set_repeat_track=true"
            ]
        );

        control.send(Ctl::Shutdown).unwrap();
        looping.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn reads_what_soloist_logs_on_either_stream() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("psst-soloist-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("soloist");
        fs::write(
            &exe,
            "#!/bin/sh\n\
             echo 'I [x] ready, device_name=Psst device_id=abc' >&2\n\
             echo 'I [x] api: websocket server listening on 127.0.0.1:12345'\n\
             exec sleep 30\n",
        )
        .unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let child: Arc<Mutex<Option<Child>>> = Arc::default();
        let (control, _inbox) = crossbeam_channel::unbounded();
        let supervising = {
            let plan = Plan {
                exe,
                key: "key".into(),
                dir: dir.clone(),
                cache_mb: 1,
                volume: 50,
            };
            let (shared, child) = (shared.clone(), child.clone());
            thread::spawn(move || supervise(plan, shared, child, Arc::new(|_| {}), control))
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        while shared.lock().port.is_none() || shared.lock().device.is_none() {
            assert!(Instant::now() < deadline, "Psst missed Soloist's log");
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(shared.lock().device.as_deref(), Some("abc"));
        assert_eq!(shared.lock().port, Some(12345));
        assert!(shared.lock().logged_in);

        shared.lock().shutting_down = true;
        if let Some(child) = child.lock().as_mut() {
            let _ = child.kill();
        }
        supervising.join().unwrap();
        let log = fs::read_to_string(dir.join("soloist.log")).unwrap();
        assert!(log.contains("psst: ready as Spotify device abc"), "{log}");
        let _ = fs::remove_dir_all(&dir);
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
