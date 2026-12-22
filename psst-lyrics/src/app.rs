//! The window: winit events, the GPU surface, frame pacing, input and the link to Psst.
//!
//! Frames are paced, not free-running: full rate only while words are being sung or something
//! animates, a low rate for the slow backdrop, and none at all when paused, minimized or hidden
//! behind a fullscreen game.

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{CursorIcon, Fullscreen, Icon, Theme, Window, WindowId, WindowLevel},
};

use crate::{
    clock::Clock,
    cover::{self, Cover},
    demo::{self, DemoPlayer},
    gpu::{Frame, Renderer},
    ipc::{self, FromWindow, ToWindow},
    platform,
    scene::{Action, Need, Scene},
    settings::Settings,
    text::TextEngine,
};

/// Controls fade out after this long without the mouse moving.
const CONTROLS_IDLE: Duration = Duration::from_millis(2500);
/// How often to look for a fullscreen app covering the window, or retry a hidden surface.
const RECHECK: Duration = Duration::from_millis(500);
/// A window still waiting for its first frame is shown after this anyway.
const SHOW_AT_LATEST: Duration = Duration::from_millis(500);
/// Frame rate for slow motion: the backdrop, the progress bar, interlude dots.
const AMBIENT_FPS: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Driven by Psst over stdin and stdout.
    Ipc,
    /// Plays the built-in demo songs.
    Demo,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub mode: Mode,
    /// Where the window's preferences are kept.
    pub state_path: Option<PathBuf>,
}

pub enum UserEvent {
    Message(ToWindow),
    Disconnected,
    Art { track_id: String, cover: Cover },
}

enum CoverJob {
    Encoded { track_id: String, data: String },
    Demo { track_id: String, index: usize },
}

enum Link {
    Ipc,
    Demo(DemoPlayer),
}

struct Gfx {
    window: Arc<Window>,
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    platform::lower_priority();
    // Fonts load while the window and the GPU come up.
    let text = thread::Builder::new()
        .name("lyrics-fonts".into())
        .spawn(TextEngine::new)?;
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    if options.mode == Mode::Ipc {
        spawn_reader(proxy.clone())?;
    }
    let covers = spawn_cover_worker(proxy)?;
    let mut app = App::new(options, covers, text);
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.failure.take() {
        return Err(error.into());
    }
    Ok(())
}

/// Reads Psst's messages from stdin. Psst closing the pipe closes the window.
fn spawn_reader(proxy: EventLoopProxy<UserEvent>) -> std::io::Result<()> {
    thread::Builder::new()
        .name("lyrics-ipc".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                if let Some(message) = ipc::decode::<ToWindow>(&line) {
                    if proxy.send_event(UserEvent::Message(message)).is_err() {
                        return;
                    }
                }
            }
            let _ = proxy.send_event(UserEvent::Disconnected);
        })
        .map(|_| ())
}

/// Decodes cover art off the main thread; only the newest request matters.
fn spawn_cover_worker(proxy: EventLoopProxy<UserEvent>) -> std::io::Result<mpsc::Sender<CoverJob>> {
    let (sender, receiver) = mpsc::channel::<CoverJob>();
    thread::Builder::new()
        .name("lyrics-covers".into())
        .spawn(move || {
            while let Ok(mut job) = receiver.recv() {
                while let Ok(newer) = receiver.try_recv() {
                    job = newer;
                }
                let (track_id, cover) = match job {
                    CoverJob::Encoded { track_id, data } => {
                        use base64::Engine;
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(data.as_bytes())
                            .unwrap_or_default();
                        let cover = if bytes.is_empty() {
                            None
                        } else {
                            cover::decode(&bytes)
                        };
                        (track_id, cover.unwrap_or_else(cover::placeholder))
                    }
                    CoverJob::Demo { track_id, index } => {
                        (track_id, cover::from_image(demo::cover(index)))
                    }
                };
                if proxy
                    .send_event(UserEvent::Art { track_id, cover })
                    .is_err()
                {
                    return;
                }
            }
        })?;
    Ok(sender)
}

struct App {
    mode: Mode,
    state_path: Option<PathBuf>,
    settings: Settings,
    start: Instant,
    covers: mpsc::Sender<CoverJob>,
    fonts: Option<thread::JoinHandle<TextEngine>>,
    text: Option<TextEngine>,
    gfx: Option<Gfx>,
    scene: Scene,
    clock: Clock,
    link: Link,
    pending_art: Option<Cover>,
    /// A seek we asked Psst for: reports from before it landed are ignored for a moment.
    pending_seek: Option<(f64, Instant)>,
    scale: f32,

    modifiers: ModifiersState,
    pointer: (f32, f32),
    pointer_inside: bool,
    last_click: Option<(Instant, f32, f32)>,
    last_motion: Instant,
    cursor_hidden: bool,
    cursor_icon: CursorIcon,

    refresh_hz: f64,
    last_frame: Option<Instant>,
    last_render: Option<Instant>,
    frame_slot: Option<Instant>,
    minimized: bool,
    occluded: bool,
    surface_hidden: bool,
    covered: bool,
    next_cover_check: Instant,
    /// The window is visible: it starts hidden on Windows until its first frame is up.
    shown: bool,
    /// When to show the window even if no frame could be presented yet.
    show_by: Option<Instant>,
    exiting: bool,
    failure: Option<String>,
}

impl App {
    fn new(
        options: Options,
        covers: mpsc::Sender<CoverJob>,
        fonts: thread::JoinHandle<TextEngine>,
    ) -> Self {
        let settings = Settings::load(options.state_path.as_deref());
        let mut clock = Clock::new();
        clock.offset = -(settings.offset_ms as f64) / 1000.0;
        let now = Instant::now();
        let link = match options.mode {
            Mode::Ipc => Link::Ipc,
            Mode::Demo => Link::Demo(DemoPlayer::new(0)),
        };
        let size = (settings.width as f32, settings.height as f32);
        Self {
            mode: options.mode,
            state_path: options.state_path,
            settings,
            start: now,
            covers,
            fonts: Some(fonts),
            text: None,
            gfx: None,
            scene: Scene::new(size.0, size.1, 1.0),
            clock,
            link,
            pending_art: None,
            pending_seek: None,
            scale: 1.0,
            modifiers: ModifiersState::empty(),
            pointer: (0.0, 0.0),
            pointer_inside: false,
            last_click: None,
            last_motion: now,
            cursor_hidden: false,
            cursor_icon: CursorIcon::Default,
            refresh_hz: 60.0,
            last_frame: None,
            last_render: None,
            frame_slot: None,
            minimized: false,
            occluded: false,
            surface_hidden: false,
            covered: false,
            next_cover_check: now,
            shown: false,
            show_by: None,
            exiting: false,
            failure: None,
        }
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<Gfx, String> {
        let s = &self.settings;
        let mut attributes = Window::default_attributes()
            .with_title("Psst Lyrics")
            .with_inner_size(LogicalSize::new(s.width, s.height))
            .with_min_inner_size(LogicalSize::new(420.0, 320.0))
            .with_theme(Some(Theme::Dark))
            .with_window_icon(icon());
        // A white window flashing up before the first frame looks broken on Windows.
        if cfg!(windows) {
            attributes = attributes.with_visible(false);
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            attributes = attributes.with_name("psst", "psst-lyrics");
        }
        if let (Some(x), Some(y)) = (s.x, s.y) {
            let on_screen = event_loop.available_monitors().any(|monitor| {
                let (p, size) = (monitor.position(), monitor.size());
                x + 60 >= p.x
                    && y + 20 >= p.y
                    && x + 60 < p.x + size.width as i32
                    && y + 20 < p.y + size.height as i32
            });
            if on_screen {
                attributes = attributes.with_position(PhysicalPosition::new(x, y));
            }
        }
        if s.maximized {
            attributes = attributes.with_maximized(true);
        }
        if s.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        if s.on_top {
            attributes = attributes.with_window_level(WindowLevel::AlwaysOnTop);
        }
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|err| format!("cannot open the lyrics window: {err}"))?,
        );

        let (instance, surface, adapter) = open_gpu(&window)?;
        let info = adapter.get_info();
        log::info!("lyrics window: {} on {:?}", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("psst lyrics"),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|err| format!("cannot open the GPU: {err}"))?;

        let size = window.inner_size();
        let config = surface_config(&surface, &adapter, size.width, size.height)
            .ok_or("the GPU cannot draw into this window")?;
        surface.configure(&device, &config);
        let max_texture = device.limits().max_texture_dimension_2d;
        let renderer = Renderer::new(device, queue, config.format, config.width, config.height);

        self.scale = window.scale_factor() as f32;
        self.refresh_hz = refresh_rate(&window);
        self.scene
            .resize(config.width as f32, config.height as f32, self.scale);
        let mut text = match self.fonts.take().map(thread::JoinHandle::join) {
            Some(Ok(text)) => text,
            _ => TextEngine::new(),
        };
        text.atlas.max_size = max_texture.min(4096);
        self.text = Some(text);
        Ok(Gfx {
            window,
            instance,
            surface,
            config,
            renderer,
        })
    }

    // Messages and actions.

    fn handle_message(&mut self, event_loop: &ActiveEventLoop, message: ToWindow) {
        match message {
            ToWindow::Track(info) => {
                let title = format!("{} · {}", info.title, info.artist);
                self.scene.set_track(Some(info));
                self.set_title(&title);
            }
            ToWindow::Lyrics(payload) => self.scene.set_lyrics(&payload),
            ToWindow::Cover { track_id, data } => {
                let _ = self.covers.send(CoverJob::Encoded { track_id, data });
            }
            ToWindow::Playback {
                position_ms,
                playing,
            } => {
                let position = position_ms as f64 / 1000.0;
                if let Some((target, at)) = self.pending_seek {
                    if at.elapsed() < Duration::from_millis(1500) && (position - target).abs() > 1.5
                    {
                        return;
                    }
                    self.pending_seek = None;
                }
                self.clock.sync(position, playing);
                self.scene.set_playing(playing);
            }
            ToWindow::Stopped => {
                self.scene.set_track(None);
                self.scene.set_playing(false);
                self.clock.sync(0.0, false);
                self.set_title("Psst Lyrics");
            }
            ToWindow::Focus => {
                if let Some(gfx) = &self.gfx {
                    gfx.window.set_minimized(false);
                    gfx.window.focus_window();
                }
            }
            ToWindow::Quit => self.quit(event_loop, false),
        }
    }

    fn set_art(&mut self, track_id: String, cover: Cover) {
        if self.scene.track_id() != Some(track_id.as_str()) {
            return;
        }
        self.scene.set_art(cover.light);
        match &mut self.gfx {
            Some(gfx) => gfx.renderer.set_art(&cover),
            None => self.pending_art = Some(cover),
        }
    }

    fn set_title(&self, title: &str) {
        if let Some(gfx) = &self.gfx {
            gfx.window.set_title(title);
        }
    }

    fn send(&mut self, message: FromWindow) {
        if self.mode != Mode::Ipc {
            return;
        }
        let mut out = std::io::stdout().lock();
        let sent = out
            .write_all(ipc::encode(&message).as_bytes())
            .and_then(|()| out.flush());
        if let Err(err) = sent {
            log::warn!("lyrics window: cannot reach Psst: {err}");
        }
    }

    fn load_demo_track(&mut self) {
        let Link::Demo(player) = &self.link else {
            return;
        };
        let track = player.track();
        let info = track.info.clone();
        let lyrics = track.lyrics();
        let index = player.index();
        let (position, playing) = (player.position(), player.playing());
        let title = format!("{} · {}", info.title, info.artist);
        let track_id = info.id.clone();
        self.scene.set_track(Some(info));
        self.scene.set_lyrics(&lyrics);
        let _ = self.covers.send(CoverJob::Demo { track_id, index });
        self.clock.sync(position, playing);
        self.scene.set_playing(playing);
        self.set_title(&title);
    }

    fn sync_demo(&mut self) {
        if let Link::Demo(player) = &self.link {
            self.clock.sync(player.position(), player.playing());
            self.scene.set_playing(player.playing());
        }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Seek(t) => self.seek(t),
            Action::SeekLyric(t) => self.seek(t - self.clock.offset),
            Action::PlayPause => self.play_pause(),
            Action::Next => self.skip(1),
            Action::Previous => self.skip(-1),
            // This window has no library to save to and shows no heart, and nothing behind the
            // lyrics to go back to.
            Action::Like | Action::Close => {}
        }
    }

    fn seek(&mut self, position: f64) {
        let duration = self.scene.duration();
        let position = if duration > 0.0 {
            position.clamp(0.0, (duration - 0.5).max(0.0))
        } else {
            position.max(0.0)
        };
        match &mut self.link {
            Link::Ipc => {
                self.send(FromWindow::Seek {
                    position_ms: (position * 1000.0).round() as u64,
                });
                self.pending_seek = Some((position, Instant::now()));
                self.clock.jump(position);
            }
            Link::Demo(player) => {
                player.seek(position);
                self.sync_demo();
            }
        }
    }

    fn play_pause(&mut self) {
        match &mut self.link {
            Link::Ipc => {
                self.send(FromWindow::PlayPause);
                // Answer at once; Psst's report confirms it a moment later.
                let playing = !self.clock.playing();
                self.clock.sync(self.clock.position(), playing);
                self.scene.set_playing(playing);
            }
            Link::Demo(player) => {
                player.play_pause();
                self.sync_demo();
            }
        }
    }

    fn skip(&mut self, step: i32) {
        match &mut self.link {
            Link::Ipc => self.send(if step > 0 {
                FromWindow::Next
            } else {
                FromWindow::Previous
            }),
            Link::Demo(player) => {
                player.skip(step);
                self.load_demo_track();
            }
        }
    }

    fn jump_line(&mut self, step: i32) {
        if let Some(start) = self.scene.line_start_from(self.clock.now(), step) {
            self.act(Action::SeekLyric(start));
        }
    }

    fn nudge_offset(&mut self, delta_ms: i32) {
        self.settings.offset_ms = if delta_ms == 0 {
            0
        } else {
            (self.settings.offset_ms + delta_ms).clamp(-5000, 5000)
        };
        self.clock.offset = -(self.settings.offset_ms as f64) / 1000.0;
        let offset = self.settings.offset_ms;
        self.scene.toast(match offset {
            0 => "Lyrics offset reset".to_string(),
            o if o > 0 => format!("Lyrics {o} ms later"),
            o => format!("Lyrics {} ms earlier", -o),
        });
        self.save_settings();
    }

    fn toggle_fullscreen(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        let fullscreen = gfx.window.fullscreen().is_none();
        gfx.window
            .set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        if !fullscreen {
            self.show_cursor();
        }
        self.settings.fullscreen = fullscreen;
    }

    fn toggle_on_top(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        self.settings.on_top = !self.settings.on_top;
        gfx.window.set_window_level(if self.settings.on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        });
        self.scene.toast(if self.settings.on_top {
            "Kept on top of other windows"
        } else {
            "No longer kept on top"
        });
        self.save_settings();
    }

    fn cycle_fps(&mut self) {
        let cap = self.settings.cycle_fps();
        let rate = 1.0 / self.frame_interval(Need::Full).as_secs_f64();
        self.scene.toast(if cap == 0 {
            format!("Frame rate: match the display ({rate:.0} fps)")
        } else if (rate - cap as f64).abs() < 0.5 {
            format!("Frame rate: up to {cap} fps")
        } else {
            format!("Frame rate: up to {cap} fps ({rate:.0} on this display)")
        });
        self.save_settings();
    }

    // Input.

    fn key(&mut self, event_loop: &ActiveEventLoop, event: KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        self.activity();
        let shift = self.modifiers.shift_key();
        let command = self.modifiers.control_key() || self.modifiers.super_key();
        let repeat = event.repeat;
        match event.logical_key.as_ref() {
            Key::Named(NamedKey::Space) if !repeat => self.play_pause(),
            Key::Named(NamedKey::ArrowLeft) if shift => {
                if !repeat {
                    self.skip(-1)
                }
            }
            Key::Named(NamedKey::ArrowRight) if shift => {
                if !repeat {
                    self.skip(1)
                }
            }
            Key::Named(NamedKey::ArrowLeft) => self.seek(self.clock.position() - 5.0),
            Key::Named(NamedKey::ArrowRight) => self.seek(self.clock.position() + 5.0),
            Key::Named(NamedKey::ArrowUp) => self.jump_line(-1),
            Key::Named(NamedKey::ArrowDown) => self.jump_line(1),
            Key::Named(NamedKey::MediaPlayPause) if !repeat => self.play_pause(),
            Key::Named(NamedKey::MediaTrackNext) if !repeat => self.skip(1),
            Key::Named(NamedKey::MediaTrackPrevious) if !repeat => self.skip(-1),
            Key::Named(NamedKey::F11) if !repeat => self.toggle_fullscreen(),
            Key::Named(NamedKey::F1) if !repeat => self.scene.toggle_help(),
            Key::Named(NamedKey::Escape) if !repeat => {
                if self.scene_help_visible() {
                    self.scene.toggle_help();
                } else if self.settings.fullscreen {
                    self.toggle_fullscreen();
                }
            }
            Key::Character(c) => {
                let c = c.to_lowercase();
                match c.as_str() {
                    "[" => self.nudge_offset(-50),
                    "]" => self.nudge_offset(50),
                    _ if repeat => {}
                    "w" | "q" if command => self.quit(event_loop, true),
                    "f" => self.toggle_fullscreen(),
                    "t" => self.toggle_on_top(),
                    "h" | "?" => self.scene.toggle_help(),
                    "l" => self.cycle_fps(),
                    "n" => self.skip(1),
                    "p" => self.skip(-1),
                    "0" => self.nudge_offset(0),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn scene_help_visible(&self) -> bool {
        self.scene.help_visible()
    }

    fn click(&mut self, button: MouseButton) {
        self.activity();
        let (x, y) = self.pointer;
        match button {
            MouseButton::Left => {
                let now = Instant::now();
                let double = self.last_click.is_some_and(|(at, px, py)| {
                    now.duration_since(at) < Duration::from_millis(400)
                        && (x - px).abs() < 6.0 * self.scale
                        && (y - py).abs() < 6.0 * self.scale
                });
                match self.scene.click(x, y) {
                    Some(action) => {
                        self.act(action);
                        self.last_click = None;
                    }
                    None if double => {
                        self.toggle_fullscreen();
                        self.last_click = None;
                    }
                    None => self.last_click = Some((now, x, y)),
                }
            }
            MouseButton::Back => self.skip(-1),
            MouseButton::Forward => self.skip(1),
            _ => {}
        }
    }

    /// The user did something: bring the controls and the cursor back.
    fn activity(&mut self) {
        self.last_motion = Instant::now();
        self.scene.set_controls_visible(true);
        self.show_cursor();
    }

    fn show_cursor(&mut self) {
        if self.cursor_hidden {
            if let Some(gfx) = &self.gfx {
                gfx.window.set_cursor_visible(true);
            }
            self.cursor_hidden = false;
        }
    }

    fn update_cursor_icon(&mut self) {
        let icon = if self.scene.hovering_clickable() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        if icon != self.cursor_icon {
            if let Some(gfx) = &self.gfx {
                gfx.window.set_cursor(icon);
            }
            self.cursor_icon = icon;
        }
    }

    // Frames.

    fn frame_interval(&self, need: Need) -> Duration {
        let refresh = self.refresh_hz;
        let cap = match need {
            Need::Ambient => AMBIENT_FPS,
            _ => match self.settings.fps {
                0 => refresh,
                fps => fps as f64,
            },
        }
        .min(refresh);
        // A whole number of display refreshes per frame keeps the motion even.
        let refreshes = (refresh / cap).round().max(1.0);
        Duration::from_secs_f64(refreshes / refresh)
    }

    fn render(&mut self) {
        if self.minimized || self.gfx.is_none() || self.text.is_none() {
            return;
        }
        let now = Instant::now();
        let dt = self
            .last_render
            .map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.last_render = Some(now);
        // Keep the beat: a frame that was due a moment ago counts as on time.
        let slot = self
            .frame_slot
            .take()
            .filter(|due| now.saturating_duration_since(*due) < Duration::from_millis(8));
        self.last_frame = Some(slot.unwrap_or(now));

        let wall = now.duration_since(self.start).as_secs_f64();
        let song_t = self.clock.now();
        let text = self.text.as_mut().unwrap();
        self.scene.update(text, wall, song_t, dt);
        let gfx = self.gfx.as_mut().unwrap();
        gfx.renderer.sync_atlas(&mut text.atlas);
        if self.scene.lyrics_changed {
            gfx.renderer.set_lyric_glyphs(self.scene.lyric_glyphs());
            self.scene.lyrics_changed = false;
        }
        if self.scene.labels_changed {
            gfx.renderer.set_label_glyphs(self.scene.label_glyphs());
            self.scene.labels_changed = false;
        }

        let texture = match gfx.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                // Draw this one, then match the surface again.
                let view = texture.texture.create_view(&Default::default());
                gfx.renderer
                    .render(&view, &frame_of(&self.scene, song_t));
                gfx.window.pre_present_notify();
                gfx.renderer.queue().present(texture);
                gfx.surface.configure(gfx.renderer.device(), &gfx.config);
                self.after_present();
                return;
            }
            wgpu::CurrentSurfaceTexture::Timeout => return,
            wgpu::CurrentSurfaceTexture::Occluded => {
                self.surface_hidden = true;
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                gfx.surface.configure(gfx.renderer.device(), &gfx.config);
                gfx.window.request_redraw();
                return;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                match gfx.instance.create_surface(gfx.window.clone()) {
                    Ok(surface) => {
                        surface.configure(gfx.renderer.device(), &gfx.config);
                        gfx.surface = surface;
                        gfx.window.request_redraw();
                    }
                    Err(err) => log::error!("lyrics window: lost the window surface: {err}"),
                }
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("lyrics window: the surface rejected a frame");
                return;
            }
        };
        self.surface_hidden = false;
        let view = texture.texture.create_view(&Default::default());
        gfx.renderer
            .render(&view, &frame_of(&self.scene, song_t));
        gfx.window.pre_present_notify();
        gfx.renderer.queue().present(texture);
        self.after_present();
    }

    fn after_present(&mut self) {
        if !self.shown {
            self.shown = true;
            if let Some(gfx) = &self.gfx {
                gfx.window.set_visible(true);
            }
        }
        self.update_cursor_icon();
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            self.minimized = true;
            return;
        }
        self.minimized = false;
        let Some(gfx) = &mut self.gfx else { return };
        gfx.config.width = width;
        gfx.config.height = height;
        gfx.surface.configure(gfx.renderer.device(), &gfx.config);
        gfx.renderer.resize(width, height);
        self.scene.resize(width as f32, height as f32, self.scale);
        self.refresh_hz = refresh_rate(&gfx.window);
        gfx.window.request_redraw();
    }

    fn capture_geometry(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        let window = &gfx.window;
        self.settings.fullscreen = window.fullscreen().is_some();
        self.settings.maximized = window.is_maximized();
        if !self.settings.fullscreen
            && !self.settings.maximized
            && window.is_minimized() != Some(true)
        {
            let size: LogicalSize<f64> = window.inner_size().to_logical(window.scale_factor());
            if size.width >= 1.0 && size.height >= 1.0 {
                self.settings.width = size.width;
                self.settings.height = size.height;
            }
            if let Ok(position) = window.outer_position() {
                self.settings.x = Some(position.x);
                self.settings.y = Some(position.y);
            }
        }
    }

    fn save_settings(&mut self) {
        self.capture_geometry();
        self.settings.save(self.state_path.as_deref());
    }

    fn quit(&mut self, event_loop: &ActiveEventLoop, by_user: bool) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        self.save_settings();
        if by_user {
            self.send(FromWindow::Closed);
        }
        event_loop.exit();
    }
}

/// Finds a GPU that can draw into `window`.
///
/// Windows tries Direct3D 12 first: it presents through the DXGI flip model, which suits the
/// compositor and a game running alongside, and it keeps third-party Vulkan layers (overlays,
/// recorders) out of this process. `WGPU_BACKEND` overrides the choice.
fn open_gpu(
    window: &Arc<Window>,
) -> Result<(wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter), String> {
    let power_preference = match std::env::var("PSST_LYRICS_GPU").as_deref() {
        Ok("low") => wgpu::PowerPreference::LowPower,
        Ok("high") => wgpu::PowerPreference::HighPerformance,
        _ => wgpu::PowerPreference::None,
    };
    let everything = wgpu::InstanceDescriptor::new_without_display_handle_from_env().backends;
    let mut attempts = vec![everything];
    if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
        attempts.insert(0, wgpu::Backends::DX12);
    }
    let mut failure = String::from("no usable GPU");
    for backends in attempts {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        descriptor.backends = backends;
        let instance = wgpu::Instance::new(descriptor);
        let surface = match instance.create_surface(window.clone()) {
            Ok(surface) => surface,
            Err(err) => {
                failure = format!("cannot draw into the window: {err}");
                continue;
            }
        };
        let request = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        });
        match pollster::block_on(request) {
            Ok(adapter) => return Ok((instance, surface, adapter)),
            Err(err) => failure = format!("no usable GPU: {err}"),
        }
    }
    Err(failure)
}

fn frame_of(scene: &Scene, song_t: f64) -> Frame<'_> {
    Frame {
        globals: scene.globals(song_t),
        lines: scene.line_states(),
        shapes: scene.shapes(),
        overlay_from: scene.overlay_from(),
        redraw_backdrop: scene.backdrop_moved(),
    }
}

fn surface_config(
    surface: &wgpu::Surface,
    adapter: &wgpu::Adapter,
    width: u32,
    height: u32,
) -> Option<wgpu::SurfaceConfiguration> {
    let mut config = surface.get_default_config(adapter, width.max(1), height.max(1))?;
    let capabilities = surface.get_capabilities(adapter);
    // The shaders blend in sRGB space, like the web does; a plain 8-bit target keeps it that way.
    if let Some(format) = capabilities.formats.iter().copied().find(|format| {
        matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
        )
    }) {
        config.format = format;
    }
    config.present_mode = wgpu::PresentMode::Fifo;
    config.desired_maximum_frame_latency = 2;
    if capabilities
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::Opaque)
    {
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    }
    Some(config)
}

fn refresh_rate(window: &Window) -> f64 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .map(|millihertz| millihertz as f64 / 1000.0)
        .filter(|hz| (20.0..=1000.0).contains(hz))
        .unwrap_or(60.0)
}

fn icon() -> Option<Icon> {
    let image = image::load_from_memory(include_bytes!("../assets/logo_64.png")).ok()?;
    let image = image.to_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).ok()
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        match self.create_window(event_loop) {
            Ok(gfx) => {
                self.gfx = Some(gfx);
                if let (Some(cover), Some(gfx)) = (self.pending_art.take(), &mut self.gfx) {
                    gfx.renderer.set_art(&cover);
                }
                match self.link {
                    Link::Ipc => self.send(FromWindow::Ready),
                    Link::Demo(_) => self.load_demo_track(),
                }
                // Drawn right away: an invisible window may never be asked to redraw.
                self.show_by = Some(Instant::now() + SHOW_AT_LATEST);
                self.render();
            }
            Err(err) => {
                log::error!("lyrics window: {err}");
                self.failure = Some(err);
                self.quit(event_loop, true);
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Message(message) => self.handle_message(event_loop, message),
            UserEvent::Disconnected => {
                log::info!("lyrics window: Psst went away, closing");
                self.quit(event_loop, false);
            }
            UserEvent::Art { track_id, cover } => self.set_art(track_id, cover),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => self.render(),
            WindowEvent::Resized(size) => self.resize(size.width, size.height),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale = scale_factor as f32;
                if let Some(gfx) = &self.gfx {
                    let size = gfx.window.inner_size();
                    self.resize(size.width, size.height);
                }
            }
            WindowEvent::Moved(_) => {
                if let Some(gfx) = &self.gfx {
                    self.refresh_hz = refresh_rate(&gfx.window);
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if !occluded {
                    if let Some(gfx) = &self.gfx {
                        gfx.window.request_redraw();
                    }
                }
            }
            WindowEvent::CloseRequested => self.quit(event_loop, true),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event_loop, event),
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x as f32, position.y as f32);
                self.pointer_inside = true;
                self.scene.pointer_moved(self.pointer.0, self.pointer.1);
                self.activity();
                self.update_cursor_icon();
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer_inside = false;
                self.scene.pointer_left();
                // Leaving the window counts as going idle, a little sooner.
                self.last_motion = Instant::now()
                    .checked_sub(CONTROLS_IDLE - Duration::from_millis(700))
                    .unwrap_or(self.last_motion);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => self.click(button),
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines * 56.0 * self.scale,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                self.scene.scroll(pixels);
                self.activity();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.exiting {
            return;
        }
        let now = Instant::now();
        if let Link::Demo(player) = &mut self.link {
            if player.advance() {
                self.load_demo_track();
            }
        }
        if self.gfx.is_none() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let mut wake: Option<Instant> = None;
        let mut soon = |at: Instant| wake = Some(wake.map_or(at, |w: Instant| w.min(at)));

        if let Some(show_by) = self.show_by.filter(|_| !self.shown) {
            if now >= show_by {
                log::warn!("lyrics window: no frame yet, showing the window anyway");
                self.shown = true;
                if let Some(gfx) = &self.gfx {
                    gfx.window.set_visible(true);
                    gfx.window.request_redraw();
                }
            } else {
                soon(show_by);
            }
        }

        // Controls fade, and the cursor hides in fullscreen, when the mouse rests.
        let idle_at = self.last_motion + CONTROLS_IDLE;
        if now >= idle_at {
            if !self.scene.hovering_clickable() {
                self.scene.set_controls_visible(false);
            }
            if self.settings.fullscreen && self.pointer_inside && !self.cursor_hidden {
                if let Some(gfx) = &self.gfx {
                    gfx.window.set_cursor_visible(false);
                }
                self.cursor_hidden = true;
            }
        } else {
            soon(idle_at);
        }

        let gfx = self.gfx.as_ref().unwrap();
        let need = self.scene.need(self.clock.now());
        if need != Need::Idle && now >= self.next_cover_check {
            let covered = !self.settings.on_top && platform::covered_by_fullscreen(&gfx.window);
            if covered != self.covered {
                log::debug!("lyrics window: covered by a fullscreen app: {covered}");
                self.covered = covered;
            }
            self.next_cover_check = now + RECHECK;
        }
        let hidden = self.minimized || self.occluded || self.covered;
        if !hidden {
            if need != Need::Idle {
                let interval = self.frame_interval(need);
                let due = self.last_frame.map_or(now, |last| last + interval);
                if due <= now + Duration::from_micros(800) {
                    self.frame_slot = Some(due.min(now));
                    gfx.window.request_redraw();
                } else {
                    soon(due);
                }
            }
            if let Some(at) = self.scene.wake_at() {
                let at = self.start + Duration::from_secs_f64(at.max(0.0));
                if at <= now {
                    gfx.window.request_redraw();
                } else {
                    soon(at);
                }
            }
        }
        if (self.covered || self.surface_hidden) && need != Need::Idle {
            if self.surface_hidden && !self.covered {
                // Try a frame now and then; the surface says when it is visible again.
                gfx.window.request_redraw();
            }
            soon(now + RECHECK);
        }
        event_loop.set_control_flow(match wake {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if !self.exiting {
            self.exiting = true;
            self.save_settings();
        }
    }
}
