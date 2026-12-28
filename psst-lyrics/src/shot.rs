//! Renders the demo without a window: screenshots for checking the look, and a benchmark of
//! what each frame costs the CPU.

use std::{path::PathBuf, sync::Arc, time::Instant};

use crate::{
    cover, demo,
    gpu::{Frame, Renderer},
    ipc::{LyricsPayload, TrackInfo},
    kinetic::{self, Kinetic},
    scene::Scene,
    text::TextEngine,
};

#[derive(Debug, Clone)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// Seconds into the demo track.
    pub at: f64,
    pub track: usize,
    pub paused: bool,
    pub help: bool,
    /// Pointer position, to show hover states.
    pub pointer: Option<(f32, f32)>,
    /// Hide the transport controls, as after the mouse rests.
    pub idle: bool,
    /// Lines in the middle of their column.
    pub center: bool,
    /// A song folder as Psst keeps it, in place of a demo track; no words are printed.
    pub song: Option<PathBuf>,
    /// A song of your own in its place: words in LRC form, and what it is called.
    pub lrc: Option<PathBuf>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub cover: Option<PathBuf>,
    /// A steady beat at this tempo, as if heard, when the song folder has none.
    pub bpm: Option<f32>,
    /// Song times to show in one sheet, in order, instead of the frame at `at`.
    pub times: Vec<f64>,
    /// Frames across the sheet.
    pub columns: u32,
    /// The other demo song comes on this many seconds in.
    pub change: Option<f64>,
    /// The view is opened at this song time.
    pub open: Option<f64>,
}

impl Default for Shot {
    fn default() -> Self {
        Self {
            width: 1600,
            height: 900,
            scale: 1.0,
            at: 14.0,
            track: 0,
            paused: false,
            help: false,
            pointer: None,
            idle: false,
            center: false,
            song: None,
            lrc: None,
            title: None,
            artist: None,
            cover: None,
            bpm: None,
            times: Vec::new(),
            columns: 2,
            change: None,
            open: None,
        }
    }
}

struct Offscreen {
    renderer: Renderer,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    text: TextEngine,
    scene: Scene,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn gpu() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::None,
        force_fallback_adapter: false,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .map_err(|err| format!("no GPU: {err}"))?;
    let info = adapter.get_info();
    eprintln!("rendering on {} ({:?})", info.name, info.backend);
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("psst lyrics offscreen"),
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|err| format!("cannot open the GPU: {err}"))
}

fn target(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lyrics shot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    (target, view)
}

fn setup(shot: &Shot) -> Result<Offscreen, String> {
    let (device, queue) = gpu()?;
    let (target, view) = target(&device, shot.width, shot.height);
    let mut renderer = Renderer::new(device, queue, FORMAT, shot.width, shot.height);
    let text = TextEngine::new();
    let mut scene = Scene::new(shot.width as f32, shot.height as f32, shot.scale);

    let (info, lyrics, art, heard) = match &shot.song {
        Some(dir) => kept_song(dir)?,
        None => {
            let track = &demo::tracks()[shot.track % 2];
            let art = match &shot.cover {
                Some(path) => cover::from_image(open_image(path)?),
                None => cover::from_image(demo::cover(shot.track)),
            };
            let (mut info, mut lyrics) = (track.info.clone(), track.lyrics());
            if let Some(path) = &shot.lrc {
                let words = std::fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
                lyrics.lines = parse_lrc(&words);
                info.duration_ms = lyrics.lines.last().map_or(0, |l| l.start_ms) + 10_000;
            }
            for (own, of) in [(&mut info.title, &shot.title), (&mut info.artist, &shot.artist)] {
                if let Some(name) = of {
                    own.clone_from(name);
                }
            }
            (info, lyrics, art, None)
        }
    };
    let duration = info.duration_ms as f32 / 1000.0;
    let music = heard.or_else(|| {
        let mut music = steady_beat(shot.bpm?, duration).hear(duration).0;
        music.source = kinetic::music::Source::Audio;
        Some(music)
    });
    scene.set_text_style(1.0, shot.center);
    scene.set_track(Some(info));
    scene.set_lyrics(&lyrics);
    let shape = crate::contour(duration, music.as_ref().filter(|m| !m.energy.is_empty()), Some(scene.song()));
    scene.set_contour(&Arc::new(shape));
    scene.set_music(music.map(Arc::new), 0.0);
    scene.set_liked(Some(shot.track.is_multiple_of(2)));
    renderer.set_art(&art);
    scene.set_art(art.light);
    scene.set_playing(true);
    Ok(Offscreen {
        renderer,
        target,
        view,
        text,
        scene,
    })
}

impl Offscreen {
    /// Another demo song comes on.
    fn play(&mut self, track: usize) {
        let song = &demo::tracks()[track % 2];
        let art = cover::from_image(demo::cover(track));
        self.scene.set_track(Some(song.info.clone()));
        self.scene.set_lyrics(&song.lyrics());
        let duration = song.info.duration_ms as f32 / 1000.0;
        let shape = crate::contour(duration, None, Some(self.scene.song()));
        self.scene.set_contour(&Arc::new(shape));
        self.renderer.set_art(&art);
        self.scene.set_art(art.light);
    }

    fn step(&mut self, wall: f64, song_t: f64, dt: f32) {
        self.scene.update(&mut self.text, wall, song_t, dt);
        self.renderer.sync_atlas(&mut self.text.atlas);
        if self.scene.lyrics_changed {
            self.renderer.set_lyric_glyphs(self.scene.lyric_glyphs());
            self.scene.lyrics_changed = false;
        }
        if self.scene.labels_changed {
            self.renderer.set_label_glyphs(self.scene.label_glyphs());
            self.scene.labels_changed = false;
        }
    }

    fn draw(&mut self, song_t: f64) {
        let frame = Frame {
            globals: self.scene.globals(song_t),
            lines: self.scene.line_states(),
            shapes: self.scene.shapes(),
            overlay_from: self.scene.overlay_from(),
            redraw_backdrop: self.scene.backdrop_moved(),
        };
        self.renderer.render(&self.view, &frame);
    }

    fn read_back(&self, width: u32, height: u32) -> Result<image::RgbaImage, String> {
        read_back(
            self.renderer.device(),
            self.renderer.queue(),
            &self.target,
            width,
            height,
        )
    }
}

/// A song Psst kept: what it is, its words, its cover, and what was heard of it.
#[allow(clippy::type_complexity)]
fn kept_song(
    dir: &std::path::Path,
) -> Result<(TrackInfo, LyricsPayload, cover::Cover, Option<kinetic::music::Music>), String> {
    let read = |name: &str| std::fs::read(dir.join(name)).map_err(|err| format!("cannot read {name}: {err}"));
    let lyrics: LyricsPayload =
        serde_json::from_slice(&read("lyrics.json")?).map_err(|err| format!("lyrics.json: {err}"))?;
    let film: kinetic::Film = serde_json::from_slice(&read("film.json")?).map_err(|err| format!("film.json: {err}"))?;
    let art = read("cover.jpg").map(|b| crate::stage::decode_cover(&b)).unwrap_or_else(|_| cover::placeholder());
    let heard = read("heard.bin")
        .ok()
        .and_then(|b| kinetic::hearing::Heard::load(&mut b.as_slice()).ok())
        .and_then(|heard| heard.hear(film.duration));
    let info = TrackInfo {
        id: lyrics.track_id.clone(),
        title: film.title,
        artist: film.artist,
        album: film.album,
        duration_ms: (film.duration * 1000.0) as u64,
    };
    Ok((info, lyrics, art, heard.map(|h| h.music)))
}

/// Plays the song up to `shot.at`, or to each of `shot.times`, and saves what is seen as a PNG.
pub fn screenshot(shot: &Shot, out: &PathBuf) -> Result<(), String> {
    let mut offscreen = setup(shot)?;
    let times = if shot.times.is_empty() {
        vec![shot.at]
    } else {
        shot.times.clone()
    };
    let columns = shot.columns.clamp(1, times.len() as u32);
    let rows = (times.len() as u32).div_ceil(columns);
    let mut sheet = image::RgbaImage::new(shot.width * columns, shot.height * rows);
    let step = 1.0 / 60.0;
    let mut wall = 0.0;
    let mut t = f64::NEG_INFINITY;
    let mut first = true;
    let mut change = shot.change;
    let mut open = shot.open;
    for (index, &at) in times.iter().enumerate() {
        // Play the seconds before, so everything has settled the way it would on screen.
        if at < t || at - t > 5.0 {
            t = (at - 5.0).max(0.0);
        }
        let mut frame = 0u64;
        while t < at {
            if shot.help && first {
                offscreen.scene.toggle_help();
            }
            if let Some((x, y)) = shot.pointer {
                offscreen.scene.pointer_moved(x, y);
            }
            if shot.idle && wall > 0.2 {
                offscreen.scene.set_controls_visible(false);
            }
            if shot.paused && t > at - 1.0 {
                offscreen.scene.set_playing(false);
            }
            if change.is_some_and(|change| t >= change) {
                change = None;
                offscreen.play(shot.track + 1);
            }
            if open.is_some_and(|open| t >= open) {
                open = None;
                offscreen.scene.enter();
            }
            offscreen.step(wall, t, step as f32);
            first = false;
            frame += 1;
            t += step;
            wall += step;
            // Let the GPU catch up now and then, as vsync would.
            if frame.is_multiple_of(60) {
                offscreen.draw(t);
            }
        }
        offscreen.step(wall, at, step as f32);
        offscreen.draw(at);
        t = at;
        let image = offscreen.read_back(shot.width, shot.height)?;
        let (x, y) = (index as u32 % columns * shot.width, index as u32 / columns * shot.height);
        image::imageops::replace(&mut sheet, &image, x as i64, y as i64);
    }
    sheet
        .save(out)
        .map_err(|err| format!("cannot save {}: {err}", out.display()))?;
    Ok(())
}

/// Measures the CPU time of `frames` frames at 60 fps: scene update, uploads and command
/// recording, the work the window's main thread does per frame.
pub fn bench(shot: &Shot, frames: usize) -> Result<String, String> {
    let mut offscreen = setup(shot)?;
    let mut update = Vec::with_capacity(frames);
    let mut record = Vec::with_capacity(frames);
    let mut t = shot.at;
    // Warm up: lay out text, fill the atlas.
    for _ in 0..30 {
        offscreen.step(t, t, 1.0 / 60.0);
        offscreen.draw(t);
        t += 1.0 / 60.0;
    }
    offscreen
        .renderer
        .device()
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| err.to_string())?;
    for frame in 0..frames {
        let started = Instant::now();
        offscreen.step(t, t, 1.0 / 60.0);
        let updated = Instant::now();
        offscreen.draw(t);
        let recorded = Instant::now();
        update.push(updated.duration_since(started).as_secs_f64() * 1e6);
        record.push(recorded.duration_since(updated).as_secs_f64() * 1e6);
        // Let the GPU catch up now and then, as vsync would.
        if frame % 4 == 3 {
            offscreen
                .renderer
                .device()
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|err| err.to_string())?;
        }
        t += 1.0 / 60.0;
    }
    let summary = |name: &str, samples: &mut Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        let p50 = samples[samples.len() / 2];
        let p99 = samples[(samples.len() * 99) / 100];
        format!("{name}: mean {mean:.0} µs, median {p50:.0} µs, p99 {p99:.0} µs")
    };
    Ok(format!(
        "{} frames from {:.1} s\n{}\n{}",
        frames,
        shot.at,
        summary("scene update", &mut update),
        summary("upload + record + submit", &mut record)
    ))
}

fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<image::RgbaImage, String> {
    let row = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lyrics shot read back"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| format!("GPU did not finish: {err}"))?;
    receiver
        .recv()
        .map_err(|_| "read back was dropped".to_string())?
        .map_err(|err| format!("cannot read the frame: {err}"))?;
    let data = slice
        .get_mapped_range()
        .map_err(|err| format!("cannot read the frame: {err}"))?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let start = y * row as usize;
        pixels.extend_from_slice(&data[start..start + width as usize * 4]);
    }
    drop(data);
    buffer.unmap();
    image::RgbaImage::from_raw(width, height, pixels).ok_or_else(|| "bad frame size".to_string())
}

/// Dynamic Lyrics without a window: a contact sheet of frames from a song's film.
#[derive(Debug, Clone)]
pub struct FilmShot {
    pub width: u32,
    pub height: u32,
    /// Which demo song, when no lyrics file is given.
    pub track: usize,
    /// Give the sung shots every layout, backdrop and word effect in turn, to see them all.
    pub all_kinds: bool,
    pub frames: usize,
    /// Seconds into each shot to show; negative picks a moment near the shot's middle.
    pub into: f32,
    /// A song of your own: timed lyrics in LRC form.
    pub lrc: Option<PathBuf>,
    pub title: Option<String>,
    pub artist: Option<String>,
    /// Spotify's number of the song.
    pub track_id: Option<String>,
    pub genres: Vec<String>,
    /// What else is known of the artist: a biography, similar artists, records.
    pub about: kinetic::About,
    /// The cover, instead of a painted one.
    pub cover: Option<PathBuf>,
    /// Photos of the artist.
    pub photos: Vec<PathBuf>,
    /// Covers of the artist's other records.
    pub sleeves: Vec<PathBuf>,
    /// Spotify's audio analysis of the song, as JSON.
    pub analysis: Option<PathBuf>,
    /// A steady beat at this tempo, standing in for Spotify's analysis.
    pub bpm: Option<f32>,
    /// The song as it is heard for the first time, its beat found while it plays: a recording
    /// (`.wav` of 16 bits) or what Psst kept of one (`heard.bin`).
    pub live: Option<PathBuf>,
    /// With a steady beat: the song as if heard, the drums coming in this many seconds in.
    pub intro: Option<f32>,
    /// A look to use instead of the one the song suggests.
    pub look: Option<kinetic::Look>,
    /// Song times to show, instead of one frame per shot.
    pub at: Vec<f32>,
    /// Frames across the sheet.
    pub columns: u32,
    /// A song folder as Psst keeps it (lyrics.json, cover.jpg, heard.bin, film.json): the
    /// film is directed again from it the way Psst does, and no words are printed.
    pub song: Option<PathBuf>,
    /// Frames from `from` to `to` seconds at `fps`, saved one PNG each, to check motion.
    pub clip: Option<(f32, f32, f32)>,
    /// What the listener chose: motion, flashes, grain.
    pub options: kinetic::Options,
}

impl Default for FilmShot {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            track: 0,
            all_kinds: false,
            frames: 12,
            into: -1.0,
            lrc: None,
            title: None,
            artist: None,
            track_id: None,
            genres: Vec::new(),
            about: kinetic::About::default(),
            cover: None,
            photos: Vec::new(),
            sleeves: Vec::new(),
            analysis: None,
            live: None,
            bpm: None,
            intro: None,
            look: None,
            at: Vec::new(),
            columns: 3,
            song: None,
            clip: None,
            options: kinetic::Options::default(),
        }
    }
}

/// Reads timed lyrics in LRC form: `[mm:ss.xx] words`, one or more times to a line.
pub fn parse_lrc(text: &str) -> Vec<crate::ipc::LyricLine> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            if let Some(ms) = lrc_time(&inner[..end]) {
                stamps.push(ms);
            }
            rest = inner[end + 1..].trim_start();
        }
        for ms in stamps {
            lines.push(crate::ipc::LyricLine {
                start_ms: ms,
                end_ms: 0,
                text: rest.to_string(),
                words: Vec::new(),
            });
        }
    }
    lines.sort_by_key(|l| l.start_ms);
    lines
}

fn lrc_time(tag: &str) -> Option<u64> {
    let (m, s) = tag.split_once(':')?;
    let m: u64 = m.trim().parse().ok()?;
    let s: f64 = s.trim().parse().ok()?;
    Some(m * 60_000 + (s * 1000.0).round() as u64)
}

/// A beat that never drifts, bars of four, and nothing else heard.
fn steady_beat(bpm: f32, duration: f32) -> kinetic::music::Analysis {
    let period = 60.0 / bpm.clamp(40.0, 240.0);
    let beats: Vec<f32> = (0..)
        .map(|i| i as f32 * period)
        .take_while(|&t| t < duration)
        .collect();
    let bars = beats.iter().step_by(4).copied().collect();
    kinetic::music::Analysis {
        duration,
        tempo: bpm,
        loudness: -8.0,
        beats,
        bars,
        ..Default::default()
    }
}

fn open_image(path: &PathBuf) -> Result<image::RgbaImage, String> {
    image::open(path)
        .map(|i| i.to_rgba8())
        .map_err(|err| format!("cannot open {}: {err}", path.display()))
}

/// The pictures a film draws from, the cover first, and what the director is told of the rest.
fn pictures_of(shot: &FilmShot, cover: cover::Photo) -> Result<(Vec<cover::Photo>, Vec<kinetic::PictureInput>), String> {
    let mut photos = vec![cover];
    let mut pictures = Vec::new();
    let artist = shot.photos.iter().map(|p| (p, kinetic::PictureKind::Artist));
    let sleeves = shot.sleeves.iter().map(|p| (p, kinetic::PictureKind::Release));
    for (path, kind) in artist.chain(sleeves) {
        let photo = cover::photo(&open_image(path)?);
        pictures.push(kinetic::PictureInput {
            kind,
            file: path.display().to_string(),
            luma: photo.luma,
            aspect: photo.aspect,
        });
        photos.push(photo);
    }
    Ok((photos, pictures))
}

/// What Psst makes of the beat as it hears a song for the first time: news of it every second.
#[derive(Default)]
struct News {
    all: Vec<Option<Arc<kinetic::music::Music>>>,
    told: usize,
}

impl News {
    fn of(shot: &FilmShot) -> Result<Self, String> {
        let all = shot.live.as_ref().map_or(Ok(Vec::new()), heard_live)?;
        Ok(Self { all, told: usize::MAX })
    }

    /// Gives `player` what is known of the beat at `t`, if that is news.
    fn tell(&mut self, player: &mut Kinetic, t: f64) -> bool {
        let second = t.max(0.0) as usize;
        let known = self.all.get(second).cloned().flatten().filter(|_| second != self.told);
        self.told = second;
        let new = known.is_some();
        if new {
            player.set_live_music(known);
        }
        new
    }
}

fn heard_live(path: &PathBuf) -> Result<Vec<Option<Arc<kinetic::music::Music>>>, String> {
    use kinetic::hearing::{Ear, Heard, FPS};
    let bytes = std::fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    let heard = if bytes.starts_with(b"RIFF") {
        let number = |at: usize| bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let (channels, rate) = ((number(22) & 0xffff) as usize, number(24));
        let data = bytes.windows(4).position(|w| w == b"data").ok_or("no sound in that file")? + 8;
        let samples: Vec<f32> = bytes[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let mut ear = Ear::default();
        ear.push(0.0, &samples, channels.max(1), rate);
        ear.into_heard()
    } else {
        Heard::load(&mut bytes.as_slice()).map_err(|err| format!("{}: {err}", path.display()))?
    };
    let mut period = None;
    let seconds = heard.frames() / FPS as usize;
    let news = (0..=seconds).map(|second| {
        // No more than was heard by then.
        let n = (second * FPS as usize).min(heard.frames());
        let slow = (n * heard.chroma.len()).checked_div(heard.frames()).unwrap_or(0);
        let so_far = Heard {
            onset: heard.onset[..n].to_vec(),
            low: heard.low[..n].to_vec(),
            high: heard.high[..n].to_vec(),
            loud: heard.loud[..n].to_vec(),
            known: heard.known[..n].to_vec(),
            chroma: heard.chroma[..slow].to_vec(),
            bright: heard.bright[..slow].to_vec(),
        };
        let (music, own) = so_far.live(second as f32, period)?;
        period = Some(own);
        Some(Arc::new(music))
    });
    Ok(news.collect())
}

/// How whoever dances moves while the beat becomes known, for whoever checks that nothing
/// jumps: the frames right after news of the beat, beside the ones before them.
#[derive(Default)]
struct Stirred {
    last: Vec<(usize, Vec<glam::Vec3>)>,
    /// How far any joint went since the picture before, where somebody was there in both.
    went: Option<f32>,
    all: Vec<(f64, f32, f32)>,
    /// Whoever stays where they are and is another way all of a sudden, without a cut.
    odd: Vec<(f64, f32)>,
}

impl Stirred {
    fn frame(&mut self, player: &Kinetic, t: f64, news: bool) {
        let now = player.joints();
        let went = now
            .iter()
            .zip(&self.last)
            .filter(|(a, b)| a.0 == b.0)
            .flat_map(|(a, b)| a.1.iter().zip(&b.1).map(|(p, q)| p.distance(*q)))
            .max_by(f32::total_cmp);
        if let (true, Some(went), Some(before)) = (news, went, self.went) {
            self.all.push((t, went, before));
        }
        for (a, b) in now.iter().zip(&self.last).filter(|(a, b)| a.0 == b.0) {
            let way = a.1[0] - b.1[0];
            let most = a.1.iter().zip(&b.1).map(|(p, q)| (*p - *q - way).length()).fold(0.0, f32::max);
            if way.length() < 0.25 && most > 0.24 && !player.cut() {
                self.odd.push((t, most));
            }
        }
        (self.last, self.went) = (now, went);
    }

    fn told(mut self) -> String {
        let n = self.all.len().max(1);
        let jumps = self.all.iter().filter(|(_, went, before)| *went > before * 1.6 + 0.02).count();
        self.all.sort_by(|a, b| (b.1 - b.2).total_cmp(&(a.1 - a.2)));
        let worst: Vec<String> = self.all.iter().take(8).map(|(t, went, before)| format!("{:.0} cm at {t:.0} s (before {:.1})", went * 100.0, before * 100.0)).collect();
        self.odd.sort_by(|a, b| b.1.total_cmp(&a.1));
        let odd: Vec<String> = self.odd.iter().take(6).map(|(t, most)| format!("{:.0} cm at {t:.2} s", most * 100.0)).collect();
        format!("news of the beat {n} times, a jump {jumps} times; most: {}; without news or a cut {}: {}", worst.join(", "), self.odd.len(), odd.join(", "))
    }
}

/// Directs a song kept by Psst again, from what Psst kept of it.
fn song_film(dir: &std::path::Path, shot: &FilmShot) -> Result<(kinetic::Film, Vec<cover::Photo>), String> {
    let read = |name: &str| std::fs::read(dir.join(name)).map_err(|err| format!("cannot read {name}: {err}"));
    let lyrics: crate::ipc::LyricsPayload =
        serde_json::from_slice(&read("lyrics.json")?).map_err(|err| format!("lyrics.json: {err}"))?;
    let old: kinetic::Film = serde_json::from_slice(&read("film.json")?).map_err(|err| format!("film.json: {err}"))?;
    let art = read("cover.jpg").map(|b| crate::stage::decode_cover(&b)).unwrap_or_else(|_| cover::placeholder());
    let hearing = read("heard.bin")
        .ok()
        .and_then(|b| kinetic::hearing::Heard::load(&mut b.as_slice()).ok())
        .and_then(|heard| heard.hear(old.duration));
    match &hearing {
        Some(h) => eprintln!(
            "heard {:.0}% of the song: {:.1} bpm, clarity {:.2}, {} beats, intro ends {:?}",
            h.coverage * 100.0,
            h.music.tempo,
            h.clarity,
            h.music.beats.len(),
            h.intro_end
        ),
        None => eprintln!("nothing heard"),
    }
    let (photos, pictures) = pictures_of(shot, art.photo())?;
    let input = kinetic::FilmInput {
        track_id: &old.track_id,
        title: &old.title,
        artist: &old.artist,
        album: &old.album,
        duration: old.duration,
        lyrics: &lyrics,
        cover: Some(&art),
        analysis: None,
        hearing: hearing.as_ref(),
        genres: &shot.genres,
        about: &shot.about,
        pictures: &pictures,
        look: shot.look,
        explicit: false,
    };
    Ok((kinetic::direct(&input), photos))
}

fn demo_film(shot: &FilmShot) -> Result<(kinetic::Film, Vec<cover::Photo>), String> {
    use crate::ipc::{LyricsPayload, LyricsStatus};
    let tracks = demo::tracks();
    let track = &tracks[shot.track % tracks.len()];
    let (lyrics, id, mut title, mut artist, album, duration) = match &shot.lrc {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
            let lines = parse_lrc(&text);
            let end = lines.last().map_or(0, |l| l.start_ms) as f32 / 1000.0 + 10.0;
            let name = path
                .file_stem()
                .map_or("Untitled".into(), |s| s.to_string_lossy().replace(['-', '_'], " "));
            let id = format!("lrc:{}", path.display());
            let payload = LyricsPayload {
                track_id: id.clone(),
                status: LyricsStatus::Synced,
                lines,
            };
            (payload, id, name, "Test Artist".to_string(), String::new(), end)
        }
        None => (
            track.lyrics(),
            track.info.id.clone(),
            track.info.title.clone(),
            track.info.artist.clone(),
            track.info.album.clone(),
            track.info.duration_ms as f32 / 1000.0,
        ),
    };
    if let Some(t) = &shot.title {
        title = t.clone();
    }
    if let Some(a) = &shot.artist {
        artist = a.clone();
    }
    let art = match &shot.cover {
        Some(path) => cover::from_image(open_image(path)?),
        None => cover::from_image(demo::cover(shot.track)),
    };
    let (photos, pictures) = pictures_of(shot, art.photo())?;
    let analysis = match (&shot.analysis, shot.bpm) {
        (Some(path), _) => {
            let bytes = std::fs::read(path)
                .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
            Some(
                kinetic::music::Analysis::from_json(&bytes)
                    .ok_or_else(|| format!("{} is not an audio analysis", path.display()))?,
            )
        }
        (None, Some(bpm)) => Some(steady_beat(bpm, duration)),
        (None, None) => None,
    };
    // A steady beat heard in full, with an intro before the drums.
    let hearing = match (shot.intro, &analysis) {
        (Some(end), Some(a)) => {
            let (music, feel, sections) = a.hear(duration);
            Some(kinetic::hearing::Hearing {
                music,
                feel,
                sections,
                key: None,
                clarity: 1.0,
                intro_end: Some(end),
                coverage: 1.0,
            })
        }
        _ => None,
    };
    let input = kinetic::FilmInput {
        track_id: shot.track_id.as_ref().unwrap_or(&id),
        title: &title,
        artist: &artist,
        album: &album,
        duration,
        lyrics: &lyrics,
        cover: Some(&art),
        analysis: analysis.as_ref(),
        hearing: hearing.as_ref(),
        genres: &shot.genres,
        about: &shot.about,
        pictures: &pictures,
        look: shot.look,
        explicit: false,
    };
    let mut film = kinetic::direct(&input);
    if shot.all_kinds {
        every_kind(&mut film);
    }
    Ok((film, photos))
}

/// Gives the sung shots every layout, backdrop and word effect in turn.
fn every_kind(film: &mut kinetic::Film) {
    use kinetic::{Back, Fx, Layout};
    const BACKS: [Back; 19] = [
        Back::Image,
        Back::Solid,
        Back::Duotone,
        Back::Halftone,
        Back::Xerox,
        Back::Poster,
        Back::Blur,
        Back::Split,
        Back::Paper,
        Back::Rays,
        Back::Aura,
        Back::Stripes,
        Back::Grid,
        Back::Stars,
        Back::Checker,
        Back::Collage,
        Back::Tunnel,
        Back::Screen,
        Back::Smoke,
    ];
    const FXS: [Fx; 15] = [
        Fx::Fall,
        Fx::Rise,
        Fx::Shake,
        Fx::Spin,
        Fx::Stretch,
        Fx::Glitch,
        Fx::Flicker,
        Fx::Melt,
        Fx::Burn,
        Fx::Freeze,
        Fx::Explode,
        Fx::Wave,
        Fx::Big,
        Fx::Small,
        Fx::Echo,
    ];
    let faces = film.faces;
    let mut k = 0;
    for s in film.shots.iter_mut() {
        if !Layout::SUNG.contains(&s.layout) || s.words.is_empty() {
            continue;
        }
        s.layout = Layout::SUNG[k % Layout::SUNG.len()];
        s.back = Some(BACKS[k % BACKS.len()]);
        s.face = match s.layout {
            Layout::Labels | Layout::Arc | Layout::Grid | Layout::Bubbles => faces.label,
            Layout::Neon => faces.script,
            Layout::Typewriter => faces.mono,
            Layout::Stack | Layout::Flow => faces.serif,
            _ => faces.display,
        };
        if let Some(w) = s.words.iter_mut().rev().find(|w| w.text.chars().count() > 3) {
            w.fx = FXS[k % FXS.len()];
            w.emphasis = true;
        }
        k += 1;
    }
}

/// Saves a grid of frames, one per shot or one per time asked for, as a PNG.
pub fn film_sheet(shot: &FilmShot, out: &PathBuf) -> Result<(), String> {
    let (device, queue) = gpu()?;
    let (film, photos) = match &shot.song {
        Some(dir) => song_film(dir, shot)?,
        None => demo_film(shot)?,
    };
    let private = shot.song.is_some();
    if std::env::var("PSST_ICONS").is_ok() {
        for s in &film.shots {
            if let Some(icon) = s.icon {
                let k = s.words.iter().position(|w| w.icon);
                let line: Vec<String> = s
                    .words
                    .iter()
                    .enumerate()
                    .map(|(i, w)| if Some(i) == k { format!("[{}]", w.text) } else { w.text.clone() })
                    .collect();
                let at = k.map_or(f32::NAN, |k| s.words[k].at);
                eprintln!("icon {:7.2} word {:7.2} {} {:?} | {}", s.start, at, icon, s.page.page, line.join(" "));
            }
        }
    }
    if std::env::var("PSST_SHOT_TIMES").is_ok() {
        for (i, s) in film.shots.iter().enumerate() {
            let first = s.words.first().map_or(f32::NAN, |w| w.at);
            let last = s.words.last().map_or(f32::NAN, |w| w.at + w.hold);
            eprintln!(
                "shot {i:2} {:7.2}-{:7.2} first word {:7.2} last ends {:7.2} {:?}{} {:?} {:?} {:?} tilt {} {}",
                s.start,
                s.end,
                first,
                last,
                s.page.ground,
                if s.chorus { " chorus" } else { "" },
                s.page.page,
                s.page.cam,
                s.page.trans,
                s.page.tilt,
                if s.icon.is_some() { "icon" } else { "" }
            );
        }
    }
    if let Ok(path) = std::env::var("PSST_DUMP_MUSIC") {
        let json = serde_json::to_vec(&film.music).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    eprintln!(
        "film: {:?}, beat {:?} at {:.0} bpm, {} scenes, {} shots, faces {:?}",
        film.look,
        film.music.source,
        film.music.tempo,
        film.scenes.len(),
        film.shots.len(),
        film.faces
    );
    let hex = |c: [f32; 3]| format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
    let scheme = |s: &kinetic::Scheme| format!("bg {} ink {} accent {} accent2 {}", hex(s.bg), hex(s.ink), hex(s.accent), hex(s.accent2));
    eprintln!("mood {:?}, scheme {}", film.mood, scheme(&film.scheme));
    for (i, s) in film.schemes.iter().enumerate() {
        eprintln!("  world {i}: {}", scheme(s));
    }
    for s in &film.scenes {
        eprintln!(
            "  scene {:6.2}–{:6.2} {:?} {:?} {:?} {:?} motif {:?} repeat {}",
            s.start, s.end, s.role, s.back, s.tone, s.particles, s.motif, s.repeat
        );
    }
    for s in film.shots.iter().filter(|_| !private) {
        // Each word, `*` when it carries the line, its effect in brackets.
        let words: Vec<String> = s
            .words
            .iter()
            .map(|w| {
                let mut t = w.text.clone();
                if w.emphasis {
                    t.push('*');
                }
                if w.fx != kinetic::film::Fx::None {
                    t.push_str(&format!("[{:?}]", w.fx));
                }
                t
            })
            .collect();
        eprintln!(
            "  shot {:6.2}–{:6.2} {:?} {:?} {:?}{} “{}”",
            s.start,
            s.end,
            s.layout,
            s.face,
            s.enter,
            if s.chorus { " chorus" } else { "" },
            words.join(" ")
        );
    }
    let (texture, view) = target(&device, shot.width, shot.height);
    let mut player = Kinetic::new(kinetic::Backstage::new(device.clone(), queue.clone(), FORMAT), shot.width, shot.height);
    player.set_options(shot.options);
    let label = |s: &kinetic::Shot, t: f32| {
        let words: Vec<&str> = s.words.iter().map(|w| w.text.as_str()).collect();
        let back = s
            .back
            .unwrap_or_else(|| film.scenes[film.scene_at(t)].back);
        let mut line = words.join(" ");
        if line.chars().count() > 48 {
            line = line.chars().take(47).collect::<String>() + "…";
        }
        // A real song's words are its own: only how many there are.
        if private {
            line = format!("{} words", words.len());
        }
        if film.version >= 7 {
            format!("({:?} on {:?}{}) “{line}”", s.page.page, s.page.ground, if s.page.flash { " flash" } else { "" })
        } else {
            format!("{:?}/{:?}/{:?} “{line}”", s.layout, back, s.face)
        }
    };
    let times: Vec<(f64, String)> = if shot.at.is_empty() {
        film.shots
            .iter()
            .take(shot.frames)
            .map(|s| {
                let len = s.end - s.start;
                let into = if shot.into >= 0.0 {
                    shot.into.min(len - 0.05)
                } else {
                    (len * 0.6).min(2.2)
                };
                let t = s.start + into;
                (t as f64, label(s, t))
            })
            .collect()
    } else {
        shot.at
            .iter()
            .map(|&t| {
                let s = &film.shots[kinetic::current_shot(&film.shots, t)];
                (t as f64, label(s, t))
            })
            .collect()
    };
    let only = |name: &str| std::env::var(name).unwrap_or_default();
    player.rehearse(&only("PSST_WORLD"), &only("PSST_STAGING"));
    player.set_film(Some(Arc::new(film)), &photos);
    player.gather();
    if let Some((from, to, fps)) = shot.clip {
        std::fs::create_dir_all(out).map_err(|err| format!("cannot make {}: {err}", out.display()))?;
        let step = 1.0 / fps.max(0.01) as f64;
        let to = to.min(player.film().map_or(to, |f| f.duration));
        let mut t = from as f64;
        let mut n = 0;
        let mut news = News::of(shot)?;
        let mut stirred = std::env::var("PSST_STIR").is_ok().then(Stirred::default);
        while t <= to as f64 {
            let new = news.tell(&mut player, t);
            player.sync(t, false);
            if stirred.is_some() {
                player.build_frame();
            } else {
                player.render(&view);
            }
            if let Some(stirred) = &mut stirred {
                stirred.frame(&player, t, new);
                n += 1;
                t += step;
                continue;
            }
            let frame = read_back(&device, &queue, &texture, shot.width, shot.height)?;
            let path = out.join(format!("f{n:05}.png"));
            frame.save(&path).map_err(|err| format!("cannot save {}: {err}", path.display()))?;
            n += 1;
            t += step;
        }
        eprintln!("{n} frames");
        if let Some(stirred) = stirred {
            println!("{}", stirred.told());
        }
        return Ok(());
    }
    let cols = shot.columns.max(1);
    let rows = (times.len() as u32).div_ceil(cols);
    // One frame is kept at full size.
    let (tw, th) = if times.len() == 1 {
        (shot.width, shot.height)
    } else {
        (shot.width / 2, shot.height / 2)
    };
    let mut sheet = image::RgbaImage::new(tw * cols, th * rows.max(1));
    for (i, (t, label)) in times.iter().enumerate() {
        player.sync(*t, false);
        // Twice: the first frame lays the words out.
        player.render(&view);
        player.render(&view);
        let frame = read_back(&device, &queue, &texture, shot.width, shot.height)?;
        let small = image::imageops::resize(&frame, tw, th, image::imageops::FilterType::Triangle);
        image::imageops::replace(
            &mut sheet,
            &small,
            ((i as u32 % cols) * tw) as i64,
            ((i as u32 / cols) * th) as i64,
        );
        eprintln!("{i}: {t:.2}s {} {label}", player.describe(*t as f32));
    }
    sheet
        .save(out)
        .map_err(|err| format!("cannot save {}: {err}", out.display()))
}

/// Which words of a song's film cannot be read as they are sung, one line each, without
/// saying what they are.
/// The robots of the house by themselves, to judge them. `PSST_CREW` says from where, one view
/// after another: `who,yaw,pitch,distance,height,night,time` with −1 for all four.
pub fn crew_sheet(shot: &FilmShot, out: &PathBuf) -> Result<(), String> {
    use crate::space::{Camera, Engine, Frame};
    let views = std::env::var("PSST_CREW").unwrap_or("-1,0,0,9,1.6,0,0".into());
    let views: Vec<Vec<f32>> = views.split(';').map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).collect();
    let (device, queue) = gpu()?;
    let mut engine = Engine::new(device.clone(), queue.clone(), FORMAT);
    let (texture, view) = target(&device, shot.width, shot.height);

    let columns = shot.columns.clamp(1, views.len() as u32);
    let mut sheet = image::RgbaImage::new(shot.width * columns, shot.height * (views.len() as u32).div_ceil(columns));
    for (k, v) in views.iter().enumerate() {
        let &[who, yaw, pitch, far, high, night, t] = v.as_slice() else { return Err("a view has seven numbers".into()) };
        let (list, mut globals, post) = kinetic::lineup(&mut engine, (who >= 0.0).then_some(who as usize), night > 0.5);
        let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
        let mut camera = Camera { eye: glam::Vec3::ZERO, yaw, pitch, roll: 0.0, spread: 0.3 };
        camera.eye = glam::Vec3::new(0.0, high, 0.0) - camera.axes()[2] * far;
        let beat = t * 1.6;
        globals.beat = [t, beat, (-beat.fract() * 5.0).exp(), (-(beat * 0.25).fract() * 8.0).exp()];
        globals.song = [0.8, 0.0, if t > 0.0 { 1.0 } else { 0.0 }, 0.0];
        let frame = Frame { camera, before: camera, globals, post, dust: 0, floor: true, set: None, list: &list, dolls: &[], over: None };
        submit(&device, &queue, |encoder| engine.render(encoder, &view, (shot.width, shot.height), &frame, None));
        let picture = read_back(&device, &queue, &texture, shot.width, shot.height)?;
        let (x, y) = (k as u32 % columns * shot.width, k as u32 / columns * shot.height);
        image::imageops::replace(&mut sheet, &picture, x as i64, y as i64);
    }
    sheet.save(out).map_err(|err| format!("cannot save {}: {err}", out.display()))
}

/// The singers by themselves, to judge them. `PSST_SINGER` says from where, one view after
/// another: `who,yaw,pitch,distance,height,beat,dance`, with a beat below 0 for how they were
/// modelled. With `--clip FROM,TO,FPS` the beats run on and `out` is a folder of frames.
pub fn singer_sheet(shot: &FilmShot, out: &PathBuf) -> Result<(), String> {
    use crate::space::{Camera, Engine, Frame};
    let views = std::env::var("PSST_SINGER").unwrap_or("0,0,0,4.2,0.95,-1,0".into());
    let mut views: Vec<Vec<f32>> = views.split(';').map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).collect();
    let (device, queue) = gpu()?;
    let mut engine = Engine::new(device.clone(), queue.clone(), FORMAT);
    let (texture, view) = target(&device, shot.width, shot.height);
    if let Some((from, to, fps)) = shot.clip {
        std::fs::create_dir_all(out).map_err(|err| format!("cannot make {}: {err}", out.display()))?;
        let one = views.first().cloned().unwrap_or_default();
        let frames = ((to - from) * fps).ceil().max(1.0) as usize;
        // A cut every few beats: yaw, pitch, distance and height, from one to the other.
        const SHOTS: [([f32; 4], [f32; 4], f32); 6] = [
            ([-14.0, -4.0, 3.7, 0.97], [6.0, -4.0, 3.45, 0.97], 8.0),
            ([16.0, -3.0, 2.35, 1.2], [4.0, -2.0, 2.15, 1.23], 4.0),
            ([-24.0, -2.0, 1.4, 1.4], [-10.0, -1.0, 1.25, 1.42], 4.0),
            ([24.0, -6.0, 3.6, 0.98], [-10.0, -4.0, 3.3, 0.98], 8.0),
            ([4.0, -3.0, 2.2, 1.2], [-8.0, -2.0, 2.0, 1.24], 4.0),
            ([-10.0, -8.0, 4.0, 0.98], [10.0, -5.0, 3.5, 0.98], 4.0),
        ];
        let pace = 2.1;
        let whole: f32 = SHOTS.iter().map(|s| s.2).sum();
        views = (0..frames)
            .map(|i| {
                let beat = (from + i as f32 / fps) * pace;
                let mut at = beat.rem_euclid(whole);
                let shot = SHOTS.iter().find(|s| { let here = at < s.2; if !here { at -= s.2; } here }).unwrap_or(&SHOTS[0]);
                let k = (at / shot.2).clamp(0.0, 1.0);
                let n = |j: usize| shot.0[j] + (shot.1[j] - shot.0[j]) * k;
                vec![one[0], n(0), n(1), n(2), n(3), beat, one[6]]
            })
            .collect();
    }
    let columns = shot.columns.clamp(1, views.len() as u32);
    let mut sheet = (shot.clip.is_none()).then(|| image::RgbaImage::new(shot.width * columns, shot.height * (views.len() as u32).div_ceil(columns)));
    for (k, v) in views.iter().enumerate() {
        let &[who, yaw, pitch, far, high, beat, number] = v.as_slice() else { return Err("a view has seven numbers".into()) };
        let start = engine.next_mesh();
        let (list, dolls, mut globals, post) = kinetic::alone(&mut engine, who as usize, beat, number as usize, shot.clip.is_some());
        let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
        let mut camera = Camera { eye: glam::Vec3::ZERO, yaw, pitch, roll: 0.0, spread: 0.3 };
        camera.eye = glam::Vec3::new(0.0, high, 0.0) - camera.axes()[2] * far;
        let b = beat.max(0.0);
        globals.beat = [b / 2.1, b, (-b.fract() * 5.0).exp(), (-(b * 0.25).fract() * 8.0).exp()];
        globals.song = [0.8, 0.0, 1.0, 0.0];
        let frame = Frame { camera, before: camera, globals, post, dust: if shot.clip.is_some() { 160 } else { 0 }, floor: true, set: None, list: &list, dolls: &dolls, over: None };
        submit(&device, &queue, |encoder| engine.render(encoder, &view, (shot.width, shot.height), &frame, None));
        if k == 0 {
            println!("{:?}", engine.tally(&frame, (shot.width, shot.height)));
        }
        let picture = read_back(&device, &queue, &texture, shot.width, shot.height)?;
        match &mut sheet {
            Some(sheet) => {
                let (x, y) = (k as u32 % columns * shot.width, k as u32 / columns * shot.height);
                image::imageops::replace(sheet, &picture, x as i64, y as i64);
            }
            None => {
                let path = out.join(format!("f{k:05}.png"));
                picture.save(&path).map_err(|err| format!("cannot save {}: {err}", path.display()))?;
            }
        }
        engine.forget_from(start);
    }
    sheet.map_or(Ok(()), |s| s.save(out).map_err(|err| format!("cannot save {}: {err}", out.display())))
}

/// How well the words of a film can be read, moment by moment.
pub fn film_audit(shot: &FilmShot) -> Result<String, String> {
    let (device, queue) = gpu()?;
    let (film, photos) = match &shot.song {
        Some(dir) => song_film(dir, shot)?,
        None => demo_film(shot)?,
    };
    let mut player = Kinetic::new(kinetic::Backstage::new(device, queue, FORMAT), shot.width, shot.height);
    player.set_options(shot.options);
    let only = |name: &str| std::env::var(name).unwrap_or_default();
    player.rehearse(&only("PSST_WORLD"), &only("PSST_STAGING"));
    player.set_film(Some(Arc::new(film)), &photos);
    player.gather();
    Ok(player.audit().join("\n"))
}

fn submit(device: &wgpu::Device, queue: &wgpu::Queue, record: impl FnOnce(&mut wgpu::CommandEncoder)) {
    let mut encoder = device.create_command_encoder(&Default::default());
    record(&mut encoder);
    queue.submit(Some(encoder.finish()));
}

/// What each pass of a song's film costs the graphics card, over `frames` moments of it.
pub fn film_cost(shot: &FilmShot, frames: usize) -> Result<String, String> {
    let (device, queue) = gpu()?;
    let (film, photos) = match &shot.song {
        Some(dir) => song_film(dir, shot)?,
        None => demo_film(shot)?,
    };
    let mut timer = crate::GpuTimer::new(&device, &queue).ok_or("this graphics driver cannot time its work")?;
    let (_texture, view) = target(&device, shot.width, shot.height);
    let mut player = Kinetic::new(kinetic::Backstage::new(device.clone(), queue.clone(), FORMAT), shot.width, shot.height);
    player.set_options(shot.options);
    let step = std::env::var("PSST_DETAIL").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    player.set_step(step);
    let end = film.duration as f64;
    let only = |name: &str| std::env::var(name).unwrap_or_default();
    player.rehearse(&only("PSST_WORLD"), &only("PSST_STAGING"));
    player.set_film(Some(Arc::new(film)), &photos);
    player.gather();
    // Each moment is drawn a few times and the fastest counts: the rest is noise.
    let mut parts: Vec<(&'static str, f32)> = Vec::new();
    let mut timed = 0usize;
    for n in 0..frames {
        player.sync((n as f64 + 0.37) / frames as f64 * end, false);
        player.build_frame();
        submit(&device, &queue, |encoder| player.draw_frame(encoder, &view, None));
        let mut best: Option<(f32, Vec<(&'static str, f32)>)> = None;
        for _ in 0..5 {
            submit(&device, &queue, |encoder| {
                player.draw_frame(encoder, &view, Some(&timer));
                timer.resolve(encoder);
            });
            device.poll(wgpu::PollType::wait_indefinitely()).map_err(|err| err.to_string())?;
            let sum: f32 = timer.collect(&device).iter().sum();
            let own = timer.parts();
            if best.as_ref().is_none_or(|b| sum < b.0) {
                best = Some((sum, own));
            }
        }
        timed += 1;
        for (name, ms) in best.into_iter().flat_map(|b| b.1) {
            match parts.iter_mut().find(|p| p.0 == name) {
                Some(p) => p.1 += ms,
                None => parts.push((name, ms)),
            }
        }
    }
    let n = timed.max(1) as f32;
    let sum: f32 = parts.iter().map(|p| p.1).sum();
    let mut out = format!("{timed} moments at step {step}: {:.2} ms a frame", sum / n);
    for (name, ms) in parts {
        out += &format!("\n  {name:8} {:8.2} ms  {:4.1}%", ms / n, ms * 100.0 / sum);
    }
    Ok(out)
}

/// How much a song's film asks the graphics card to draw, without drawing it.
pub fn film_load(shot: &FilmShot) -> Result<String, String> {
    let (device, queue) = gpu()?;
    let (film, photos) = match &shot.song {
        Some(dir) => song_film(dir, shot)?,
        None => demo_film(shot)?,
    };
    let mut player = Kinetic::new(kinetic::Backstage::new(device, queue, FORMAT), shot.width, shot.height);
    player.set_options(shot.options);
    let end = film.duration as f64;
    let only = |name: &str| std::env::var(name).unwrap_or_default();
    player.rehearse(&only("PSST_WORLD"), &only("PSST_STAGING"));
    kinetic::wake(&film);
    player.set_film(Some(Arc::new(film)), &photos);
    player.gather();
    let mut frames: Vec<([crate::space::Tally; 3], String, f64)> = Vec::new();
    let mut held: Vec<(f64, usize)> = Vec::new();
    let mut news = News::of(shot)?;
    let mut t = 0.0;
    while t < end {
        news.tell(&mut player, t);
        player.sync(t, false);
        let started = Instant::now();
        player.build_frame();
        held.push((started.elapsed().as_secs_f64() * 1e3, frames.len()));
        frames.push((player.tally(), player.describe(t as f32), t));
        t += 0.1;
    }
    let mut out = Vec::new();
    held.sort_by(|a, b| b.0.total_cmp(&a.0));
    let longest: Vec<String> = held.iter().take(6).map(|(ms, k)| format!("{ms:.1} ms at {:.1} s", frames[*k].2)).collect();
    out.push(format!("  longest to lay out: {}", longest.join(", ")));
    let n = frames.len().max(1);
    for (k, name) in ["shadows", "mirror", "picture"].iter().enumerate() {
        let mean = |f: &dyn Fn(&crate::space::Tally) -> usize| frames.iter().map(|x| f(&x.0[k])).sum::<usize>() / n;
        let most = frames.iter().map(|x| x.0[k].triangles).max().unwrap_or(0);
        out.push(format!(
            "  {name}: {} draws, {} bodies, {} triangles on average, at most {most} triangles",
            mean(&|t| t.draws),
            mean(&|t| t.bodies),
            mean(&|t| t.triangles),
        ));
    }
    let mut heavy: Vec<_> = frames.iter().map(|x| (x.0.iter().map(|t| t.triangles).sum::<usize>(), x.2, x.1.as_str())).collect();
    heavy.sort_by_key(|h| std::cmp::Reverse(h.0));
    let mut seen: Vec<&str> = Vec::new();
    for (sum, at, what) in heavy {
        if !seen.contains(&what) && seen.len() < 5 {
            seen.push(what);
            out.push(format!("  {sum} triangles in all passes at {at:.1} s, {what}"));
        }
    }
    Ok(out.join("\n"))
}

/// The CPU cost of Dynamic Lyrics frames: composing, uploading and recording.
pub fn film_bench(shot: &FilmShot, frames: usize) -> Result<String, String> {
    let (device, queue) = gpu()?;
    let (film, photos) = match &shot.song {
        Some(dir) => song_film(dir, shot)?,
        None => demo_film(shot)?,
    };
    let (_texture, view) = target(&device, shot.width, shot.height);
    let mut player = Kinetic::new(kinetic::Backstage::new(device.clone(), queue.clone(), FORMAT), shot.width, shot.height);
    player.set_options(shot.options);
    let start = film.shots.get(1).map_or(0.0, |s| s.start as f64);
    let end = film.duration as f64;
    kinetic::wake(&film);
    player.set_film(Some(Arc::new(film)), &photos);
    player.gather();
    // Played for the first time, everything still to be made: what holds a frame up.
    let mut held: Vec<(f64, f64)> = Vec::new();
    let mut t = 0.0;
    while t < end {
        player.sync(t, false);
        let started = Instant::now();
        player.build_frame();
        held.push((started.elapsed().as_secs_f64() * 1e3, t));
        t += 1.0 / 30.0;
    }
    held.sort_by(|a, b| b.0.total_cmp(&a.0));
    let late = held.iter().filter(|h| h.0 > 4.0).count();
    let cold = format!(
        "first time through: {late} frames held up over 4 ms, the longest {}",
        held.iter().take(5).map(|h| format!("{:.1} ms at {:.1} s", h.0, h.1)).collect::<Vec<_>>().join(", ")
    );
    // Warm up the words of the whole song, as a long session would have.
    let warm = Instant::now();
    let mut t = 0.0;
    while t < end {
        player.sync(t, false);
        player.render(&view);
        t += 0.25;
    }
    let warm = warm.elapsed();
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| err.to_string())?;
    let mut t = start;
    let mut samples = Vec::with_capacity(frames);
    let mut built = Vec::with_capacity(frames);
    let mut bodies = 0usize;
    for frame in 0..frames {
        player.sync(t, false);
        let started = Instant::now();
        player.build_frame();
        let laid = Instant::now();
        submit(&device, &queue, |encoder| player.draw_frame(encoder, &view, None));
        samples.push(started.elapsed().as_secs_f64() * 1e6);
        built.push(laid.duration_since(started).as_secs_f64() * 1e6);
        bodies = bodies.max(player.bodies());
        if frame % 4 == 3 {
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|err| err.to_string())?;
        }
        t += 1.0 / 60.0;
        if t >= end {
            t = start;
        }
    }
    // Playing the song through at 60 frames a second on a 60 Hz screen: the frames the pacing
    // draws, and how many of them run at the cap.
    let (mut drawn, mut fast_frames) = (0usize, 0usize);
    let mut t = 0.0f32;
    let end32 = end as f32;
    while t < end32 {
        player.sync(t as f64, false);
        player.build_frame();
        drawn += 1;
        let pace = player.pace();
        if t < pace.fast_until {
            fast_frames += 1;
        }
        let drift = (pace.drift > 0.0).then(|| (60.0 / pace.drift).round().max(1.0) / 60.0);
        t = kinetic::next_due(pace, t, t, 1.0 / 60.0, drift);
    }
    let paced = format!(
        "paced playback: {drawn} frames over {end:.0} s = {:.1} a second ({:.0}% of them at the cap), \
         against {:.0} unpaced",
        drawn as f64 / end,
        fast_frames as f64 * 100.0 / drawn.max(1) as f64,
        end * 60.0
    );
    let summary = |samples: &mut Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        let mean = samples.iter().sum::<f64>() / samples.len() as f64;
        format!(
            "mean {mean:.0} µs, median {:.0} µs, p99 {:.0} µs, max {:.0} µs",
            samples[samples.len() / 2],
            samples[(samples.len() * 99) / 100],
            samples[samples.len() - 1]
        )
    };
    Ok(format!(
        "{frames} frames, at most {bodies} bodies beside the set (warm-up of the whole song {:.0} ms)\n  \
         building the frame (camera, words, light): {}\n  \
         whole frame with upload and submit: {}\n  \
         {cold}\n  \
         {paced}",
        warm.as_secs_f64() * 1e3,
        summary(&mut built),
        summary(&mut samples),
    ))
}
