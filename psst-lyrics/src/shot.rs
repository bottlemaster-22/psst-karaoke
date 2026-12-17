//! Renders the demo without a window: screenshots for checking the look, and a benchmark of
//! what each frame costs the CPU.

use std::{path::PathBuf, sync::Arc, time::Instant};

use crate::{
    cover, demo,
    gpu::{Frame, Renderer},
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

    let track = &demo::tracks()[shot.track % 2];
    scene.set_track(Some(track.info.clone()));
    scene.set_lyrics(&track.lyrics());
    let art = cover::from_image(demo::cover(shot.track));
    renderer.set_art(&art);
    scene.set_art(art.accent, art.luma);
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
        self.renderer.render(&self.view, &frame, None);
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

/// Plays the demo up to `shot.at` and saves that frame as a PNG.
pub fn screenshot(shot: &Shot, out: &PathBuf) -> Result<(), String> {
    let mut offscreen = setup(shot)?;
    // Play the seconds before, so everything has settled the way it would on screen.
    let fps = 60.0;
    let start = (shot.at - 5.0).max(0.0);
    let mut t = start;
    let mut first = true;
    while t < shot.at {
        if shot.help && first {
            offscreen.scene.toggle_help();
        }
        if let Some((x, y)) = shot.pointer {
            offscreen.scene.pointer_moved(x, y);
        }
        if shot.idle && t > start + 0.2 {
            offscreen.scene.set_controls_visible(false);
        }
        if shot.paused && t > shot.at - 1.0 {
            offscreen.scene.set_playing(false);
        }
        offscreen.step(t, t, (1.0 / fps) as f32);
        // Draw now and then, as a window would, so the backdrop crossfade happens.
        if first || (((t - start) * fps).round() as u64).is_multiple_of(30) {
            offscreen.draw(t);
        }
        first = false;
        t += 1.0 / fps;
    }
    offscreen.step(shot.at, shot.at, (1.0 / fps) as f32);
    offscreen.draw(shot.at);
    let image = offscreen.read_back(shot.width, shot.height)?;
    image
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

/// Dynamic Lyrics without a window: a contact sheet of frames from the demo song's film.
#[derive(Debug, Clone)]
pub struct FilmShot {
    pub width: u32,
    pub height: u32,
    pub track: usize,
    /// Cycle every look and background through the shots, to see them all.
    pub all_kinds: bool,
    pub frames: usize,
    /// Seconds into each shot to show; negative picks a moment near the shot's middle.
    pub into: f32,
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
        }
    }
}

fn demo_film(shot: &FilmShot) -> (kinetic::Film, cover::Cover) {
    let track = &demo::tracks()[shot.track % 2];
    let art = cover::from_image(demo::cover(shot.track));
    let lyrics = track.lyrics();
    let input = kinetic::FilmInput {
        track_id: &track.info.id,
        title: &track.info.title,
        artist: &track.info.artist,
        album: &track.info.album,
        duration: track.info.duration_ms as f32 / 1000.0,
        lyrics: &lyrics,
        cover: Some(&art),
    };
    let mut film = kinetic::direct(&input);
    if shot.all_kinds {
        use kinetic::{Back, Kind};
        let kinds = [
            Kind::Labels,
            Kind::Giant,
            Kind::Scatter,
            Kind::Echo,
            Kind::Arc,
            Kind::Neon,
            Kind::Tile,
            Kind::Typewriter,
            Kind::Burst,
            Kind::Blocks,
            Kind::Stack,
        ];
        let backs = [
            Back::Cover,
            Back::Solid,
            Back::Duotone,
            Back::Halftone,
            Back::Split,
            Back::Paper,
        ];
        let mut k = 0;
        for s in film.shots.iter_mut() {
            if matches!(s.kind, Kind::Title | Kind::Interlude) || s.words.is_empty() {
                continue;
            }
            s.kind = kinds[k % kinds.len()];
            s.back = if s.kind == Kind::Neon {
                Back::Night
            } else {
                backs[k % backs.len()]
            };
            s.face = match s.kind {
                Kind::Labels | Kind::Arc => film.faces.label,
                Kind::Neon => film.faces.script,
                Kind::Typewriter => film.faces.mono,
                _ => film.faces.display,
            };
            k += 1;
        }
    }
    (film, art)
}

/// Saves a grid of frames, one per shot, as a PNG.
pub fn film_sheet(shot: &FilmShot, out: &PathBuf) -> Result<(), String> {
    let (device, queue) = gpu()?;
    let (film, art) = demo_film(shot);
    eprintln!(
        "film: {:?}, {} shots, faces {:?}",
        film.style,
        film.shots.len(),
        film.faces
    );
    let (texture, view) = target(&device, shot.width, shot.height);
    let mut player = Kinetic::new(
        device.clone(),
        queue.clone(),
        FORMAT,
        shot.width,
        shot.height,
        Kinetic::text_engine(),
    );
    let times: Vec<(f64, String)> = film
        .shots
        .iter()
        .take(shot.frames)
        .map(|s| {
            let len = s.end - s.start;
            let into = if shot.into >= 0.0 {
                shot.into.min(len - 0.05)
            } else {
                (len * 0.6).min(2.2)
            };
            (
                (s.start + into) as f64,
                format!("{:?}/{:?}", s.kind, s.back),
            )
        })
        .collect();
    player.set_film(Some(Arc::new(film)), Some(&art));
    let cols = 3u32;
    let rows = (times.len() as u32).div_ceil(cols);
    let (tw, th) = (shot.width / 2, shot.height / 2);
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
        eprintln!("{i}: {t:.2}s {label}");
    }
    sheet
        .save(out)
        .map_err(|err| format!("cannot save {}: {err}", out.display()))
}

/// The CPU cost of Dynamic Lyrics frames: composing, uploading and recording.
pub fn film_bench(shot: &FilmShot, frames: usize) -> Result<String, String> {
    let (device, queue) = gpu()?;
    let (film, art) = demo_film(shot);
    let (_texture, view) = target(&device, shot.width, shot.height);
    let mut player = Kinetic::new(
        device.clone(),
        queue,
        FORMAT,
        shot.width,
        shot.height,
        Kinetic::text_engine(),
    );
    let start = film.shots.get(1).map_or(0.0, |s| s.start as f64);
    player.set_film(Some(Arc::new(film)), Some(&art));
    let mut t = start;
    // Warm up the words of the whole song, as a long session would have.
    let warm = Instant::now();
    for _ in 0..(60 * 20) {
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
    for frame in 0..frames {
        player.sync(t, false);
        let started = Instant::now();
        player.render(&view);
        samples.push(started.elapsed().as_secs_f64() * 1e6);
        if frame % 4 == 3 {
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(|err| err.to_string())?;
        }
        t += 1.0 / 60.0;
    }
    samples.sort_by(f64::total_cmp);
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    Ok(format!(
        "{frames} frames: mean {mean:.0} µs, median {:.0} µs, p99 {:.0} µs (warm-up of the whole song {:.0} ms)",
        samples[samples.len() / 2],
        samples[(samples.len() * 99) / 100],
        warm.as_secs_f64() * 1e3
    ))
}
