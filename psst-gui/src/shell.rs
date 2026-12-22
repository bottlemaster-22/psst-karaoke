//! The one window: winit for the window, wgpu for drawing, egui for the interface. Frames are
//! drawn only when something changed or something moves, so an idle Psst costs nothing.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use egui::{ViewportCommand, ViewportEvent, ViewportId, ViewportInfo};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Icon, Window, WindowId},
};

use crate::{
    app::{images::WIDEST, App},
    data::{config::GpuPower, Config},
    perf::{Perf, Wake},
    theme,
};

#[derive(Debug)]
pub enum UserEvent {
    /// egui (or a background job) wants a frame at this moment.
    Repaint(Instant),
}

/// The GPU, shared by egui and the lyrics renderers.
#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub format: wgpu::TextureFormat,
    pub adapter: String,
}

/// What a frame is drawn on: the window's picture, its size in pixels and its scale.
pub struct Canvas<'a> {
    pub view: &'a wgpu::TextureView,
    pub size: [u32; 2],
    pub scale: f32,
}

pub fn run(config: Config) -> Result<(), String> {
    let mut watch = Stopwatch::start();
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|err| format!("cannot start the event loop: {err}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    watch.lap("events");
    let mut shell = Shell {
        proxy,
        config: Some(config),
        watch,
        running: None,
        failure: None,
    };
    event_loop
        .run_app(&mut shell)
        .map_err(|err| format!("the event loop failed: {err}"))?;
    match shell.failure {
        Some(failure) => Err(failure),
        None => Ok(()),
    }
}

/// What a start took, step by step, for the log.
struct Stopwatch {
    began: Instant,
    last: Instant,
    steps: Vec<String>,
}

impl Stopwatch {
    fn start() -> Self {
        let now = Instant::now();
        Self {
            began: now,
            last: now,
            steps: Vec::new(),
        }
    }

    /// The step called `what` is done.
    fn lap(&mut self, what: &str) {
        let now = Instant::now();
        self.steps
            .push(format!("{what} {:.0}", (now - self.last).as_secs_f32() * 1e3));
        self.last = now;
    }

    fn report(&self) -> String {
        format!(
            "{:.0} ms ({})",
            (self.last - self.began).as_secs_f32() * 1e3,
            self.steps.join(", ")
        )
    }
}

struct Shell {
    proxy: EventLoopProxy<UserEvent>,
    config: Option<Config>,
    watch: Stopwatch,
    running: Option<Running>,
    failure: Option<String>,
}

struct Running {
    window: Arc<Window>,
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    ctx: egui::Context,
    egui_state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    /// The widest picture the graphics card takes.
    max_texture: usize,
    info: ViewportInfo,
    app: App,
    /// The last tessellated interface, drawn again while only the lyrics move.
    jobs: Vec<egui::ClippedPrimitive>,
    /// `jobs` changed since the graphics card was last sent them.
    unsent: bool,
    screen: egui_wgpu::ScreenDescriptor,
    egui_due: Option<Instant>,
    egui_dirty: bool,
    shown: bool,
    minimized: bool,
    occluded: bool,
    /// Another window, usually a game, covers this one completely.
    covered: bool,
    focused: bool,
    cover_checked: Option<Instant>,
    refresh_hz: f64,
    /// When the last frame started.
    last_frame: Option<Instant>,
    /// When the interface last ran, drawn or not: input runs it no more often than frames.
    last_run: Option<Instant>,
    /// What the window shows now, as the interface last painted it. A run that paints the
    /// same again, as most pointer moves over empty space do, draws and presents nothing.
    shown_shapes: Vec<egui::epaint::ClippedShape>,
    /// The window's contents must be drawn again whatever the interface paints: after a
    /// resize, a lost surface, or coming back into view.
    must_draw: bool,
    /// Frame accounting: for the log, for PSST_FRAME_STATS and for Settings.
    perf: Option<Perf>,
    timer: Option<psst_lyrics::GpuTimer>,
    perf_env: bool,
}

impl ApplicationHandler<UserEvent> for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let Some(config) = self.config.take() else {
            return;
        };
        match Running::start(event_loop, self.proxy.clone(), config, &mut self.watch) {
            Ok(mut running) => {
                // Windows sends no redraws to a hidden window, so the first frame cannot wait
                // for one: draw it now, then show the window whether or not it worked.
                if running.frame() {
                    running.app.exiting(&running.window);
                    event_loop.exit();
                }
                self.watch.lap("first frame");
                running.show();
                log::info!("window up in {}", self.watch.report());
                self.running = Some(running);
            }
            Err(err) => {
                log::error!("{err}");
                self.failure = Some(err);
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let Some(run) = &mut self.running else { return };
        match event {
            UserEvent::Repaint(at) => {
                run.egui_due = Some(run.egui_due.map_or(at, |due| due.min(at)));
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(run) = &mut self.running else { return };
        // egui asks to repaint after every redraw too: passing those on made each frame order
        // the next, forever. Only real input and window changes count.
        let response = if matches!(event, WindowEvent::RedrawRequested) {
            egui_winit::EventResponse::default()
        } else {
            run.egui_state.on_window_event(&run.window, &event)
        };
        if response.repaint {
            run.wake(Wake::Input);
            run.egui_dirty = true;
            // Input between frames is taken in by the next one, when the frame cap allows it.
            if run.run_allowed().is_none_or(|at| at <= Instant::now()) {
                run.window.request_redraw();
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                run.app.exiting(&run.window);
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                run.minimized = size.width == 0 || size.height == 0;
                if !run.minimized {
                    run.surface_config.width = size.width;
                    run.surface_config.height = size.height;
                    run.surface.configure(&run.gpu.device, &run.surface_config);
                    run.refresh_hz = refresh_rate(&run.window);
                }
                run.wake(Wake::Resize);
                run.egui_dirty = true;
                run.must_draw = true;
                run.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                run.egui_dirty = true;
                run.must_draw = true;
                run.window.request_redraw();
            }
            WindowEvent::Occluded(occluded) => {
                run.occluded = occluded;
                if !occluded {
                    run.egui_dirty = true;
                    run.must_draw = true;
                    run.window.request_redraw();
                }
            }
            WindowEvent::Moved(_) => run.refresh_hz = refresh_rate(&run.window),
            WindowEvent::Focused(focused) => {
                run.focused = focused;
                run.cover_checked = None;
            }
            WindowEvent::RedrawRequested if run.frame() => {
                run.app.exiting(&run.window);
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = &mut self.running else { return };
        let now = Instant::now();
        // Background work landed: let the app take it in, even while hidden.
        if run.app.pump() {
            run.wake(Wake::App);
            run.egui_dirty = true;
        }
        let perf_due = run.measure();
        let cover_due = run.check_cover(now);
        let hidden = run.minimized || run.occluded || run.covered;
        let mut wake: Option<Instant> = run.app.next_tick();
        let mut soon = |at: Instant| wake = Some(wake.map_or(at, |w: Instant| w.min(at)));
        if !hidden {
            // Scrolling, hovering and every other animation keep to the frame cap as the
            // lyrics do, rather than drawing at the display's full rate.
            let allowed = run.frame_allowed();
            let ready = |at: Instant| allowed.map_or(at, |a| a.max(at));
            // The interface also runs no more often than that, drawn or not; a run that
            // changed nothing does not hold back the lyrics' next frame.
            let run_allowed = run.run_allowed();
            let run_ready = |at: Instant| run_allowed.map_or(at, |a| a.max(at));
            let close = now + Duration::from_micros(900);
            if run.egui_dirty {
                if run_ready(now) <= close {
                    run.window.request_redraw();
                } else {
                    soon(run_ready(now));
                }
            }
            if let Some(due) = run.egui_due.map(run_ready) {
                if due <= close {
                    if let Some(perf) = &mut run.perf {
                        perf.wake(Wake::Timer);
                    }
                    run.egui_dirty = true;
                    run.egui_due = None;
                    run.window.request_redraw();
                } else {
                    soon(due);
                }
            }
            let cap = run.app.fps_cap(run.refresh_hz, run.focused);
            if let Some(due) = run.app.stage_next_frame(run.refresh_hz, cap).map(ready) {
                if due <= close {
                    if let Some(perf) = &mut run.perf {
                        perf.wake(Wake::Lyrics);
                    }
                    run.window.request_redraw();
                } else {
                    soon(due);
                }
            }
        } else if let Some(due) = run.egui_due {
            // Hidden: keep egui's clock ticking slowly, without drawing.
            soon(due.max(now + Duration::from_millis(500)));
        }
        if let Some(due) = perf_due {
            soon(due);
        }
        if let Some(due) = cover_due {
            soon(due);
        }
        // Never a moment already past: that would spin the event loop without drawing.
        event_loop.set_control_flow(match wake {
            Some(at) => ControlFlow::WaitUntil(at.max(now + Duration::from_millis(1))),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(run) = &mut self.running {
            run.app.exiting(&run.window);
        }
    }
}

impl Running {
    fn start(
        event_loop: &ActiveEventLoop,
        proxy: EventLoopProxy<UserEvent>,
        config: Config,
        watch: &mut Stopwatch,
    ) -> Result<Self, String> {
        let mut attributes = Window::default_attributes()
            .with_title("Psst")
            .with_decorations(false)
            .with_min_inner_size(LogicalSize::new(900.0, 580.0))
            .with_inner_size(LogicalSize::new(1320.0, 860.0))
            .with_window_icon(icon())
            .with_visible(false);
        // First run: fit the screen, leaving room for a taskbar, and sit in the middle.
        if let Some(monitor) = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
        {
            let scale = monitor.scale_factor();
            let screen = monitor.size().to_logical::<f64>(scale);
            let (w, h) = (
                1320f64.min(screen.width * 0.9).max(900.0),
                860f64.min(screen.height * 0.86).max(580.0),
            );
            let x = monitor.position().x + ((screen.width - w) / 2.0 * scale).max(0.0) as i32;
            let y = monitor.position().y + ((screen.height - h) / 2.5 * scale).max(0.0) as i32;
            attributes = attributes
                .with_inner_size(LogicalSize::new(w, h))
                .with_position(PhysicalPosition::new(x, y));
        }
        if let Some([x, y, w, h]) = config.window {
            attributes = attributes.with_inner_size(LogicalSize::new(w.max(900.0), h.max(580.0)));
            let (x, y) = (x as i32, y as i32);
            let on_screen = event_loop.available_monitors().any(|monitor| {
                let (p, size) = (monitor.position(), monitor.size());
                x + 80 >= p.x
                    && y + 20 >= p.y
                    && x + 80 < p.x + size.width as i32
                    && y + 20 < p.y + size.height as i32
            });
            if on_screen {
                attributes = attributes.with_position(PhysicalPosition::new(x, y));
            }
        }
        if config.maximized {
            attributes = attributes.with_maximized(true);
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes = attributes.with_undecorated_shadow(true);
        }
        #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "openbsd"))]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            attributes = attributes.with_name("psst", "psst");
        }
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|err| format!("cannot open the window: {err}"))?,
        );
        crate::platform::round_corners(&window);
        watch.lap("window");

        let (instance, surface, adapter) = open_gpu(&window, config.gpu_power)?;
        let adapter_info = adapter.get_info();
        log::info!(
            "drawing with {} on {:?}",
            adapter_info.name,
            adapter_info.backend
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("psst"),
            // Lets Settings → Performance time each frame on the GPU; costs nothing unused.
            required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|err| format!("cannot open the GPU: {err}"))?;
        let size = window.inner_size();
        let surface_config = surface_config(&surface, &adapter, size.width, size.height)
            .ok_or("the GPU cannot draw into this window")?;
        surface.configure(&device, &surface_config);
        let max_texture = device.limits().max_texture_dimension_2d as usize;
        watch.lap("graphics");
        let gpu = Gpu {
            device,
            queue,
            format: surface_config.format,
            adapter: format!("{} ({:?})", adapter_info.name, adapter_info.backend),
        };

        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.set_zoom_factor(config.ui_scale);
        ctx.options_mut(|o| o.input_options.line_scroll_speed = crate::platform::wheel_notch());
        {
            let proxy = proxy.clone();
            ctx.set_request_repaint_callback(move |info| {
                let _ = proxy.send_event(UserEvent::Repaint(Instant::now() + info.delay));
            });
        }
        let egui_state = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            Some(winit::window::Theme::Dark),
            Some(texture_side(window.scale_factor() as f32 * config.ui_scale, max_texture)),
        );
        let renderer = egui_wgpu::Renderer::new(
            &gpu.device,
            gpu.format,
            egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                dithering: true,
                ..Default::default()
            },
        );
        let mut info = ViewportInfo::default();
        egui_winit::update_viewport_info(&mut info, &ctx, &window, true);
        watch.lap("interface");
        let app = App::new(ctx.clone(), gpu.clone(), window.clone(), config);
        watch.lap("app");
        let refresh_hz = refresh_rate(&window);
        window.request_redraw();
        Ok(Self {
            window,
            instance,
            surface,
            surface_config,
            gpu,
            ctx,
            egui_state,
            renderer,
            max_texture,
            info,
            app,
            jobs: Vec::new(),
            unsent: false,
            screen: egui_wgpu::ScreenDescriptor {
                size_in_pixels: [size.width.max(1), size.height.max(1)],
                pixels_per_point: 1.0,
            },
            egui_due: None,
            egui_dirty: true,
            shown: false,
            minimized: false,
            occluded: false,
            covered: false,
            focused: true,
            cover_checked: None,
            refresh_hz,
            last_frame: None,
            last_run: None,
            shown_shapes: Vec::new(),
            must_draw: true,
            perf: None,
            timer: None,
            perf_env: std::env::var_os("PSST_FRAME_STATS").is_some_and(|v| v != "0"),
        })
    }

    /// Draws one frame. Returns true when the interface asked to close the window.
    fn frame(&mut self) -> bool {
        let started = Instant::now();
        if self.app.pump() {
            self.wake(Wake::App);
            self.egui_dirty = true;
        }
        self.collect();
        if self.minimized {
            return false;
        }
        let mut close = false;
        let mut textures = egui::TexturesDelta::default();
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return false;
        }
        // Run the interface when it changed; while only the lyrics move, reuse its last frame.
        let run_ui = self.egui_dirty
            || self.jobs.is_empty()
            || self.egui_due.is_some_and(|due| due <= Instant::now());
        let mut repaint = !run_ui;
        if run_ui {
            self.egui_dirty = false;
            self.egui_due = None;
            self.last_run = Some(started);
            egui_winit::update_viewport_info(&mut self.info, &self.ctx, &self.window, false);
            self.egui_state
                .egui_input_mut()
                .viewports
                .insert(ViewportId::ROOT, self.info.clone());
            let mut input = self.egui_state.take_egui_input(&self.window);
            input.max_texture_side = Some(texture_side(self.ctx.pixels_per_point(), self.max_texture));
            let app = &mut self.app;
            let output = self.ctx.run_ui(input, |ui| app.ui(ui));
            if let Some(perf) = &mut self.perf {
                perf.causes(self.ctx.repaint_causes());
            }
            self.egui_state
                .handle_platform_output(&self.window, output.platform_output);
            if let Some(viewport) = output.viewport_output.get(&ViewportId::ROOT) {
                let commands: Vec<ViewportCommand> = viewport.commands.clone();
                let mut actions = Vec::new();
                egui_winit::process_viewport_commands(
                    &self.ctx,
                    &mut self.info,
                    commands,
                    &self.window,
                    &mut actions,
                );
                if self
                    .info
                    .events
                    .drain(..)
                    .any(|event| matches!(event, ViewportEvent::Close))
                {
                    close = true;
                }
                if viewport.repaint_delay < Duration::from_secs(3600) {
                    let at = Instant::now() + viewport.repaint_delay;
                    self.egui_due = Some(self.egui_due.map_or(at, |due| due.min(at)));
                }
            }
            textures = output.textures_delta;
            let screen = egui_wgpu::ScreenDescriptor {
                size_in_pixels: [size.width, size.height],
                pixels_per_point: output.pixels_per_point,
            };
            repaint = self.jobs.is_empty()
                || !textures.is_empty()
                || screen.size_in_pixels != self.screen.size_in_pixels
                || screen.pixels_per_point != self.screen.pixels_per_point
                || output.shapes != self.shown_shapes;
            if repaint {
                self.jobs = self
                    .ctx
                    .tessellate(output.shapes.clone(), output.pixels_per_point);
                self.shown_shapes = output.shapes;
                self.screen = screen;
                self.unsent = true;
            }
        }
        if close {
            textures.clear();
            return true;
        }
        // Nothing on screen would change: the pointer moved over empty space, or a timer
        // fired for something that looks the same. Keep the frame already shown.
        let stage_due = self.stage_due();
        if !repaint && !stage_due && !self.must_draw {
            if let Some(perf) = &mut self.perf {
                perf.skipped();
            }
            return false;
        }

        let waiting = Instant::now();
        let acquired = self.surface.get_current_texture();
        let waited = waiting.elapsed();
        let texture = match acquired {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                self.skip_textures(&mut textures);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface
                    .configure(&self.gpu.device, &self.surface_config);
                self.skip_textures(&mut textures);
                self.egui_dirty = true;
                self.must_draw = true;
                self.window.request_redraw();
                return false;
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                match self.instance.create_surface(self.window.clone()) {
                    Ok(surface) => {
                        surface.configure(&self.gpu.device, &self.surface_config);
                        self.surface = surface;
                    }
                    Err(err) => log::error!("lost the window surface: {err}"),
                }
                self.skip_textures(&mut textures);
                self.egui_dirty = true;
                self.must_draw = true;
                self.window.request_redraw();
                return false;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("the surface rejected a frame");
                self.skip_textures(&mut textures);
                return false;
            }
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.apply_textures(&textures);

        // The lyrics draw first, into the whole window; the interface goes on top. It all goes
        // to the graphics card in one piece: every submission costs the driver about as much
        // as what is in it.
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        let staged = self.app.record_stage(
            &mut encoder,
            &Canvas {
                view: &view,
                size: [size.width, size.height],
                scale: self.window.scale_factor() as f32,
            },
            self.timer.as_ref(),
        );
        let mut buffers = Vec::new();
        // While only the lyrics move, what the card has of the interface still holds.
        if std::mem::take(&mut self.unsent) {
            buffers = self.renderer.update_buffers(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &self.jobs,
                &self.screen,
            );
        }
        {
            let bg = theme::BG;
            let load = if staged {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: bg.r() as f64 / 255.0,
                    g: bg.g() as f64 / 255.0,
                    b: bg.b() as f64 / 255.0,
                    a: 1.0,
                })
            };
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("interface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: self.timer.as_ref().and_then(|t| t.pass("interface")),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut pass = pass.forget_lifetime();
            self.renderer.render(&mut pass, &self.jobs, &self.screen);
        }
        if let Some(timer) = &mut self.timer {
            timer.resolve(&mut encoder);
        }
        buffers.push(encoder.finish());
        // Psst's own work ends here; submitting and presenting belong to the driver.
        let prepared = started.elapsed().saturating_sub(waited);
        self.gpu.queue.submit(buffers);
        self.window.pre_present_notify();
        self.gpu.queue.present(texture);
        self.free_textures(&textures);
        textures.clear();
        self.last_frame = Some(started);
        self.must_draw = false;
        self.app.framed(started.elapsed());
        if let Some(perf) = &mut self.perf {
            perf.frame(run_ui, staged, prepared);
        }
        self.show();
        false
    }

    /// While another window has focus, asks now and then whether it covers this one, and
    /// stops drawing while it does. Gives when to ask again.
    fn check_cover(&mut self, now: Instant) -> Option<Instant> {
        const EVERY: Duration = Duration::from_millis(500);
        let watch = crate::platform::KNOWS_WHEN_COVERED
            && !self.focused
            && !self.minimized
            && self.app.config.pause_when_covered;
        if !watch {
            self.cover_checked = None;
            if self.covered {
                self.covered = false;
                self.egui_dirty = true;
                self.must_draw = true;
                self.window.request_redraw();
            }
            return None;
        }
        if self.cover_checked.is_none_or(|at| now >= at + EVERY) {
            self.cover_checked = Some(now);
            let covered = crate::platform::covered(&self.window).unwrap_or(false);
            if covered != self.covered {
                self.covered = covered;
                if !covered {
                    self.egui_dirty = true;
                    self.must_draw = true;
                    self.window.request_redraw();
                }
            }
        }
        self.cover_checked.map(|at| at + EVERY)
    }

    fn wake(&mut self, why: Wake) {
        if let Some(perf) = &mut self.perf {
            perf.wake(why);
        }
    }

    /// Takes in what the last frames cost the graphics card.
    fn collect(&mut self) {
        if let (Some(perf), Some(timer)) = (&mut self.perf, &mut self.timer) {
            let frames = timer.collect(&self.gpu.device);
            if !frames.is_empty() {
                self.app.lyrics.timed(&frames);
                perf.gpu(frames, timer.parts());
            }
        }
    }

    /// Sums up the second that just ended, for the log, and for Settings where it is shown.
    /// Gives when to look again: only there, for the log alone is not worth waking up.
    fn measure(&mut self) -> Option<Instant> {
        let shown = self.app.config.show_frame_cost;
        let loud = self.perf_env || shown;
        if self.perf.is_none() {
            self.perf = Some(Perf::new(self.perf_env));
            self.timer = psst_lyrics::GpuTimer::new(&self.gpu.device, &self.gpu.queue);
        }
        if !shown {
            self.app.perf = None;
        }
        let perf = self.perf.as_mut()?;
        perf.quiet = !loud;
        if !loud && (perf.idle() || perf.next_report() > Instant::now()) {
            return None;
        }
        self.collect();
        let perf = self.perf.as_mut()?;
        let (app, size, refresh) = (&self.app, self.window.inner_size(), self.refresh_hz);
        let place = || format!("{} at {}×{}, {refresh:.0} Hz", app.place(), size.width, size.height);
        if let Some(report) = perf.tick(self.timer.is_some(), place) {
            self.app.perf = shown.then_some(report);
            if shown {
                // The numbers on screen change once a second.
                perf.wake(Wake::App);
                self.egui_dirty = true;
                self.window.request_redraw();
            }
        }
        loud.then(|| perf.next_report())
    }

    /// The soonest the next frame may start, under the frame cap: a whole number of the
    /// display's refreshes after the last one, so motion stays even. A little early, since
    /// the frame waits for its refresh anyway.
    fn frame_allowed(&self) -> Option<Instant> {
        self.last_frame.map(|at| at + self.frame_gap())
    }

    /// The soonest the interface may run again, whether or not that run draws.
    fn run_allowed(&self) -> Option<Instant> {
        match (
            self.frame_allowed(),
            self.last_run.map(|at| at + self.frame_gap()),
        ) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        }
    }

    fn frame_gap(&self) -> Duration {
        let refresh = self.refresh_hz.max(1.0);
        let cap = self.app.fps_cap(refresh, self.focused).clamp(1.0, refresh);
        let gap = (refresh / cap).round().max(1.0) / refresh;
        Duration::from_secs_f64(gap * 0.9)
    }

    /// The lyrics have a new frame to show now.
    fn stage_due(&self) -> bool {
        let refresh = self.refresh_hz.max(1.0);
        let cap = self.app.fps_cap(refresh, self.focused).clamp(1.0, refresh);
        self.app
            .stage_next_frame(refresh, cap)
            .is_some_and(|at| at <= Instant::now() + Duration::from_micros(900))
    }

    /// Shows the window the first time it is called; it starts hidden so it never flashes
    /// an empty frame.
    fn show(&mut self) {
        if !self.shown {
            self.shown = true;
            // The first frame was drawn while hidden: draw it again once it can be seen.
            self.must_draw = true;
            self.window.set_visible(true);
            self.window.request_redraw();
        }
    }

    /// Keeps the interface's textures up to date through a frame that is not drawn.
    fn skip_textures(&mut self, textures: &mut egui::TexturesDelta) {
        self.apply_textures(textures);
        self.free_textures(textures);
        textures.clear();
    }

    fn apply_textures(&mut self, textures: &egui::TexturesDelta) {
        for (id, deltas) in &textures.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&self.gpu.device, &self.gpu.queue, *id, delta);
            }
        }
    }

    fn free_textures(&mut self, textures: &egui::TexturesDelta) {
        for id in &textures.free {
            self.renderer.free_texture(id);
        }
    }
}

fn open_gpu(
    window: &Arc<Window>,
    power: GpuPower,
) -> Result<(wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter), String> {
    let power_preference = match power {
        GpuPower::LowPower => wgpu::PowerPreference::LowPower,
        GpuPower::HighPerformance => wgpu::PowerPreference::HighPerformance,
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

fn surface_config(
    surface: &wgpu::Surface,
    adapter: &wgpu::Adapter,
    width: u32,
    height: u32,
) -> Option<wgpu::SurfaceConfiguration> {
    let mut config = surface.get_default_config(adapter, width.max(1), height.max(1))?;
    let capabilities = surface.get_capabilities(adapter);
    // egui and the lyrics both blend in sRGB space: a plain 8-bit target keeps it that way.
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

/// How wide a picture of the interface's may be, the one its letters are kept in among them.
/// egui makes that one as wide as allowed and empties it only once it is nearly as high: with
/// all that a card takes, a row of tall letters is megabytes, and it grows all day.
fn texture_side(pixels_per_point: f32, most: usize) -> usize {
    let side = WIDEST as usize;
    if pixels_per_point > 2.0 { 2 * side } else { side }.min(most)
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
