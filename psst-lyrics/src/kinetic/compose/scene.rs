//! The world behind the words: backdrops, particles and the scene's motif, and what goes over
//! everything: light, scanlines, transitions between scenes, grain.

use super::{draw::Treat, *};

impl Composer {
    /// Draws the scene's backdrop and returns the colour to clear to.
    pub(super) fn backdrop(&mut self, c: &Ctx) -> [f32; 3] {
        let pal = c.pal;
        let (w, h) = (c.w, c.h);
        let center = c.center();
        let scene = c.scene;
        let seed = scene.seed;
        let since = (c.t - scene.start).max(0.0);
        let p = clamp01(since / (scene.end - scene.start).max(1.0));
        let m = c.motion;
        let stage = c.stage;
        let light = luma(stage) > 0.55;
        let picture = if c.shot.back.is_some() {
            c.shot.picture
        } else {
            scene.picture
        };
        // A slow push into pictures over the scene, from a corner the scene picks.
        let zoom = 1.06 + 0.14 * p * m.min(1.0) + c.bar * 0.01 * m;
        let pan = [
            (rand(seed, 1) * 2.0 - 1.0) * (1.0 - p) + (rand(seed, 2) * 2.0 - 1.0) * p,
            (rand(seed, 3) * 2.0 - 1.0) * (1.0 - p) + (rand(seed, 4) * 2.0 - 1.0) * p,
        ];
        let full = [w, h];
        // A picture under the words, held back so they read.
        let held = |dark: [f32; 3], bright: f32, amount: f32| {
            if light {
                Treat::plain(1.0).duo(mix(pal.ink, stage, 0.55), stage, 0.9)
            } else {
                Treat::plain(bright).duo(dark, mix(pal.paper, pal.hot, 0.12), amount)
            }
        };
        match c.back {
            Back::Solid => {
                self.gradient(
                    [0.0, 0.0, w, h],
                    with_alpha(mix(stage, pal.ink, 0.05), 1.0),
                    with_alpha(stage, 1.0),
                );
                let corner = [
                    if rand(seed, 5) > 0.5 { w * 0.85 } else { w * 0.15 },
                    if rand(seed, 6) > 0.5 { h * 0.8 } else { h * 0.2 },
                ];
                self.glow(c, corner, c.u * 0.9, pal.hot, 0.1 + c.bar * 0.05);
            }
            Back::Image => {
                self.picture(c, picture, center, full, 0.0, zoom, pan, held(pal.bg, 0.55, 0.3));
                self.rect([0.0, 0.0, w, h], with_alpha(stage, 0.18));
            }
            Back::Duotone => {
                let treat = if light {
                    Treat::plain(1.0).duo(mix(pal.hot, pal.ink, 0.25), stage, 1.0)
                } else {
                    Treat::plain(1.0).duo(pal.deep, pal.hot, 1.0)
                };
                self.picture(c, picture, center, full, 0.0, zoom, pan, treat);
                self.rect([0.0, 0.0, w, h], with_alpha(stage, 0.32));
            }
            Back::Halftone => {
                let dots = if light {
                    mix(stage, pal.hot, 0.55)
                } else {
                    mix(stage, pal.hot, 0.5)
                };
                let mut treat = Treat::plain(1.0).duo(dots, stage, 1.0);
                treat.halftone = Some(((c.u / 60.0).max(5.0), 1.0));
                self.picture(c, picture, center, full, 0.0, zoom, pan, treat);
            }
            Back::Xerox => {
                let (dark, bright) = if light {
                    (mix(pal.ink, stage, 0.2), stage)
                } else {
                    (stage, mix(stage, pal.ink, 0.38))
                };
                let mut treat = Treat::plain(1.0).duo(dark, bright, 1.0);
                treat.xerox = 1.0;
                self.picture(c, picture, center, full, 0.0, zoom, pan, treat);
                // A second pass in colour, off register.
                let shift = c.u * 0.008;
                let tint = if light { mix(pal.hot, [1.0; 3], 0.35) } else { mix(pal.hot, [0.0; 3], 0.45) };
                let (copy_dark, copy_light) = if light { (tint, [1.0; 3]) } else { ([0.0; 3], tint) };
                let mut copy = Treat::plain(1.0).duo(copy_dark, copy_light, 1.0);
                copy.xerox = 1.0;
                copy.alpha = 0.55;
                self.blend(if light { Blend::Multiply } else { Blend::Screen });
                self.picture(
                    c,
                    picture,
                    [center[0] + shift, center[1] - shift * 0.6],
                    full,
                    0.0,
                    zoom,
                    pan,
                    copy,
                );
                self.blend(Blend::Normal);
            }
            Back::Poster => {
                let mut treat = if light {
                    Treat::plain(1.0).duo(mix(pal.hot, pal.ink, 0.3), stage, 1.0)
                } else {
                    Treat::plain(1.0).duo(pal.deep, pal.hot, 1.0)
                };
                treat.posterize = 4.0;
                self.picture(c, picture, center, full, 0.0, zoom, pan, treat);
                self.rect([0.0, 0.0, w, h], with_alpha(stage, 0.3));
            }
            Back::Blur => {
                let mut treat = held(pal.bg, 0.62, 0.15);
                treat.blur = 4.2;
                let breathe = 1.0 + c.bar * 0.02 * m;
                self.picture(c, picture, center, [w * breathe, h * breathe], 0.0, zoom, pan, treat);
            }
            Back::Split => {
                let side = if rand(seed, 7) > 0.5 { 1.0 } else { -1.0 };
                let angle = (rand(seed, 8) - 0.5) * 0.5;
                let sway = (c.t * 0.4).sin() * w * 0.01 * m + c.bar * w * 0.006 * m;
                let band = [center[0] + side * (w * 0.38 + sway), center[1]];
                let size = [w * 0.62, h * 2.2];
                if rand(seed, 9) > 0.45 {
                    let treat = if light {
                        Treat::plain(1.0).duo(mix(pal.hot, pal.ink, 0.35), pal.hot, 1.0)
                    } else {
                        Treat::plain(1.0).duo(pal.deep, pal.hot, 1.0)
                    };
                    self.picture(c, picture, band, size, angle, 1.0, [0.0, 0.0], treat);
                } else {
                    self.box_at(band, size, angle, with_alpha(pal.hot, 1.0), 0.0);
                }
            }
            Back::Paper => {
                self.paper_scraps(c);
            }
            Back::Rays => {
                let mut q = Instance::new(Paint::Rays, center, [w * 1.5, h * 1.5]);
                let at = [
                    (rand(seed, 10) - 0.5) * w * 0.4,
                    (rand(seed, 11) - 0.3) * h * 0.4,
                ];
                q.fx = [at[0], at[1], 0.0, 0.0];
                let ray = mix(stage, pal.hot, if light { 0.2 } else { 0.24 });
                q.color = with_alpha(ray, 1.0);
                q.color2 = with_alpha(stage, 0.0);
                let turn = c.t * 0.05 * m + c.bar * 0.02 * m;
                q.params = [12.0 + (rand(seed, 12) * 10.0).floor(), turn, 0.5, c.u * 0.04];
                self.instances.push(q);
            }
            Back::Aura => {
                let mut q = Instance::new(Paint::Aura, center, full);
                q.color = with_alpha(pal.hot, 0.8);
                q.color2 = with_alpha(pal.cool, 0.65);
                q.uv = [pal.pop[0], pal.pop[1], pal.pop[2], 0.5];
                let strength = if light { 0.32 } else { 0.55 } + c.bar * 0.06;
                q.params = [0.3 * (0.5 + c.energy) * m.max(0.2), seed as f32 % 97.0, 3.2, strength];
                self.instances.push(q);
            }
            Back::Stripes => {
                let mut q = Instance::new(Paint::Stripes, center, [w * 1.5, w * 1.5]);
                let angle = [0.785, -0.785, 0.0, 1.571][(rand(seed, 13) * 4.0) as usize % 4];
                q.color = with_alpha(mix(stage, pal.hot, if light { 0.14 } else { 0.17 }), 1.0);
                q.color2 = with_alpha(stage, 0.0);
                q.params = [c.u * 0.09, angle, 0.5, c.t * 0.12 * m + c.bar * 0.05];
                self.instances.push(q);
            }
            Back::Grid => {
                if light || matches!(c.look, Look::Swiss | Look::Editorial | Look::Zine) {
                    let mut q = Instance::new(Paint::Grid, center, full);
                    q.color = with_alpha(readable(pal.ink, stage, &pal), 0.1);
                    q.params = [c.u / 8.0, 1.0, 0.0, 0.0];
                    self.instances.push(q);
                } else {
                    self.horizon(c);
                }
            }
            Back::Stars => {
                if light {
                    let mut q = Instance::new(Paint::Stripes, center, [w * 1.5, w * 1.5]);
                    q.fx[0] = 2.0;
                    q.color = with_alpha(mix(stage, pal.hot, 0.25), 1.0);
                    q.color2 = with_alpha(stage, 0.0);
                    q.params = [c.u / 40.0, 0.4, 0.4, 0.0];
                    self.instances.push(q);
                } else {
                    let mut aura = Instance::new(Paint::Aura, center, full);
                    aura.color = with_alpha(pal.cool, 0.5);
                    aura.color2 = with_alpha(pal.hot, 0.35);
                    aura.uv = [pal.deep[0], pal.deep[1], pal.deep[2], 0.6];
                    aura.params = [0.08 * m.max(0.2), seed as f32 % 53.0, 2.5, 0.28];
                    self.instances.push(aura);
                    let mut q = Instance::new(Paint::Noise, center, full);
                    q.fx[0] = 2.0;
                    q.color = with_alpha(mix(pal.paper, pal.cool, 0.2), 1.0);
                    q.params = [c.u / 16.0, 0.0, 0.55, 0.9];
                    self.instances.push(q);
                    self.blend(Blend::Screen);
                    for k in 0..4u32 {
                        let phase = (c.t * 0.25 + rand(seed, 20 + k)).fract();
                        let at = [rand(seed, 30 + k) * w, rand(seed, 40 + k) * h];
                        let r = c.u * 0.03 * (phase * std::f32::consts::PI).sin();
                        self.star(at, r, 4.0, 0.12, 0.0, with_alpha(pal.paper, 0.9), None);
                    }
                    self.blend(Blend::Normal);
                }
            }
            Back::Checker => {
                let mut q = Instance::new(Paint::Stripes, center, [w * 1.6, w * 1.6]);
                q.fx[0] = 1.0;
                let tint = if c.look == Look::Retro { pal.pop } else { pal.ink };
                q.color = with_alpha(mix(stage, tint, if light { 0.07 } else { 0.09 }), 1.0);
                q.color2 = with_alpha(stage, 0.0);
                q.params = [c.u / 7.0, (rand(seed, 14) - 0.5) * 0.6, 0.0, c.t * 0.05 * m];
                self.instances.push(q);
            }
            Back::Collage => {
                self.collage(c);
            }
            Back::Tunnel => {
                let mut q = Instance::new(Paint::Tunnel, center, full);
                let sway = [(c.t * 0.3).sin() * w * 0.04 * m, (c.t * 0.23).cos() * h * 0.04 * m];
                q.fx = [sway[0], sway[1], if rand(seed, 15) > 0.5 { 1.0 } else { 0.0 }, 0.0];
                q.color = with_alpha(mix(stage, pal.hot, if light { 0.2 } else { 0.3 }), 1.0);
                q.color2 = with_alpha(stage, 0.0);
                q.params = [3.2, 0.35 * (0.4 + c.energy) * m.max(0.15), 0.5, c.bar * 0.1];
                self.instances.push(q);
            }
            Back::Screen => {
                let mut treat = held(pal.bg, 0.6, 0.35);
                treat.duo = Some(if light {
                    (mix(pal.ink, stage, 0.5), stage, 0.9)
                } else {
                    (pal.bg, mix(pal.cool, pal.paper, 0.4), 0.45)
                });
                treat.pixel = (c.u / 160.0).max(2.0);
                self.picture(c, picture, center, full, 0.0, zoom, pan, treat);
            }
            Back::Smoke => {
                self.gradient(
                    [0.0, 0.0, w, h],
                    with_alpha(stage, 1.0),
                    with_alpha(mix(stage, pal.deep, 0.5), 1.0),
                );
                let mut q = Instance::new(Paint::Noise, center, full);
                let smoke = if c.look == Look::Gothic {
                    mix(pal.hot, pal.deep, 0.45)
                } else {
                    mix(stage, pal.ink, if light { 0.3 } else { 0.4 })
                };
                q.color = with_alpha(smoke, 1.0);
                q.params = [c.u / 3.0, 0.04 * m.max(0.2), 0.38, 0.55 + c.bar * 0.08];
                self.instances.push(q);
            }
        }
        stage
    }

    /// Soft light at `at`, added on dark stages and laid lightly on light ones.
    fn glow(&mut self, c: &Ctx, at: [f32; 2], radius: f32, color: [f32; 3], alpha: f32) {
        if luma(c.stage) > 0.55 {
            self.blob(at, radius, with_alpha(color, alpha * 0.6), 2.0);
        } else {
            self.blend(Blend::Screen);
            self.blob(at, radius, with_alpha(color, alpha), 2.0);
            self.blend(Blend::Normal);
        }
    }

    /// Paper with fibre, scraps of colour torn at the edges, and tape.
    fn paper_scraps(&mut self, c: &Ctx) {
        let pal = c.pal;
        let seed = c.scene.seed;
        let (w, h) = (c.w, c.h);
        let colors = [pal.hot, pal.cool, pal.pop];
        for k in 0..3u32 {
            let edge = (rand(seed, 50 + k) * 4.0) as u32 % 4;
            let along = 0.15 + rand(seed, 60 + k) * 0.7;
            let (at, size) = match edge {
                0 => ([w * along, h * 0.04], [w * 0.36, h * 0.16]),
                1 => ([w * 0.97, h * along], [w * 0.16, h * 0.42]),
                2 => ([w * along, h * 0.97], [w * 0.4, h * 0.15]),
                _ => ([w * 0.03, h * along], [w * 0.15, h * 0.4]),
            };
            let rot = (rand(seed, 70 + k) - 0.5) * 0.3;
            let color = colors[k as usize % 3];
            self.torn(at, size, rot, with_alpha(color, 0.92), c.u * 0.008, seed + k);
        }
        for k in 0..2u32 {
            let at = [
                w * (0.2 + 0.6 * rand(seed, 80 + k)),
                h * (0.1 + 0.8 * rand(seed, 90 + k)),
            ];
            let rot = (rand(seed, 95 + k) - 0.5) * 1.2;
            self.torn(
                at,
                [c.u * 0.16, c.u * 0.045],
                rot,
                with_alpha(mix(pal.paper, [1.0, 0.97, 0.85], 0.5), 0.55),
                c.u * 0.003,
                seed + 9 + k,
            );
        }
    }

    /// Pictures cut out and stuck around the edges, the middle left clear for the words.
    fn collage(&mut self, c: &Ctx) {
        let pal = c.pal;
        let seed = c.scene.seed;
        let (w, h) = (c.w, c.h);
        let layers = c.film.pictures.len() as u32 + 1;
        let light = luma(c.stage) > 0.55;
        let spots = [
            [0.14, 0.2],
            [0.86, 0.22],
            [0.12, 0.8],
            [0.88, 0.8],
            [0.5, 0.1],
        ];
        for (k, spot) in spots.iter().enumerate() {
            let k = k as u32;
            let layer = ((c.scene.picture as u32 + k) % layers) as u8;
            let side = c.u * (0.3 + 0.16 * rand(seed, 100 + k));
            let aspect = 0.75 + 0.5 * rand(seed, 110 + k);
            let size = [side * aspect, side];
            let drift = [
                (c.t * 0.11 + k as f32).sin() * c.u * 0.01 * c.motion,
                (c.t * 0.09 + k as f32 * 2.0).cos() * c.u * 0.01 * c.motion,
            ];
            let at = [spot[0] * w + drift[0], spot[1] * h + drift[1]];
            let rot = (rand(seed, 120 + k) - 0.5) * 0.35;
            self.box_at(
                [at[0] + c.u * 0.008, at[1] + c.u * 0.012],
                [size[0] + c.u * 0.03, size[1] + c.u * 0.03],
                rot,
                [0.0, 0.0, 0.0, 0.35],
                c.u * 0.004,
            );
            self.box_at(
                at,
                [size[0] + c.u * 0.025, size[1] + c.u * 0.025],
                rot,
                with_alpha(pal.paper, 1.0),
                0.0,
            );
            let mut treat = Treat::plain(if light { 1.0 } else { 0.85 });
            if k % 2 == 1 {
                treat = treat.duo(pal.deep, pal.hot, 0.85);
            }
            let pan = [rand(seed, 130 + k) * 2.0 - 1.0, rand(seed, 140 + k) * 2.0 - 1.0];
            self.picture(c, layer, at, size, rot, 1.2, pan, treat);
            self.torn(
                [at[0] + (rand(seed, 150 + k) - 0.5) * size[0] * 0.5, at[1] - size[1] * 0.5],
                [c.u * 0.12, c.u * 0.035],
                rot + (rand(seed, 160 + k) - 0.5) * 0.6,
                with_alpha(mix(pal.paper, [1.0, 0.96, 0.8], 0.5), 0.6),
                c.u * 0.003,
                seed + 30 + k,
            );
        }
        // Clear the middle.
        self.blob(
            c.center(),
            c.w.max(c.h) * 0.62,
            with_alpha(c.stage, 0.9),
            0.7,
        );
    }

    /// A floor of light running to a horizon, under a striped sun.
    fn horizon(&mut self, c: &Ctx) {
        let pal = c.pal;
        let (w, h) = (c.w, c.h);
        let y = h * 0.6;
        self.gradient(
            [0.0, 0.0, w, y],
            with_alpha(c.stage, 1.0),
            with_alpha(mix(c.stage, pal.deep, 0.7), 1.0),
        );
        let sun = [w * 0.5, y - c.u * 0.14];
        let r = c.u * 0.24 * (1.0 + c.bar * 0.02);
        let mut disc = Instance::new(Paint::Ring, sun, [r * 2.0, r * 2.0]);
        disc.color = with_alpha(pal.pop, 1.0);
        disc.color2 = with_alpha(pal.hot, 1.0);
        disc.fx[2] = 1.0;
        self.instances.push(disc);
        // Slits of sky across the sun's lower half, in the sky's colour at their height.
        for k in 0..6 {
            let f = k as f32 / 6.0;
            let band_y = sun[1] + r * (0.1 + f * 0.9);
            let band_h = r * (0.03 + 0.05 * f);
            let sky = mix(c.stage, pal.deep, 0.7 * clamp01(band_y / y));
            self.rect([sun[0] - r * 1.1, band_y, r * 2.2, band_h], with_alpha(sky, 1.0));
        }
        self.rect([0.0, y, w, h - y], with_alpha(mix(c.stage, pal.deep, 0.5), 1.0));
        let mut q = Instance::new(Paint::Grid, [w * 0.5, h * 0.5], [w * 1.2, h]);
        q.fx = [1.0, y, 0.0, 0.0];
        q.color = with_alpha(pal.hot, 0.9);
        q.params = [c.u * 0.3, 1.6, 0.9, c.t * 0.9 * (0.4 + c.energy) * c.motion.max(0.15)];
        self.blend(Blend::Screen);
        self.instances.push(q);
        self.blob([w * 0.5, y], w * 0.6, with_alpha(pal.hot, 0.35), 3.0);
        self.blend(Blend::Normal);
    }

    /// The scene's particles; `front` draws the nearer half, over the words.
    pub(super) fn particles(&mut self, c: &Ctx, front: bool) {
        let kind = c.scene.particles;
        if kind == Particles::None {
            return;
        }
        let pal = c.pal;
        let (w, h) = (c.w, c.h);
        let seed = c.scene.seed ^ 0x5EED;
        let k = c.u / 1000.0;
        let t = c.t;
        let m = c.motion.max(0.25);
        let amount = (0.6 + c.energy * 0.6) * (1.0 + 0.15 * c.scene.repeat.min(3) as f32);
        let base = match kind {
            Particles::Rain => 70.0,
            Particles::Snow => 60.0,
            Particles::Embers => 40.0,
            Particles::Sparkles => 22.0,
            Particles::Bubbles => 20.0,
            Particles::Ash => 40.0,
            Particles::Petals => 24.0,
            Particles::Confetti => 46.0,
            Particles::Dust => 40.0,
            Particles::Icons => 10.0,
            Particles::None => 0.0,
        };
        let n = (base * amount) as u32;
        let light = luma(c.stage) > 0.55;
        let glowing = matches!(kind, Particles::Embers | Particles::Sparkles | Particles::Dust) && !light;
        if glowing {
            self.blend(Blend::Screen);
        }
        for i in 0..n {
            // A third of them are near, bigger and over the words.
            let near = rand(seed, i * 7) < 0.3;
            if near != front {
                continue;
            }
            let depth = if near { 1.6 } else { 0.6 + rand(seed, i * 7 + 1) * 0.5 };
            let r1 = rand(seed, i * 7 + 2);
            let r2 = rand(seed, i * 7 + 3);
            let r3 = rand(seed, i * 7 + 4);
            let wrap = |v: f32, span: f32| v.rem_euclid(span);
            match kind {
                Particles::Rain => {
                    let speed = h * (1.4 + r2) * depth;
                    let len = 26.0 * k * depth;
                    let x = wrap(r1 * w + t * speed * 0.12, w);
                    let y = wrap(r3 * (h + len * 2.0) + t * speed, h + len * 2.0) - len;
                    let color = mix(pal.ink, pal.cool, 0.3);
                    self.box_at([x, y], [1.5 * k * depth + 0.5, len], -0.12, with_alpha(color, 0.22 * depth.min(1.2)), 0.0);
                }
                Particles::Snow => {
                    let speed = 55.0 * k * depth * m;
                    let x = wrap(r1 * w + (t * 0.7 + r2 * 9.0).sin() * 30.0 * k * depth, w);
                    let y = wrap(r3 * h + t * speed, h + 20.0) - 10.0;
                    self.blob([x, y], (2.5 + r2 * 3.0) * k * depth, with_alpha(pal.paper, 0.85), 1.5);
                }
                Particles::Embers => {
                    let speed = 70.0 * k * depth * m * (0.6 + c.energy);
                    let x = wrap(r1 * w + (t * 1.3 + r2 * 7.0).sin() * 24.0 * k, w);
                    let y = h - wrap(r3 * h + t * speed, h + 20.0) + 10.0;
                    let fl = 0.6 + 0.4 * (t * (5.0 + r2 * 6.0) + r1 * 20.0).sin();
                    let color = mix(pal.pop, [1.0, 0.45, 0.1], r2);
                    self.blob([x, y], (2.0 + r2 * 3.0) * k * depth, with_alpha(color, 0.9 * fl), 1.3);
                }
                Particles::Sparkles => {
                    let life = 1.2 + r2 * 1.4;
                    let cycle = ((t + r1 * life) / life).floor() as u32;
                    let phase = ((t + r1 * life) / life).fract();
                    let x = rand(seed, i * 13 + cycle * 101) * w;
                    let y = rand(seed, i * 17 + cycle * 103) * h;
                    let s = (phase * std::f32::consts::PI).sin() * (8.0 + r3 * 10.0) * k * depth;
                    let color = if light { pal.hot } else { mix(pal.paper, pal.pop, 0.4) };
                    self.star([x, y], s, 4.0, 0.16, phase * 0.6, with_alpha(color, 0.95), None);
                }
                Particles::Bubbles => {
                    let speed = 40.0 * k * depth * m;
                    let x = wrap(r1 * w + (t * 1.1 + r2 * 9.0).sin() * 18.0 * k, w);
                    let y = h - wrap(r3 * h + t * speed, h + 60.0) + 30.0;
                    let r = (6.0 + r2 * 14.0) * k * depth;
                    let color = readable(pal.paper, c.stage, &pal);
                    self.ring([x, y], r, (1.5 * k * depth).max(1.0), with_alpha(color, 0.5));
                }
                Particles::Ash => {
                    let speed = 28.0 * k * depth * m;
                    let x = wrap(r1 * w + (t * 0.5 + r2 * 9.0).sin() * 40.0 * k, w);
                    let y = wrap(r3 * h + t * speed, h + 20.0) - 10.0;
                    let color = if light { mix(pal.ink, c.stage, 0.4) } else { mix(pal.paper, c.stage, 0.45) };
                    self.box_at(
                        [x, y],
                        [3.0 * k * depth + 0.5, 5.0 * k * depth + 0.5],
                        t * (1.0 + r2) + r1 * 6.0,
                        with_alpha(color, 0.7),
                        0.0,
                    );
                }
                Particles::Petals => {
                    let speed = 50.0 * k * depth * m;
                    let x = wrap(r1 * w + (t * 0.8 + r2 * 9.0).sin() * 50.0 * k + t * 20.0 * k, w);
                    let y = wrap(r3 * h + t * speed, h + 30.0) - 15.0;
                    let color = mix(pal.pop, [1.0, 0.75, 0.85], 0.5);
                    let size = [12.0 * k * depth, 7.0 * k * depth];
                    self.box_at([x, y], size, t * (1.5 + r2) + r1 * 6.0, with_alpha(color, 0.85), size[1] * 0.5);
                }
                Particles::Confetti => {
                    let burst = c.hit * 1.5;
                    let speed = (140.0 + 120.0 * r2) * k * depth * m * (1.0 + burst);
                    let x = wrap(r1 * w + (t * 2.0 + r2 * 9.0).sin() * 20.0 * k, w);
                    let y = wrap(r3 * h + t * speed, h + 30.0) - 15.0;
                    let color = [pal.hot, pal.cool, pal.pop, pal.paper][(i % 4) as usize];
                    let flip = (t * (6.0 + r2 * 6.0) + r1 * 10.0).sin();
                    self.box_at(
                        [x, y],
                        [7.0 * k * depth, 11.0 * k * depth * flip.abs().max(0.15)],
                        t * (3.0 + r2 * 3.0) + r1 * 6.0,
                        with_alpha(color, 0.95),
                        0.0,
                    );
                }
                Particles::Dust => {
                    let x = wrap(r1 * w + t * (6.0 + r2 * 10.0) * k * m, w);
                    let y = wrap(r3 * h + (t * 0.3 + r1 * 9.0).sin() * 30.0 * k - t * 4.0 * k * m, h);
                    let tw = 0.5 + 0.5 * (t * (1.0 + r2 * 2.0) + r1 * 30.0).sin();
                    let color = if light { mix(pal.ink, c.stage, 0.5) } else { pal.paper };
                    self.blob([x, y], (1.2 + r2 * 2.2) * k * depth, with_alpha(color, 0.35 * tw), 1.5);
                }
                // Pictograms float with the motif, where the text engine is at hand.
                Particles::Icons | Particles::None => {}
            }
        }
        if glowing {
            self.blend(Blend::Normal);
        }
    }

    /// The scene's pictogram, big and quiet behind the words; floating copies when the scene's
    /// particles are pictograms.
    pub(super) fn motif(&mut self, text: &mut TextEngine, c: &Ctx, motif: char) {
        let Some(shape) = self.icon(text, motif) else { return };
        let pal = c.pal;
        let seed = c.scene.seed;
        let m = c.motion;
        let big = shape.height().max(shape.width()).max(1.0);
        if c.scene.particles == Particles::Icons {
            let n = (6.0 + c.energy * 6.0) as u32;
            for i in 0..n {
                let r1 = rand(seed, 500 + i);
                let r2 = rand(seed, 600 + i);
                let speed = (25.0 + 30.0 * r2) * c.u / 1000.0 * m.max(0.25);
                let x = (r1 * c.w + (c.t * 0.6 + r2 * 9.0).sin() * c.u * 0.02).rem_euclid(c.w);
                let y = c.h - (rand(seed, 700 + i) * c.h + c.t * speed).rem_euclid(c.h + c.u * 0.1)
                    + c.u * 0.05;
                let s = c.u * (0.035 + 0.03 * r2) / big;
                let color = mix(c.stage, c.accent(), 0.6);
                self.put_centered(
                    &shape,
                    [x, y],
                    s,
                    (c.t * 0.5 + r1 * 6.0).sin() * 0.3,
                    0.0,
                    Ink::new(color, 0.75),
                );
            }
        }
        let side = if rand(seed, 800) > 0.5 { 0.72 } else { 0.28 };
        let at = [c.w * side, c.h * 0.5 + (c.t * 0.2).sin() * c.u * 0.01 * m];
        let size = c.u * 0.78;
        let s = size / big * (1.0 + c.bar * 0.025 * m);
        let rot = (rand(seed, 801) - 0.5) * 0.3 + (c.t * 0.07).sin() * 0.04 * m;
        let light = luma(c.stage) > 0.55;
        match c.look {
            Look::Neon | Look::Chrome => {
                let ink = Ink::new(pal.pop, 0.35)
                    .outline((s * 4.0).max(2.0))
                    .glow(pal.pop, 0.35, 1.4);
                self.blend(Blend::Screen);
                self.put_centered(&shape, at, s, rot, 0.0, ink);
                self.blend(Blend::Normal);
            }
            Look::Gothic => {
                let ink = Ink::new(mix(pal.hot, c.stage, 0.55), 0.55 + c.bar * 0.1).blur(s * 3.0);
                self.put_centered(&shape, [c.w * 0.5, c.h * 0.5], s * 1.1, 0.0, 0.0, ink);
            }
            Look::Dream | Look::Film | Look::Editorial => {
                let ink = Ink::new(mix(c.stage, pal.ink, 0.2), 0.8).blur(s * 6.0);
                self.put_centered(&shape, at, s, rot, 0.0, ink);
            }
            Look::Zine | Look::Swiss => {
                let color = if light { mix(c.stage, pal.hot, 0.35) } else { mix(c.stage, pal.hot, 0.4) };
                self.put_centered(&shape, at, s, rot, 0.0, Ink::new(color, 1.0));
            }
            _ => {
                let color = mix(c.stage, c.accent(), 0.45);
                let ink = Ink::new(color, 0.6).outline((s * 6.0).max(2.0));
                self.put_centered(&shape, at, s, rot, 0.0, ink);
            }
        }
    }

    /// Light, scanlines and texture over the frame, and a flash on the song's biggest hits.
    pub(super) fn overlays(&mut self, c: &Ctx) {
        // An intro's letterbox, still while the words under it move.
        if c.shot.layout == Layout::Subtitle {
            // It closes in once, at the first line of the intro.
            let me = current_shot(&c.film.shots, c.shot.start);
            let open = me > 0 && c.film.shots[me - 1].layout == Layout::Subtitle;
            let r = if open { 1.0 } else { ease_out_cubic(clamp01(c.local / 0.5)) };
            let bar = c.h * 0.1 * r;
            self.rect([0.0, 0.0, c.w, bar], [0.0, 0.0, 0.0, 0.94]);
            self.rect([0.0, c.h - bar, c.w, bar], [0.0, 0.0, 0.0, 0.94]);
        }
        let pal = c.pal;
        let (w, h) = (c.w, c.h);
        let center = c.center();
        let light = luma(c.stage) > 0.55;
        if matches!(c.look, Look::Film | Look::Dream) && !light {
            // Light leaking in at the edges.
            self.blend(Blend::Screen);
            let seed = c.scene.seed;
            for k in 0..2u32 {
                let a = c.t * 0.07 + rand(seed, 900 + k) * TAU;
                let at = [
                    center[0] + a.cos() * w * 0.55,
                    center[1] + a.sin() * h * 0.55,
                ];
                let color = if k == 0 { [1.0, 0.55, 0.25] } else { pal.pop };
                self.blob(at, c.u * 0.7, with_alpha(color, 0.16 + c.bar * 0.04), 2.2);
            }
            self.blend(Blend::Normal);
        }
        if c.back == Back::Screen || c.look == Look::Neon {
            // Drawn with the grain, in the same pass over the screen.
            let strength = if c.back == Back::Screen { 0.3 } else { 0.12 };
            self.scan = Some(((c.u / 260.0).max(2.0), strength));
        }
        if matches!(c.look, Look::Zine | Look::Editorial) || c.back == Back::Paper {
            let mut q = Instance::new(Paint::Noise, center, [w, h]);
            q.fx[0] = 1.0;
            q.color = with_alpha([0.78, 0.72, 0.6], 1.0);
            q.params = [c.u / 5.0, 0.0, 0.0, if light { 0.55 } else { 0.25 }];
            self.blend(Blend::Multiply);
            self.instances.push(q);
            self.blend(Blend::Normal);
        }
        if c.flashes && c.hit > 0.7 && c.energy > 0.55 {
            let color = if light { pal.hot } else { pal.paper };
            self.rect([0.0, 0.0, w, h], with_alpha(color, (c.hit - 0.7) * 0.4));
        }
    }

    /// Covers the change of scene: the new world arrives under the cover.
    pub(super) fn transitions(&mut self, c: &Ctx) {
        let film = c.film;
        let half = TRANSITION * 0.5;
        // The next scene to arrive, if its cover is up now.
        let k = film.scene_at(c.t + TRANSITION);
        let Some(next) = film.scenes.get(k) else { return };
        let swap = next.start - half;
        if k == 0 || (c.t - swap).abs() > half {
            self.shot_flash(c);
            return;
        }
        let p = clamp01((c.t - (swap - half)) / TRANSITION);
        let cover = tent(p);
        let pal = film.palette.toned(next.tone);
        let (w, h) = (c.w, c.h);
        let center = c.center();
        let seed = next.seed;
        let main = [pal.hot, pal.cool, pal.pop][seed as usize % 3];
        match next.enter {
            Transition::Cut => {}
            Transition::Wipe | Transition::Push => {
                let x = -0.75 * w + ease_in_out_cubic(p) * 2.5 * w;
                let second = [pal.hot, pal.cool, pal.pop][(seed as usize + 1) % 3];
                let tilt = if next.enter == Transition::Push { 0.0 } else { 0.14 };
                self.box_at([x - w * 0.82, h * 0.5], [w * 0.22, h * 1.6], tilt, with_alpha(second, 1.0), 0.0);
                self.box_at([x, h * 0.5], [w * 1.35, h * 1.6], tilt, with_alpha(main, 1.0), 0.0);
            }
            Transition::Iris => {
                let mut q = Instance::new(Paint::Iris, center, [w, h]);
                let reach = (w * w + h * h).sqrt() * 0.55;
                q.color = with_alpha(pal.deep, 1.0);
                q.params = [reach * (1.0 - cover), 1.0, 0.0, 0.0];
                self.instances.push(q);
            }
            Transition::Blinds => {
                let n = 8;
                let band = h / n as f32;
                for b in 0..n {
                    let lag = b as f32 / n as f32 * 0.3;
                    let f = clamp01((cover * 1.3 - lag) / 1.0);
                    self.rect(
                        [0.0, band * b as f32, w, band * f + 1.0],
                        with_alpha(if b % 2 == 0 { main } else { pal.deep }, 1.0),
                    );
                }
            }
            Transition::Dots => {
                let mut q = Instance::new(Paint::Dots, center, [w, h]);
                q.color = with_alpha(main, 1.0);
                q.params = [c.u / 14.0, 0.0, 0.0, cover * 1.15];
                q.fx = [1.0, 0.4, 1.4, 0.0];
                self.instances.push(q);
            }
            Transition::Flash => {
                let color = if c.flashes { pal.paper } else { pal.deep };
                self.rect([0.0, 0.0, w, h], with_alpha(color, cover.powf(0.7)));
            }
            Transition::Glitch => {
                let slot = (c.t * 30.0) as u32;
                let mut q = Instance::new(Paint::Noise, center, [w, h]);
                q.fx[0] = 3.0;
                q.params = [(c.u / 200.0).max(2.0), 0.0, 0.0, cover * 0.8];
                self.instances.push(q);
                for b in 0..7u32 {
                    let y = rand(slot, b) * h;
                    let bh = h * (0.03 + 0.12 * rand(slot, b + 10)) * cover;
                    let color = [pal.hot, pal.cool, pal.deep][(b % 3) as usize];
                    let shift = (rand(slot, b + 20) - 0.5) * w * 0.2;
                    self.rect([shift, y, w, bh], with_alpha(color, 0.9));
                }
                if cover > 0.55 {
                    self.rect([0.0, 0.0, w, h], with_alpha(pal.deep, (cover - 0.55) * 2.2));
                }
            }
            Transition::Zoom => {
                let mut q = Instance::new(Paint::Rays, center, [w * 1.5, w * 1.5]);
                q.color = with_alpha(main, cover);
                q.color2 = with_alpha(main, 0.0);
                q.params = [28.0, c.t * 2.0, 0.5 + cover * 0.5, 0.0];
                self.instances.push(q);
                if c.flashes {
                    self.rect([0.0, 0.0, w, h], with_alpha(pal.paper, cover.powi(3) * 0.9));
                } else {
                    self.rect([0.0, 0.0, w, h], with_alpha(pal.deep, cover.powi(3)));
                }
            }
        }
    }

    /// A shot that comes in on a flash.
    fn shot_flash(&mut self, c: &Ctx) {
        if c.shot.enter == Enter::Flash && c.local < 0.2 && c.flashes {
            let a = (1.0 - c.local / 0.2).powi(2) * 0.8;
            let color = if c.rand(300) > 0.5 { c.pal.paper } else { c.pal.pop };
            self.rect([0.0, 0.0, c.w, c.h], with_alpha(color, a));
        }
    }

    /// Grain and vignette, by the look: one quad over the whole screen that does both.
    pub(super) fn finish(&mut self, c: &Ctx, options: &Options) {
        let grain = match c.look {
            _ if !options.grain => 0.0,
            Look::Film | Look::Zine => 0.16,
            Look::Gothic | Look::Street | Look::Dream => 0.11,
            Look::Swiss | Look::Chrome => 0.04,
            _ => 0.075,
        };
        let grain = if grain > 0.0 && matches!(c.back, Back::Paper | Back::Xerox | Back::Halftone) {
            grain + 0.04
        } else {
            grain
        };
        let vignette = match c.look {
            _ if luma(c.stage) >= 0.55 => 0.0,
            Look::Film | Look::Gothic => 0.55,
            Look::Neon | Look::Dream | Look::Street => 0.38,
            Look::Swiss | Look::Editorial | Look::Zine => 0.0,
            _ => 0.28,
        };
        let scan = self.scan.take();
        if grain == 0.0 && vignette == 0.0 && scan.is_none() {
            return;
        }
        self.blend(Blend::Normal);
        let mut q = Instance::new(Paint::Grain, c.center(), [c.w, c.h]);
        q.color = [0.0, 0.0, 0.0, 1.0];
        q.params = [grain, (c.u / 700.0).max(1.0), vignette, 0.3];
        if let Some((period, strength)) = scan {
            q.fx = [period, strength, 0.0, 0.0];
            q.color2 = [0.0, 0.0, 0.0, 1.0];
        }
        self.instances.push(q);
    }
}
