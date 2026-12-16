//! Renders the demo without a window: screenshots for checking the look, and a benchmark of
//! what each frame costs the CPU.

use std::{path::PathBuf, time::Instant};

use crate::{
    cover, demo,
    gpu::{Frame, Renderer},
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

fn setup(shot: &Shot) -> Result<Offscreen, String> {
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
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("psst lyrics offscreen"),
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .map_err(|err| format!("cannot open the GPU: {err}"))?;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lyrics shot"),
        size: wgpu::Extent3d {
            width: shot.width,
            height: shot.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&Default::default());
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
        self.renderer.render(&self.view, &frame);
    }

    fn read_back(&self, width: u32, height: u32) -> Result<image::RgbaImage, String> {
        let device = self.renderer.device();
        let queue = self.renderer.queue();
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
                texture: &self.target,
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
        image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "bad frame size".to_string())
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
