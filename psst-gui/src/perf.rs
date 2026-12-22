//! What drawing costs: frames, why each ran, and the CPU and GPU time spent. Logged every
//! second when PSST_FRAME_STATS is set, and shown on screen from Settings → Performance. The
//! log always gets the busiest second of every minute with something drawn in it, so that what
//! Psst costs on somebody's own computer can be read there.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Why a frame was drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// Mouse, keyboard or window input.
    Input = 0,
    /// The window changed size.
    Resize = 1,
    /// The interface asked to be drawn again at a set time.
    Timer = 2,
    /// Background work changed what the interface shows.
    App = 3,
    /// The lyrics animate.
    Lyrics = 4,
}

const WAKES: [&str; 5] = ["input", "resize", "timer", "app", "lyrics"];

/// One second of drawing, summed up.
#[derive(Clone, Default)]
pub struct Report {
    pub frames: u32,
    /// Frames that ran the interface rather than reusing its last one.
    pub interface: u32,
    pub lyrics: u32,
    /// Interface runs that changed nothing on screen, so drew nothing.
    pub skipped: u32,
    /// Main-thread milliseconds spent preparing each frame, on average.
    pub cpu_ms: f32,
    /// GPU milliseconds each frame took, on average, when the GPU can tell.
    pub gpu_ms: Option<f32>,
    /// GPU milliseconds spent on Psst in this second.
    pub gpu_busy_ms: Option<f32>,
    /// The whole process's CPU use, as a share of all cores like Task Manager shows.
    pub process_cpu: Option<f32>,
    pub wakes: [u32; 5],
    /// Where the interface asked to be drawn again, by source line, most frequent first.
    pub causes: Vec<(String, u32)>,
    /// GPU milliseconds a frame for each part of it, dearest first.
    pub parts: Vec<(&'static str, f32)>,
}

impl Report {
    pub fn line(&self) -> String {
        let mut out = format!(
            "{} fps ({} interface, {} lyrics), CPU {:.2} ms/frame",
            self.frames, self.interface, self.lyrics, self.cpu_ms
        );
        if self.skipped > 0 {
            out += &format!(", {} unchanged not drawn", self.skipped);
        }
        if let (Some(ms), Some(busy)) = (self.gpu_ms, self.gpu_busy_ms) {
            out += &format!(", GPU {ms:.3} ms/frame = {:.2}% busy", busy / 10.0);
        }
        if self.parts.len() > 1 {
            let parts: Vec<String> = self.parts.iter().map(|(name, ms)| format!("{name} {ms:.3}")).collect();
            out += &format!(" ({})", parts.join(", "));
        }
        if let Some(cpu) = self.process_cpu {
            out += &format!(", process CPU {cpu:.2}%");
        }
        let wakes: Vec<String> = WAKES
            .iter()
            .zip(self.wakes)
            .filter(|(_, n)| *n > 0)
            .map(|(name, n)| format!("{name} {n}"))
            .collect();
        if !wakes.is_empty() {
            out += &format!(", why: {}", wakes.join(" "));
        }
        if !self.causes.is_empty() {
            let causes: Vec<String> = self
                .causes
                .iter()
                .take(4)
                .map(|(at, n)| format!("{at}×{n}"))
                .collect();
            out += &format!(", asked by {}", causes.join(" "));
        }
        out
    }

    /// How hard the second was on the computer: the graphics card's share of it, else the
    /// processor's.
    fn weight(&self) -> f32 {
        self.gpu_busy_ms.map_or(0.0, |ms| ms / 10.0) + self.process_cpu.unwrap_or(0.0)
    }
}

/// How often the busiest second goes to the log.
const DIGEST: Duration = Duration::from_secs(60);

/// A minute of drawing.
struct Digest {
    since: Instant,
    /// Seconds in which something was drawn, and what they cost the card together.
    seconds: u32,
    busy_ms: f32,
    busiest: Option<(Report, String)>,
}

impl Digest {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            seconds: 0,
            busy_ms: 0.0,
            busiest: None,
        }
    }

    fn add(&mut self, report: &Report, place: impl FnOnce() -> String) {
        self.seconds += 1;
        self.busy_ms += report.gpu_busy_ms.unwrap_or(0.0);
        if self.busiest.as_ref().is_none_or(|(most, _)| report.weight() > most.weight()) {
            self.busiest = Some((report.clone(), place()));
        }
    }

    fn line(&self) -> Option<String> {
        let (report, place) = self.busiest.as_ref()?;
        let mut out = format!("cost: drew in {} s", self.seconds);
        if report.gpu_busy_ms.is_some() {
            out += &format!(", GPU {:.1}% busy on average", self.busy_ms / self.seconds as f32 / 10.0);
        }
        Some(format!("{out}; busiest second on {place}: {}", report.line()))
    }
}

pub struct Perf {
    started: Instant,
    frames: u32,
    interface: u32,
    lyrics: u32,
    skipped: u32,
    cpu: Duration,
    gpu: Vec<f32>,
    wakes: [u32; 5],
    causes: HashMap<String, u32>,
    pending: u8,
    process_mark: Option<(Instant, Duration)>,
    parts: Vec<(&'static str, f32)>,
    digest: Digest,
    /// Every second goes to the log.
    pub log: bool,
    /// Seconds count from the first frame in them, so quiet time in between is left out.
    pub quiet: bool,
}

impl Perf {
    pub fn new(log: bool) -> Self {
        Self {
            started: Instant::now(),
            frames: 0,
            interface: 0,
            lyrics: 0,
            skipped: 0,
            cpu: Duration::ZERO,
            gpu: Vec::new(),
            wakes: [0; 5],
            causes: HashMap::new(),
            pending: 0,
            process_mark: process_cpu_time().map(|t| (Instant::now(), t)),
            parts: Vec::new(),
            digest: Digest::new(Instant::now()),
            log,
            quiet: false,
        }
    }

    /// Nothing ran since the last report.
    pub fn idle(&self) -> bool {
        self.frames == 0 && self.skipped == 0
    }

    /// The first frame after a pause starts a new second, when seconds without one are left out.
    fn begin(&mut self) {
        if self.quiet && self.idle() {
            self.started = Instant::now();
            self.process_mark = process_cpu_time().map(|t| (self.started, t));
        }
    }

    /// When the current second's report is due.
    pub fn next_report(&self) -> Instant {
        self.started + Duration::from_secs(1)
    }

    /// Notes why the next frame will be drawn.
    pub fn wake(&mut self, why: Wake) {
        self.pending |= 1 << why as u8;
    }

    pub fn frame(&mut self, interface: bool, lyrics: bool, cpu: Duration) {
        self.begin();
        self.frames += 1;
        self.interface += interface as u32;
        self.lyrics += lyrics as u32;
        self.cpu += cpu;
        for (i, count) in self.wakes.iter_mut().enumerate() {
            if self.pending & (1 << i) != 0 {
                *count += 1;
            }
        }
        self.pending = 0;
    }

    /// An interface run that drew nothing, as it changed nothing.
    pub fn skipped(&mut self) {
        self.begin();
        self.skipped += 1;
        self.pending = 0;
    }

    pub fn causes(&mut self, causes: Vec<egui::RepaintCause>) {
        for cause in causes {
            let file = cause.file.rsplit(['/', '\\']).next().unwrap_or(cause.file);
            *self
                .causes
                .entry(format!("{file}:{}", cause.line))
                .or_default() += 1;
        }
    }

    pub fn gpu(&mut self, frames: Vec<f32>, parts: Vec<(&'static str, f32)>) {
        self.gpu.extend(frames);
        for (name, ms) in parts {
            match self.parts.iter_mut().find(|p| p.0 == name) {
                Some(part) => part.1 += ms,
                None => self.parts.push((name, ms)),
            }
        }
    }

    /// The report for the second that just ended, once a second has passed. `place` says
    /// what is on screen.
    pub fn tick(&mut self, timed: bool, place: impl FnOnce() -> String) -> Option<Report> {
        let now = Instant::now();
        let elapsed = now.duration_since(self.started);
        if elapsed < Duration::from_secs(1) {
            return None;
        }
        let seconds = elapsed.as_secs_f32();
        let per_second = |n: u32| (n as f32 / seconds).round() as u32;
        let gpu_total: f32 = self.gpu.iter().sum();
        let process_cpu = match (self.process_mark, process_cpu_time()) {
            (Some((then, before)), Some(after)) => {
                let wall = now.duration_since(then).as_secs_f32();
                let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
                Some((after.saturating_sub(before).as_secs_f32() / wall / cores * 100.0).max(0.0))
            }
            _ => None,
        };
        let mut causes: Vec<(String, u32)> = self.causes.drain().collect();
        causes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut parts = std::mem::take(&mut self.parts);
        parts.iter_mut().for_each(|p| p.1 /= self.gpu.len().max(1) as f32);
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let report = Report {
            frames: per_second(self.frames),
            interface: per_second(self.interface),
            lyrics: per_second(self.lyrics),
            skipped: per_second(self.skipped),
            cpu_ms: if self.frames > 0 {
                self.cpu.as_secs_f32() * 1000.0 / self.frames as f32
            } else {
                0.0
            },
            gpu_ms: (timed && !self.gpu.is_empty()).then(|| gpu_total / self.gpu.len() as f32),
            gpu_busy_ms: timed.then(|| {
                // Timings come back for most frames, not always all: scale to the frames drawn.
                let mean = if self.gpu.is_empty() {
                    0.0
                } else {
                    gpu_total / self.gpu.len() as f32
                };
                mean * self.frames as f32 / seconds
            }),
            process_cpu,
            wakes: self.wakes.map(per_second),
            causes,
            parts,
        };
        self.started = now;
        self.frames = 0;
        self.interface = 0;
        self.lyrics = 0;
        self.skipped = 0;
        self.cpu = Duration::ZERO;
        self.gpu.clear();
        self.wakes = [0; 5];
        self.process_mark = process_cpu_time().map(|t| (now, t));
        if self.log {
            log::info!("frames: {}", report.line());
        }
        if report.frames > 0 {
            self.digest.add(&report, place);
        }
        if now.duration_since(self.digest.since) >= DIGEST {
            self.digest(now);
        }
        Some(report)
    }

    fn digest(&mut self, now: Instant) {
        if let Some(line) = std::mem::replace(&mut self.digest, Digest::new(now)).line() {
            log::info!("{line}");
        }
    }
}

impl Drop for Perf {
    fn drop(&mut self) {
        self.digest(Instant::now());
    }
}

/// CPU time the whole process has used so far, all threads together.
fn process_cpu_time() -> Option<Duration> {
    #[cfg(unix)]
    {
        let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
        if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
            return None;
        }
        let micros = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
        Some(Duration::from_micros(
            micros(usage.ru_utime) + micros(usage.ru_stime),
        ))
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::FILETIME,
            System::Threading::{GetCurrentProcess, GetProcessTimes},
        };
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            return None;
        }
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        // FILETIME counts 100 ns steps.
        Some(Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_gets_the_busiest_second() {
        let second = |fps, busy| Report {
            frames: fps,
            gpu_ms: Some(busy / fps as f32),
            gpu_busy_ms: Some(busy),
            parts: vec![("interface", 0.4), ("lyrics", 0.2)],
            ..Default::default()
        };
        let mut digest = Digest::new(Instant::now());
        assert_eq!(digest.line(), None);
        digest.add(&second(60, 30.0), || "Home".into());
        digest.add(&second(144, 300.0), || "Liked Songs".into());
        digest.add(&second(60, 60.0), || "Home".into());
        let line = digest.line().unwrap();
        assert!(line.starts_with("cost: drew in 3 s, GPU 13.0% busy on average; busiest second on Liked Songs: 144 fps"), "{line}");
        assert!(line.contains("= 30.00% busy (interface 0.400, lyrics 0.200)"), "{line}");
    }
}
