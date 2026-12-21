//! Turns a film and a song time into the quads of one frame. A frame is a function of the song
//! time alone, so a paused film costs nothing and a seek lands on the exact frame.
//!
//! The frame is built back to front: the scene's backdrop and particles, its motif, the shot's
//! words (moved by the camera), particles in front, then overlays, transitions and grain.

mod draw;
mod layouts;
mod pages;
mod scene;
mod stage;

pub use stage::Pace;

use std::{collections::HashMap, f32::consts::TAU, sync::Arc, time::Instant};

use cosmic_text::Weight;

use super::{
    film::*,
    music::{Music, Source},
    render::{Blend, Grade, Instance, Paint},
};
use crate::text::{TextEngine, TextStyle};

/// Words are rasterized once at this size and scaled on the GPU.
pub const REF: f32 = 128.0;

/// The least contrast with the stage a coloured word may have (WCAG ratio); plain text asks
/// for 4.5.
const ACCENT_CONTRAST: f32 = 3.6;

/// How much wider than its letters a stretching word grows, and is laid out.
const STRETCH: f32 = 1.5;
/// How long a change of scene takes. The new world arrives under its cover, a moment before
/// the section's first words.
const TRANSITION: f32 = 0.36;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// How much things move, 0.25 to 1.5.
    pub intensity: f32,
    /// Fades instead of flying, no camera moves.
    pub reduce_motion: bool,
    /// No white flashes or flicker.
    pub no_flashes: bool,
    /// Film grain over everything.
    pub grain: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            intensity: 1.0,
            reduce_motion: false,
            no_flashes: false,
            grain: true,
        }
    }
}

/// One glyph of a laid-out word, at [`REF`] size, in the word's layout coordinates.
#[derive(Clone)]
pub struct GlyphQuad {
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub uv: [f32; 4],
    pub spread: f32,
}

pub struct Shape {
    pub glyphs: Vec<GlyphQuad>,
    /// Ink bounds: x0, y0, x1, y1.
    pub ink: [f32; 4],
}

impl Shape {
    fn width(&self) -> f32 {
        self.ink[2] - self.ink[0]
    }

    fn height(&self) -> f32 {
        self.ink[3] - self.ink[1]
    }

    fn center(&self) -> [f32; 2] {
        [
            (self.ink[0] + self.ink[2]) * 0.5,
            (self.ink[1] + self.ink[3]) * 0.5,
        ]
    }
}

/// Per typeface, at [`REF`] size.
#[derive(Clone, Copy, Debug)]
struct Metrics {
    baseline: f32,
    cap: f32,
    space: f32,
}

/// Scale, rotation and skew about an origin; maps [`REF`] units to screen pixels.
#[derive(Clone, Copy, Debug)]
struct Xf {
    origin: [f32; 2],
    s: f32,
    rot: f32,
    skew: f32,
    cos: f32,
    sin: f32,
}

impl Xf {
    fn new(origin: [f32; 2], s: f32, rot: f32, skew: f32) -> Self {
        Self {
            origin,
            s,
            rot,
            skew,
            cos: rot.cos(),
            sin: rot.sin(),
        }
    }

    fn map(&self, p: [f32; 2]) -> [f32; 2] {
        let x = (p[0] + p[1] * self.skew) * self.s;
        let y = p[1] * self.s;
        [
            self.origin[0] + x * self.cos - y * self.sin,
            self.origin[1] + x * self.sin + y * self.cos,
        ]
    }
}

/// How letters are filled.
#[derive(Clone, Copy, Debug)]
enum Fill {
    Flat,
    /// Chrome between screen heights `y0` and `y1`: a sky above a hard horizon.
    Chrome { sky: [f32; 3], y0: f32, y1: f32 },
    /// The picture in `layer`, laid over the screen as `rect` says, pulled toward the ink by
    /// `tint`.
    Picture {
        layer: f32,
        rect: [f32; 4],
        lod: f32,
        tint: f32,
    },
}

#[derive(Clone, Copy, Debug)]
struct Ink {
    color: [f32; 4],
    outline: f32,
    glow: f32,
    glow_color: [f32; 4],
    blur: f32,
    fill: Fill,
}

impl Ink {
    fn new(color: [f32; 3], alpha: f32) -> Self {
        Self {
            color: [color[0], color[1], color[2], alpha],
            outline: 0.0,
            glow: 0.0,
            glow_color: [0.0; 4],
            blur: 0.0,
            fill: Fill::Flat,
        }
    }

    fn outline(mut self, px: f32) -> Self {
        self.outline = px.max(1.0);
        self
    }

    fn glow(mut self, color: [f32; 3], alpha: f32, strength: f32) -> Self {
        self.glow = strength;
        self.glow_color = [color[0], color[1], color[2], alpha];
        self
    }

    fn blur(mut self, px: f32) -> Self {
        self.blur = px.max(0.0);
        self
    }

    fn fade(mut self, alpha: f32) -> Self {
        self.color[3] *= alpha;
        self.glow_color[3] *= alpha;
        self
    }

    fn fill(mut self, fill: Fill) -> Self {
        self.fill = fill;
        self
    }

    fn rgb(&self) -> [f32; 3] {
        [self.color[0], self.color[1], self.color[2]]
    }

    fn with_rgb(mut self, c: [f32; 3]) -> Self {
        self.color = [c[0], c[1], c[2], self.color[3]];
        self
    }
}

/// A paragraph laid out at [`REF`] size: each word's left end on its baseline, relative to the
/// block's centre.
struct Flow {
    words: Vec<(usize, [f32; 2])>,
    lines: Vec<std::ops::Range<usize>>,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
}

/// How a word comes on when it is sung.
#[derive(Clone, Copy, PartialEq)]
enum Reveal {
    /// Grows in with a little overshoot.
    Pop,
    /// Lands from bigger, hard.
    Slam,
    /// Slides up into place.
    Rise,
    /// Fades in.
    Fade,
    /// Just appears.
    Snap,
    /// Already there, faint, and lights up.
    Ghost(f32),
}

/// Everything a layout needs about the moment it draws.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    film: &'a Film,
    shot: &'a Shot,
    scene: &'a Scene,
    /// The film's colours in the scene's tone.
    pal: Palette,
    look: Look,
    back: Back,
    /// Song time.
    t: f32,
    /// Time since the shot began.
    local: f32,
    len: f32,
    w: f32,
    h: f32,
    /// The shorter side.
    u: f32,
    /// How far things travel: 0 with reduced motion.
    motion: f32,
    flashes: bool,
    /// The song's loudness now, 0..1.
    energy: f32,
    /// Spikes on each beat and each bar, and on the song's big moments.
    pulse: f32,
    bar: f32,
    hit: f32,
    /// Swings -1..1 and back over two bars, through 0 on each downbeat; 0 without a beat.
    sway: f32,
    /// The words sit on a beat that was heard, so a word's moment is a moment in the music.
    /// Otherwise only a line's first word has a time of its own: the rest are spread by guess.
    grid: bool,
    /// Seconds until the next shot starts.
    until_next: f32,
    /// The colour behind the words.
    stage: [f32; 3],
}

impl Ctx<'_> {
    fn ink(&self) -> [f32; 3] {
        self.pal.get(self.shot.ink)
    }

    /// The shot's accent, or the palette colour that stands out most when it would sink into
    /// the stage; shaded until it reads.
    fn accent(&self) -> [f32; 3] {
        let accent = self.pal.get(self.shot.accent);
        let pick = if ratio(accent, self.stage) < 2.2 {
            [accent, self.pal.pop, self.pal.hot, self.pal.cool]
                .into_iter()
                .max_by(|a, b| ratio(*a, self.stage).total_cmp(&ratio(*b, self.stage)))
                .unwrap_or(accent)
        } else {
            accent
        };
        legible(pick, self.stage, ACCENT_CONTRAST)
    }

    /// Text colour that reads on the stage.
    fn text(&self) -> [f32; 3] {
        legible(readable(self.ink(), self.stage, &self.pal), self.stage, 4.5)
    }

    /// A colour for rhyme group `k` (1..3) that reads on the stage as well as the words around
    /// it do.
    fn rhyme(&self, k: u8) -> [f32; 3] {
        let c = match k {
            1 => self.pal.hot,
            2 => self.pal.cool,
            _ => self.pal.pop,
        };
        legible(c, self.stage, 4.5)
    }

    /// The colour a word is drawn in: its own colour if it names one, the accent if it stands
    /// out, else the text colour.
    fn word_color(&self, word: &Word) -> [f32; 3] {
        if let Some(tint) = word.tint {
            return legible(tint, self.stage, ACCENT_CONTRAST);
        }
        if word.emphasis {
            self.accent()
        } else {
            self.text()
        }
    }

    fn age(&self, word: &Word) -> f32 {
        self.t - word.at
    }

    /// The word starts a line, so its time is the lyrics' own.
    fn leads(&self, word: &Word) -> bool {
        let words = &self.shot.words;
        words.first().is_some_and(|w| w.at == word.at)
            || self
                .shot
                .breaks
                .iter()
                .any(|&b| words.get(b as usize).is_some_and(|w| w.at == word.at))
    }

    /// A word's moment can carry a hit: it is on the beat, or it starts a line.
    fn firm(&self, word: &Word) -> bool {
        self.grid || self.leads(word)
    }

    /// The word means something on its own, so it can be set apart from its line: it names a
    /// thing, a colour or the song, or it is shouted. "Seventeen" or "back" alone would be a
    /// word out of context.
    fn stands_alone(&self, word: &Word) -> bool {
        if !word.emphasis || word.aside || word.spelled > 0 {
            return false;
        }
        let bare = crate::kinetic::lexicon::bare(&word.text);
        let letters: Vec<char> = word.text.chars().filter(|c| c.is_alphabetic()).collect();
        word.tint.is_some()
            || crate::kinetic::lexicon::idea(&word.text).is_some_and(|(i, _)| i != crate::kinetic::lexicon::Idea::Number)
            || (letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()))
            || self
                .film
                .title
                .split_whitespace()
                .any(|t| crate::kinetic::lexicon::bare(t) == bare)
    }

    fn sung(&self, word: &Word) -> bool {
        self.t >= word.at - 0.03
    }

    /// The word being sung now.
    fn current(&self) -> Option<usize> {
        self.shot.words.iter().rposition(|w| self.sung(w))
    }

    fn center(&self) -> [f32; 2] {
        [self.w * 0.5, self.h * 0.5]
    }

    fn rand(&self, i: u32) -> f32 {
        rand(self.shot.seed, i)
    }

    /// -1..1
    fn jitter(&self, i: u32) -> f32 {
        self.rand(i) * 2.0 - 1.0
    }

    /// Width over height of picture `layer` (0 is the cover).
    fn aspect(&self, layer: u8) -> f32 {
        match layer {
            0 => 1.0,
            k => self
                .film
                .pictures
                .get(k as usize - 1)
                .map_or(1.0, |p| p.aspect.clamp(0.2, 5.0)),
        }
    }

    /// A picture layer that exists.
    fn layer(&self, picture: u8) -> u8 {
        if picture as usize <= self.film.pictures.len() {
            picture
        } else {
            0
        }
    }

    /// How a word comes on: alpha, a lift in pixels and a scale, or `None` while it waits.
    fn reveal(&self, word: &Word, style: Reveal) -> Option<(f32, f32, f32)> {
        let age = self.age(word);
        let m = self.motion.min(1.0);
        match style {
            Reveal::Ghost(alpha) => {
                if age < -0.03 {
                    return Some((alpha, 0.0, 1.0));
                }
                let r = clamp01((age + 0.03) / 0.14);
                Some((alpha + (1.0 - alpha) * r, 0.0, 1.0 + 0.04 * (1.0 - r) * m))
            }
            _ if age < -0.03 => None,
            // A guessed moment gets a soft entrance: a hard one off the beat looks like a
            // mistake.
            Reveal::Slam | Reveal::Pop if !self.firm(word) => {
                let r = ease_out_cubic(clamp01((age + 0.03) / 0.2));
                Some((r, (1.0 - r) * self.u * 0.025 * m, 1.0 - (1.0 - r) * 0.12 * m))
            }
            Reveal::Pop => {
                let r = ease_out_back(clamp01((age + 0.03) / 0.24));
                Some((clamp01((age + 0.03) / 0.08), 0.0, 1.0 - (1.0 - r) * 0.45 * m.max(0.2)))
            }
            Reveal::Slam => {
                let r = ease_out_expo(clamp01((age + 0.03) / 0.16));
                Some((clamp01((age + 0.03) / 0.05), 0.0, 1.0 + (1.0 - r) * 0.7 * m))
            }
            Reveal::Rise => {
                let r = ease_out_cubic(clamp01((age + 0.03) / 0.28));
                Some((r, (1.0 - r) * self.u * 0.05 * m, 1.0))
            }
            Reveal::Fade => Some((ease_out_cubic(clamp01((age + 0.03) / 0.3)), 0.0, 1.0)),
            Reveal::Snap => Some((1.0, 0.0, 1.0)),
        }
    }

    /// How much bigger the word is drawn than its neighbours.
    fn word_scale(&self, word: &Word) -> f32 {
        let fx = match word.fx {
            Fx::Big => 1.35,
            Fx::Small => 0.72,
            _ => 1.0,
        };
        let aside = if word.aside { 0.62 } else { 1.0 };
        fx * aside
    }
}

pub struct Composer {
    words: HashMap<(Face, String), Option<Arc<Shape>>>,
    metrics: HashMap<Face, Metrics>,
    /// Set when the atlas had to start over this frame: no more layout until the next.
    locked: bool,
    pub instances: Vec<Instance>,
    /// Where each blend starts in [`instances`](Self::instances).
    pub runs: Vec<(Blend, u32)>,
    /// A clear spot the layout left for the shot's pictogram: centre and size.
    spot: Option<([f32; 2], f32)>,
    /// The colour right behind the word being drawn, when a layout sets words on a band or a
    /// label rather than on the stage.
    ground: Option<[f32; 3]>,
    /// Scanlines to draw with the grain: period and strength.
    scan: Option<(f32, f32)>,
    /// The beat heard live, for a film made without hearing the song.
    pub live: Option<Arc<Music>>,
    /// How far the music runs ahead of the words: the song's own lyric timing.
    pub music_shift: f32,
    /// The current shot with its words on the live beat, and what it was made for: the
    /// shot, the beat and the shift.
    retimed: Option<((usize, usize, u32), Shot)>,
    /// The page laid out for the screen, kept while it plays.
    laid: Option<stage::Laid>,
    /// How soon the picture next changes.
    pub pace: Pace,
    /// Grain and vignette over the frame, for pages that grade it as they draw.
    pub grade: Grade,
    /// The size of the stage being drawn.
    stage: [f32; 2],
}

impl Composer {
    pub fn new() -> Self {
        Self {
            words: HashMap::new(),
            metrics: HashMap::new(),
            locked: false,
            instances: Vec::with_capacity(2048),
            runs: Vec::with_capacity(16),
            spot: None,
            ground: None,
            scan: None,
            live: None,
            music_shift: 0.0,
            retimed: None,
            laid: None,
            pace: Pace::default(),
            grade: Grade::default(),
            stage: [1.0, 1.0],
        }
    }

    /// Lays out the words of the shots just ahead, within `budget`, so a new shot never
    /// waits on the rasterizer.
    pub fn prefetch(
        &mut self,
        film: &Film,
        text: &mut TextEngine,
        t: f32,
        budget: std::time::Duration,
    ) {
        let start = Instant::now();
        let from = current_shot(&film.shots, t);
        let scene = film.scene_at(t + TRANSITION);
        let motifs = film
            .scenes
            .iter()
            .skip(scene)
            .take(2)
            .filter_map(|s| s.motif);
        for m in motifs {
            if start.elapsed() > budget || self.locked {
                return;
            }
            self.icon(text, m);
        }
        for shot in film.shots.iter().skip(from).take(4) {
            if let Some(icon) = shot.icon {
                self.icon(text, icon);
            }
            for face in faces_of(film, shot) {
                if start.elapsed() > budget || self.locked {
                    return;
                }
                self.metrics(text, face);
                for word in &shot.words {
                    if start.elapsed() > budget || self.locked {
                        return;
                    }
                    self.shape(text, face, &word.text);
                }
                if matches!(shot.layout, Layout::Title | Layout::Outro | Layout::Interlude | Layout::Poster) {
                    for s in [&film.title, &film.artist, &film.album] {
                        for w in s.split_whitespace() {
                            self.shape(text, face, w);
                        }
                    }
                }
            }
        }
    }

    fn metrics(&mut self, text: &mut TextEngine, face: Face) -> Metrics {
        if let Some(m) = self.metrics.get(&face) {
            return *m;
        }
        let fallback = Metrics {
            baseline: REF,
            cap: REF * 0.7,
            space: REF * 0.28,
        };
        let h = self.layout_text(text, face, "H").map(|(shape, _)| shape);
        let hh = self.layout_text(text, face, "HH").map(|(_, width)| width);
        let h_h = self.layout_text(text, face, "H H").map(|(_, width)| width);
        let (Some(h), Some(hh_w), Some(h_h_w)) = (h, hh, h_h) else {
            return fallback;
        };
        let metrics = Metrics {
            baseline: h.ink[3],
            cap: h.height().max(1.0),
            space: (h_h_w - hh_w).clamp(REF * 0.12, REF * 0.7),
        };
        if !self.locked {
            self.metrics.insert(face, metrics);
        }
        metrics
    }

    /// The word as drawn in `face`, laid out (and rasterized) the first time it is needed.
    fn shape(&mut self, text: &mut TextEngine, face: Face, raw: &str) -> Option<Arc<Shape>> {
        let shown = display(face, raw);
        if shown.is_empty() {
            return None;
        }
        if let Some(shape) = self.words.get(&(face, shown.clone())) {
            return shape.clone();
        }
        if self.locked {
            return None;
        }
        let shape = self
            .layout_text(text, face, &shown)
            .map(|(s, _)| Arc::new(s));
        if self.locked {
            return None;
        }
        self.words.insert((face, shown), shape.clone());
        shape
    }

    /// The shape a word is laid out with: as wide as it will grow when it stretches, so the
    /// room it grows into is kept free. Its letters sit in the middle until it is sung.
    fn word_shape(&mut self, text: &mut TextEngine, face: Face, word: &Word) -> Option<Arc<Shape>> {
        let shape = self.shape(text, face, &word.text)?;
        if word.fx != Fx::Stretch {
            return Some(shape);
        }
        let key = (face, format!("{}\u{1}", display(face, &word.text)));
        if let Some(found) = self.words.get(&key) {
            return found.clone();
        }
        let pad = shape.width() * (STRETCH - 1.0) * 0.5;
        let wide = Arc::new(Shape {
            glyphs: shape.glyphs.clone(),
            ink: [shape.ink[0] - pad, shape.ink[1], shape.ink[2] + pad, shape.ink[3]],
        });
        self.words.insert(key, Some(wide.clone()));
        Some(wide)
    }

    /// A pictogram, drawn from the emoji face.
    fn icon(&mut self, text: &mut TextEngine, icon: char) -> Option<Arc<Shape>> {
        let mut buf = [0u8; 4];
        self.shape(text, Face::Emoji, icon.encode_utf8(&mut buf))
    }

    fn layout_text(
        &mut self,
        text: &mut TextEngine,
        face: Face,
        shown: &str,
    ) -> Option<(Shape, f32)> {
        if self.locked {
            return None;
        }
        let style = TextStyle {
            size: REF,
            line_height: REF * 1.3,
            weight: Weight(face.weight()),
        };
        text.align_center = false;
        let block = text.layout_in(shown, face.family(), face.italic(), style, None);
        if text.atlas.overflowed {
            // Grow the atlas, or start it over when it cannot grow; everything is laid out
            // again from the next frame.
            let size = text.atlas.size();
            let next = if size < text.atlas.max_size {
                size * 2
            } else {
                size
            };
            text.atlas.reset(next);
            self.words.clear();
            self.metrics.clear();
            self.locked = true;
            return None;
        }
        let mut glyphs = Vec::with_capacity(block.glyphs.len());
        let mut ink = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for g in block.glyphs.iter().filter(|g| !g.color) {
            let [x, y, w, h] = g.rect;
            let pad = g.spread;
            ink[0] = ink[0].min(x + pad);
            ink[1] = ink[1].min(y + pad);
            ink[2] = ink[2].max(x + w - pad);
            ink[3] = ink[3].max(y + h - pad);
            glyphs.push(GlyphQuad {
                center: [x + w * 0.5, y + h * 0.5],
                size: [w, h],
                uv: g.uv,
                spread: g.spread,
            });
        }
        if glyphs.is_empty() {
            return None;
        }
        Some((Shape { glyphs, ink }, block.width))
    }

    /// Shapes for `words` in `face`.
    fn shapes(
        &mut self,
        text: &mut TextEngine,
        face: Face,
        words: &[Word],
    ) -> Vec<Option<Arc<Shape>>> {
        words
            .iter()
            .map(|w| self.word_shape(text, face, w))
            .collect()
    }

    /// Switches how what follows blends.
    fn blend(&mut self, blend: Blend) {
        let at = self.instances.len() as u32;
        match self.runs.last_mut() {
            Some(last) if last.0 == blend => {}
            Some(last) if last.1 == at => last.0 = blend,
            _ => self.runs.push((blend, at)),
        }
    }

    /// Builds the frame at song time `t` into [`instances`](Self::instances) and
    /// [`runs`](Self::runs), and returns the colour to clear to.
    pub fn compose(
        &mut self,
        film: &Film,
        text: &mut TextEngine,
        t: f32,
        size: [f32; 2],
        options: &Options,
    ) -> [f32; 3] {
        self.locked = false;
        self.instances.clear();
        self.runs.clear();
        self.runs.push((Blend::Normal, 0));
        self.spot = None;
        self.ground = None;
        self.scan = None;
        self.grade = Grade::default();
        let (w, h) = (size[0].max(1.0), size[1].max(1.0));
        self.stage = [w, h];
        if film.version >= 7 {
            return self.compose_v7(film, text, t, size, options);
        }
        if film.shots.is_empty() || film.scenes.is_empty() {
            return film.palette.bg;
        }
        let index = current_shot(&film.shots, t);
        let live = self.live.clone().filter(|_| film.music.source != Source::Audio);
        // The beat: heard in the recording, or heard live while it plays. A beat guessed from
        // the lines is only a guess, and the picture doesn't move to it.
        let music: &Music = live.as_deref().unwrap_or(&film.music);
        let heard = music.source == Source::Audio;
        // Words of a film made before the song was heard go onto the beat heard live.
        let retimed = match &live {
            Some(live) if heard => Some(self.retime(film, index, live)),
            _ => None,
        };
        let shot = retimed.as_ref().map_or(&film.shots[index], |(_, s)| s);
        let scene = &film.scenes[film.scene_at(t + TRANSITION * 0.5)];
        let motion = if options.reduce_motion {
            0.0
        } else {
            options.intensity.clamp(0.25, 1.5) * film.look.motion()
        };
        let pal = film.palette.toned(scene.tone);
        let back = shot.back.unwrap_or(scene.back);
        let mt = if heard { t + self.music_shift } else { t };
        let sway = match music.bar_at(mt) {
            Some((bar, f)) if heard => (std::f32::consts::PI * (bar as f32 + f)).sin(),
            _ => 0.0,
        };
        let stage = if back == Back::Paper { pal.paper } else { pal.bg };
        let c = Ctx {
            film,
            shot,
            scene,
            pal,
            look: film.look,
            back,
            t,
            local: (t - shot.start).max(0.0),
            len: (shot.end - shot.start).max(0.1),
            w,
            h,
            u: w.min(h),
            motion,
            flashes: !options.no_flashes,
            energy: music.energy_at(mt),
            pulse: if heard { music.pulse(mt) } else { 0.0 },
            bar: if heard { music.bar_pulse(mt) } else { 0.0 },
            // A film made without the beat still knows where its choruses hit.
            hit: if live.is_some() {
                music.hit(mt).max(film.music.hit(t))
            } else {
                music.hit(mt)
            },
            sway,
            grid: heard,
            until_next: film.shots.get(index + 1).map_or(f32::MAX, |n| n.start - t),
            stage,
        };

        let clear = self.backdrop(&c);
        self.particles(&c, false);
        if let Some(motif) = scene.motif {
            let from = self.instances.len();
            self.motif(text, &c, motif);
            // Behind a page of small type the motif steps back, so it reads as texture.
            if matches!(shot.layout, Layout::Flow | Layout::Wall | Layout::Typewriter | Layout::Bubbles) {
                for q in &mut self.instances[from..] {
                    q.color[3] *= 0.4;
                    q.color2[3] *= 0.4;
                }
            }
        }
        let content = self.instances.len();
        match shot.layout {
            Layout::Title => self.title(text, &c),
            Layout::Giant => self.giant(text, &c),
            Layout::Burst => self.burst(text, &c),
            Layout::Neon => self.neon(text, &c),
            Layout::Echo => self.echo(text, &c),
            Layout::Labels => self.labels(text, &c),
            Layout::Stack => self.stack(text, &c),
            Layout::Blocks => self.blocks(text, &c),
            Layout::Scatter => self.scatter(text, &c),
            Layout::Arc => self.arc(text, &c),
            Layout::Tile => self.tile(text, &c),
            Layout::Typewriter => self.typewriter(text, &c),
            Layout::Marquee => self.marquee(text, &c),
            Layout::Split => self.split(text, &c),
            Layout::Poster => self.poster(text, &c),
            Layout::Grid => self.grid(text, &c),
            Layout::Bubbles => self.bubbles(text, &c),
            Layout::Cutout => self.cutout(text, &c),
            Layout::Ransom => self.ransom(text, &c),
            Layout::Spell => self.spell(text, &c),
            Layout::Subtitle => self.subtitle(text, &c),
            Layout::Flow => self.flow_page(text, &c),
            Layout::Wall => self.wall(text, &c),
            Layout::Interlude => self.interlude(text, &c),
            Layout::Outro => self.outro(text, &c),
        }
        self.adlibs(text, &c, content);
        if shot.icon.is_some() && !matches!(shot.layout, Layout::Interlude | Layout::Title | Layout::Outro) {
            self.shot_icon(text, &c);
        }
        let camera = camera(&c, options);
        transform(&mut self.instances[content..], camera, [w * 0.5, h * 0.5]);
        self.particles(&c, true);
        self.overlays(&c);
        self.transitions(&c);
        self.finish(&c, options);
        self.blend(Blend::Normal);
        self.retimed = retimed;
        clear
    }

    /// Shot `index` with its words pulled onto `live`, the beat heard as the song plays:
    /// made once a shot, and again when the beat changes.
    fn retime(&mut self, film: &Film, index: usize, live: &Arc<Music>) -> ((usize, usize, u32), Shot) {
        let key = (index, Arc::as_ptr(live) as usize, self.music_shift.to_bits());
        if let Some((k, shot)) = self.retimed.take() {
            if k == key {
                return (k, shot);
            }
        }
        let mut shot = film.shots[index].clone();
        for range in shot.lines() {
            let words = &mut shot.words[range];
            let Some(last) = words.last() else { continue };
            let end = last.at + last.hold;
            let mut times: Vec<f32> = words.iter().map(|w| w.at).collect();
            let fast = words.len() as f32 / (end - times[0]).max(0.1) > 3.4;
            live.snap_words(&mut times, fast, self.music_shift);
            for (k, word) in words.iter_mut().enumerate() {
                word.at = times[k];
                word.hold = (times.get(k + 1).copied().unwrap_or(end) - word.at).clamp(0.05, 4.0);
            }
        }
        (key, shot)
    }
}

impl Default for Composer {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    zoom: f32,
    offset: [f32; 2],
    rot: f32,
}

const STILL: Camera = Camera {
    zoom: 1.0,
    offset: [0.0, 0.0],
    rot: 0.0,
};

/// Punches, shakes and settles: the moves a hand-cut video makes, on the beat.
fn camera(c: &Ctx, options: &Options) -> Camera {
    let mut cam = STILL;
    if options.reduce_motion {
        return cam;
    }
    // Pages are read as well as watched: they move less. So does an intro, waiting.
    let calm = match c.shot.layout {
        Layout::Flow | Layout::Wall | Layout::Typewriter | Layout::Bubbles => 0.6,
        Layout::Subtitle => 0.45,
        _ => 1.0,
    };
    let k = c.motion * calm;
    let since = c.local;
    match c.shot.enter {
        Enter::Zoom => {
            let r = ease_out_cubic(since / 0.5);
            cam.zoom *= 1.0 + 0.18 * (1.0 - r) * k;
            cam.rot += (1.0 - r) * 0.035 * k * c.jitter(400);
        }
        Enter::Shake if since < 0.45 => {
            let decay = (1.0 - since / 0.45).powi(2);
            let a = c.u * 0.02 * decay * k;
            cam.offset[0] += (since * 71.0).sin() * a;
            cam.offset[1] += (since * 53.0 + 1.3).sin() * a;
            cam.rot += (since * 61.0).sin() * 0.014 * decay * k;
        }
        Enter::Punch => {
            let r = ease_out_back(since / 0.3);
            cam.zoom *= 1.0 - 0.14 * (1.0 - r) * k;
        }
        Enter::Whip => {
            let r = ease_out_expo(since / 0.34);
            let side = if c.rand(401) > 0.5 { 1.0 } else { -1.0 };
            cam.offset[0] += (1.0 - r) * c.w * 0.4 * side * k;
            cam.rot += (1.0 - r) * 0.05 * side * k;
        }
        Enter::Cut | Enter::Flash | Enter::Shake => {
            cam.zoom *= 1.0 + 0.03 * (1.0 - ease_out_cubic(since / 0.2)) * k;
        }
    }
    // Every shot travels while it is up: a push, a drift, a roll or a rise over its length,
    // so nothing sits still. It zooms in enough to keep the frame's edges covered.
    let p = ease_in_out_sine(clamp01(since / c.len.max(0.5)));
    let travel = k * (0.7 + 0.5 * c.shot.energy);
    let side = if c.rand(402) > 0.5 { 1.0 } else { -1.0 };
    match c.shot.seed % 4 {
        0 => cam.zoom *= 1.0 + 0.08 * p * travel,
        1 => {
            cam.offset[0] += (p - 0.5) * c.w * 0.04 * side * travel;
            cam.zoom *= 1.0 + 0.045 * travel;
        }
        2 => {
            cam.rot += (p - 0.5) * 0.035 * side * travel;
            cam.zoom *= 1.0 + (0.03 + 0.03 * p) * travel;
        }
        _ => {
            cam.offset[1] += (0.5 - p) * c.h * 0.035 * travel;
            cam.zoom *= 1.0 + 0.04 * travel;
        }
    }
    // Into the cut: the last moment of a shot leans toward the next.
    if c.until_next < 0.16 && c.local > 0.4 {
        let r = 1.0 - c.until_next.max(0.0) / 0.16;
        cam.zoom *= 1.0 + 0.05 * r * r * k;
    }
    // Emphasized words kick the camera when they land on the beat or start a line. A kick at
    // a guessed moment would be a kick off the beat.
    for word in c.shot.words.iter().filter(|w| w.emphasis) {
        let age = c.t - word.at;
        if (0.0..0.22).contains(&age) && c.firm(word) {
            let r = 1.0 - age / 0.22;
            cam.zoom *= 1.0 + 0.05 * r * r * k * (0.6 + c.shot.energy);
        }
    }
    // The beat: a bump on each beat, more on the bar, a sway across bars, a kick on the big
    // moments. Without a heard beat these are all 0.
    let loud = 0.35 + c.energy;
    cam.zoom *= 1.0 + (c.pulse * 0.014 + c.bar * 0.016) * k * loud + c.hit * 0.05 * k;
    cam.rot += c.sway * 0.011 * k * loud;
    cam.offset[0] += c.sway * c.u * 0.006 * k * loud;
    if c.hit > 0.4 && c.energy > 0.6 {
        let a = c.u * 0.008 * c.hit * k;
        cam.offset[0] += (c.t * 83.0).sin() * a;
        cam.offset[1] += (c.t * 67.0).cos() * a;
    }
    // A slow drift so held shots breathe.
    cam.offset[0] += (c.t * 0.31).sin() * c.u * 0.005 * k;
    cam.offset[1] += (c.t * 0.23).cos() * c.u * 0.005 * k;
    cam
}

fn transform(list: &mut [Instance], cam: Camera, center: [f32; 2]) {
    if cam == STILL {
        return;
    }
    let (sin, cos) = cam.rot.sin_cos();
    let glyph = Paint::Glyph as u32 as f32;
    for q in list {
        let d = [
            (q.center[0] - center[0]) * cam.zoom,
            (q.center[1] - center[1]) * cam.zoom,
        ];
        q.center = [
            center[0] + d[0] * cos - d[1] * sin + cam.offset[0],
            center[1] + d[0] * sin + d[1] * cos + cam.offset[1],
        ];
        q.size = [q.size[0] * cam.zoom, q.size[1] * cam.zoom];
        q.xform[0] += cam.rot;
        if q.paint() == glyph {
            q.xform[3] *= cam.zoom;
            // Chrome runs down the word on screen: move it with the word.
            if (q.fx[0] - 2.0).abs() < 0.5 {
                for k in [1, 2] {
                    q.fx[k] = center[1] + (q.fx[k] - center[1]) * cam.zoom + cam.offset[1];
                }
            }
        }
    }
}

/// The shot playing at `t`: the last one that has started.
pub fn current_shot(shots: &[Shot], t: f32) -> usize {
    shots.partition_point(|s| s.start <= t).saturating_sub(1)
}

/// Every typeface a shot may draw with.
fn faces_of(film: &Film, shot: &Shot) -> Vec<Face> {
    let f = film.faces;
    let mut faces = vec![shot.face];
    match shot.layout {
        Layout::Scatter => faces.extend([f.display, f.label, f.serif, f.script]),
        Layout::Ransom => faces.extend(f.all()),
        Layout::Stack => faces.extend([f.display, f.serif]),
        Layout::Giant | Layout::Grid | Layout::Bubbles => faces.extend([f.label, f.mono]),
        Layout::Burst => faces.extend([f.label, f.shout]),
        Layout::Poster | Layout::Title | Layout::Outro | Layout::Interlude => {
            faces.extend([f.display, f.label, f.mono])
        }
        Layout::Flow | Layout::Wall => faces.push(f.serif),
        _ => {}
    }
    let mut unique = Vec::with_capacity(faces.len());
    for face in faces {
        if !unique.contains(&face) {
            unique.push(face);
        }
    }
    unique
}

/// The word as shown: sentence punctuation trimmed from its ends, capitals for faces set in
/// capitals. Symbols that belong to the word stay: $uicideboy$, #1, 100%, A$AP.
fn display(face: Face, raw: &str) -> String {
    let loose = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ',' | '.'
                    | ';'
                    | ':'
                    | '"'
                    | '“'
                    | '”'
                    | '„'
                    | '«'
                    | '»'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '…'
                    | '–'
                    | '—'
                    | '-'
                    | '_'
                    | '/'
                    | '\\'
                    | '¿'
                    | '¡'
                    | '‘'
            )
    };
    let trimmed = raw.trim_matches(loose);
    let trimmed = trimmed.trim_start_matches(['!', '?']);
    let text = if trimmed.is_empty() {
        raw.trim()
    } else {
        trimmed
    };
    if face.caps() {
        text.to_uppercase()
    } else {
        text.to_string()
    }
}

/// Breaks the words into at most `max_lines` balanced lines and finds the largest size that
/// fits `width` by `height` pixels, with capitals no taller than `max_cap`.
fn fit(
    shapes: &[Option<Arc<Shape>>],
    m: Metrics,
    width: f32,
    height: f32,
    max_lines: usize,
    max_cap: f32,
    align: Align,
) -> Option<(Flow, f32)> {
    let widths: Vec<Option<f32>> = shapes.iter().map(|s| s.as_ref().map(|s| s.width())).collect();
    fit_widths(&widths, m, width, height, max_lines, max_cap, align)
}

/// [`fit`] for words of the given widths at [`REF`] size.
fn fit_widths(
    widths: &[Option<f32>],
    m: Metrics,
    width: f32,
    height: f32,
    max_lines: usize,
    max_cap: f32,
    align: Align,
) -> Option<(Flow, f32)> {
    let total: f32 = widths.iter().flatten().sum::<f32>()
        + m.space * widths.iter().flatten().count().saturating_sub(1) as f32;
    if total <= 0.0 {
        return None;
    }
    let widest = widths.iter().flatten().fold(0.0f32, |a, &b| a.max(b));
    let mut best: Option<(Flow, f32)> = None;
    for lines in 1..=max_lines.max(1) {
        // The narrowest measure that breaks into this many lines: balanced lines.
        let mut limit = (total / lines as f32).max(widest);
        let mut laid = flow_widths(widths, m, limit, align);
        for _ in 0..24 {
            if laid.lines.len() <= lines {
                break;
            }
            limit *= 1.04;
            laid = flow_widths(widths, m, limit, align);
        }
        if laid.lines.len() > max_lines {
            continue;
        }
        let s = (width / laid.width)
            .min(height / laid.height)
            .min(max_cap / m.cap);
        let better = best.as_ref().is_none_or(|(_, bs)| s > *bs * 1.1);
        if better {
            best = Some((laid, s));
        }
    }
    best
}

fn flow(shapes: &[Option<Arc<Shape>>], m: Metrics, limit: f32, align: Align) -> Flow {
    let widths: Vec<Option<f32>> = shapes.iter().map(|s| s.as_ref().map(|s| s.width())).collect();
    flow_widths(&widths, m, limit, align)
}

/// Breaks words of the given widths into lines no wider than `limit`.
fn flow_widths(widths: &[Option<f32>], m: Metrics, limit: f32, align: Align) -> Flow {
    let line_h = m.cap * 1.42;
    let mut lines: Vec<Vec<(usize, f32)>> = vec![Vec::new()];
    let mut widths_of_lines = vec![0.0f32];
    for (i, w) in widths.iter().enumerate() {
        let Some(w) = *w else { continue };
        let line = lines.len() - 1;
        let at = if lines[line].is_empty() {
            0.0
        } else {
            widths_of_lines[line] + m.space
        };
        if at + w > limit && !lines[line].is_empty() {
            lines.push(vec![(i, 0.0)]);
            widths_of_lines.push(w);
        } else {
            lines[line].push((i, at));
            widths_of_lines[line] = at + w;
        }
    }
    let width = widths_of_lines.iter().cloned().fold(0.0, f32::max);
    let height = line_h * (lines.len() as f32 - 1.0) + m.cap;
    let mut words = Vec::new();
    let mut ranges = Vec::new();
    for (k, line) in lines.iter().enumerate() {
        let start = words.len();
        let left = match align {
            Align::Center => -widths_of_lines[k] * 0.5,
            Align::Left => -width * 0.5,
        };
        // Baselines: the block's capitals are centred on its origin.
        let baseline = -height * 0.5 + m.cap + line_h * k as f32;
        for &(i, x) in line {
            words.push((i, [left + x, baseline]));
        }
        ranges.push(start..words.len());
    }
    Flow {
        words,
        lines: ranges,
        width,
        height,
    }
}

fn rand(seed: u32, i: u32) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A unit direction, one of eight, for words flying in.
fn direction(seed: u32, i: u32) -> [f32; 2] {
    let k = (rand(seed, i) * 8.0) as u32 % 8;
    let a = k as f32 * std::f32::consts::FRAC_PI_4;
    [a.cos(), a.sin()]
}

/// A neon tube catching: on, off, on, dim, on.
fn flicker(age: f32) -> f32 {
    match age {
        a if a < 0.04 => a.max(0.0) / 0.04,
        a if a < 0.08 => 0.25,
        a if a < 0.13 => 1.0,
        a if a < 0.17 => 0.55,
        _ => 1.0,
    }
}

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}

fn ease_in_out_sine(x: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * x).cos()
}

fn ease_in_out_cubic(x: f32) -> f32 {
    let x = clamp01(x);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

fn ease_out_expo(x: f32) -> f32 {
    let x = clamp01(x);
    if x >= 1.0 {
        1.0
    } else {
        1.0 - 2f32.powf(-10.0 * x)
    }
}

fn ease_out_back(x: f32) -> f32 {
    let x = clamp01(x);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

fn ease_out_bounce(x: f32) -> f32 {
    let x = clamp01(x);
    let (n, d) = (7.5625, 2.75);
    if x < 1.0 / d {
        n * x * x
    } else if x < 2.0 / d {
        let x = x - 1.5 / d;
        n * x * x + 0.75
    } else if x < 2.5 / d {
        let x = x - 2.25 / d;
        n * x * x + 0.9375
    } else {
        let x = x - 2.625 / d;
        n * x * x + 0.984375
    }
}

/// 0 → 1 → 0 over `x` in 0..1.
fn tent(x: f32) -> f32 {
    1.0 - (clamp01(x) * 2.0 - 1.0).abs()
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn with_alpha(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (luma(a) - luma(b)).abs()
        + ((a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()) * 0.15
}

/// Backdrops busy enough under the words that type set straight on them needs a halo.
fn haloed(back: Back) -> bool {
    back.pictured() && back != Back::Blur
}

/// Relative luminance of a straight sRGB colour.
fn lum(c: [f32; 3]) -> f32 {
    let f = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// The contrast ratio of two colours, 1 to 21.
fn ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `want`, shaded toward black on a light stage or toward white on a dark one until its
/// contrast with `on` reaches `min`, keeping its hue as long as it can.
fn legible(want: [f32; 3], on: [f32; 3], min: f32) -> [f32; 3] {
    if ratio(want, on) >= min {
        return want;
    }
    let toward = if ratio([0.0; 3], on) >= ratio([1.0; 3], on) { [0.0; 3] } else { [1.0; 3] };
    for k in 1..=10 {
        let c = mix(want, toward, k as f32 * 0.1);
        if ratio(c, on) >= min {
            return c;
        }
    }
    toward
}

/// Whichever of `a` and `b` stands out more against `on`.
fn contrast(on: [f32; 3], a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    if (luma(a) - luma(on)).abs() >= (luma(b) - luma(on)).abs() {
        a
    } else {
        b
    }
}

/// `want` if it reads on `on`, else the palette's paper or a near black, whichever reads.
fn readable(want: [f32; 3], on: [f32; 3], pal: &Palette) -> [f32; 3] {
    if distance(want, on) >= 0.35 {
        want
    } else {
        contrast(on, pal.paper, [0.05, 0.05, 0.06])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sung layout with every backdrop, word effect and look, at the start, middle and
    /// end of each shot: no frame may hold a number that is not finite, nor more quads than a
    /// frame can afford.
    #[test]
    fn every_layout_back_and_effect_composes_cleanly() {
        use crate::ipc::{LyricLine, LyricsPayload, LyricsStatus};
        use super::super::director::{direct, FilmInput};
        const BACKS: [Back; 19] = [
            Back::Image, Back::Solid, Back::Duotone, Back::Halftone, Back::Xerox, Back::Poster,
            Back::Blur, Back::Split, Back::Paper, Back::Rays, Back::Aura, Back::Stripes,
            Back::Grid, Back::Stars, Back::Checker, Back::Collage, Back::Tunnel, Back::Screen,
            Back::Smoke,
        ];
        const FXS: [Fx; 16] = [
            Fx::None, Fx::Fall, Fx::Rise, Fx::Shake, Fx::Spin, Fx::Stretch, Fx::Glitch,
            Fx::Flicker, Fx::Melt, Fx::Burn, Fx::Freeze, Fx::Explode, Fx::Wave, Fx::Big,
            Fx::Small, Fx::Echo,
        ];
        let lines = [
            "Fire",
            "Monster",
            "Ooooh",
            "We are velvet static tonight",
            "Burn it down, burn it down (yeah)",
            "Counting every dollar like the rent is something I can keep",
            "I write your name in the margins of the Sunday paper every week, every year, every time",
            "Supercalifragilisticexpialidocious",
            "$uicideboy$ — 100% #1",
        ];
        let payload = LyricsPayload {
            track_id: "test".into(),
            status: LyricsStatus::Synced,
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, text)| LyricLine {
                    start_ms: 3000 + i as u64 * 2600,
                    end_ms: 0,
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
        };
        let art = crate::cover::placeholder();
        let duration = 3.0 + lines.len() as f32 * 2.6 + 6.0;
        let base = direct(&FilmInput {
            track_id: "test",
            title: "Test Song",
            artist: "Test Artist",
            album: "Test Album",
            duration,
            lyrics: &payload,
            cover: Some(&art),
            analysis: None,
            hearing: None,
            genres: &[],
            pictures: &[],
            look: None,
        });
        let mut text = TextEngine::new();
        let mut composer = Composer::new();
        let options = Options::default();
        let mut worst = (0usize, String::new());
        for (k, layout) in Layout::SUNG.iter().enumerate() {
            let mut film = base.clone();
            film.look = Look::ALL[k % Look::ALL.len()];
            for (j, shot) in film.shots.iter_mut().enumerate() {
                if shot.words.is_empty() || !Layout::SUNG.contains(&shot.layout) {
                    continue;
                }
                shot.layout = *layout;
                shot.back = Some(BACKS[(k + j) % BACKS.len()]);
                for (i, word) in shot.words.iter_mut().enumerate() {
                    word.fx = FXS[(k + j + i) % FXS.len()];
                    word.emphasis = i % 3 == 0;
                }
            }
            for shot in &film.shots {
                for f in [0.0, 0.31, 0.62, 0.97] {
                    let t = shot.start + (shot.end - shot.start) * f;
                    for size in [[1920.0, 1080.0], [720.0, 1280.0]] {
                        composer.compose(&film, &mut text, t, size, &options);
                        let what = format!("{layout:?} on {:?} at {t:.2}s in {size:?}", shot.back);
                        for q in &composer.instances {
                            let numbers = q
                                .center
                                .iter()
                                .chain(&q.size)
                                .chain(&q.xform)
                                .chain(&q.color)
                                .chain(&q.color2)
                                .chain(&q.uv)
                                .chain(&q.params)
                                .chain(&q.fx);
                            for v in numbers {
                                assert!(v.is_finite(), "{what}: a quad holds {v}: {q:?}");
                            }
                        }
                        if composer.instances.len() > worst.0 {
                            worst = (composer.instances.len(), what);
                        }
                    }
                }
            }
        }
        let overridden = base.shots.iter().filter(|s| !s.words.is_empty() && Layout::SUNG.contains(&s.layout)).count();
        assert!(overridden >= 6, "only {overridden} sung shots to try");
        eprintln!("most quads in a frame: {} ({})", worst.0, worst.1);
        assert!(worst.0 <= 3000, "too many quads: {} ({})", worst.0, worst.1);
    }

    #[test]
    fn display_keeps_symbols_that_belong_to_the_word() {
        assert_eq!(display(Face::Anton, "$uicideboy$,"), "$UICIDEBOY$");
        assert_eq!(display(Face::DmSerif, "#1"), "#1");
        assert_eq!(display(Face::DmSerif, "100%."), "100%");
        assert_eq!(display(Face::DmSerif, "A$AP"), "A$AP");
        assert_eq!(display(Face::DmSerif, "(yeah)"), "yeah");
        assert_eq!(display(Face::DmSerif, "¿qué?"), "qué?");
    }

    fn shape(width: f32) -> Option<Arc<Shape>> {
        Some(Arc::new(Shape {
            glyphs: Vec::new(),
            ink: [0.0, 0.0, width, 90.0],
        }))
    }

    #[test]
    fn fit_balances_lines_and_respects_the_box() {
        let m = Metrics {
            baseline: 100.0,
            cap: 90.0,
            space: 30.0,
        };
        let shapes: Vec<_> = (0..6).map(|_| shape(200.0)).collect();
        let (flow, s) = fit(&shapes, m, 1000.0, 800.0, 3, 400.0, Align::Center).unwrap();
        assert!(flow.width * s <= 1000.0 + 1e-3);
        assert!(flow.height * s <= 800.0 + 1e-3);
        assert!(flow.lines.len() >= 2);
    }

    #[test]
    fn current_shot_is_the_last_started() {
        let shot = |start: f32| Shot {
            start,
            end: start + 1.0,
            layout: Layout::Stack,
            words: Vec::new(),
            breaks: Vec::new(),
            seed: 0,
            energy: 0.5,
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: Face::Anton,
            ink: Slot::Ink,
            accent: Slot::Hot,
            icon: None,
            back: None,
            picture: 0,
            adlibs: Vec::new(),
            page: PagePlan::default(),
            heavy: false,
        };
        let shots = [shot(0.0), shot(2.0), shot(5.0)];
        assert_eq!(current_shot(&shots, -1.0), 0);
        assert_eq!(current_shot(&shots, 1.0), 0);
        assert_eq!(current_shot(&shots, 2.0), 1);
        assert_eq!(current_shot(&shots, 9.0), 2);
    }

    #[test]
    fn legible_colours_reach_their_contrast() {
        let stages = [[0.9, 0.65, 0.58], [0.05, 0.05, 0.08], [0.5, 0.5, 0.5], [1.0; 3], [0.2, 0.6, 0.9]];
        let wants = [[0.5, 0.85, 0.95], [1.0, 0.4, 0.1], [0.9, 0.9, 0.2], [0.2, 0.2, 0.2], [0.6, 0.6, 0.65]];
        for on in stages {
            for want in wants {
                let got = legible(want, on, 3.0);
                assert!(ratio(got, on) >= 2.999, "{want:?} on {on:?} became {got:?}");
                if ratio(want, on) >= 3.0 {
                    assert_eq!(got, want, "a colour that reads is left alone");
                }
            }
        }
    }

    #[test]
    fn eases_land_on_their_ends() {
        for f in [
            ease_out_cubic,
            ease_in_out_cubic,
            ease_out_expo,
            ease_out_back,
            ease_out_bounce,
        ] {
            assert!(f(0.0).abs() < 1e-4);
            assert!((f(1.0) - 1.0).abs() < 1e-4);
        }
        assert!(tent(0.5) > 0.99 && tent(0.0) < 1e-4 && tent(1.0) < 1e-4);
    }

    /// A film made before the song was heard puts its words on the beat once it is heard
    /// live: all but each line's first, which keeps the lyrics' own time.
    #[test]
    fn words_land_on_a_beat_heard_live() {
        use crate::ipc::{LyricLine, LyricsPayload, LyricsStatus};
        use super::super::director::{direct, FilmInput};
        let lines = ["one two three four five six seven", "and back again we go"];
        let payload = LyricsPayload {
            track_id: "live".into(),
            status: LyricsStatus::Synced,
            lines: lines
                .iter()
                .enumerate()
                .map(|(i, text)| LyricLine {
                    start_ms: 2_030 + i as u64 * 4_000,
                    end_ms: 0,
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
        };
        let film = direct(&FilmInput {
            track_id: "live",
            title: "Live",
            artist: "Someone",
            album: "Album",
            duration: 14.0,
            lyrics: &payload,
            cover: None,
            analysis: None,
            hearing: None,
            genres: &[],
            pictures: &[],
            look: None,
        });
        assert_ne!(film.music.source, Source::Audio);
        let (beats, downbeats) = super::super::music::grid(0.5, 0.0, 14.0);
        let mut composer = Composer::new();
        composer.live = Some(Arc::new(Music {
            source: Source::Audio,
            tempo: 120.0,
            beats,
            downbeats,
            ..Music::default()
        }));
        let mut text = TextEngine::new();
        let t = 2.5;
        let index = current_shot(&film.shots, t);
        composer.compose(&film, &mut text, t, [640.0, 360.0], &Options::default());
        let (_, shot) = composer.retimed.as_ref().expect("the shot was retimed");
        let before = &film.shots[index];
        assert_eq!(shot.words[0].at, before.words[0].at);
        let on = shot.words[1..]
            .iter()
            .filter(|w| ((w.at / 0.25).round() * 0.25 - w.at).abs() < 1e-3)
            .count();
        assert!(on * 2 >= shot.words.len() - 1, "{on} of {} on the grid", shot.words.len() - 1);
        for pair in shot.words.windows(2) {
            assert!(pair[1].at > pair[0].at);
        }
    }
}
