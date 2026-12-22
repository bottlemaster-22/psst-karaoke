//! Listening to what Psst plays, so Dynamic Lyrics can follow the real beat.
//!
//! On Windows a loopback capture of Psst's own process tree (Psst and the Soloist it starts)
//! hears the song as it plays and nothing else: games and calls stay out of it. Each piece of
//! audio is placed at its song time by the player's clock and boiled down by
//! [`Ear`](psst_lyrics::kinetic::hearing::Ear); once a second the beat heard so far goes to the
//! lyrics. When a song has been heard through, what was heard is kept in its Dynamic Lyrics
//! folder, and its film is made again from the real beat.
//!
//! While a song plays, its audio is also laid down on a [`Tape`](crate::voice::tape::Tape)
//! in memory; heard through, the tape goes to [`voice`](crate::voice) to time the words.
//! Nothing of it is written to disk.
//!
//! Windows older than 10 build 20348 can't capture one program, so there the whole system's
//! sound is heard instead; that only steers the beat live and is never kept or taped, since
//! a game's sound or a call may be mixed in.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use parking_lot::Mutex;
use psst_lyrics::kinetic::music::Music;

use crate::data::Track;

/// What was heard of a song, kept beside its film.
pub const HEARD_FILE: &str = "heard.bin";

/// A song to listen to.
#[derive(Clone)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Song {
    pub key: String,
    pub track: Arc<Track>,
    pub duration: f32,
    /// The song's Dynamic Lyrics folder, where [`HEARD_FILE`] is kept.
    pub folder: PathBuf,
}

#[derive(Clone)]
struct State {
    song: Option<Song>,
    playing: bool,
    /// The player's reading: where the song was at `since`.
    at: Duration,
    since: Instant,
    /// Audio before this is let go: just after a seek, a pause or a new song.
    settle_until: Instant,
    /// Songs are taped for [`voice`](crate::voice) to time.
    keep_tape: bool,
    /// Someone looks at the lyrics: the beat is worked out while the song plays.
    follow: bool,
    stop: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl State {
    /// Where the song was at `when`, by the player's clock.
    fn position_at(&self, when: Instant) -> f64 {
        let at = self.at.as_secs_f64();
        if !self.playing {
            return at;
        }
        at + signed_secs(self.since, when)
    }
}

/// `b - a` in seconds, either way round.
fn signed_secs(a: Instant, b: Instant) -> f64 {
    match b.checked_duration_since(a) {
        Some(d) => d.as_secs_f64(),
        None => -a.duration_since(b).as_secs_f64(),
    }
}

struct LiveSlot {
    key: String,
    music: Option<Arc<Music>>,
    generation: u64,
}

/// A song heard far enough to be worth making its film again.
pub struct HeardSong {
    pub track: Arc<Track>,
    pub coverage: f32,
}

pub struct Listener {
    state: Arc<Mutex<State>>,
    live: Arc<Mutex<LiveSlot>>,
    heard: Receiver<HeardSong>,
    tapes: Receiver<crate::voice::Job>,
    last: Option<(Option<String>, bool, Duration, Instant)>,
}

impl Listener {
    /// Starts listening where the platform allows it.
    pub fn start() -> Self {
        let now = Instant::now();
        let state = Arc::new(Mutex::new(State {
            song: None,
            playing: false,
            at: Duration::ZERO,
            since: now,
            settle_until: now,
            keep_tape: false,
            follow: false,
            stop: false,
        }));
        let live = Arc::new(Mutex::new(LiveSlot {
            key: String::new(),
            music: None,
            generation: 0,
        }));
        let (heard_tx, heard) = crossbeam_channel::unbounded();
        let (tapes_tx, tapes) = crossbeam_channel::unbounded();
        #[cfg(windows)]
        {
            let (state, live) = (state.clone(), live.clone());
            let spawned = std::thread::Builder::new()
                .name("listen".into())
                .spawn(move || capture::run(state, live, heard_tx, tapes_tx));
            if let Err(err) = spawned {
                log::warn!("listening: could not start: {err}");
            }
        }
        #[cfg(not(windows))]
        drop((heard_tx, tapes_tx));
        Self {
            state,
            live,
            heard,
            tapes,
            last: None,
        }
    }

    /// Tells the listener what is playing and where, by the player's latest reading.
    pub fn update(&mut self, song: Option<&Song>, anchor: (Duration, Instant), playing: bool) {
        let key = song.map(|s| s.key.clone());
        let reading = (key.clone(), playing, anchor.0, anchor.1);
        if self.last.as_ref() == Some(&reading) {
            return;
        }
        // A seek, a pause, a new song: let the audio settle before trusting where it lands.
        let jumped = match &self.last {
            Some((k, p, at, since)) if *k == key && *p == playing => {
                let expected = if playing {
                    at.as_secs_f64() + signed_secs(*since, anchor.1)
                } else {
                    at.as_secs_f64()
                };
                (expected - anchor.0.as_secs_f64()).abs() > 0.25
            }
            _ => true,
        };
        let mut state = self.state.lock();
        if jumped {
            state.settle_until = Instant::now() + Duration::from_millis(350);
        }
        if state.song.as_ref().map(|s| &s.key) != key.as_ref() {
            state.song = song.cloned();
        }
        state.playing = playing;
        state.at = anchor.0;
        state.since = anchor.1;
        self.last = Some(reading);
    }

    /// The beat heard so far of song `key`, with a number that changes whenever it does.
    pub fn live(&self, key: &str) -> (u64, Option<Arc<Music>>) {
        let live = self.live.lock();
        if live.key == key {
            (live.generation, live.music.clone())
        } else {
            (0, None)
        }
    }

    /// Songs heard through since the last call.
    pub fn take_heard(&self) -> Vec<HeardSong> {
        self.heard.try_iter().collect()
    }

    /// Whether to work out the beat heard so far every second, for [`live`](Self::live).
    pub fn follow_live(&self, follow: bool) {
        let mut state = self.state.lock();
        if state.follow != follow {
            state.follow = follow;
        }
    }

    /// Whether songs are taped for their words to be timed, from the next song on.
    pub fn keep_tapes(&self, keep: bool) {
        let mut state = self.state.lock();
        if state.keep_tape != keep {
            state.keep_tape = keep;
        }
    }

    /// Tapes of songs heard through since the last call.
    pub fn take_tapes(&self) -> Vec<crate::voice::Job> {
        self.tapes.try_iter().collect()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.state.lock().stop = true;
    }
}

#[cfg(windows)]
mod capture {
    use std::fs;
    use std::io::BufWriter;
    use std::mem::ManuallyDrop;
    use std::sync::Condvar;

    use crossbeam_channel::Sender;
    use psst_lyrics::kinetic::hearing::{Ear, Heard};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
        IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
        IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
        AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;
    use windows_core::{implement, IUnknown, Interface, Ref, HRESULT};

    use super::*;
    use crate::voice::{tape::Tape, Job};

    const RATE: u32 = 48_000;
    const CHANNELS: usize = 2;
    /// A song counts as heard through once this much of it was heard.
    const THROUGH: f32 = 0.85;
    /// Seconds of a song to hear before its words are listened to: about a verse.
    const TAPED: f32 = 20.0;
    /// Seconds heard after which the song's own beat is known well enough to use.
    const ENOUGH: f32 = 30.0;

    /// The song being heard now.
    struct Hearing {
        song: Song,
        ear: Ear,
        /// Seconds heard when it was loaded, to tell whether anything new was heard.
        loaded: f32,
        /// The beat period found last time, so the live beat doesn't flip octave.
        period: Option<f32>,
        next_live: Instant,
        /// The song as heard, for its words to be timed.
        tape: Option<Tape>,
    }

    /// A shared-mode loopback capture, as 32-bit float stereo at 48 kHz.
    struct Capture {
        client: IAudioClient,
        capture: IAudioCaptureClient,
        event: HANDLE,
        /// The whole system's sound rather than Psst's alone.
        whole_system: bool,
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            unsafe {
                let _ = self.client.Stop();
                let _ = CloseHandle(self.event);
            }
        }
    }

    pub fn run(
        state: Arc<Mutex<State>>,
        live: Arc<Mutex<LiveSlot>>,
        heard: Sender<HeardSong>,
        tapes: Sender<Job>,
    ) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let capture = match open() {
            Ok(c) => c,
            Err(err) => {
                log::warn!("listening: no audio capture: {err}");
                return;
            }
        };
        log::info!(
            "listening: capturing {}",
            if capture.whole_system {
                "the whole system's sound (this Windows can't capture one program)"
            } else {
                "Psst and Soloist only"
            }
        );
        let clock = QpcClock::new();
        let mut samples: Vec<f32> = Vec::with_capacity(RATE as usize * CHANNELS / 5);
        let mut now_hearing: Option<Hearing> = None;
        loop {
            unsafe {
                WaitForSingleObject(capture.event, 200);
            }
            let snapshot = state.lock().clone();
            if snapshot.stop {
                if let Some(h) = now_hearing.take() {
                    finish(h, capture.whole_system, &heard, &tapes);
                }
                break;
            }
            // A new song: keep what was heard of the last one, pick up what was heard of this.
            let key = snapshot.song.as_ref().map(|s| s.key.as_str());
            if now_hearing.as_ref().map(|h| h.song.key.as_str()) != key {
                if let Some(h) = now_hearing.take() {
                    finish(h, capture.whole_system, &heard, &tapes);
                }
                let tape = snapshot.keep_tape && !capture.whole_system;
                now_hearing = snapshot.song.clone().map(|song| begin(song, tape));
                let mut slot = live.lock();
                slot.key = key.unwrap_or_default().to_string();
                slot.music = None;
                slot.generation += 1;
            }
            loop {
                let packet = match unsafe { capture.capture.GetNextPacketSize() } {
                    Ok(n) if n > 0 => n,
                    _ => break,
                };
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                let mut qpc = 0u64;
                let got = unsafe {
                    capture.capture.GetBuffer(
                        &mut data,
                        &mut frames,
                        &mut flags,
                        None,
                        Some(&mut qpc),
                    )
                };
                if got.is_err() {
                    break;
                }
                let read = Instant::now();
                samples.clear();
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if silent || data.is_null() {
                    samples.resize(frames as usize * CHANNELS, 0.0);
                } else {
                    let floats = unsafe {
                        std::slice::from_raw_parts(data as *const f32, frames as usize * CHANNELS)
                    };
                    samples.extend_from_slice(floats);
                }
                unsafe {
                    let _ = capture.capture.ReleaseBuffer(frames);
                }
                let _ = packet;
                let Some(h) = now_hearing.as_mut() else {
                    continue;
                };
                if !snapshot.playing || read < snapshot.settle_until {
                    h.ear.break_off();
                    if let Some(tape) = h.tape.as_mut() {
                        tape.break_off();
                    }
                    continue;
                }
                // When the first frame of the packet was captured, on the player's clock.
                let stamped = qpc != 0 && flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0;
                let captured = if stamped {
                    clock.instant(qpc, read)
                } else {
                    read.checked_sub(Duration::from_secs_f64(frames as f64 / RATE as f64))
                        .unwrap_or(read)
                };
                let at = snapshot.position_at(captured);
                if at < 0.0 || at > h.song.duration as f64 + 2.0 {
                    h.ear.break_off();
                    if let Some(tape) = h.tape.as_mut() {
                        tape.break_off();
                    }
                    continue;
                }
                h.ear.push(at, &samples, CHANNELS, RATE);
                if let Some(tape) = h.tape.as_mut() {
                    tape.push(at, &samples, CHANNELS, RATE);
                }
            }
            // The beat so far, once a second while playing with the lyrics open.
            if let Some(h) = now_hearing.as_mut() {
                if snapshot.playing && snapshot.follow && Instant::now() >= h.next_live {
                    h.next_live = Instant::now() + Duration::from_secs(1);
                    let now = snapshot.position_at(Instant::now()) as f32;
                    if let Some((music, period)) = h.ear.heard().live(now, h.period) {
                        h.period = Some(period);
                        let mut slot = live.lock();
                        if slot.key == h.song.key {
                            slot.music = Some(Arc::new(music));
                            slot.generation += 1;
                        }
                    }
                }
            }
        }
    }

    fn format() -> WAVEFORMATEX {
        let block = (CHANNELS * 4) as u16;
        WAVEFORMATEX {
            wFormatTag: 3, // IEEE float
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * block as u32,
            nBlockAlign: block,
            wBitsPerSample: 32,
            cbSize: 0,
        }
    }

    /// Psst's own process tree where Windows can capture one, else the whole system.
    fn open() -> windows_core::Result<Capture> {
        match process_client() {
            Ok(client) => match start(client, false) {
                Ok(capture) => return Ok(capture),
                Err(err) => log::info!("listening: process capture refused: {err}"),
            },
            Err(err) => log::info!("listening: process capture unavailable: {err}"),
        }
        let client: IAudioClient = unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?
        };
        start(client, true)
    }

    fn start(client: IAudioClient, whole_system: bool) -> windows_core::Result<Capture> {
        let format = format();
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000,
                0,
                &format,
                None,
            )?;
            let event = CreateEventW(None, false, false, None)?;
            client.SetEventHandle(event)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Capture {
                client,
                capture,
                event,
                whole_system,
            })
        }
    }

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Activated(Arc<(std::sync::Mutex<bool>, Condvar)>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
        fn ActivateCompleted(
            &self,
            _operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
        ) -> windows_core::Result<()> {
            let (lock, ready) = &*self.0;
            if let Ok(mut done) = lock.lock() {
                *done = true;
            }
            ready.notify_one();
            Ok(())
        }
    }

    /// An audio client that hears Psst's process and the ones it started (Soloist).
    fn process_client() -> windows_core::Result<IAudioClient> {
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: std::process::id(),
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let prop = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast(),
                        },
                    },
                }),
            },
        });
        let signal = Arc::new((std::sync::Mutex::new(false), Condvar::new()));
        let handler: IActivateAudioInterfaceCompletionHandler = Activated(signal.clone()).into();
        unsafe {
            let operation = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*prop as *const PROPVARIANT),
                &handler,
            )?;
            let (lock, ready) = &*signal;
            let mut done = lock.lock().map_err(|_| windows_core::Error::empty())?;
            while !*done {
                let (next, timeout) = ready
                    .wait_timeout(done, Duration::from_secs(5))
                    .map_err(|_| windows_core::Error::empty())?;
                done = next;
                if timeout.timed_out() && !*done {
                    return Err(windows_core::Error::empty());
                }
            }
            drop(done);
            let mut result = HRESULT::default();
            let mut client: Option<IUnknown> = None;
            operation.GetActivateResult(&mut result, &mut client)?;
            result.ok()?;
            client
                .ok_or_else(windows_core::Error::empty)?
                .cast::<IAudioClient>()
        }
    }

    fn begin(song: Song, tape: bool) -> Hearing {
        let heard = fs::read(song.folder.join(HEARD_FILE))
            .ok()
            .and_then(|bytes| Heard::load(&mut bytes.as_slice()).ok())
            .unwrap_or_default();
        let loaded = heard.seconds();
        // A song timed all through needs no tape.
        let tape = (tape && !crate::voice::timed_through(&song.folder)).then(|| Tape::new(song.duration));
        Hearing {
            song,
            ear: Ear::new(heard),
            loaded,
            period: None,
            next_live: Instant::now() + Duration::from_secs(2),
            tape,
        }
    }

    /// Keeps what was heard of a song, and says so when it was heard through for the first
    /// time. What was taped of it goes to have its words timed, where it was enough.
    fn finish(h: Hearing, whole_system: bool, heard: &Sender<HeardSong>, tapes: &Sender<Job>) {
        let Hearing {
            song,
            ear,
            loaded,
            tape,
            ..
        } = h;
        if let Some(tape) = tape.filter(|t| t.heard_seconds() >= TAPED) {
            let (samples, heard) = tape.into_parts();
            let _ = tapes.send(Job {
                track: song.track.clone(),
                folder: song.folder.clone(),
                tape: samples,
                heard,
                length: song.duration,
            });
        }
        let data = ear.into_heard();
        let seconds = data.seconds();
        if whole_system || seconds < loaded + 5.0 {
            return;
        }
        if fs::create_dir_all(&song.folder).is_err() {
            return;
        }
        let path = song.folder.join(HEARD_FILE);
        let tmp = song.folder.join("heard.bin.tmp");
        let written = fs::File::create(&tmp).and_then(|file| {
            let mut out = BufWriter::new(file);
            data.save(&mut out)?;
            std::io::Write::flush(&mut out)
        });
        if written.is_err() || fs::rename(&tmp, &path).is_err() {
            log::warn!("listening: could not keep what was heard of {}", song.key);
            return;
        }
        let before = loaded / song.duration.max(1.0);
        let coverage = data.coverage(song.duration);
        log::info!(
            "listening: heard {:.0}% of {} ({:.0} s)",
            coverage * 100.0,
            song.track.name,
            seconds
        );
        // The film is made again once half a minute has been heard, when the heard beat can
        // replace the guessed one, and again once the song was heard through.
        let enough = seconds >= ENOUGH && loaded < ENOUGH;
        if enough || (coverage >= THROUGH && before < THROUGH) {
            let _ = heard.send(HeardSong {
                track: song.track,
                coverage,
            });
        }
    }

    /// Turns the capture's timestamps, in 100 ns ticks of the performance counter, into
    /// instants; `Instant` runs on the same counter.
    struct QpcClock {
        frequency: i64,
    }

    impl QpcClock {
        fn new() -> Self {
            let mut frequency = 0i64;
            unsafe {
                windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut frequency);
            }
            Self {
                frequency: frequency.max(1),
            }
        }

        fn now_ticks(&self) -> i64 {
            let mut counter = 0i64;
            unsafe {
                windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut counter);
            }
            (counter as i128 * 10_000_000 / self.frequency as i128) as i64
        }

        /// The instant of `ticks`, given that `now` is about this moment.
        fn instant(&self, ticks: u64, now: Instant) -> Instant {
            let ago = self.now_ticks() - ticks as i64;
            if ago <= 0 {
                return now;
            }
            // A timestamp from more than a second ago is not to be believed.
            let ago = Duration::from_nanos((ago as u64).min(10_000_000) * 100);
            now.checked_sub(ago).unwrap_or(now)
        }
    }
}
