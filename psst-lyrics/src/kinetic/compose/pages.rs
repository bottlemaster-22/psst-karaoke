//! Layouts that hold more than a line: pages for fast verses, and the title, the breaks and the
//! end of the song.

use std::{f32::consts::FRAC_PI_2, ops::Range};

use super::*;

impl Composer {
    /// A page of fast lines: the line being sung lit, the ones before dimmed, the ones to come
    /// waiting faintly, words that rhyme in their rhyme's colour.
    pub(super) fn flow_page(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let mut m = self.metrics(text, face);
        m.space *= 1.12;
        let shapes = self.shapes(text, face, words);
        let lines = c.shot.lines();
        // The page takes one side; down the other its key word stands on end, the last word
        // that carried a line, changing as each is sung. Pages take turns at the sides.
        let keyed = words.iter().any(|w| c.stands_alone(w)) && c.w > c.h * 1.2;
        let word_right = c.shot.seed.is_multiple_of(2);
        let (width, height) = (c.w * if keyed { 0.66 } else { 0.8 }, c.h * 0.78);
        let gap = m.cap * 0.62;
        // One size for the page, as big as fits with no line taking more than three rows, each
        // line broken into rows of even length. A line alone is set bigger.
        let big = match lines.len() {
            1 => 1.45,
            2 => 1.2,
            _ => 1.0,
        };
        let mut s = (c.h * 0.095).min(c.u * 0.125) * big / m.cap;
        let mut flows: Vec<Flow> = Vec::with_capacity(lines.len());
        let mut total = 0.0;
        for _ in 0..18 {
            flows.clear();
            let mut fits = true;
            for range in &lines {
                let f = balanced(&shapes[range.clone()], m, width / s);
                fits &= f.lines.len() <= 3;
                flows.push(f);
            }
            total = (flows.iter().map(|f| f.height).sum::<f32>()
                + gap * flows.len().saturating_sub(1) as f32)
                * s;
            if fits && total <= height {
                break;
            }
            s *= 0.92;
        }
        let wide = flows.iter().map(|f| f.width).fold(0.0, f32::max) * s;
        let busy = busy(c.back);
        let current = lines
            .iter()
            .rposition(|r| r.start < words.len() && c.sung(&words[r.start]));
        let left = match (keyed, word_right) {
            (false, _) => (c.w - wide) * 0.5,
            (true, true) => c.w * 0.07 + (c.w * 0.66 - wide) * 0.25,
            (true, false) => c.w * 0.93 - wide - (c.w * 0.66 - wide) * 0.25,
        };
        let accent = c.accent();
        let plain = c.text();
        let glow = c.look == Look::Neon;
        let mut top = c.h * 0.5 - total * 0.5;
        if keyed {
            let strip = if word_right {
                [left + wide + c.u * 0.08, c.w - c.u * 0.03]
            } else {
                [c.u * 0.03, left - c.u * 0.1]
            };
            self.key_word(text, c, strip, word_right);
        }
        let card = [left - c.u * 0.06, top - c.u * 0.045, wide + c.u * 0.1, total + c.u * 0.09];
        if busy {
            self.panel(c, card);
        }
        // The pictogram stuck on the card's top corner, away from the key word.
        let corner = if keyed && word_right {
            [card[0] - c.u * 0.01, card[1] - c.u * 0.01]
        } else {
            [card[0] + card[2] + c.u * 0.01, card[1] - c.u * 0.01]
        };
        let size = c.u * 0.11;
        self.spot = Some(([corner[0], corner[1].max(size * 0.6)], size));
        let mut marks = Vec::with_capacity(lines.len());
        for (li, (range, f)) in lines.iter().zip(&flows).enumerate() {
            let block = f.height * s;
            marks.push((top, top + block));
            for &(k, p) in &f.words {
                let i = range.start + k;
                let Some(shape) = shapes[i].clone() else { continue };
                let word = &words[i];
                let at = [left + (p[0] + f.width * 0.5) * s, top + (p[1] + f.height * 0.5) * s];
                let anchor = [shape.ink[0], m.baseline];
                let skew = if word.aside { -0.14 } else { 0.0 };
                let lit = c.sung(word);
                let mut color = if lit && word.rhyme > 0 {
                    c.rhyme(word.rhyme)
                } else if lit {
                    c.word_color(word)
                } else {
                    plain
                };
                if word.aside {
                    color = mix(color, accent, 0.35);
                }
                match current {
                    Some(now) if li < now => {
                        // Sung lines fall back. Colours lighten first, so a coloured word fades
                        // only as far as the text around it.
                        let xf = Xf::new(at, s, 0.0, skew);
                        self.put(&shape, anchor, &xf, Ink::new(legible(color, c.stage, 7.0), 0.42));
                    }
                    Some(now) if li == now && lit => {
                        let mut ink = Ink::new(color, 1.0);
                        if glow {
                            ink = ink.glow(accent, 0.6, 1.0);
                        }
                        self.lay(c, i, &shape, m, at, s, ink, Reveal::Ghost(0.3), 0.0, skew);
                    }
                    Some(now) if li == now => {
                        let xf = Xf::new(at, s, 0.0, skew);
                        self.put(&shape, anchor, &xf, Ink::new(plain, 0.3));
                    }
                    _ => {
                        let xf = Xf::new(at, s, 0.0, skew);
                        self.put(&shape, anchor, &xf, Ink::new(plain, 0.16));
                    }
                }
            }
            top += block + gap * s;
        }
        // A mark beside the line being sung, sliding down from the last one.
        if let Some(now) = current {
            let (t0, t1) = marks[now];
            let (p0, p1) = if now > 0 { marks[now - 1] } else { (t0, t1) };
            let r = ease_out_cubic(c.age(&words[lines[now].start]) / 0.22);
            let y0 = p0 + (t0 - p0) * r;
            let y1 = p1 + (t1 - p1) * r;
            let pad = m.cap * s * 0.12;
            let x = left - c.u * 0.035;
            self.rect(
                [x, y0 - pad, (c.u * 0.007).max(2.0), y1 - y0 + pad * 2.0],
                with_alpha(accent, 0.95),
            );
        }
    }

    /// The last sung word that carried its line, set on end down a strip at the side of a
    /// page: it lands as it is sung and stays until the next.
    fn key_word(&mut self, text: &mut TextEngine, c: &Ctx, strip: [f32; 2], right: bool) {
        let words = &c.shot.words;
        let Some(i) = words.iter().rposition(|w| c.stands_alone(w) && c.sung(w)) else { return };
        let word = &words[i];
        let face = c.film.faces.display;
        let Some(shape) = self.word_shape(text, face, word) else { return };
        let m = self.metrics(text, face);
        let room = (strip[1] - strip[0]).max(1.0);
        let s = (c.h * 0.84 / shape.width().max(1.0)).min(room * 0.86 / m.cap).min(c.w * 0.2 / m.cap);
        let age = c.age(word);
        let land = ease_out_expo(clamp01((age + 0.03) / 0.22));
        let grow = 1.0 + (1.0 - land) * 0.25 * c.motion.min(1.0);
        let alpha = clamp01((age + 0.03) / 0.06);
        // Turned so its foot faces the page: down the right side, up the left.
        let rot = if right { FRAC_PI_2 } else { -FRAC_PI_2 };
        let center = [(strip[0] + strip[1]) * 0.5, c.h * 0.5];
        let xf = Xf::new(center, s * grow, rot, 0.0);
        let accent = c.accent();
        let ink = match c.look {
            Look::Neon | Look::Chrome => Ink::new(accent, alpha * 0.9)
                .outline((s * 3.0).max(1.5))
                .glow(accent, 0.6 * alpha, 1.2),
            Look::Gothic | Look::Dream | Look::Film => {
                Ink::new(mix(c.stage, accent, 0.55), alpha).blur((1.0 - land) * s * 8.0)
            }
            Look::Swiss | Look::Editorial | Look::Cover => Ink::new(c.text(), alpha),
            _ => Ink::new(accent, alpha),
        };
        self.word(c, word, &shape, shape.center(), &xf, ink);
    }

    /// A card behind a page of small type, so it reads over a picture or a loud pattern; cut
    /// to the look.
    fn panel(&mut self, c: &Ctx, r: [f32; 4]) {
        let center = [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5];
        let size = [r[2], r[3]];
        let open = ease_out_cubic(c.local / 0.3).clamp(0.0, 1.0);
        let close = ease_out_cubic((c.len - c.local) / 0.25).clamp(0.0, 1.0);
        let a = open.min(close);
        if a <= 0.0 {
            return;
        }
        let accent = c.accent();
        match c.look {
            Look::Zine | Look::Street | Look::Poster | Look::Retro => {
                // A slab pasted on at an angle, a block of colour under it.
                let tilt = (rand(c.shot.seed, 31) - 0.5) * 0.03;
                let off = c.u * 0.012;
                self.box_at([center[0] + off, center[1] + off], size, tilt, with_alpha(accent, a), 0.0);
                self.box_at(center, size, tilt, with_alpha(c.stage, 0.94 * a), 0.0);
            }
            Look::Neon | Look::Chrome => {
                let r = c.u * 0.018;
                self.box_at(center, size, 0.0, with_alpha(c.stage, 0.86 * a), r);
                self.blend(Blend::Screen);
                self.frame_at(center, size, 0.0, with_alpha(accent, 0.7 * a), (c.u * 0.003).max(1.5), r);
                self.blend(Blend::Normal);
            }
            Look::Swiss | Look::Editorial | Look::Cover => {
                self.box_at(center, size, 0.0, with_alpha(c.stage, 0.92 * a), 0.0);
                self.rect([r[0], r[1], (c.u * 0.008).max(2.0), r[3]], with_alpha(accent, a));
            }
            _ => {
                self.box_at(center, size, 0.0, with_alpha(c.stage, 0.8 * a), c.u * 0.024);
            }
        }
    }

    /// A wall of type: each line set right across the page, short lines huge, long ones small.
    pub(super) fn wall(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        if words.is_empty() {
            return;
        }
        let face = c.shot.face;
        let m = self.metrics(text, face);
        let shapes = self.shapes(text, face, words);
        let lines = c.shot.lines();
        let width = c.w * 0.86;
        let span = |r: &Range<usize>| -> f32 {
            let mut sum = 0.0;
            let mut n = 0usize;
            for shape in shapes[r.clone()].iter().flatten() {
                sum += shape.width();
                n += 1;
            }
            sum + m.space * n.max(1).saturating_sub(1) as f32
        };
        // Lines too long to read on one row break in two near the middle.
        let mut rows: Vec<(Range<usize>, usize)> = Vec::with_capacity(lines.len() * 2);
        for (li, r) in lines.iter().enumerate() {
            let w = span(r);
            if w <= 0.0 {
                continue;
            }
            if m.cap * width / w < c.h * 0.055 && r.len() >= 4 {
                let mut acc = 0.0;
                let mut cut = r.start + r.len() / 2;
                for i in r.clone() {
                    acc += shapes[i].as_ref().map_or(0.0, |s| s.width()) + m.space;
                    if acc >= w * 0.5 {
                        cut = (i + 1).clamp(r.start + 1, r.end - 1);
                        break;
                    }
                }
                rows.push((r.start..cut, li));
                rows.push((cut..r.end, li));
            } else {
                rows.push((r.clone(), li));
            }
        }
        if rows.is_empty() {
            return;
        }
        let lead = 0.26;
        let scales: Vec<f32> = rows
            .iter()
            .map(|(r, _)| (width / span(r).max(1.0)).min(c.h * 0.2 / m.cap))
            .collect();
        let caps: f32 = scales.iter().map(|s| m.cap * s).sum();
        let last = m.cap * scales[scales.len() - 1];
        let total = caps * (1.0 + lead) - last * lead;
        let k = (c.h * 0.82 / total).min(1.0);
        let current = lines
            .iter()
            .rposition(|r| r.start < words.len() && c.sung(&words[r.start]));
        let accent = c.accent();
        let plain = c.text();
        let skew = if c.look == Look::Street { -0.08 } else { 0.0 };
        let mut y = c.h * 0.5 - total * k * 0.5;
        for ((r, li), &scale) in rows.iter().zip(&scales) {
            let s = scale * k;
            let cap = m.cap * s;
            y += cap;
            let mut pen = c.w * 0.5 - span(r) * s * 0.5;
            let on_line = Some(*li) == current;
            // Lines already sung keep alternating colours on a poster.
            let past = if c.look == Look::Poster && li % 2 == 1 {
                readable(c.pal.pop, c.stage, &c.pal)
            } else {
                plain
            };
            for i in r.clone() {
                let Some(shape) = shapes[i].clone() else { continue };
                let word = &words[i];
                let anchor = [shape.ink[0], m.baseline];
                if !c.sung(word) {
                    let xf = Xf::new([pen, y], s, 0.0, skew);
                    self.put(&shape, anchor, &xf, Ink::new(plain, 0.14));
                } else if on_line {
                    let color = if word.tint.is_some() { c.word_color(word) } else { accent };
                    let ink = Ink::new(color, 1.0);
                    self.lay(c, i, &shape, m, [pen, y], s, ink, Reveal::Ghost(0.14), 0.0, skew);
                } else {
                    let xf = Xf::new([pen, y], s, 0.0, skew);
                    self.put(&shape, anchor, &xf, Ink::new(past, 1.0));
                }
                pen += (shape.width() + m.space) * s;
            }
            y += cap * lead;
        }
    }

    /// The song's name beside its cover, the artist and album under it.
    pub(super) fn title(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let keep = title_len(words);
        let wide = c.w > c.h * 1.15;
        let since = c.local;
        let k = c.motion.min(1.0);
        let pal = c.pal;
        let card = if wide { c.u * 0.56 } else { c.u * 0.6 };
        let card_at = if wide { [c.w * 0.31, c.h * 0.5] } else { [c.w * 0.5, c.h * 0.36] };
        let a = clamp01(since / 0.25);
        if a > 0.0 {
            let r = ease_out_back(clamp01((since - 0.05) / 0.55));
            let tilt = if matches!(c.look, Look::Swiss | Look::Editorial) {
                0.0
            } else {
                c.jitter(1) * 0.035 * k
            };
            let size = card * (0.88 + 0.12 * r);
            let at = [card_at[0], card_at[1] + (1.0 - r) * c.u * 0.04 * k];
            self.cover_card(c, at, size, tilt, a);
        }
        let face = c.shot.face;
        let (room, align) = if wide {
            let x0 = card_at[0] + card * 0.5 + c.w * 0.05;
            ([c.w * 0.93 - x0, c.h * 0.4], Align::Left)
        } else {
            ([c.w * 0.84, c.h * 0.2], Align::Center)
        };
        let Some(b) = self.block(text, c, face, 0..keep, room, 3, c.h * 0.15, align) else {
            return;
        };
        let (bw, bh) = (b.flow.width * b.s, b.flow.height * b.s);
        let artist_cap = c.u * 0.042;
        let album_cap = c.u * 0.024;
        let below = artist_cap * 2.2 + album_cap * 2.6;
        let center = if wide {
            [card_at[0] + card * 0.5 + c.w * 0.05 + bw * 0.5, c.h * 0.5 - below * 0.5]
        } else {
            [c.w * 0.5, c.h * 0.74 - below * 0.4]
        };
        let shadow = matches!(c.look, Look::Poster | Look::Street | Look::Retro | Look::Zine);
        let skew = if matches!(c.look, Look::Poster | Look::Street | Look::Retro) { -0.08 } else { 0.0 };
        for j in 0..b.flow.words.len() {
            let Some((at, i)) = b.at(j, center) else { continue };
            let Some(shape) = b.shapes[i - b.first].clone() else { continue };
            let word = &words[i];
            if shadow {
                let off = b.m.cap * b.s * 0.06;
                let ink = Ink::new(pal.deep, 0.85);
                self.lay(c, i, &shape, b.m, [at[0] + off, at[1] + off], b.s, ink, Reveal::Rise, 0.0, skew);
            }
            let mut ink = Ink::new(c.word_color(word), 1.0);
            if c.look == Look::Neon {
                ink = ink.glow(c.accent(), 0.8, 1.4);
            } else if c.look == Look::Chrome {
                ink = ink.fill(Fill::Chrome {
                    sky: pal.cool,
                    y0: at[1] - b.m.cap * b.s,
                    y1: at[1],
                });
            }
            self.lay(c, i, &shape, b.m, at, b.s, ink, Reveal::Rise, 0.0, skew);
        }
        // The artist and the album fade in after.
        let x = match align {
            Align::Left => center[0] - bw * 0.5,
            _ => center[0],
        };
        let y = center[1] + bh * 0.5 + artist_cap * 2.2;
        let r = clamp01((since - 0.7) / 0.4);
        if r > 0.0 {
            let lift = (1.0 - ease_out_cubic(r)) * artist_cap;
            let color = with_alpha(c.text(), 0.95 * r);
            let wide = self.small_text(text, c.film.faces.label, &c.film.artist, [x, y + lift], artist_cap, align, color);
            // A short rule in the accent over the name.
            let rule = (wide * 0.3).min(c.u * 0.08) * ease_out_cubic(r);
            let rx = if align == Align::Left { x } else { x - rule * 0.5 };
            let ry = y - artist_cap * 1.6 + lift;
            self.rect([rx, ry, rule, (c.u * 0.005).max(2.0)], with_alpha(c.accent(), r));
        }
        let r = clamp01((since - 0.95) / 0.4);
        if r > 0.0 && !c.film.album.is_empty() && c.film.album != c.film.title {
            let color = with_alpha(c.text(), 0.6 * r);
            self.small_text(text, c.film.faces.mono, &c.film.album, [x, y + album_cap * 2.6], album_cap, align, color);
        }
    }

    /// The cover as a print: framed and shadowed by the look.
    fn cover_card(&mut self, c: &Ctx, at: [f32; 2], size: f32, tilt: f32, alpha: f32) {
        let pal = c.pal;
        let mut treat = draw::Treat::plain(1.0);
        treat.alpha = alpha;
        let shadow = [0.0, 0.0, 0.0, 0.45 * alpha];
        match c.look {
            Look::Film | Look::Dream => {
                // A print with a white border, wider at the foot.
                let border = size * 0.05;
                let frame = [size + border * 2.0, size + border * 4.0];
                let mid = [at[0], at[1] + border];
                self.box_at([mid[0] + size * 0.02, mid[1] + size * 0.03], frame, tilt, shadow, 0.0);
                self.box_at(mid, frame, tilt, with_alpha(pal.paper, alpha), 0.0);
            }
            Look::Zine | Look::Street => {
                treat = treat.duo(pal.deep, pal.paper, 0.85);
                treat.halftone = Some(((c.u / 110.0).max(3.0), 0.8));
                self.box_at([at[0] + size * 0.03, at[1] + size * 0.035], [size, size], tilt, shadow, 0.0);
            }
            Look::Gothic => {
                treat = treat.duo([0.02, 0.0, 0.0], pal.hot, 0.7);
                self.box_at([at[0] + size * 0.02, at[1] + size * 0.03], [size, size], tilt, shadow, 0.0);
            }
            Look::Neon => {
                self.blend(Blend::Screen);
                self.blob(at, size * 0.9, with_alpha(c.accent(), 0.25 * alpha), 1.3);
                self.blend(Blend::Normal);
                let line = (c.u * 0.004).max(1.5);
                let frame = [size + line * 6.0, size + line * 6.0];
                self.frame_at(at, frame, tilt, with_alpha(c.accent(), alpha), line, 0.0);
            }
            _ => {
                self.box_at([at[0] + size * 0.03, at[1] + size * 0.035], [size, size], tilt, shadow, 0.0);
            }
        }
        let zoom = 1.0 + 0.05 * clamp01(c.local / c.len);
        self.picture(c, 0, at, [size, size], tilt, zoom, [0.0, 0.0], treat);
    }

    /// Between sung lines: a photograph of the artist when there is one, else the song's name
    /// drifting past; a ring on each bar, and dots counting in the next line.
    pub(super) fn interlude(&mut self, text: &mut TextEngine, c: &Ctx) {
        let left = (c.shot.end - c.t).max(0.0);
        let a = clamp01(c.local / 0.6) * clamp01(left / 0.4);
        if a <= 0.0 {
            return;
        }
        let center = c.center();
        let accent = c.accent();
        if c.bar > 0.02 && c.motion > 0.0 {
            let r = c.u * (0.18 + 0.3 * (1.0 - c.bar));
            self.ring(center, r, (c.u * 0.003).max(1.0), with_alpha(accent, c.bar * 0.45 * a));
        }
        let picture = c.shot.picture;
        if picture > 0 && c.layer(picture) == picture {
            let aspect = c.aspect(picture).clamp(0.62, 1.6);
            let mut hgt = c.h * 0.54;
            let mut wid = hgt * aspect;
            if wid > c.w * 0.8 {
                wid = c.w * 0.8;
                hgt = wid / aspect;
            }
            let tilt = c.jitter(3) * 0.03 * c.motion.min(1.0);
            let lift = (1.0 - ease_out_cubic(c.local / 0.7)) * c.u * 0.05 * c.motion;
            let at = [center[0], center[1] - c.h * 0.03 + lift];
            let pal = c.pal;
            self.box_at([at[0] + c.u * 0.012, at[1] + c.u * 0.016], [wid, hgt], tilt, [0.0, 0.0, 0.0, 0.4 * a], 0.0);
            let mut treat = draw::Treat::plain(1.0);
            treat.alpha = a;
            match c.look {
                Look::Zine | Look::Street | Look::Poster => {
                    treat = treat.duo(pal.deep, pal.paper, 0.9);
                    treat.halftone = Some(((c.u / 110.0).max(3.0), 0.75));
                }
                // Black and white, like a press photo.
                Look::Gothic | Look::Film => treat = treat.duo([0.03; 3], [0.95, 0.93, 0.88], 1.0),
                Look::Neon | Look::Chrome | Look::Retro => treat = treat.duo(pal.deep, pal.pop, 0.6),
                _ => {}
            }
            let zoom = 1.04 + 0.1 * clamp01(c.local / c.len);
            let pan = [c.jitter(4) * (1.0 - c.local / c.len), c.jitter(5) * 0.5];
            self.picture(c, picture, at, [wid, hgt], tilt, zoom, pan, treat);
            let y = at[1] + hgt * 0.5 + c.u * 0.06;
            let color = with_alpha(c.text(), 0.8 * a);
            self.small_text(text, c.film.faces.label, &c.film.artist, [center[0], y], c.u * 0.026, Align::Center, color);
        } else {
            // The song's name in outline, running across slowly.
            let face = c.film.faces.display;
            let m = self.metrics(text, face);
            let shapes: Vec<Option<Arc<Shape>>> = c
                .film
                .title
                .split_whitespace()
                .map(|w| self.shape(text, face, w))
                .collect();
            let width: f32 = shapes.iter().flatten().map(|s| s.width() + m.space).sum::<f32>() + m.space * 2.0;
            if width > m.space * 2.0 {
                let s = c.h * 0.22 / m.cap;
                let period = width * s;
                let speed = c.u * 0.03 * c.motion.max(0.2);
                let mut start = -(c.t * speed).rem_euclid(period) - period * 0.2;
                let y = center[1] + m.cap * s * 0.5;
                let ink = Ink::new(c.text(), 0.3 * a).outline((s * 2.5).max(1.2));
                for _ in 0..((c.w / period).ceil() as usize + 2).min(24) {
                    let mut pen = start;
                    for shape in shapes.iter().flatten() {
                        if pen < c.w && pen + shape.width() * s > 0.0 {
                            let xf = Xf::new([pen, y], s, 0.0, 0.0);
                            self.put(shape, [shape.ink[0], m.baseline], &xf, ink);
                        }
                        pen += (shape.width() + m.space) * s;
                    }
                    start += period;
                }
            }
            let color = with_alpha(c.text(), 0.75 * a);
            self.small_text(text, c.film.faces.label, &c.film.artist, [center[0], c.h * 0.3], c.u * 0.026, Align::Center, color);
        }
        // Three dots fill in over the last three seconds before the words come back.
        if c.len >= 4.0 && left < 3.6 {
            let r = c.u * 0.012;
            let y = c.h * 0.86;
            let show = clamp01((3.6 - left) / 0.3);
            for d in 0..3 {
                let x = center[0] + (d as f32 - 1.0) * r * 4.0;
                let due = 3.0 - d as f32;
                let fill = clamp01((due - left) / 0.2);
                let beat = 1.0 + c.pulse * 0.15 * c.motion.min(1.0);
                self.ring([x, y], r * beat, (r * 0.25).max(1.0), with_alpha(c.text(), 0.6 * show * a));
                if fill > 0.0 {
                    self.ring([x, y], r * beat * (0.6 + 0.4 * fill), 0.0, with_alpha(accent, fill * a));
                }
            }
        }
    }

    /// The end: the cover, the song's name and who made it, rolling up and fading out.
    pub(super) fn outro(&mut self, text: &mut TextEngine, c: &Ctx) {
        let words = &c.shot.words;
        let keep = title_len(words);
        let left = (c.shot.end - c.t).max(0.0);
        let fade = clamp01(left / 1.6);
        let a = clamp01(c.local / 0.8) * fade;
        if a <= 0.0 {
            return;
        }
        let roll = c.local * c.u * 0.012 * c.motion.min(1.0);
        let center = [c.w * 0.5, c.h * 0.5 - roll];
        let card = c.u * 0.24;
        let card_at = [center[0], center[1] - c.h * 0.17];
        let tilt = if matches!(c.look, Look::Swiss | Look::Editorial) { 0.0 } else { c.jitter(2) * 0.03 };
        self.cover_card(c, card_at, card, tilt, a);
        let face = c.shot.face;
        let room = [c.w * 0.7, c.h * 0.14];
        let title_at = [center[0], card_at[1] + card * 0.5 + c.h * 0.11];
        let mut bottom = title_at[1];
        if let Some(b) = self.block(text, c, face, 0..keep, room, 2, c.h * 0.09, Align::Center) {
            for j in 0..b.flow.words.len() {
                let Some((at, i)) = b.at(j, title_at) else { continue };
                let Some(shape) = b.shapes[i - b.first].clone() else { continue };
                let ink = Ink::new(c.text(), fade);
                self.lay(c, i, &shape, b.m, at, b.s, ink, Reveal::Rise, 0.0, 0.0);
            }
            bottom = title_at[1] + b.flow.height * b.s * 0.5;
        }
        let r = clamp01((c.local - 0.6) / 0.5) * fade;
        if r > 0.0 {
            let rule = c.u * 0.12 * ease_out_cubic(r);
            let y = bottom + c.u * 0.035;
            self.rect([center[0] - rule * 0.5, y, rule, (c.u * 0.003).max(1.0)], with_alpha(c.accent(), r));
            let artist_cap = c.u * 0.036;
            self.small_text(
                text,
                c.film.faces.label,
                &c.film.artist,
                [center[0], y + artist_cap * 2.4],
                artist_cap,
                Align::Center,
                with_alpha(c.text(), 0.95 * r),
            );
            if !c.film.album.is_empty() && c.film.album != c.film.title {
                let album_cap = c.u * 0.022;
                self.small_text(
                    text,
                    c.film.faces.mono,
                    &c.film.album,
                    [center[0], y + artist_cap * 2.4 + album_cap * 2.8],
                    album_cap,
                    Align::Center,
                    with_alpha(c.text(), 0.6 * r),
                );
            }
        }
    }
}

/// How many of the title's words are its name, before "(feat. …)", "- Remastered" and the like.
/// Words broken into rows no wider than `limit`, and then into rows as even as that many allow.
fn balanced(shapes: &[Option<Arc<Shape>>], m: Metrics, limit: f32) -> Flow {
    let first = flow(shapes, m, limit, Align::Left);
    let rows = first.lines.len();
    if rows < 2 {
        return first;
    }
    let widths: Vec<f32> = shapes.iter().flatten().map(|s| s.width()).collect();
    let total = widths.iter().sum::<f32>() + m.space * widths.len().saturating_sub(1) as f32;
    let widest = widths.iter().cloned().fold(0.0, f32::max);
    let mut narrow = (total / rows as f32).max(widest);
    while narrow < limit {
        let f = flow(shapes, m, narrow, Align::Left);
        if f.lines.len() <= rows {
            return f;
        }
        narrow *= 1.04;
    }
    first
}

/// Backdrops loud enough that small type needs a card behind it.
fn busy(back: Back) -> bool {
    back.pictured()
        || matches!(back, Back::Stripes | Back::Checker | Back::Tunnel | Back::Rays | Back::Grid)
}

fn title_len(words: &[Word]) -> usize {
    let n = words
        .iter()
        .take_while(|w| {
            let lower = w.text.to_lowercase();
            !w.text.starts_with(['(', '['])
                && w.text != "-"
                && w.text != "–"
                && !lower.starts_with("feat")
                && lower != "ft."
                && lower != "ft"
        })
        .count();
    if n == 0 {
        words.len()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str) -> Word {
        Word {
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
        }
    }

    #[test]
    fn titles_lose_their_features_and_versions() {
        let words: Vec<Word> = "Glass Harbor (feat. Someone) - Remastered"
            .split_whitespace()
            .map(word)
            .collect();
        assert_eq!(title_len(&words), 2);
        let words: Vec<Word> = "(Untitled)".split_whitespace().map(word).collect();
        assert_eq!(title_len(&words), 1);
    }
}
