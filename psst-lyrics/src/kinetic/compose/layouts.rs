//! Layouts for a sung line: each places the line's words on screen and brings each word on as
//! it is sung. A line that comes back has the same seed, so it comes back looking the same.

use std::ops::Range;

use super::*;

/// A block of words laid out in balanced lines: where each word sits and at what size.
pub(super) struct Block {
    pub flow: Flow,
    pub s: f32,
    pub shapes: Vec<Option<Arc<Shape>>>,
    pub m: Metrics,
    /// The shot's index of the block's first word.
    pub first: usize,
}

impl Block {
    /// The screen point of word `k`'s left end on its baseline, for a block centred on `center`.
    pub fn at(&self, k: usize, center: [f32; 2]) -> Option<([f32; 2], usize)> {
        let &(i, p) = self.flow.words.get(k)?;
        Some(([center[0] + p[0] * self.s, center[1] + p[1] * self.s], self.first + i))
    }
}

impl Composer {
    /// Lays out the shot's words in `range` in `face`, in at most `lines` balanced lines that fit
    /// `size`, with capitals no taller than `max_cap` pixels.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn block(
        &mut self,
        text: &mut TextEngine,
        c: &Ctx,
        face: Face,
        range: Range<usize>,
        size: [f32; 2],
        lines: usize,
        max_cap: f32,
        align: Align,
    ) -> Option<Block> {
        let words = &c.shot.words[range.clone()];
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let (flow, s) = fit(&shapes, m, size[0], size[1], lines, max_cap, align)?;
        Some(Block {
            flow,
            s,
            shapes,
            m,
            first: range.start,
        })
    }

    /// Draws word `i` of the shot with its left end on its baseline at `at`, as it comes on.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lay(
        &mut self,
        c: &Ctx,
        i: usize,
        shape: &Shape,
        m: Metrics,
        at: [f32; 2],
        s: f32,
        ink: Ink,
        reveal: Reveal,
        rot: f32,
        skew: f32,
    ) {
        let word = &c.shot.words[i];
        let Some((alpha, lift, grow)) = c.reveal(word, reveal) else {
            return;
        };
        let sc = s * grow;
        let cx = at[0] + shape.width() * s * 0.5;
        let origin = [cx - shape.width() * sc * 0.5, at[1] - lift];
        let xf = Xf::new(origin, sc, rot, skew);
        self.word(c, word, shape, [shape.ink[0], m.baseline], &xf, ink.fade(alpha));
    }

    /// The line in small type, the sung words lit: under a word shown alone, so the whole line
    /// can still be read.
    pub(super) fn caption(&mut self, text: &mut TextEngine, c: &Ctx, y: f32, current: Option<usize>) {
        let face = c.film.faces.label;
        let n = c.shot.words.len();
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.8, c.h * 0.12], 2, c.u * 0.034, Align::Center) else {
            return;
        };
        let lit = c.text();
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, [c.w * 0.5, y]) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &c.shot.words[i];
            let alpha = if Some(i) == current {
                1.0
            } else if c.sung(word) {
                0.75
            } else {
                0.3
            };
            let color = if Some(i) == current { c.accent() } else { lit };
            let xf = Xf::new(at, b.s, 0.0, 0.0);
            let mut ink = Ink::new(color, alpha);
            if haloed(c.back) {
                ink = ink.glow(c.stage, 0.6 * alpha, 0.8);
            }
            self.put(&shape, [shape.ink[0], b.m.baseline], &xf, ink);
        }
    }

    /// One word at a time, as big as the screen allows, with the line below.
    pub(super) fn giant(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        if words.len() > 1 {
            self.caption(text, c, c.h * 0.88, c.current());
        }
        let Some(cur) = c.current() else { return };
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let word = &words[cur];
        let Some(shape) = self.word_shape(text, face, word) else { return };
        let age = c.age(word);
        // Room for what the word's effect does to its width (a stretch's is in its shape).
        let spread = match word.fx {
            Fx::Big => 1.3,
            Fx::Explode | Fx::Shake | Fx::Wave | Fx::Spin => 1.1,
            _ => 1.0,
        };
        let s = (c.w * 0.86 / (shape.width() * spread)).min(c.h * 0.46 / m.cap);
        let k = c.motion.min(1.0);
        let tilt = if cur % 2 == 0 { -0.035 } else { 0.03 } * k * (0.7 + c.rand(cur as u32) * 0.6);
        let center = [c.w * 0.5, c.h * 0.45];
        let color = c.word_color(word);
        // The word before shrinks quickly away behind, faint, so it never fights the new one.
        if cur > 0 && age < 0.2 && c.motion > 0.0 {
            let prev = &words[cur - 1];
            if let Some(prev_shape) = self.word_shape(text, face, prev) {
                let r = ease_out_cubic(clamp01(age / 0.2));
                let ps = (c.w * 0.84 / prev_shape.width()).min(c.h * 0.46 / m.cap) * (1.0 - 0.5 * r);
                self.put_centered(&prev_shape, center, ps, -tilt, 0.0, Ink::new(c.text(), (1.0 - r) * 0.16));
            }
        }
        let block_behind = matches!(c.look, Look::Poster | Look::Street | Look::Cover | Look::Swiss)
            && (cur + c.shot.seed as usize) % 3 == 1;
        let r = ease_out_expo(clamp01((age + 0.03) / 0.18));
        let scale = s * (1.0 + (1.0 - r) * 0.35 * k);
        let mut ink = Ink::new(color, clamp01((age + 0.03) / 0.05));
        if block_behind {
            let pad = m.cap * s * 0.25;
            let size = [shape.width() * scale + pad * 2.0, m.cap * scale + pad * 2.0];
            let accent = c.accent();
            self.box_at(center, size, tilt, with_alpha(accent, ink.color[3]), 0.0);
            ink = ink.with_rgb(readable(c.pal.bg, accent, &c.pal));
        } else if c.look == Look::Chrome {
            let half = m.cap * scale * 0.5;
            ink = ink.fill(Fill::Chrome {
                sky: c.pal.cool,
                y0: center[1] - half,
                y1: center[1] + half,
            });
        }
        let xf = Xf::new(center, scale, tilt, if c.look == Look::Street { -0.12 } else { 0.0 });
        self.word(c, word, &shape, shape.center(), &xf, ink);
        self.spot = Some(([c.w * 0.85, c.h * 0.16], c.u * 0.15));
    }

    /// A word spelled out: its letters on a row of tiles, each stamped on as it is sung, with
    /// the line in small type above. A word that names a colour comes in that colour, and GREY
    /// carries a 59, like the number on a jersey.
    pub(super) fn spell(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        // One word spelled out at a time: the last one begun, so a chant stamps it again.
        let mut groups: Vec<u8> = words.iter().map(|w| w.spelled).filter(|&g| g > 0).collect();
        groups.dedup();
        let Some(&first) = groups.first() else {
            return self.giant(text, c);
        };
        let begun = |g: u8| words.iter().find(|w| w.spelled == g).is_some_and(|w| c.sung(w));
        let group = groups.iter().rev().copied().find(|&g| begun(g)).unwrap_or(first);
        let letters: Vec<usize> = (0..words.len()).filter(|&i| words[i].spelled == group).collect();
        if letters.len() < 2 {
            return self.giant(text, c);
        }
        let n = letters.len();
        let k = c.motion.min(1.0);
        let spelled: String = letters.iter().map(|&i| words[i].text.as_str()).collect();
        // The rest of the line above; a chant of the word alone gets a pip for each time round.
        let chant = words.iter().all(|w| w.spelled > 0);
        if !chant {
            self.caption(text, c, c.h * 0.16, c.current());
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let gap = c.u * 0.022;
        // Room at the sides for the camera's moves.
        let cell = ((c.w * 0.8 - gap * (n - 1) as f32) / n as f32).min(c.h * 0.38);
        let total = cell * n as f32 + gap * (n - 1) as f32;
        let y = c.h * 0.54;
        let tile = crate::kinetic::lexicon::tint(&spelled).map_or_else(|| c.accent(), |t| legible(t, c.stage, 1.8));
        let letter = readable(c.stage, tile, &c.pal);
        let shadow = mix(c.stage, [0.0; 3], 0.55);
        for (j, &i) in letters.iter().enumerate() {
            let word = &words[i];
            let center = [c.w * 0.5 - total * 0.5 + cell * 0.5 + (cell + gap) * j as f32, y];
            let age = c.age(word);
            if age < -0.03 {
                // The tiles to come wait as outlines.
                let edge = (c.u * 0.004).max(1.5);
                self.frame_at(center, [cell, cell], 0.0, with_alpha(c.text(), 0.16), edge, cell * 0.06);
                continue;
            }
            let r = ease_out_expo(clamp01((age + 0.03) / 0.18));
            let land = 1.0 + (1.0 - r) * 0.9 * k;
            let tilt = c.jitter(30 + j as u32) * 0.07 * k;
            let alpha = clamp01((age + 0.03) / 0.06);
            let size = [cell * land, cell * land];
            let drop = cell * 0.05 * r;
            self.box_at([center[0] + drop, center[1] + drop], size, tilt, with_alpha(shadow, alpha * 0.6), cell * 0.06);
            self.box_at(center, size, tilt, with_alpha(tile, alpha), cell * 0.06);
            if let Some(shape) = self.word_shape(text, face, word) {
                let s = (cell * 0.62 / m.cap).min(cell * 0.74 / shape.width().max(1.0)) * land;
                self.put_centered(&shape, center, s, tilt, 0.0, Ink::new(letter, alpha));
            }
            // A ring knocked out from the tile as it lands.
            if (0.0..0.3).contains(&age) {
                let p = age / 0.3;
                let stroke = (cell * 0.03 * (1.0 - p)).max(1.0);
                self.ring(center, cell * (0.55 + 0.35 * p), stroke, with_alpha(tile, (1.0 - p) * 0.8));
            }
        }
        if chant && groups.len() > 1 {
            let d = (c.u * 0.012).max(3.0);
            let step = d * 2.6;
            let row = y + cell * 0.5 + c.u * 0.06;
            let here = groups.iter().position(|&g| g == group).unwrap_or(0);
            for (gi, _) in groups.iter().enumerate() {
                let x = c.w * 0.5 + (gi as f32 - (groups.len() - 1) as f32 * 0.5) * step;
                let color = if gi == here {
                    with_alpha(tile, 1.0)
                } else if gi < here {
                    with_alpha(c.text(), 0.55)
                } else {
                    with_alpha(c.text(), 0.18)
                };
                self.box_at([x, row], [d, d], 0.0, color, d * 0.5);
            }
        }
        let tag = match spelled.as_str() {
            "GREY" => Some("59"),
            _ => None,
        };
        if let (Some(tag), Some(&last)) = (tag, letters.last()) {
            let age = c.age(&words[last]) - 0.12;
            let label = c.film.faces.label;
            if age > 0.0 {
                if let Some(shape) = self.shape(text, label, tag) {
                    let lm = self.metrics(text, label);
                    let r = ease_out_back(clamp01(age / 0.3));
                    let s = cell * 0.2 / lm.cap * r;
                    // Stuck on the last tile's corner, like a number on a jersey.
                    let at = [c.w * 0.5 + total * 0.5 - cell * 0.08, y - cell * 0.46];
                    let size = [shape.width() * s + cell * 0.12, lm.cap * s + cell * 0.1];
                    self.box_at(at, size, 0.12, with_alpha(c.accent(), clamp01(age / 0.1)), cell * 0.03);
                    let ink = Ink::new(readable(c.stage, c.accent(), &c.pal), clamp01(age / 0.1));
                    self.put_centered(&shape, at, s, 0.12, 0.0, ink);
                }
            }
        }
        self.spot = Some(([c.w * 0.86, c.h * 0.17], c.u * 0.13));
    }

    /// A line over the intro, before the beat comes in: low on the screen, like the subtitles
    /// of a film's opening, the words lighting as they are sung. The letterbox is an overlay.
    pub(super) fn subtitle(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.74, c.h * 0.2], 2, c.u * 0.05, Align::Center) else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.72];
        let color = legible(c.pal.ink, c.stage, 7.0);
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &c.shot.words[i];
            let lit = if word.emphasis && c.sung(word) { c.accent() } else { color };
            let ink = Ink::new(lit, 1.0).glow(mix(c.stage, [0.0; 3], 0.6), 0.55, 0.8);
            self.lay(c, i, &shape, b.m, at, b.s, ink, Reveal::Ghost(0.22), 0.0, 0.0);
        }
        self.spot = Some(([c.w * 0.86, c.h * 0.22], c.u * 0.12));
    }

    /// The line's big word inside a comic burst, the rest around it.
    pub(super) fn burst(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let key = words.iter().position(|w| w.emphasis).unwrap_or(n - 1);
        let face = c.shot.face;
        let side_face = c.film.faces.label;
        let k = c.motion.min(1.0);
        let center = [
            c.w * (0.5 + c.jitter(1) * 0.06),
            c.h * (0.5 + c.jitter(2) * 0.04),
        ];
        let radius = c.u * (0.28 + 0.04 * c.shot.energy);
        let spin = c.jitter(3) * 0.15;
        let key_word = &words[key];
        let landed = c.age(key_word) >= -0.03;
        let since = if landed { c.age(key_word) + 0.03 } else { c.local };
        let grow = if landed {
            0.7 + 0.3 * ease_out_back(clamp01(since / 0.25))
        } else {
            0.6 * ease_out_back(clamp01(since / 0.3))
        };
        // Speed lines, then the burst with its outline.
        let accent = c.accent();
        let mut lines = Instance::new(Paint::Rays, center, [c.w * 1.6, c.w * 1.6]);
        lines.color = with_alpha(mix(c.stage, c.text(), 0.25), 0.8);
        lines.color2 = with_alpha(c.stage, 0.0);
        lines.params = [36.0, spin + c.t * 0.05 * k, 0.18, radius * 1.15];
        self.instances.push(lines);
        let outline = readable(c.pal.ink, accent, &c.pal);
        let r = radius * grow * (1.0 + c.pulse * 0.03 * k);
        self.star(
            [center[0] + r * 0.05, center[1] + r * 0.06],
            r,
            18.0,
            0.72,
            spin,
            with_alpha(outline, 0.9),
            None,
        );
        self.star(center, r, 18.0, 0.72, spin, with_alpha(accent, 1.0), Some((with_alpha(outline, 1.0), r * 0.035)));
        if let Some(shape) = self.word_shape(text, face, key_word) {
            let m = self.metrics(text, face);
            let s = (r * 1.45 / shape.width()).min(r * 0.62 / m.cap);
            if landed {
                let ink = Ink::new(readable(c.pal.paper, accent, &c.pal), 1.0)
                    .glow(outline, 0.9, 0.6);
                let xf = Xf::new(center, s, spin * 0.5, -0.08);
                self.ground = Some(accent);
                self.word(c, key_word, &shape, shape.center(), &xf, ink);
                self.ground = None;
            }
        }
        // The words before above, the words after below.
        let m = self.metrics(text, side_face);
        let color = c.text();
        for (range, y) in [(0..key, center[1] - radius * 1.12), (key + 1..n, center[1] + radius * 1.12)] {
            if range.is_empty() {
                continue;
            }
            let Some(b) = self.block(text, c, side_face, range, [c.w * 0.86, c.h * 0.16], 1, c.u * 0.075, Align::Center) else {
                continue;
            };
            for j in 0..b.flow.words.len() {
                let Some((at, i)) = b.at(j, [c.w * 0.5, y]) else { continue };
                let Some(shape) = b.shapes[i - b.first].clone() else { continue };
                self.lay(c, i, &shape, m, at, b.s, Ink::new(color, 1.0), Reveal::Pop, 0.0, 0.0);
            }
        }
        self.spot = Some(([center[0] + radius * 1.1, center[1] - radius * 0.9], c.u * 0.13));
    }

    /// A neon sign: the unlit tubes are there from the start and light up word by word.
    pub(super) fn neon(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let center = [c.w * 0.5, c.h * 0.48];
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.8, c.h * 0.5], 3, c.h * 0.2, Align::Center) else {
            return;
        };
        let tube = c.accent();
        let core = mix(tube, [1.0; 3], 0.6);
        let sign = c.look == Look::Neon;
        if sign {
            let size = [b.flow.width * b.s + c.u * 0.12, b.flow.height * b.s + c.u * 0.12];
            self.blend(Blend::Screen);
            self.blob(center, size[0].max(size[1]) * 0.7, with_alpha(tube, 0.12 + c.bar * 0.04), 1.4);
            self.blend(Blend::Normal);
            self.frame_at(center, size, 0.0, with_alpha(tube, 0.5), (c.u * 0.004).max(1.5), c.u * 0.02);
        }
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &c.shot.words[i];
            let xf = Xf::new(at, b.s, 0.0, 0.0);
            let anchor = [shape.ink[0], b.m.baseline];
            if !c.sung(word) {
                let unlit = mix(c.stage, tube, 0.35);
                self.put(&shape, anchor, &xf, Ink::new(unlit, 0.5));
                continue;
            }
            let on = if c.flashes { flicker(c.age(word) + 0.03) } else { 1.0 };
            let color = if word.emphasis { core } else { mix(core, c.text(), 0.3) };
            let ink = Ink::new(color, on).glow(tube, 0.95 * on, 1.7);
            self.blend(Blend::Screen);
            self.word(c, word, &shape, anchor, &xf, ink);
            self.blend(Blend::Normal);
        }
    }

    /// The line with outlines rippling off each word.
    pub(super) fn echo(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let center = [c.w * 0.5, c.h * 0.42];
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.84, c.h * 0.42], 2, c.h * 0.2, Align::Center) else {
            return;
        };
        let accent = c.accent();
        let down = if c.rand(5) > 0.5 { 1.0 } else { -1.0 };
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &c.shot.words[i];
            let Some((alpha, _, _)) = c.reveal(word, Reveal::Fade) else { continue };
            let spread = ease_out_cubic(clamp01((c.age(word) + 0.03) / 0.5)) * c.motion.max(0.3);
            let anchor = [shape.ink[0], b.m.baseline];
            for e in (1..=4).rev() {
                let f = e as f32;
                let off = b.m.cap * b.s * 0.34 * f * spread * down;
                let xf = Xf::new([at[0], at[1] + off], b.s, 0.0, 0.0);
                let ink = Ink::new(accent, alpha * (0.75 - 0.15 * f)).outline((b.s * 2.5).max(1.2));
                self.put(&shape, anchor, &xf, ink);
            }
            self.lay(c, i, &shape, b.m, at, b.s, Ink::new(c.word_color(word), 1.0), Reveal::Fade, 0.0, 0.0);
        }
        self.spot = Some(([c.w * 0.5, c.h * 0.82], c.u * 0.13));
    }

    /// Each word on its own label.
    pub(super) fn labels(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let mut m = self.metrics(text, face);
        m.space *= 1.9;
        let shapes = self.shapes(text, face, words);
        let Some((flow, s)) = fit(&shapes, m, c.w * 0.82, c.h * 0.6, 3, c.h * 0.12, Align::Center) else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.48];
        let colors = [c.accent(), c.pal.paper, c.pal.cool, c.pal.pop, c.pal.hot];
        let pad = [m.cap * s * 0.3, m.cap * s * 0.24];
        for &(i, p) in &flow.words {
            let Some(shape) = shapes[i].clone() else { continue };
            let word = &words[i];
            let Some((alpha, _, grow)) = c.reveal(word, Reveal::Pop) else { continue };
            let width = shape.width() * s;
            let at = [center[0] + p[0] * s, center[1] + p[1] * s];
            let mid = [at[0] + width * 0.5, at[1] - m.cap * s * 0.5];
            let rot = match c.look {
                Look::Swiss | Look::Editorial => 0.0,
                _ => c.jitter(i as u32 + 10) * 0.06 * c.motion.min(1.0),
            };
            let color = colors[(i + c.shot.seed as usize) % colors.len()];
            let color = if distance(color, c.stage) < 0.2 { c.pal.ink } else { color };
            let size = [(width + pad[0] * 2.0) * grow, (m.cap * s + pad[1] * 2.0) * grow];
            match c.look {
                Look::Zine | Look::Gothic | Look::Film => {
                    self.torn(mid, size, rot, with_alpha(color, alpha), c.u * 0.004, c.shot.seed + i as u32);
                }
                Look::Retro | Look::Chrome | Look::Dream => {
                    self.box_at(
                        [mid[0] + c.u * 0.006, mid[1] + c.u * 0.008],
                        size,
                        rot,
                        [0.0, 0.0, 0.0, 0.3 * alpha],
                        size[1] * 0.5,
                    );
                    self.box_at(mid, size, rot, with_alpha(color, alpha), size[1] * 0.5);
                }
                _ => self.box_at(mid, size, rot, with_alpha(color, alpha), c.u * 0.004),
            }
            let ink = legible(readable(c.pal.ink, color, &c.pal), color, 4.5);
            let xf = Xf::new(mid, s * grow, rot, 0.0);
            self.ground = Some(color);
            self.word(c, word, &shape, shape.center(), &xf, Ink::new(ink, alpha));
            self.ground = None;
        }
        self.spot = Some(([c.w * 0.84, c.h * 0.15], c.u * 0.14));
    }

    /// An editorial stack: the words that matter big, the small ones small, read top down.
    pub(super) fn stack(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let small_face = if c.film.faces.serif != face {
            c.film.faces.serif
        } else {
            c.film.faces.label
        };
        let big = self.metrics(text, face);
        let small = self.metrics(text, small_face);
        // Each word's shape, its capitals against the line's (k), and the scale that gives its
        // face those capitals (f).
        let mut items: Vec<(Option<Arc<Shape>>, Metrics, f32, f32)> = Vec::with_capacity(n);
        for word in words {
            let minor = lexicon_stop(&word.text) && !word.emphasis;
            let (f, m, k) = if minor {
                (small_face, small, 0.55)
            } else if word.emphasis {
                (face, big, 1.3)
            } else {
                (face, big, 1.0)
            };
            let k = k * c.word_scale(word);
            items.push((self.word_shape(text, f, word), m, k, k * big.cap / m.cap.max(1.0)));
        }
        let unit = |i: usize| items[i].0.as_ref().map_or(0.0, |s| s.width()) * items[i].3;
        let total: f32 = (0..n).map(unit).sum::<f32>() + big.space * n.saturating_sub(1) as f32;
        // Rows: the sung lines when the shot holds several, else the balance that sets the
        // words biggest.
        let candidates: Vec<Vec<Range<usize>>> = if !c.shot.breaks.is_empty() {
            vec![c.shot.lines()]
        } else {
            (1..=4usize.min(n))
                .map(|rows| {
                    let limit = (total / rows as f32 * 1.1).max((0..n).map(unit).fold(0.0, f32::max));
                    let mut ranges = Vec::new();
                    let (mut start, mut width) = (0, 0.0);
                    for i in 0..n {
                        let wi = unit(i);
                        if i > start && width + big.space + wi > limit {
                            ranges.push(start..i);
                            (start, width) = (i, wi);
                        } else {
                            width += if i > start { big.space + wi } else { wi };
                        }
                    }
                    ranges.push(start..n);
                    ranges
                })
                .collect()
        };
        let mut best: Option<(Vec<Range<usize>>, f32)> = None;
        for ranges in candidates {
            let widest = ranges
                .iter()
                .map(|r| r.clone().map(unit).sum::<f32>() + big.space * (r.len().saturating_sub(1)) as f32)
                .fold(0.0, f32::max);
            let height: f32 = ranges
                .iter()
                .map(|r| r.clone().map(|i| big.cap * items[i].2).fold(0.0, f32::max) * 1.28)
                .sum();
            let s = (c.w * 0.8 / widest).min(c.h * 0.74 / height).min(c.h * 0.16 / big.cap);
            if best.as_ref().is_none_or(|(_, bs)| s > *bs * 1.08) {
                best = Some((ranges, s));
            }
        }
        let Some((ranges, s)) = best else { return };
        let heights: Vec<f32> = ranges
            .iter()
            .map(|r| r.clone().map(|i| big.cap * items[i].2).fold(0.0, f32::max) * s)
            .collect();
        let total_h: f32 = heights.iter().map(|h| h * 1.28).sum::<f32>() - heights.last().unwrap_or(&0.0) * 0.28;
        let left = c.w * 0.1;
        let mut y = c.h * 0.5 - total_h * 0.5;
        let skew = if matches!(c.look, Look::Poster | Look::Street) { -0.08 } else { 0.0 };
        for (row, range) in ranges.iter().enumerate() {
            y += heights[row];
            let mut x = left;
            for i in range.clone() {
                let (Some(shape), m, f) = (items[i].0.clone(), items[i].1, items[i].3) else { continue };
                let ws = s * f;
                let word = &words[i];
                let color = c.word_color(word);
                self.lay(c, i, &shape, m, [x, y], ws, Ink::new(color, 1.0), Reveal::Ghost(0.16), 0.0, skew);
                x += shape.width() * ws + big.space * s;
            }
            y += heights[row] * 0.28;
        }
        self.spot = Some(([c.w * 0.84, c.h * 0.2], c.u * 0.15));
    }

    /// Bands of colour across the screen, a few words on each, sliding in as they are sung.
    pub(super) fn blocks(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        // A band for each sung line when the shot holds several, else a band or two a word.
        let ranges: Vec<Range<usize>> = if c.shot.breaks.is_empty() {
            band_split(words)
        } else {
            c.shot.lines().into_iter().take(6).collect()
        };
        let bands = ranges.len().max(1);
        let band_h = c.h / bands as f32;
        // Each band a colour of the palette, never the stage's and never its neighbour's.
        let cycle = [c.accent(), c.pal.cool, c.pal.pop, c.pal.paper, c.pal.hot];
        let mut colors: Vec<[f32; 3]> = Vec::with_capacity(bands);
        let mut next = c.shot.seed as usize;
        for _ in 0..bands {
            let prev = colors.last().copied();
            let mut pick = None;
            for _ in 0..cycle.len() {
                let color = cycle[next % cycle.len()];
                next += 1;
                if distance(color, c.stage) < 0.2 || prev.is_some_and(|p| distance(p, color) < 0.15) {
                    continue;
                }
                pick = Some(color);
                break;
            }
            let spare = if prev.is_some_and(|p| distance(p, c.pal.paper) < 0.15) { c.pal.ink } else { c.pal.paper };
            colors.push(pick.unwrap_or(spare));
        }
        // The pictogram sits in the empty end of the band holding the word it belongs to.
        let icon_band = words
            .iter()
            .position(|w| w.icon)
            .and_then(|i| ranges.iter().position(|r| r.contains(&i)))
            .unwrap_or(0);
        for (b, range) in ranges.iter().enumerate() {
            let (from, to) = (range.start, range.end);
            if from >= to {
                continue;
            }
            if b == icon_band {
                let side = if (b + c.shot.seed as usize).is_multiple_of(2) { -1.0 } else { 1.0 };
                let x = if side < 0.0 { c.w * 0.88 } else { c.w * 0.12 };
                self.spot = Some(([x, band_h * (b as f32 + 0.5)], (band_h * 0.62).min(c.u * 0.15)));
            }
            let age = c.age(&words[from]);
            if age < -0.06 {
                continue;
            }
            let side = if (b + c.shot.seed as usize).is_multiple_of(2) { -1.0 } else { 1.0 };
            let r = ease_out_expo(clamp01((age + 0.06) / 0.3));
            let slide = (1.0 - r) * c.w * side * c.motion.min(1.0);
            let fade = if c.motion > 0.0 { 1.0 } else { r };
            let color = colors[b];
            let y = band_h * (b as f32 + 0.5);
            let nudge = c.bar * c.u * 0.004 * side * c.motion;
            self.box_at([c.w * 0.5 + slide + nudge, y], [c.w * 1.3, band_h + 1.0], 0.0, with_alpha(color, fade), 0.0);
            let shapes: Vec<Option<Arc<Shape>>> = (from..to).map(|i| self.word_shape(text, face, &words[i])).collect();
            let width: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
                + m.space * shapes.len().saturating_sub(1) as f32;
            if width <= 0.0 {
                continue;
            }
            let s = (band_h * 0.56 / m.cap).min(c.w * 0.88 / width);
            let ink = legible(readable(contrast(color, c.pal.bg, c.pal.paper), color, &c.pal), color, 4.5);
            self.ground = Some(color);
            let mut pen = if side < 0.0 { c.w * 0.06 } else { c.w * 0.94 - width * s };
            pen += slide + nudge;
            for (k, shape) in shapes.iter().enumerate() {
                let Some(shape) = shape else { continue };
                let i = from + k;
                let word = &words[i];
                if c.sung(word) {
                    let wr = clamp01((c.age(word) + 0.03) / 0.12);
                    let xf = Xf::new([pen, y + m.cap * s * 0.5], s, 0.0, -0.1);
                    self.word(c, word, shape, [shape.ink[0], m.baseline], &xf, Ink::new(ink, wr * fade));
                }
                pen += (shape.width() + m.space) * s;
            }
            self.ground = None;
        }
    }

    /// Words thrown across the screen in reading order, each its own size, angle and face.
    pub(super) fn scatter(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let faces = c.film.faces;
        let cycle = [faces.display, faces.label, faces.serif, faces.script];
        let base = c.shot.face;
        let mut m = self.metrics(text, base);
        m.space *= 1.6;
        // Each word gets a slot as wide as it is in the base face, bigger for the words that
        // matter and a little off for the rest; it is then drawn in its own face to fill it.
        let mut slots: Vec<Option<f32>> = Vec::with_capacity(n);
        let mut shapes: Vec<Option<(Arc<Shape>, Face)>> = Vec::with_capacity(n);
        for (i, word) in words.iter().enumerate() {
            let face = if word.emphasis {
                faces.display
            } else {
                cycle[(i + c.shot.seed as usize) % cycle.len()]
            };
            let shape = self.word_shape(text, face, word);
            let size = if word.emphasis { 1.35 } else { 0.8 + 0.3 * c.rand(i as u32 + 40) };
            let base_w = self.word_shape(text, base, word).map(|s| s.width());
            slots.push(base_w.map(|w| w * size * c.word_scale(word)));
            shapes.push(shape.map(|s| (s, face)));
        }
        let Some((flow, s)) = fit_widths(&slots, m, c.w * 0.76, c.h * 0.58, 3, c.h * 0.16, Align::Center) else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.5];
        for &(i, p) in &flow.words {
            let (Some((shape, face)), Some(slot)) = (shapes[i].clone(), slots[i]) else { continue };
            let fm = self.metrics(text, face);
            let word = &words[i];
            let Some((alpha, lift, grow)) = c.reveal(word, Reveal::Pop) else { continue };
            // As wide as its slot, but no taller than the biggest words around it.
            let ws = (slot * s / shape.width().max(1.0)).min(m.cap * s * 1.7 / fm.cap);
            let jig = c.jitter(i as u32 + 60) * m.cap * s * 0.16;
            let mid = [
                center[0] + p[0] * s + slot * s * 0.5,
                center[1] + p[1] * s - m.cap * s * 0.5 + jig,
            ];
            let rot = c.jitter(i as u32 + 70) * 0.12 * c.motion.min(1.0);
            let color = if i % 3 == 1 && !word.emphasis { mix(c.text(), c.accent(), 0.5) } else { c.word_color(word) };
            let xf = Xf::new([mid[0], mid[1] - lift], ws * grow, rot, 0.0);
            self.word(c, word, &shape, shape.center(), &xf, Ink::new(color, alpha));
        }
    }

    /// The line set around a ring like a badge, turning slowly, the pictogram in the middle.
    pub(super) fn arc(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let total: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
            + m.space * 1.4 * n.saturating_sub(1) as f32;
        if total <= 0.0 {
            return;
        }
        let center = [c.w * 0.5, c.h * 0.5];
        let radius = c.u * 0.3;
        let s = (radius * TAU * 0.86 / total).min(c.u * 0.1 / m.cap);
        let span = total * s / radius;
        let turn = -span * 0.5 + c.t * 0.12 * c.motion + c.rand(9) * 0.3;
        let accent = c.accent();
        let beat = 1.0 + c.pulse * 0.02 * c.motion;
        self.ring(center, radius * 1.3 * beat, (c.u * 0.004).max(1.5), with_alpha(accent, 0.8));
        self.ring(center, radius * 0.72 * beat, (c.u * 0.003).max(1.0), with_alpha(accent, 0.6));
        if c.shot.icon.is_none() {
            self.star(center, radius * 0.5 * beat, 12.0, 0.6, c.t * 0.2 * c.motion, with_alpha(accent, 0.9), None);
        }
        let mut pen = 0.0;
        for (i, shape) in shapes.iter().enumerate() {
            let Some(shape) = shape else { continue };
            let word = &words[i];
            let Some((alpha, _, _)) = c.reveal(word, Reveal::Fade) else {
                pen += (shape.width() + m.space * 1.4) * s;
                continue;
            };
            let tint = c.word_color(word);
            for g in &shape.glyphs {
                let x = pen + (g.center[0] - shape.ink[0]) * s;
                let a = turn + x / radius;
                let lift = (m.baseline - m.cap * 0.5 - g.center[1]) * s;
                let r = radius + lift;
                let at = [center[0] + a.sin() * r, center[1] - a.cos() * r];
                self.put_glyph(g, at, [s, s], a, 0.0, Ink::new(tint, alpha));
            }
            pen += (shape.width() + m.space * 1.4) * s;
        }
        self.spot = Some((center, radius * 0.75));
    }

    /// The line over and over in rows that slide past each other; the middle row is the one to
    /// read.
    pub(super) fn tile(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let rows = 7usize;
        let row_h = c.h / rows as f32;
        let s = row_h * 0.58 / m.cap;
        let accent = c.accent();
        let speed = c.w * 0.05 * (0.5 + c.energy) * c.motion.max(0.15);
        let gap = m.space * 3.0 * s;
        let mid = rows / 2;
        let widths: Vec<f32> = shapes.iter().map(|s| s.as_ref().map_or(0.0, |s| s.width())).collect();
        let line_ref: f32 = widths.iter().sum::<f32>() + m.space * words.len().saturating_sub(1) as f32;
        let line_w = line_ref * s;
        if line_w <= 0.0 {
            return;
        }
        // The repeats: rows of the sung words sliding past, every other one outlined.
        let faint = mix(c.stage, c.text(), 0.32);
        for r in 0..rows {
            if r == mid {
                continue;
            }
            let y = row_h * (r as f32 + 0.5) + m.cap * s * 0.5;
            let dir = if r % 2 == 0 { 1.0 } else { -1.0 };
            let period = line_w + gap;
            let shift = (c.t * speed * dir + r as f32 * period * 0.37).rem_euclid(period);
            let mut start = shift - period;
            for _ in 0..repeats(c.w, period) {
                let mut pen = start;
                for (i, shape) in shapes.iter().enumerate() {
                    let Some(shape) = shape else { continue };
                    if c.sung(&words[i]) && pen + widths[i] * s > 0.0 && pen < c.w {
                        let xf = Xf::new([pen, y], s, 0.0, 0.0);
                        let anchor = [shape.ink[0], m.baseline];
                        let ink = if r % 2 == 1 {
                            Ink::new(accent, 0.5).outline((s * 3.0).max(1.0))
                        } else {
                            Ink::new(faint, 1.0)
                        };
                        self.put(shape, anchor, &xf, ink);
                    }
                    pen += (widths[i] + m.space) * s;
                }
                start += period;
            }
        }
        // The line itself holds still on a band across the middle, whole and bigger.
        let big = (c.w * 0.88 / line_ref).min(row_h * 1.05 / m.cap);
        let band_h = m.cap * big * 2.1;
        let cy = row_h * (mid as f32 + 0.5);
        let open = ease_out_cubic(c.local / 0.25);
        self.rect([0.0, cy - band_h * 0.5, c.w, band_h], with_alpha(c.stage, 0.94 * open));
        let rule = (c.u * 0.006).max(2.0);
        let reach = c.w * open;
        self.rect([0.0, cy - band_h * 0.5, reach, rule], with_alpha(accent, 1.0));
        self.rect([c.w - reach, cy + band_h * 0.5 - rule, reach, rule], with_alpha(accent, 1.0));
        let mut pen = c.w * 0.5 - line_ref * big * 0.5;
        let y = cy + m.cap * big * 0.5;
        for (i, shape) in shapes.iter().enumerate() {
            let Some(shape) = shape else { continue };
            let word = &words[i];
            let color = if word.emphasis { accent } else { c.text() };
            self.lay(c, i, shape, m, [pen, y], big, Ink::new(color, 1.0), Reveal::Ghost(0.2), 0.0, 0.0);
            pen += (widths[i] + m.space) * big;
        }
        self.spot = Some(([c.w * 0.5, cy - band_h * 0.5 - c.u * 0.08], c.u * 0.11));
    }

    /// Typed out letter by letter, on paper or a terminal, with a cursor.
    pub(super) fn typewriter(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let light = luma(c.stage) > 0.55;
        let paper = matches!(c.look, Look::Film | Look::Zine | Look::Editorial) || light;
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.72, c.h * 0.5], 4, c.h * 0.085, Align::Left) else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.5];
        let (sheet, ink) = if paper {
            (c.pal.paper, readable([0.08, 0.08, 0.09], c.pal.paper, &c.pal))
        } else {
            (mix(c.stage, [0.0; 3], 0.4), readable(c.pal.ink, c.stage, &c.pal))
        };
        let size = [b.flow.width * b.s + c.u * 0.12, b.flow.height * b.s + c.u * 0.12];
        let tilt = if paper { c.jitter(3) * 0.02 } else { 0.0 };
        self.box_at([center[0] + c.u * 0.01, center[1] + c.u * 0.014], size, tilt, [0.0, 0.0, 0.0, 0.35], c.u * 0.004);
        self.box_at(center, size, tilt, with_alpha(sheet, 0.96), c.u * 0.004);
        let mut cursor = None;
        let mut marked = false;
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &words[i];
            let age = c.age(word) + 0.02;
            if age < 0.0 {
                continue;
            }
            let count = shape.glyphs.len();
            let typing = word.hold.clamp(0.1, 0.4);
            let shown = ((age / typing) * count as f32).ceil().clamp(1.0, count as f32) as usize;
            // The key word is marked: a highlighter stroke on paper, inverse video on a terminal.
            let mut color = if word.tint.is_some() { c.word_color(word) } else { ink };
            marked = word.emphasis;
            if word.emphasis {
                let width = shape.width() * b.s * (shown as f32 / count as f32);
                let h = b.m.cap * b.s;
                let size = [width + h * 0.2, h * 1.2];
                let at = [at[0] + width * 0.5, at[1] - h * 0.45];
                if paper {
                    let full = shown == count;
                    self.blend(Blend::Multiply);
                    self.box_at(at, size, -0.01, with_alpha(c.pal.pop, if full { 0.7 } else { 0.5 }), h * 0.1);
                    self.blend(Blend::Normal);
                } else {
                    let block = c.accent();
                    self.box_at(at, size, 0.0, with_alpha(block, 0.95), 0.0);
                    color = legible(sheet, block, 4.5);
                }
            }
            let xf = Xf::new(at, b.s, 0.0, 0.0);
            let anchor = [shape.ink[0], b.m.baseline];
            for g in shape.glyphs.iter().take(shown) {
                // Each key strikes a little off true.
                let jig = (g.center[0] * 13.7).sin() * REF * 0.012;
                let p = xf.map([g.center[0] - anchor[0], g.center[1] - anchor[1] + jig]);
                self.put_glyph(g, p, [b.s, b.s], 0.0, 0.0, Ink::new(color, 0.95));
            }
            let last = &shape.glyphs[shown - 1];
            let edge = xf.map([last.center[0] + last.size[0] * 0.3 - anchor[0], -b.m.cap * 0.5]);
            cursor = Some([edge[0] + b.s * REF * 0.06, at[1] - b.m.cap * b.s * 0.5]);
        }
        let blink = (c.t * 2.0).fract() < 0.55;
        if let Some(at) = cursor {
            if blink {
                let h = b.m.cap * b.s * 1.1;
                let caret = if paper || marked { ink } else { c.accent() };
                self.box_at(at, [h * 0.45, h], 0.0, with_alpha(caret, 0.9), 0.0);
            }
        }
        self.spot = Some(([center[0] + size[0] * 0.5, center[1] - size[1] * 0.5], c.u * 0.12));
    }

    /// The line as huge tickers running across the screen, the other way on each row.
    pub(super) fn marquee(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let s = c.h * 0.19 / m.cap;
        let widths: Vec<f32> = shapes.iter().map(|s| s.as_ref().map_or(0.0, |s| s.width())).collect();
        let line_ref: f32 = widths.iter().sum::<f32>() + m.space * words.len().saturating_sub(1) as f32;
        let line_w = (line_ref + m.space * 3.0) * s;
        if line_ref <= 0.0 {
            return;
        }
        let accent = c.accent();
        let speed = c.w * 0.12 * (0.6 + c.energy) * c.motion.max(0.15);
        // Above and below, the sung words in huge outline, running opposite ways.
        for r in [0usize, 2] {
            let y = c.h * (0.22 + 0.3 * r as f32) + m.cap * s * 0.5;
            let dir = if r == 0 { -1.0 } else { 1.0 };
            let shift = (c.local * speed * dir + r as f32 * line_w * 0.4).rem_euclid(line_w);
            let mut start = shift - line_w;
            for _ in 0..repeats(c.w, line_w) {
                let mut pen = start;
                for (i, shape) in shapes.iter().enumerate() {
                    let Some(shape) = shape else { continue };
                    if c.sung(&words[i]) && pen + widths[i] * s > 0.0 && pen < c.w {
                        let xf = Xf::new([pen, y], s, 0.0, -0.06);
                        let ink = Ink::new(c.text(), 0.9).outline((s * 3.0).max(1.2));
                        self.put(shape, [shape.ink[0], m.baseline], &xf, ink);
                    }
                    pen += (widths[i] + m.space) * s;
                }
                start += line_w;
            }
        }
        // Across the middle, a band with the whole line on it: it runs in from the side and
        // drifts, but never leaves the screen.
        let big = (c.w * 0.86 / line_ref).min(c.h * 0.17 / m.cap);
        let y = c.h * 0.52 + m.cap * big * 0.5;
        let band_h = m.cap * big * 1.6;
        let motion = c.motion.min(1.0);
        let arrive = 1.0 - ease_out_expo(c.local / 0.45);
        let drift = (c.local * 0.6).sin() * c.w * 0.015 * motion;
        let slide = arrive * c.w * motion + drift;
        self.rect([-c.w * 0.1 + slide, c.h * 0.52 - band_h * 0.5, c.w * 1.2, band_h], with_alpha(accent, 0.95));
        let ink = legible(readable(c.pal.bg, accent, &c.pal), accent, 4.5);
        self.ground = Some(accent);
        let mut pen = c.w * 0.5 - line_ref * big * 0.5 + slide;
        for (i, shape) in shapes.iter().enumerate() {
            let Some(shape) = shape else { continue };
            self.lay(c, i, shape, m, [pen, y], big, Ink::new(ink, 1.0), Reveal::Ghost(0.22), 0.0, -0.06);
            pen += (widths[i] + m.space) * big;
        }
        self.ground = None;
        self.spot = Some(([c.w * 0.88, c.h * 0.52 - band_h * 0.5 - c.u * 0.07], c.u * 0.1));
    }

    /// The screen cut in two on a slant: the words change colour where they cross.
    pub(super) fn split(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let center = [c.w * 0.5, c.h * 0.5];
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.84, c.h * 0.62], 3, c.h * 0.2, Align::Center) else {
            return;
        };
        let invert = matches!(c.look, Look::Swiss | Look::Poster | Look::Street | Look::Zine | Look::Chrome);
        let color = if invert { c.text() } else { [1.0; 3] };
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &c.shot.words[i];
            let tint = if invert { c.word_color(word) } else { color };
            self.lay(c, i, &shape, b.m, at, b.s, Ink::new(tint, 1.0), Reveal::Slam, 0.0, -0.05);
        }
        // On a backdrop that is already cut in two, the backdrop's cut is the one.
        if c.back == Back::Split {
            return;
        }
        // The cut moves across over the shot and nudges on the bar.
        let angle = 0.35 + c.jitter(5) * 0.2;
        let travel = ease_in_out_cubic(clamp01(c.local / c.len.min(4.0)));
        let x = c.w * (0.62 - 0.24 * travel) + c.bar * c.u * 0.01 * c.motion;
        let size = [c.w * 1.2, c.h * 3.0];
        let half = size[0] * 0.5;
        let at = [x + half * angle.cos(), c.h * 0.5 + half * angle.sin()];
        if invert {
            self.blend(Blend::Invert);
            self.box_at(at, size, angle, [1.0, 1.0, 1.0, 1.0], 0.0);
        } else {
            self.blend(Blend::Multiply);
            self.box_at(at, size, angle, with_alpha(c.accent(), 1.0), 0.0);
        }
        self.blend(Blend::Normal);
    }

    /// A gig poster: the picture big, the line as the headline, the credits small.
    pub(super) fn poster(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let pal = c.pal;
        let wide = c.w > c.h * 1.2;
        let side = c.rand(6) > 0.5;
        let (pic_center, pic_size, text_center, text_size) = if wide {
            let pw = c.w * 0.42;
            let px = if side { c.w * 0.27 } else { c.w * 0.73 };
            let tx = if side { c.w * 0.72 } else { c.w * 0.3 };
            ([px, c.h * 0.5], [pw, c.h * 0.78], [tx, c.h * 0.5], [c.w * 0.42, c.h * 0.62])
        } else {
            ([c.w * 0.5, c.h * 0.32], [c.w * 0.8, c.h * 0.44], [c.w * 0.5, c.h * 0.74], [c.w * 0.84, c.h * 0.3])
        };
        let age = c.local;
        let r = ease_out_cubic(clamp01(age / 0.5));
        let lift = (1.0 - r) * c.u * 0.04 * c.motion;
        let frame = with_alpha(readable(pal.paper, c.stage, &pal), 1.0);
        self.box_at([pic_center[0] + c.u * 0.012, pic_center[1] + c.u * 0.016 + lift], pic_size, 0.0, [0.0, 0.0, 0.0, 0.35], 0.0);
        self.box_at([pic_center[0], pic_center[1] + lift], [pic_size[0] + c.u * 0.02, pic_size[1] + c.u * 0.02], 0.0, frame, 0.0);
        let mut treat = draw::Treat::plain(1.0).duo(pal.deep, pal.hot, 0.65);
        if matches!(c.look, Look::Zine | Look::Street) {
            treat.halftone = Some(((c.u / 90.0).max(4.0), 0.7));
        }
        let zoom = 1.05 + 0.08 * clamp01(c.local / c.len);
        self.picture(c, c.shot.picture, [pic_center[0], pic_center[1] + lift], pic_size, 0.0, zoom, [c.jitter(7), c.jitter(8)], treat);
        let face = c.shot.face;
        if let Some(b) = self.block(text, c, face, 0..n, text_size, 4, c.h * 0.13, if wide { Align::Left } else { Align::Center }) {
            for k in 0..b.flow.words.len() {
                let Some((at, i)) = b.at(k, text_center) else { continue };
                let Some(shape) = b.shapes[i - b.first].clone() else { continue };
                let word = &c.shot.words[i];
                self.lay(c, i, &shape, b.m, at, b.s, Ink::new(c.word_color(word), 1.0), Reveal::Ghost(0.18), 0.0, 0.0);
            }
            // Credits under a rule.
            let below = text_center[1] + b.flow.height * b.s * 0.5 + c.u * 0.05;
            let left = text_center[0] - b.flow.width * b.s * 0.5;
            let rule_w = if wide { b.flow.width * b.s } else { c.w * 0.5 };
            let rule_x = if wide { left } else { c.w * 0.25 };
            self.rect([rule_x, below, rule_w, (c.u * 0.003).max(1.0)], with_alpha(c.accent(), 0.9));
            let credit = format!("{} · {}", c.film.title, c.film.artist);
            self.small_text(text, c.film.faces.label, &credit, [if wide { left } else { c.w * 0.5 }, below + c.u * 0.045], c.u * 0.022, if wide { Align::Left } else { Align::Center }, with_alpha(c.text(), 0.7));
        }
        self.spot = Some(([pic_center[0] + pic_size[0] * 0.42, pic_center[1] - pic_size[1] * 0.42], c.u * 0.13));
    }

    /// A line of small type in `face`, its capitals `cap` pixels tall, its baseline at `at`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn small_text(
        &mut self,
        text: &mut TextEngine,
        face: Face,
        line: &str,
        at: [f32; 2],
        cap: f32,
        align: Align,
        color: [f32; 4],
    ) -> f32 {
        let m = self.metrics(text, face);
        let s = cap / m.cap;
        let shapes: Vec<Option<Arc<Shape>>> = line.split_whitespace().map(|w| self.shape(text, face, w)).collect();
        let width: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
            + m.space * shapes.len().saturating_sub(1) as f32;
        let mut pen = match align {
            Align::Left => at[0],
            Align::Center => at[0] - width * s * 0.5,
        };
        let ink = Ink::new([color[0], color[1], color[2]], color[3]);
        for shape in shapes.iter().flatten() {
            self.put(shape, [shape.ink[0], m.baseline], &Xf::new([pen, at[1]], s, 0.0, 0.0), ink);
            pen += (shape.width() + m.space) * s;
        }
        width * s
    }

    /// A Swiss grid: each word in its own row, stepping across the columns, numbered.
    pub(super) fn grid(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        // A row for each sung line when the shot holds several, else the words shared out.
        let ranges: Vec<Range<usize>> = if c.shot.breaks.is_empty() {
            let rows = n.min(6);
            let per = n.div_ceil(rows);
            (0..rows).map(|r| r * per..((r + 1) * per).min(n)).collect()
        } else {
            c.shot.lines().into_iter().take(6).collect()
        };
        let rows = ranges.len().max(1);
        let top = c.h * 0.14;
        let row_h = c.h * 0.72 / rows as f32;
        let cols = 12.0;
        let col = c.w * 0.84 / cols;
        let left = c.w * 0.08;
        let line = with_alpha(readable(c.pal.ink, c.stage, &c.pal), 0.12);
        for k in 0..=cols as usize {
            self.rect([left + col * k as f32, top - c.h * 0.04, 1.0, c.h * 0.8], line);
        }
        let accent = c.accent();
        for (r, range) in ranges.iter().cloned().enumerate() {
            if range.is_empty() {
                continue;
            }
            let shapes: Vec<Option<Arc<Shape>>> = range.clone().map(|i| self.word_shape(text, face, &words[i])).collect();
            let width: f32 = shapes.iter().flatten().map(|s| s.width()).sum::<f32>()
                + m.space * shapes.len().saturating_sub(1) as f32;
            if width <= 0.0 {
                continue;
            }
            let step = ((r * 5 + c.shot.seed as usize % 3) % 7) as f32;
            let x0 = left + col * step;
            let room = (left + col * cols - x0).max(col * 4.0);
            let s = (row_h * 0.62 / m.cap).min(room / width);
            let y = top + row_h * (r as f32 + 1.0) - row_h * 0.22;
            let first = &words[range.start];
            if c.sung(first) {
                let number = format!("{:02}", r + 1);
                self.small_text(text, c.film.faces.mono, &number, [x0, y - m.cap * s - c.u * 0.012], c.u * 0.016, Align::Left, with_alpha(accent, 1.0));
            }
            let mut pen = x0;
            for (k, shape) in shapes.iter().enumerate() {
                let Some(shape) = shape else { continue };
                let i = range.start + k;
                let word = &words[i];
                if word.emphasis && c.sung(word) {
                    let grow = ease_out_cubic(clamp01((c.age(word) + 0.03) / 0.3));
                    self.rect([pen, y + c.u * 0.012, shape.width() * s * grow, (c.u * 0.008).max(2.0)], with_alpha(accent, 1.0));
                }
                self.lay(c, i, shape, m, [pen, y], s, Ink::new(c.word_color(word), 1.0), Reveal::Snap, 0.0, 0.0);
                pen += (shape.width() + m.space) * s;
            }
        }
        self.spot = Some(([c.w * 0.86, c.h * 0.12], c.u * 0.1));
    }

    /// Messages on a phone: each part of the line its own bubble, after a moment of typing.
    pub(super) fn bubbles(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        // Break the line at commas, or every few words.
        let mut parts: Vec<Range<usize>> = Vec::new();
        let mut start = 0;
        for (i, word) in words.iter().enumerate() {
            let end_here = word.text.ends_with([',', '?', '!', '.']) || i + 1 - start >= 5;
            if end_here || i + 1 == n {
                parts.push(start..i + 1);
                start = i + 1;
            }
        }
        let s = c.u * 0.045 / m.cap;
        let pad = [m.cap * s * 0.9, m.cap * s * 0.75];
        let max_w = c.w * 0.56;
        let mut laid: Vec<(Range<usize>, Flow, bool)> = Vec::new();
        for (k, part) in parts.iter().enumerate() {
            let shapes = self.shapes(text, face, &words[part.clone()]);
            let flow = flow(&shapes, m, max_w / s, Align::Left);
            laid.push((part.clone(), flow, (k + c.shot.seed as usize) % 2 == 1));
        }
        let bottom = c.h * 0.84;
        let gap = c.u * 0.025;
        let mut y = bottom;
        let mine = c.accent();
        let theirs = mix(c.stage, readable(c.pal.paper, c.stage, &c.pal), 0.22);
        for (range, flow, right) in laid.iter().rev() {
            let first = &words[range.start];
            let lead = c.t - (first.at - 0.45);
            if lead < 0.0 {
                continue;
            }
            let box_w = flow.width * s + pad[0] * 2.0;
            let box_h = flow.height * s + pad[1] * 2.0;
            let x = if *right { c.w * 0.9 - box_w } else { c.w * 0.1 };
            let fill = if *right { mine } else { theirs };
            let ink = readable(c.pal.paper, fill, &c.pal);
            if c.t < first.at - 0.03 {
                // Typing: three dots.
                let h = c.u * 0.06;
                let w = h * 2.0;
                let at = [if *right { c.w * 0.9 - w * 0.5 } else { c.w * 0.1 + w * 0.5 }, y - h * 0.5];
                self.box_at(at, [w, h], 0.0, with_alpha(fill, 1.0), h * 0.5);
                for d in 0..3 {
                    let pulse = 0.5 + 0.5 * (c.t * 8.0 - d as f32 * 0.9).sin();
                    self.ring([at[0] + (d as f32 - 1.0) * h * 0.45, at[1]], h * 0.1, 0.0, with_alpha(ink, 0.4 + 0.5 * pulse));
                }
                y -= h + gap;
                continue;
            }
            let pop = ease_out_back(clamp01((c.t - first.at + 0.03) / 0.25));
            let center = [x + box_w * 0.5, y - box_h * 0.5];
            let size = [box_w * pop, box_h * pop];
            self.box_at(center, size, 0.0, with_alpha(fill, 1.0), (m.cap * s * 1.1).min(box_h * 0.5));
            let tail = [if *right { x + box_w - c.u * 0.01 } else { x + c.u * 0.01 }, y - c.u * 0.008];
            self.box_at(tail, [c.u * 0.03 * pop, c.u * 0.03 * pop], 0.785, with_alpha(fill, 1.0), c.u * 0.004);
            let origin = [x + pad[0], y - box_h + pad[1]];
            for &(k, p) in &flow.words {
                let i = range.start + k;
                let Some(shape) = self.word_shape(text, face, &words[i]) else { continue };
                let at = [origin[0] + (p[0] + flow.width * 0.5) * s, origin[1] + (p[1] + flow.height * 0.5) * s];
                let word = &words[i];
                let color = if word.tint.is_some() { c.word_color(word) } else { ink };
                self.lay(c, i, &shape, m, at, s, Ink::new(color, pop.min(1.0)), Reveal::Ghost(0.0), 0.0, 0.0);
            }
            y -= box_h + gap;
        }
        // The contact at the top.
        self.small_text(text, c.film.faces.label, &c.film.artist, [c.w * 0.5, c.h * 0.1], c.u * 0.022, Align::Center, with_alpha(c.text(), 0.6));
        self.spot = Some(([c.w * 0.82, c.h * 0.2], c.u * 0.12));
    }

    /// Huge letters cut out of the picture.
    pub(super) fn cutout(&mut self, text: &mut TextEngine, c: &Ctx) {
        let n = c.shot.words.len();
        if n == 0 {
            return;
        }
        let face = c.shot.face;
        let center = [c.w * 0.5, c.h * 0.5];
        self.rect([-c.w * 0.1, -c.h * 0.1, c.w * 1.2, c.h * 1.2], with_alpha(c.stage, 0.9));
        let Some(b) = self.block(text, c, face, 0..n, [c.w * 0.9, c.h * 0.74], 3, c.h * 0.36, Align::Center) else {
            return;
        };
        let zoom = 1.1 + 0.1 * clamp01(c.local / c.len);
        let fill = self.screen_fill(c, c.shot.picture, zoom, [c.jitter(11), c.jitter(12)], 0.0);
        let edge = c.accent();
        for k in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(k, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let ink = Ink::new(c.text(), 1.0).fill(fill);
            self.lay(c, i, &shape, b.m, at, b.s, ink, Reveal::Slam, 0.0, 0.0);
            let outline = Ink::new(edge, 0.9).outline((b.s * 4.0).max(1.5));
            self.lay(c, i, &shape, b.m, at, b.s, outline, Reveal::Slam, 0.0, 0.0);
        }
    }

    /// A ransom note: every word cut from somewhere else.
    pub(super) fn ransom(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let n = words.len();
        if n == 0 {
            return;
        }
        let faces = c.film.faces.all();
        let base = c.shot.face;
        let mut m = self.metrics(text, base);
        m.space *= 1.8;
        let shapes = self.shapes(text, base, words);
        let Some((flow, s)) = fit(&shapes, m, c.w * 0.8, c.h * 0.6, 3, c.h * 0.12, Align::Center) else {
            return;
        };
        let center = [c.w * 0.5, c.h * 0.5];
        let scraps = [c.pal.paper, c.pal.pop, c.pal.hot, c.pal.cool, [0.08, 0.08, 0.09], [0.96, 0.94, 0.88]];
        for &(i, p) in &flow.words {
            let Some(base_shape) = shapes[i].as_ref() else { continue };
            let face = faces[(i * 7 + c.shot.seed as usize) % faces.len()];
            let Some(shape) = self.word_shape(text, face, &words[i]) else { continue };
            let fm = self.metrics(text, face);
            let word = &words[i];
            let Some((alpha, _, grow)) = c.reveal(word, Reveal::Pop) else { continue };
            let ws = (base_shape.width() * s / shape.width().max(1.0)).min(m.cap * s * 1.4 / fm.cap)
                * (0.9 + 0.25 * c.rand(i as u32 + 80));
            let mid = [
                center[0] + p[0] * s + base_shape.width() * s * 0.5,
                center[1] + p[1] * s - m.cap * s * 0.5 + c.jitter(i as u32 + 81) * m.cap * s * 0.15,
            ];
            let rot = c.jitter(i as u32 + 82) * 0.1 * c.motion.min(1.0);
            let scrap = scraps[(i * 5 + c.shot.seed as usize) % scraps.len()];
            let size = [
                shape.width() * ws * grow + m.cap * s * 0.5,
                shape.height() * ws * grow + m.cap * s * 0.42,
            ];
            self.box_at([mid[0] + c.u * 0.005, mid[1] + c.u * 0.007], size, rot, [0.0, 0.0, 0.0, 0.3 * alpha], 0.0);
            self.torn(mid, size, rot, with_alpha(scrap, alpha), c.u * 0.003, c.shot.seed + i as u32);
            let ink = legible(readable(if word.emphasis { c.pal.hot } else { [0.06; 3] }, scrap, &c.pal), scrap, 4.5);
            let xf = Xf::new(mid, ws * grow, rot, 0.0);
            self.ground = Some(scrap);
            self.word(c, word, &shape, shape.center(), &xf, Ink::new(ink, alpha));
            self.ground = None;
        }
    }
}

/// Small words that hold a line together: the stack sets them small.
/// A line shared out over a few bands: about two words a band, the bands as even as can be,
/// and no band ending on, or made only of, little words like "the" and "in".
fn band_split(words: &[Word]) -> Vec<Range<usize>> {
    let n = words.len();
    let bands = ((n as f32 / 2.3).round() as usize).clamp(1, 4).min(n);
    let weight: Vec<f32> = words.iter().map(|w| w.text.chars().count().max(1) as f32 + 1.0).collect();
    let little: Vec<bool> = words.iter().map(|w| lexicon_stop(&w.text) && !w.emphasis).collect();
    let cost = |cuts: &[usize]| -> f32 {
        let mut bounds = vec![0];
        bounds.extend_from_slice(cuts);
        bounds.push(n);
        let sizes: Vec<f32> = bounds.windows(2).map(|b| weight[b[0]..b[1]].iter().sum()).collect();
        let widest = sizes.iter().cloned().fold(0.0, f32::max);
        let mut penalty = 0.0;
        for b in bounds.windows(2) {
            if b[1] < n && little[b[1] - 1] {
                penalty += 6.0;
            }
            if little[b[0]..b[1]].iter().all(|&l| l) {
                penalty += 12.0;
            }
        }
        widest + penalty
    };
    // Every way to cut the line into that many bands; lines are short.
    let mut best: (Vec<usize>, f32) = (Vec::new(), f32::MAX);
    let mut cuts = Vec::with_capacity(bands.saturating_sub(1));
    fn walk(from: usize, left: usize, n: usize, cuts: &mut Vec<usize>, best: &mut (Vec<usize>, f32), cost: &dyn Fn(&[usize]) -> f32) {
        if left == 0 {
            let c = cost(cuts);
            if c < best.1 {
                *best = (cuts.clone(), c);
            }
            return;
        }
        for at in from..=n - left {
            cuts.push(at);
            walk(at + 1, left - 1, n, cuts, best, cost);
            cuts.pop();
        }
    }
    if n > 16 {
        let per = n.div_ceil(bands);
        return (0..bands).map(|b| b * per..((b + 1) * per).min(n)).filter(|r| r.start < r.end).collect();
    }
    walk(1, bands - 1, n, &mut cuts, &mut best, &cost);
    let mut bounds = vec![0];
    bounds.extend(best.0);
    bounds.push(n);
    bounds.windows(2).map(|b| b[0]..b[1]).collect()
}

fn lexicon_stop(word: &str) -> bool {
    crate::kinetic::lexicon::is_stopword(word)
}

/// How many copies of something `period` wide it takes to cross `width` from one period before
/// its left edge, at most 48.
fn repeats(width: f32, period: f32) -> usize {
    if period <= 0.0 {
        return 0;
    }
    ((width / period).ceil() as usize + 2).min(48)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<Word> {
        line.split_whitespace()
            .map(|text| Word {
                text: text.into(),
                at: 0.0,
                hold: 0.3,
                emphasis: false,
                fx: Fx::None,
                tint: None,
                aside: false,
                rhyme: 0,
                icon: false,
                spelled: 0,
            })
            .collect()
    }

    fn texts(words: &[Word], bands: &[Range<usize>]) -> Vec<String> {
        bands
            .iter()
            .map(|r| words[r.clone()].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))
            .collect()
    }

    #[test]
    fn bands_share_a_line_out_without_stranding_little_words() {
        for line in [
            "I write your name in the margins",
            "Let the whole world shake",
            "Every light is pointing back to you",
            "Burn it down, burn it down (yeah)",
            "Fire",
        ] {
            let w = words(line);
            let bands = band_split(&w);
            let found = texts(&w, &bands);
            assert_eq!(bands.first().map(|r| r.start), Some(0), "{found:?}");
            assert_eq!(bands.last().map(|r| r.end), Some(w.len()), "{found:?}");
            assert!(bands.windows(2).all(|b| b[0].end == b[1].start), "{found:?}");
            assert!(bands.len() <= 4, "{found:?}");
            for band in &bands {
                let all_little = w[band.clone()].iter().all(|w| lexicon_stop(&w.text));
                assert!(!all_little || bands.len() == 1, "a band of only little words in {found:?}");
            }
        }
        let w = words("I write your name in the margins");
        assert_eq!(texts(&w, &band_split(&w)).len(), 3);
    }
}
