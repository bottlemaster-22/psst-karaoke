//! What is on screen and how it moves. The scene owns the springs and the layout; each frame it
//! fills a few hundred bytes of line states and a handful of shapes for the renderer. Glyph
//! instances are rebuilt only when text or layout changes, never per frame.

use cosmic_text::Weight;

use crate::{
    gpu::{
        shape, Globals, GlyphInstance, LineState, ShapeInstance, FLAG_COLOR, FLAG_STATIC,
        MAX_LINES, UI_SLOTS,
    },
    ipc::{LyricsPayload, LyricsStatus, TrackInfo},
    model::{Focus, Line, Song},
    spring::Spring,
    text::{TextBlock, TextEngine, TextStyle},
};

const SLOT_TITLE: usize = 0;
const SLOT_ARTIST: usize = 1;
const SLOT_ELAPSED: usize = 2;
const SLOT_REMAINING: usize = 3;
const SLOT_MESSAGE: usize = 4;
const SLOT_TOAST: usize = 5;
const SLOT_HELP_KEYS: usize = 6;
const SLOT_HELP_TEXT: usize = 7;

const DIRTY_TRACK: u8 = 1;
const DIRTY_TIMES: u8 = 2;
const DIRTY_MESSAGE: u8 = 4;
const DIRTY_TOAST: u8 = 8;
const DIRTY_HELP: u8 = 16;
const DIRTY_LABELS: u8 = 31;

/// How long the "loading" message waits before showing: lyrics usually beat it.
const LOADING_DELAY: f64 = 0.7;
/// Free scrolling of synced lyrics ends this long after the last scroll.
const FREE_SCROLL_TIME: f64 = 3.0;

const HELP: &[(&str, &str)] = &[
    ("Space", "Play or pause"),
    ("Left / Right", "Seek 5 seconds"),
    ("Shift + Left / Right", "Previous or next track"),
    ("Up / Down", "Previous or next line"),
    ("Click a line", "Jump to it"),
    ("F, F11, double-click", "Fullscreen"),
    ("T", "Keep on top"),
    ("[ and ]", "Lyrics earlier or later"),
    ("L", "Frame rate cap"),
    ("H", "Show or hide this"),
];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn contains(&self, x: f32, y: f32, slop: f32) -> bool {
        x >= self.x - slop
            && x <= self.x + self.w + slop
            && y >= self.y - slop
            && y <= self.y + self.h + slop
    }

    fn grow(&self, by: f32) -> Rect {
        Rect::new(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }

    fn arr(&self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    None,
    Button(Button),
    /// The progress bar, at a fraction of the track.
    Bar(f32),
    Line(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// To a point in the audio, seconds.
    Seek(f64),
    /// To a point in the lyrics' own time (the audio time minus any offset), seconds.
    SeekLyric(f64),
    PlayPause,
    Next,
    Previous,
}

/// How often the window needs new frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// Nothing moves: draw nothing until something happens.
    Idle,
    /// Only slow motion (backdrop, progress bar, interlude dots): a low frame rate looks the same.
    Ambient,
    /// Words are being sung or something is animating.
    Full,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Wide windows: cover and controls on the left, lyrics on the right.
    pub cinema: bool,
    pub column_x: f32,
    pub column_w: f32,
    /// Where the current line sits.
    pub anchor: f32,
    /// Top of the lyrics area.
    pub top: f32,
    pub font: f32,
    pub line_height: f32,
    pub gap: f32,
    /// Lines fade in over fade[0]..fade[1] and out over fade[2]..fade[3] (y, pixels).
    pub fade: [f32; 4],
    /// The most blur a distant line gets; kept inside the glyphs' distance-field reach.
    pub max_blur: f32,
    pub cover: Rect,
    pub cover_radius: f32,
    pub title: Rect,
    pub title_size: f32,
    pub artist_y: f32,
    pub artist_size: f32,
    pub bar: Rect,
    pub times_y: f32,
    pub time_size: f32,
    pub buttons: [Rect; 3],
    pub dot: f32,
}

impl Layout {
    pub fn compute(width: f32, height: f32, s: f32) -> Layout {
        Self::compute_scaled(width, height, s, 1.0)
    }

    /// `text` scales the lyrics alone, for the text size setting.
    pub fn compute_scaled(width: f32, height: f32, s: f32, text: f32) -> Layout {
        let (w, h) = (width.max(1.0), height.max(1.0));
        let mut l = Layout {
            cinema: w >= h * 1.2 && w >= 760.0 * s,
            time_size: (12.5 * s).round(),
            ..Layout::default()
        };
        if l.cinema {
            let pad = 40.0 * s;
            let panel = (w * 0.4).clamp(320.0 * s, 640.0 * s);
            let cover = (panel - 2.0 * pad).min(h * 0.48).max(120.0 * s).round();
            l.title_size = (cover * 0.068).clamp(17.0 * s, 30.0 * s).round();
            l.artist_size = (l.title_size * 0.78).round();
            let block = cover
                + 22.0 * s
                + l.title_size * 1.25
                + l.artist_size * 1.35
                + 20.0 * s
                + 4.0 * s
                + 24.0 * s
                + 56.0 * s;
            let top = ((h - block) * 0.45).max(24.0 * s).round();
            let cx = (panel * 0.5 + 12.0 * s).round();
            l.cover = Rect::new(cx - cover * 0.5, top, cover, cover);
            l.cover_radius = 14.0 * s;
            l.title = Rect::new(
                l.cover.x,
                (l.cover.y + cover + 22.0 * s).round(),
                cover,
                l.title_size,
            );
            l.artist_y = (l.title.y + l.title_size * 1.25).round();
            l.bar = Rect::new(
                l.cover.x,
                (l.artist_y + l.artist_size * 1.35 + 20.0 * s).round(),
                cover,
                (4.0 * s).round(),
            );
            l.times_y = (l.bar.y + l.bar.h + 8.0 * s).round();
            let row = l.times_y + l.time_size + 36.0 * s;
            let play = 46.0 * s;
            let side = 28.0 * s;
            l.buttons = [
                Rect::new(cx - 78.0 * s - side * 0.5, row - side * 0.5, side, side),
                Rect::new(cx - play * 0.5, row - play * 0.5, play, play),
                Rect::new(cx + 78.0 * s - side * 0.5, row - side * 0.5, side, side),
            ];
            l.column_x = (panel + 28.0 * s).round();
            l.column_w = (w - l.column_x - 56.0 * s).max(120.0 * s);
            l.anchor = (h * 0.36).round();
            l.top = 0.0;
            l.fade = [h * 0.03, h * 0.2, h * 0.8, h * 0.985];
        } else {
            let pad = 20.0 * s;
            let thumb = (46.0 * s).round();
            l.cover = Rect::new(pad, pad, thumb, thumb);
            l.cover_radius = 7.0 * s;
            l.title_size = (15.5 * s).round();
            l.artist_size = (13.0 * s).round();
            let text_x = pad + thumb + 12.0 * s;
            let next = w - pad - 14.0 * s;
            let play = next - 46.0 * s;
            let previous = play - 46.0 * s;
            let cy = pad + thumb * 0.5;
            let side = 22.0 * s;
            let big = 30.0 * s;
            l.buttons = [
                Rect::new(previous - side * 0.5, cy - side * 0.5, side, side),
                Rect::new(play - big * 0.5, cy - big * 0.5, big, big),
                Rect::new(next - side * 0.5, cy - side * 0.5, side, side),
            ];
            l.title = Rect::new(
                text_x.round(),
                (pad + 3.0 * s).round(),
                (previous - side - 16.0 * s - text_x).max(40.0 * s),
                l.title_size,
            );
            l.artist_y = (l.title.y + 21.0 * s).round();
            l.bar = Rect::new(
                pad,
                (h - pad * 0.7 - 3.0 * s).round(),
                w - 2.0 * pad,
                (3.0 * s).round(),
            );
            l.times_y = (l.bar.y - 20.0 * s).round();
            let header = pad + thumb + 14.0 * s;
            l.column_x = (pad + 4.0 * s).round();
            l.column_w = (w - 2.0 * l.column_x).max(100.0 * s);
            l.top = header;
            l.anchor = (header + (h - header) * 0.28).round();
            l.fade = [
                header - 2.0 * s,
                header + h * 0.1,
                h * 0.78,
                l.times_y - 4.0 * s,
            ];
        }
        // Whole steps of 2 px, so resizing a window rarely changes the size of the text.
        let font =
            (l.column_w * 0.062).min(h * 0.07).clamp(20.0 * s, 62.0 * s) * text.clamp(0.6, 1.6);
        l.font = (font * 0.5).round() * 2.0;
        l.line_height = (l.font * 1.16).round();
        l.gap = (l.font * 0.55).round();
        l.dot = (l.font * 0.3).round();
        l.max_blur = 0.7 * crate::text::tile_pad(l.font) as f32;
        l
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    Line(usize),
    Interlude(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum LyricsState {
    /// No track.
    Nothing,
    /// Asked for, not here yet.
    Waiting {
        since: f64,
    },
    Ready(LyricsStatus),
}

struct LineView {
    height: f32,
    y: Spring,
    opacity: Spring,
    blur: Spring,
    scale: Spring,
    active: Spring,
    release_at: f64,
    /// Fading in after new lyrics arrived; held back until released.
    entering: bool,
}

impl LineView {
    fn new(height: f32) -> Self {
        Self {
            height,
            y: Spring::new(0.0, 1.25, 0.82),
            opacity: Spring::new(0.0, 2.2, 1.0),
            blur: Spring::new(0.0, 2.2, 1.0),
            scale: Spring::new(0.965, 2.2, 1.0),
            active: Spring::new(0.0, 2.6, 1.0),
            release_at: 0.0,
            entering: false,
        }
    }
}

struct InterludeView {
    y: Spring,
    open: Spring,
    release_at: f64,
}

pub struct Scene {
    layout: Layout,
    width: f32,
    height: f32,
    scale: f32,

    track: Option<TrackInfo>,
    duration: f64,
    song: Song,
    lyrics: LyricsState,
    lines: Vec<LineView>,
    interludes: Vec<InterludeView>,
    positions: Vec<f32>,
    interlude_positions: Vec<f32>,
    focus: Focus,
    anchor: Anchor,
    /// Jump straight to the resting layout (after a resize).
    snap: bool,
    /// New lyrics: let them rise in.
    entrance: bool,

    free_scroll: Spring,
    free_until: f64,
    scroll_range: (f32, f32),

    pointer: Option<(f32, f32)>,
    hover: Target,
    hover_glow: [Spring; 4],
    controls: Spring,
    /// The mouse moved lately, so the controls should show.
    controls_wanted: bool,
    toast: Option<(String, f64)>,
    help: bool,
    label_alpha: [Spring; UI_SLOTS],
    label_pos: [(f32, f32); UI_SLOTS],
    label_size: [(f32, f32); UI_SLOTS],
    label_slots: [Vec<GlyphInstance>; UI_SLOTS],
    label_glyphs: Vec<GlyphInstance>,
    message_shown: bool,

    art_mix: Spring,
    accent: [f32; 3],
    accent_before: [f32; 3],
    luma: f32,
    luma_before: f32,

    playing: bool,
    wall: f64,
    backdrop_time: f64,
    shown_seconds: (i64, i64),
    animating: bool,
    backdrop_moved: bool,

    lyric_glyphs: Vec<GlyphInstance>,
    /// The lyric glyph instances changed: upload them again.
    pub lyrics_changed: bool,
    /// The label glyph instances changed: upload them again.
    pub labels_changed: bool,
    lyrics_dirty: bool,
    text_scale: f32,
    center: bool,
    dirty: u8,

    line_states: Vec<LineState>,
    shapes: Vec<ShapeInstance>,
    overlay_from: usize,
}

impl Scene {
    pub fn new(width: f32, height: f32, scale: f32) -> Self {
        let fade = |v: f32| Spring::new(v, 2.4, 1.0);
        Self {
            layout: Layout::compute(width, height, scale),
            text_scale: 1.0,
            center: false,
            width,
            height,
            scale,
            track: None,
            duration: 0.0,
            song: Song::default(),
            lyrics: LyricsState::Nothing,
            lines: Vec::new(),
            interludes: Vec::new(),
            positions: Vec::new(),
            interlude_positions: Vec::new(),
            focus: Focus::None,
            anchor: Anchor::Line(0),
            snap: true,
            entrance: false,
            free_scroll: Spring::new(0.0, 2.4, 1.0),
            free_until: 0.0,
            scroll_range: (0.0, 0.0),
            pointer: None,
            hover: Target::None,
            hover_glow: [fade(0.0), fade(0.0), fade(0.0), fade(0.0)],
            controls: Spring::new(1.0, 1.8, 1.0),
            controls_wanted: true,
            toast: None,
            help: false,
            label_alpha: std::array::from_fn(|_| fade(0.0)),
            label_pos: [(0.0, 0.0); UI_SLOTS],
            label_size: [(0.0, 0.0); UI_SLOTS],
            label_slots: std::array::from_fn(|_| Vec::new()),
            label_glyphs: Vec::new(),
            message_shown: false,
            art_mix: Spring::new(1.0, 0.9, 1.0),
            accent: [1.0; 3],
            accent_before: [1.0; 3],
            luma: 0.3,
            luma_before: 0.3,
            playing: false,
            wall: 0.0,
            backdrop_time: 0.0,
            shown_seconds: (-1, -1),
            animating: true,
            backdrop_moved: true,
            lyric_glyphs: Vec::new(),
            lyrics_changed: true,
            labels_changed: true,
            lyrics_dirty: true,
            dirty: DIRTY_LABELS,
            line_states: vec![LineState::default(); MAX_LINES],
            shapes: Vec::with_capacity(32),
            overlay_from: 0,
        }
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        if (width, height, scale) == (self.width, self.height, self.scale) {
            return;
        }
        let old = (self.layout.font, self.layout.column_w);
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.layout = Layout::compute_scaled(width, height, scale, self.text_scale);
        if (self.layout.font, self.layout.column_w) != old {
            self.lyrics_dirty = true;
        }
        self.dirty = DIRTY_LABELS;
        self.snap = true;
        self.animating = true;
        self.backdrop_moved = true;
    }

    /// Lyrics text size (1 is the default) and whether lines are centred.
    pub fn set_text_style(&mut self, scale: f32, center: bool) {
        if (scale, center) == (self.text_scale, self.center) {
            return;
        }
        self.text_scale = scale;
        self.center = center;
        self.layout = Layout::compute_scaled(self.width, self.height, self.scale, scale);
        self.lyrics_dirty = true;
        self.dirty = DIRTY_LABELS;
        self.snap = true;
        self.animating = true;
    }

    pub fn set_track(&mut self, track: Option<TrackInfo>) {
        let same = match (&self.track, &track) {
            (Some(a), Some(b)) => a.id == b.id,
            (None, None) => true,
            _ => false,
        };
        if same {
            if let (Some(current), Some(new)) = (&mut self.track, track) {
                if *current != new {
                    self.duration = new.duration_ms as f64 / 1000.0;
                    *current = new;
                    self.dirty |= DIRTY_TRACK | DIRTY_TIMES;
                    self.animating = true;
                }
            }
            return;
        }
        self.duration = track
            .as_ref()
            .map_or(0.0, |t| t.duration_ms as f64 / 1000.0);
        self.lyrics = if track.is_some() {
            LyricsState::Waiting { since: self.wall }
        } else {
            LyricsState::Nothing
        };
        self.track = track;
        self.song = Song::default();
        self.focus = Focus::None;
        self.anchor = Anchor::Line(0);
        self.free_scroll.snap(0.0);
        self.free_until = 0.0;
        self.message_shown = false;
        self.shown_seconds = (-1, -1);
        self.lyrics_dirty = true;
        self.dirty = DIRTY_LABELS;
        self.animating = true;
    }

    pub fn track_id(&self) -> Option<&str> {
        self.track.as_ref().map(|t| t.id.as_str())
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    pub fn set_lyrics(&mut self, payload: &LyricsPayload) {
        if self.track_id() != Some(payload.track_id.as_str()) {
            return;
        }
        self.song = Song::build(payload.status, &payload.lines, self.duration);
        let status = if self.song.lines.is_empty() {
            LyricsStatus::Missing
        } else if self.song.synced {
            LyricsStatus::Synced
        } else {
            LyricsStatus::Unsynced
        };
        self.lyrics = LyricsState::Ready(status);
        self.focus = Focus::None;
        self.anchor = Anchor::Line(0);
        self.free_scroll.snap(0.0);
        self.free_until = 0.0;
        self.lines.clear();
        self.lyrics_dirty = true;
        self.entrance = true;
        self.dirty |= DIRTY_MESSAGE;
        self.animating = true;
    }

    /// Colours of new cover art; the renderer crossfades to it.
    pub fn set_art(&mut self, accent: [f32; 3], luma: f32) {
        self.accent_before = self.mixed_accent();
        self.luma_before = self.mixed_luma();
        self.accent = accent;
        self.luma = luma;
        self.art_mix.snap(0.0);
        self.art_mix.target = 1.0;
        self.animating = true;
        self.backdrop_moved = true;
    }

    fn mixed_accent(&self) -> [f32; 3] {
        let t = self.art_mix.value.clamp(0.0, 1.0);
        std::array::from_fn(|i| {
            self.accent_before[i] + (self.accent[i] - self.accent_before[i]) * t
        })
    }

    fn mixed_luma(&self) -> f32 {
        let t = self.art_mix.value.clamp(0.0, 1.0);
        self.luma_before + (self.luma - self.luma_before) * t
    }

    pub fn set_playing(&mut self, playing: bool) {
        if self.playing != playing {
            self.playing = playing;
            // The play button changes.
            self.animating = true;
            self.aim_controls();
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), self.wall + 1.8));
        self.dirty |= DIRTY_TOAST;
        self.animating = true;
    }

    pub fn toggle_help(&mut self) {
        self.help = !self.help;
        self.dirty |= DIRTY_HELP;
        self.animating = true;
    }

    pub fn help_visible(&self) -> bool {
        self.help
    }

    pub fn set_controls_visible(&mut self, visible: bool) {
        self.controls_wanted = visible;
        self.aim_controls();
    }

    /// The controls show while the mouse moves, and always while paused, so a pause can be
    /// seen at a glance.
    fn aim_controls(&mut self) {
        let target = if self.controls_wanted || !self.playing {
            1.0
        } else {
            0.0
        };
        if self.controls.target != target {
            self.controls.target = target;
            self.animating = true;
        }
    }

    /// Start time of the line `step` lines away from the one at `t`.
    pub fn line_start_from(&self, t: f64, step: i32) -> Option<f64> {
        if !self.song.synced || self.song.lines.is_empty() {
            return None;
        }
        let current = self.song.lines.partition_point(|l| l.start <= t + 0.05) as i64 - 1;
        let target = (current + step as i64).clamp(0, self.song.lines.len() as i64 - 1) as usize;
        Some(self.song.lines[target].start)
    }

    // Input.

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
        self.update_hover();
    }

    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.update_hover();
    }

    fn update_hover(&mut self) {
        let hover = match self.pointer {
            Some((x, y)) => self.hit(x, y),
            None => Target::None,
        };
        if hover != self.hover {
            self.hover = hover;
            self.animating = true;
        }
    }

    pub fn hovering_clickable(&self) -> bool {
        self.hover != Target::None
    }

    pub fn click(&mut self, x: f32, y: f32) -> Option<Action> {
        if self.help {
            self.toggle_help();
            return None;
        }
        match self.hit(x, y) {
            Target::None => None,
            Target::Button(Button::Previous) => Some(Action::Previous),
            Target::Button(Button::PlayPause) => Some(Action::PlayPause),
            Target::Button(Button::Next) => Some(Action::Next),
            Target::Bar(fraction) => Some(Action::Seek(fraction as f64 * self.duration)),
            Target::Line(index) => {
                self.end_free_scroll();
                Some(Action::SeekLyric(self.song.lines[index].start))
            }
        }
    }

    /// Wheel or touchpad scrolling, in pixels: positive moves the text down, to earlier lines.
    pub fn scroll(&mut self, delta: f32) {
        if self.song.lines.is_empty() {
            return;
        }
        let (low, high) = self.scroll_range;
        self.free_scroll.target = (self.free_scroll.target + delta).clamp(low, high);
        if self.song.synced {
            self.free_until = self.wall + FREE_SCROLL_TIME;
        }
        self.animating = true;
    }

    fn end_free_scroll(&mut self) {
        if self.song.synced {
            self.free_until = 0.0;
            self.free_scroll.target = 0.0;
            self.animating = true;
        }
    }

    fn hit(&self, x: f32, y: f32) -> Target {
        if self.help {
            return Target::None;
        }
        let l = &self.layout;
        let s = self.scale;
        if self.track.is_some() {
            if self.controls.value > 0.3 {
                let buttons = [Button::Previous, Button::PlayPause, Button::Next];
                for (rect, button) in l.buttons.iter().zip(buttons) {
                    if rect.contains(x, y, 8.0 * s) {
                        return Target::Button(button);
                    }
                }
            }
            if self.duration > 0.0 && l.bar.contains(x, y, 9.0 * s) {
                return Target::Bar(((x - l.bar.x) / l.bar.w).clamp(0.0, 1.0));
            }
        }
        let in_column = x >= l.column_x - 12.0 * s && x <= l.column_x + l.column_w + 12.0 * s;
        if self.song.synced && in_column && y >= l.fade[0] && y <= l.fade[3] {
            for (index, view) in self.lines.iter().enumerate() {
                let middle = view.y.value + view.height * 0.5;
                let half = view.height * view.scale.value * 0.5 + l.gap * 0.5;
                if (y - middle).abs() < half && view.opacity.value > 0.05 {
                    return Target::Line(index);
                }
            }
        }
        Target::None
    }

    // Frames.

    /// Advances the scene to `song_t` (seconds into the track) at `wall` (seconds since start).
    pub fn update(&mut self, text: &mut TextEngine, wall: f64, song_t: f64, dt: f32) {
        self.wall = wall;
        let dt = dt.clamp(0.0, 0.1);
        self.backdrop_moved = self.playing;
        if self.playing {
            self.backdrop_time += dt as f64;
        }

        if let Some((_, until)) = &self.toast {
            if wall > *until {
                self.toast = None;
                self.dirty |= DIRTY_TOAST;
            }
        }
        if let LyricsState::Waiting { since } = self.lyrics {
            if !self.message_shown && wall - since >= LOADING_DELAY {
                self.dirty |= DIRTY_MESSAGE;
            }
        }
        if self.track.is_some() && self.duration > 0.0 {
            let t = song_t.clamp(0.0, self.duration);
            let shown = (t.floor() as i64, (self.duration - t).ceil() as i64);
            if shown != self.shown_seconds {
                self.shown_seconds = shown;
                self.dirty |= DIRTY_TIMES;
            }
        }
        if self.lyrics_dirty || self.dirty != 0 {
            self.rebuild(text);
        }

        let focus = self.song.focus_at(song_t);
        if focus != self.focus {
            self.change_focus(focus);
        }
        if self.free_until > 0.0 && wall >= self.free_until {
            self.end_free_scroll();
        }

        let mut moving = self.place(dt);
        moving |= self.step_ui(dt);
        self.animating = moving;
        // Lines move under a still pointer.
        if self.pointer.is_some() {
            self.update_hover();
        }
        self.build_shapes();
    }

    /// How fast frames must come at `song_t`.
    pub fn need(&self, song_t: f64) -> Need {
        if self.animating {
            return Need::Full;
        }
        if !self.playing {
            return Need::Idle;
        }
        if let Focus::Line(index) = self.focus {
            let line = &self.song.lines[index];
            if song_t >= line.start - 0.05 && song_t < line.end + 0.7 {
                return Need::Full;
            }
        }
        Need::Ambient
    }

    /// The next moment (wall seconds) something changes on its own while nothing animates.
    pub fn wake_at(&self) -> Option<f64> {
        let mut at = f64::INFINITY;
        if self.free_until > 0.0 {
            at = at.min(self.free_until);
        }
        if let Some((_, until)) = &self.toast {
            at = at.min(until + 0.001);
        }
        if let LyricsState::Waiting { since } = self.lyrics {
            if !self.message_shown {
                at = at.min(since + LOADING_DELAY);
            }
        }
        at.is_finite().then_some(at)
    }

    pub fn globals(&self, song_t: f64) -> Globals {
        let l = &self.layout;
        let luma = self.mixed_luma();
        let accent = self.mixed_accent();
        Globals {
            screen: [
                self.width,
                self.height,
                1.0 / self.width.max(1.0),
                1.0 / self.height.max(1.0),
            ],
            time: [
                (self.backdrop_time % 20_000.0) as f32,
                song_t as f32,
                self.art_mix.value.clamp(0.0, 1.0),
                self.scale,
            ],
            fill: [1.0, 1.0, 1.0, 0.42],
            glow: [accent[0], accent[1], accent[2], 0.9],
            bg: [(0.24 + luma * 0.42).clamp(0.22, 0.62), 1.3, 0.38, 1.0],
            fade: l.fade,
            text: [l.font * 0.045, l.font * 0.32, 0.0, 0.0],
            misc: [0.0; 4],
        }
    }

    pub fn line_states(&self) -> &[LineState] {
        &self.line_states[..(UI_SLOTS + self.lines.len()).min(MAX_LINES)]
    }

    pub fn shapes(&self) -> &[ShapeInstance] {
        &self.shapes
    }

    /// Shapes from this index on go above the lyrics.
    pub fn overlay_from(&self) -> usize {
        self.overlay_from
    }

    pub fn lyric_glyphs(&self) -> &[GlyphInstance] {
        &self.lyric_glyphs
    }

    pub fn label_glyphs(&self) -> &[GlyphInstance] {
        &self.label_glyphs
    }

    pub fn backdrop_moved(&self) -> bool {
        self.backdrop_moved || self.art_mix.value < 1.0
    }

    fn rebuild(&mut self, text: &mut TextEngine) {
        for _ in 0..4 {
            if self.lyrics_dirty {
                self.layout_lyrics(text);
            }
            if self.dirty != 0 {
                self.layout_labels(text, self.dirty);
            }
            if !text.atlas.overflowed {
                break;
            }
            let size = (text.atlas.size() * 2).min(text.atlas.max_size);
            log::info!("lyrics window: glyph atlas is full, starting over at {size}");
            text.atlas.reset(size);
            self.lyrics_dirty = true;
            self.dirty = DIRTY_LABELS;
        }
        self.lyrics_dirty = false;
        self.dirty = 0;
    }

    fn layout_lyrics(&mut self, text: &mut TextEngine) {
        let l = self.layout.clone();
        let style = TextStyle {
            size: l.font,
            line_height: l.line_height,
            weight: Weight::BOLD,
        };
        self.lyric_glyphs.clear();
        let karaoke = self.song.synced;
        let count = self.song.lines.len().min(MAX_LINES - UI_SLOTS);
        let keep = self.lines.len() == count;
        if !keep {
            self.lines.clear();
        }
        text.align_center = self.center;
        for index in 0..count {
            let line = &self.song.lines[index];
            let block = text.layout(&line.text, style, Some(l.column_w));
            push_line_glyphs(
                &mut self.lyric_glyphs,
                &block,
                line,
                (UI_SLOTS + index) as u32,
                karaoke,
            );
            let height = block.height.max(l.line_height);
            if keep {
                self.lines[index].height = height;
            } else {
                self.lines.push(LineView::new(height));
            }
        }
        text.align_center = false;
        if !keep || self.interludes.len() != self.song.interludes.len() {
            self.interludes = self
                .song
                .interludes
                .iter()
                .map(|_| InterludeView {
                    y: Spring::new(0.0, 1.25, 0.82),
                    open: Spring::new(0.0, 1.6, 1.0),
                    release_at: 0.0,
                })
                .collect();
        }
        self.positions.resize(self.lines.len(), 0.0);
        self.interlude_positions.resize(self.interludes.len(), 0.0);
        self.lyrics_changed = true;
    }

    fn layout_labels(&mut self, text: &mut TextEngine, mask: u8) {
        if mask & DIRTY_TRACK != 0 {
            self.layout_track(text);
        }
        if mask & DIRTY_TIMES != 0 {
            self.layout_times(text);
        }
        if mask & DIRTY_MESSAGE != 0 {
            self.layout_message(text);
        }
        if mask & DIRTY_TOAST != 0 {
            self.layout_toast(text);
        }
        if mask & DIRTY_HELP != 0 {
            self.layout_help(text);
        }
        self.label_glyphs.clear();
        for slot in &self.label_slots {
            self.label_glyphs.extend_from_slice(slot);
        }
        self.labels_changed = true;
    }

    fn layout_track(&mut self, text: &mut TextEngine) {
        let l = self.layout.clone();
        let Some(track) = self.track.clone() else {
            self.show(SLOT_TITLE, 0.0);
            self.show(SLOT_ARTIST, 0.0);
            return;
        };
        let title = TextStyle {
            size: l.title_size,
            line_height: (l.title_size * 1.25).round(),
            weight: Weight::BOLD,
        };
        let block = fit_line(text, &track.title, title, l.title.w);
        self.place_label(SLOT_TITLE, &block, l.title.x, l.title.y);
        self.show(SLOT_TITLE, 1.0);
        let artist = TextStyle {
            size: l.artist_size,
            line_height: (l.artist_size * 1.3).round(),
            weight: Weight::MEDIUM,
        };
        let block = fit_line(text, &track.artist, artist, l.title.w);
        self.place_label(SLOT_ARTIST, &block, l.title.x, l.artist_y);
        self.show(SLOT_ARTIST, 0.7);
    }

    fn layout_times(&mut self, text: &mut TextEngine) {
        let l = self.layout.clone();
        if self.track.is_none() || self.duration <= 0.0 || self.shown_seconds.0 < 0 {
            self.show(SLOT_ELAPSED, 0.0);
            self.show(SLOT_REMAINING, 0.0);
            return;
        }
        let style = TextStyle {
            size: l.time_size,
            line_height: (l.time_size * 1.3).round(),
            weight: Weight::SEMIBOLD,
        };
        let (elapsed, remaining) = self.shown_seconds;
        let block = text.layout(&clock_text(elapsed, ""), style, None);
        self.place_label(SLOT_ELAPSED, &block, l.bar.x, l.times_y);
        let block = text.layout(&clock_text(remaining, "-"), style, None);
        self.place_label(
            SLOT_REMAINING,
            &block,
            l.bar.x + l.bar.w - block.width,
            l.times_y,
        );
        self.show(SLOT_ELAPSED, 0.6);
        self.show(SLOT_REMAINING, 0.6);
    }

    fn layout_message(&mut self, text: &mut TextEngine) {
        let l = self.layout.clone();
        let s = self.scale;
        let waiting_long = matches!(self.lyrics, LyricsState::Waiting { since } if self.wall - since >= LOADING_DELAY);
        self.message_shown = waiting_long;
        let message = match self.lyrics {
            LyricsState::Nothing => Some("Play something in Psst"),
            LyricsState::Waiting { .. } if waiting_long => Some("Loading lyrics…"),
            LyricsState::Waiting { .. } => None,
            LyricsState::Ready(LyricsStatus::Missing) => Some("No lyrics for this one"),
            LyricsState::Ready(LyricsStatus::Unsynced) => Some("These lyrics aren't synced"),
            LyricsState::Ready(LyricsStatus::Synced) => None,
        };
        let Some(message) = message else {
            self.show(SLOT_MESSAGE, 0.0);
            return;
        };
        let unsynced = self.lyrics == LyricsState::Ready(LyricsStatus::Unsynced);
        let size = if unsynced { l.font * 0.4 } else { l.font * 0.8 };
        let style = TextStyle {
            size: size.round(),
            line_height: (size * 1.2).round(),
            weight: Weight::BOLD,
        };
        let block = text.layout(message, style, Some(l.column_w));
        let y = if unsynced {
            (l.top.max(l.fade[0]) + 20.0 * s).round()
        } else {
            l.anchor
        };
        self.place_label(SLOT_MESSAGE, &block, l.column_x, y);
        self.show(SLOT_MESSAGE, if unsynced { 0.5 } else { 0.55 });
    }

    fn layout_toast(&mut self, text: &mut TextEngine) {
        let s = self.scale;
        let Some((toast, _)) = self.toast.clone() else {
            self.show(SLOT_TOAST, 0.0);
            return;
        };
        let style = TextStyle {
            size: (14.0 * s).round(),
            line_height: (18.0 * s).round(),
            weight: Weight::SEMIBOLD,
        };
        let block = text.layout(&toast, style, None);
        let x = ((self.width - block.width) * 0.5).round();
        let y = (self.height - 72.0 * s).round();
        self.place_label(SLOT_TOAST, &block, x, y);
        self.show(SLOT_TOAST, 1.0);
    }

    fn layout_help(&mut self, text: &mut TextEngine) {
        let s = self.scale;
        if !self.help {
            self.show(SLOT_HELP_KEYS, 0.0);
            self.show(SLOT_HELP_TEXT, 0.0);
            return;
        }
        let style = TextStyle {
            size: (15.0 * s).round(),
            line_height: (27.0 * s).round(),
            weight: Weight::BOLD,
        };
        let keys: Vec<&str> = HELP.iter().map(|(k, _)| *k).collect();
        let what: Vec<&str> = HELP.iter().map(|(_, w)| *w).collect();
        let keys = text.layout(&keys.join("\n"), style, None);
        let what = text.layout(
            &what.join("\n"),
            TextStyle {
                weight: Weight::MEDIUM,
                ..style
            },
            None,
        );
        let gap = 28.0 * s;
        let x = ((self.width - (keys.width + gap + what.width)) * 0.5).round();
        let y = ((self.height - keys.height) * 0.5).round();
        self.place_label(SLOT_HELP_KEYS, &keys, x, y);
        self.place_label(SLOT_HELP_TEXT, &what, (x + keys.width + gap).round(), y);
        self.show(SLOT_HELP_KEYS, 1.0);
        self.show(SLOT_HELP_TEXT, 0.78);
    }

    fn show(&mut self, slot: usize, alpha: f32) {
        if self.label_alpha[slot].target != alpha {
            self.label_alpha[slot].target = alpha;
            self.animating = true;
        }
    }

    fn place_label(&mut self, slot: usize, block: &TextBlock, x: f32, y: f32) {
        self.label_pos[slot] = (x.round(), y.round());
        self.label_size[slot] = (block.width, block.height);
        let glyphs = &mut self.label_slots[slot];
        glyphs.clear();
        for glyph in &block.glyphs {
            let mut flags = FLAG_STATIC;
            if glyph.color {
                flags |= FLAG_COLOR;
            }
            glyphs.push(GlyphInstance {
                rect: glyph.rect,
                uv: glyph.uv,
                word: [0.0; 4],
                extra: [1.0, 0.0, glyph.spread, 0.0],
                meta: [slot as u32, flags, 0, 0],
            });
        }
        self.animating = true;
    }

    fn change_focus(&mut self, focus: Focus) {
        let previous = self.focus;
        self.focus = focus;
        match focus {
            Focus::Line(index) => self.anchor = Anchor::Line(index),
            Focus::Interlude(index) => self.anchor = Anchor::Interlude(index),
            Focus::None => {}
        }
        let center = self.anchor_index();
        // Seeks move everything at once; moving on to the next line ripples down the page.
        let previous_center = match previous {
            Focus::Line(index) => index as f32,
            Focus::Interlude(index) => self
                .song
                .interludes
                .get(index)
                .map_or(center, |i| i.before as f32 - 0.5),
            Focus::None => f32::INFINITY,
        };
        let jump = (center - previous_center).abs() > 2.0;
        let wall = self.wall;
        let delay = |d: f32| {
            if jump || d < 0.0 {
                wall
            } else {
                wall + (d.min(8.0) * 0.045) as f64
            }
        };
        for (index, view) in self.lines.iter_mut().enumerate() {
            if !view.entering {
                view.release_at = delay(index as f32 - center);
            }
        }
        for (index, view) in self.interludes.iter_mut().enumerate() {
            view.release_at = delay(self.song.interludes[index].before as f32 - 0.5 - center);
        }
        self.animating = true;
    }

    fn anchor_index(&self) -> f32 {
        match self.anchor {
            Anchor::Line(index) => index as f32,
            Anchor::Interlude(index) => self
                .song
                .interludes
                .get(index)
                .map_or(0.0, |i| i.before as f32 - 0.5),
        }
    }

    /// Moves lines and dots towards where they belong. Returns whether anything still moves.
    fn place(&mut self, dt: f32) -> bool {
        let l = &self.layout;
        let s = self.scale;
        let synced = self.song.synced;
        let wall = self.wall;
        let mut moving = false;

        // Interludes open while they are the focus.
        for (index, view) in self.interludes.iter_mut().enumerate() {
            view.open.target = if self.focus == Focus::Interlude(index) {
                1.0
            } else {
                0.0
            };
            view.open.step(dt);
            moving |= !view.open.settle(0.002);
        }

        // Stack everything, open interludes taking room before their line.
        let dot_block = l.dot * 1.6 + l.gap;
        let mut y = 0.0;
        let mut next = 0;
        for (index, view) in self.lines.iter().enumerate() {
            while next < self.interludes.len() && self.song.interludes[next].before == index {
                self.interlude_positions[next] = y;
                y += dot_block * self.interludes[next].open.value.clamp(0.0, 1.0);
                next += 1;
            }
            self.positions[index] = y;
            y += view.height + l.gap;
        }
        while next < self.interludes.len() {
            self.interlude_positions[next] = y;
            next += 1;
        }
        let total = y;

        let anchor_at = match self.anchor {
            Anchor::Line(index) => self.positions.get(index).copied().unwrap_or(0.0),
            Anchor::Interlude(index) => self.interlude_positions.get(index).copied().unwrap_or(0.0),
        };
        let anchor_y = if synced {
            l.anchor
        } else {
            (l.top.max(l.fade[0]) + l.font * 1.6 + 20.0 * s).round()
        };
        self.scroll_range = if synced {
            (anchor_at - total, anchor_at)
        } else {
            (-(total - (l.fade[3] - anchor_y) * 0.7).max(0.0), 0.0)
        };
        self.free_scroll.step(dt);
        moving |= !self.free_scroll.settle(0.1);
        let free = self.free_until > 0.0 || self.free_scroll.value.abs() > 1.0;
        let scroll = self.free_scroll.value;

        let center = self.anchor_index();
        let help = self.label_alpha[SLOT_HELP_KEYS].value;
        let hover_line = match self.hover {
            Target::Line(index) => Some(index),
            _ => None,
        };
        let snap = std::mem::take(&mut self.snap);
        let entrance = std::mem::take(&mut self.entrance);
        let screen = self.height;
        for (index, view) in self.lines.iter_mut().enumerate() {
            let target_y = anchor_y + self.positions[index] - anchor_at + scroll;
            let d = (index as f32 - center).abs();
            if entrance {
                view.y.snap(target_y + 36.0 * s);
                view.opacity.snap(0.0);
                view.entering = true;
                view.release_at = wall + (d.min(10.0) * 0.04) as f64;
            }
            let released = snap || wall >= view.release_at;
            if released {
                view.y.target = target_y;
                view.entering = false;
            }
            if snap {
                view.y.snap(target_y);
            }

            let active = synced && self.focus == Focus::Line(index);
            let hovered = hover_line == Some(index);
            let (opacity, blur, scale) = if !synced {
                (if hovered { 1.0 } else { 0.86 }, 0.0, 1.0)
            } else if active {
                (1.0, 0.0, 1.0)
            } else if hovered {
                (0.75, 0.0, 0.975)
            } else if free {
                (0.5, 0.0, 0.965)
            } else {
                let past = (index as f32) < center;
                let opacity = if past { 0.3 } else { 0.36 };
                (
                    opacity,
                    ((d - 0.5).max(0.0) * 1.35 * s).min(l.max_blur),
                    0.965,
                )
            };
            view.opacity.target = if view.entering {
                0.0
            } else {
                opacity * (1.0 - 0.92 * help)
            };
            view.blur.target = blur;
            view.scale.target = scale;
            view.active.target = if active { 1.0 } else { 0.0 };
            for spring in [
                &mut view.opacity,
                &mut view.blur,
                &mut view.scale,
                &mut view.active,
            ] {
                if snap {
                    spring.snap(spring.target);
                }
                spring.step(dt);
            }
            view.y.step(dt);
            // Far off screen there is nothing to see: skip the animation.
            let away = |v: f32| v < -screen || v > screen * 2.0;
            if away(view.y.value) && away(view.y.target) {
                view.y.snap(view.y.target);
            }
            let settled = view.y.settle(0.1)
                & view.opacity.settle(0.002)
                & view.blur.settle(0.02)
                & view.scale.settle(0.0005)
                & view.active.settle(0.002);
            moving |= !settled || wall < view.release_at;

            self.line_states[UI_SLOTS + index] = LineState {
                a: [
                    l.column_x,
                    view.y.value,
                    view.scale.value,
                    view.opacity.value,
                ],
                b: [view.blur.value, view.active.value, view.height, 0.0],
            };
        }
        for (index, view) in self.interludes.iter_mut().enumerate() {
            let target_y = anchor_y + self.interlude_positions[index] - anchor_at + scroll;
            if snap || entrance || wall >= view.release_at {
                view.y.target = target_y;
            }
            if snap || entrance {
                view.y.snap(target_y);
            }
            view.y.step(dt);
            moving |= !view.y.settle(0.1) || wall < view.release_at;
        }
        moving
    }

    fn step_ui(&mut self, dt: f32) -> bool {
        let mut moving = false;
        let hovered = match self.hover {
            Target::Button(Button::Previous) => Some(0),
            Target::Button(Button::PlayPause) => Some(1),
            Target::Button(Button::Next) => Some(2),
            Target::Bar(_) => Some(3),
            _ => None,
        };
        for (index, glow) in self.hover_glow.iter_mut().enumerate() {
            glow.target = if hovered == Some(index) { 1.0 } else { 0.0 };
            glow.step(dt);
            moving |= !glow.settle(0.002);
        }
        self.controls.step(dt);
        moving |= !self.controls.settle(0.002);
        self.art_mix.step(dt);
        moving |= !self.art_mix.settle(0.002);
        let bar_alpha = 0.45 + 0.55 * self.controls.value;
        let help = self.label_alpha[SLOT_HELP_KEYS].value;
        for slot in 0..UI_SLOTS {
            let alpha = &mut self.label_alpha[slot];
            alpha.step(dt);
            moving |= !alpha.settle(0.002);
            let mut opacity = alpha.value;
            if slot == SLOT_ELAPSED || slot == SLOT_REMAINING {
                opacity *= bar_alpha;
            }
            if slot <= SLOT_MESSAGE {
                // Under the help panel's shade.
                opacity *= 1.0 - 0.6 * help;
            }
            let (x, y) = self.label_pos[slot];
            self.line_states[slot] = LineState {
                a: [x, y, 1.0, opacity],
                b: [0.0, 0.0, self.label_size[slot].1, 1.0],
            };
        }
        moving
    }

    fn build_shapes(&mut self) {
        let l = self.layout.clone();
        let s = self.scale;
        self.shapes.clear();
        let controls = self.controls.value;
        let bar_alpha = 0.45 + 0.55 * controls;

        if self.track.is_some() {
            let radius = l.cover_radius;
            let (offset, blur, alpha) = if l.cinema {
                (18.0 * s, 44.0 * s, 0.5)
            } else {
                (3.0 * s, 10.0 * s, 0.4)
            };
            self.shapes.push(ShapeInstance {
                rect: [l.cover.x, l.cover.y + offset, l.cover.w, l.cover.h],
                color: [0.0, 0.0, 0.0, alpha],
                params: [0.0, blur, 0.0, 0.0],
                kind: [shape::SHADOW, radius, blur * 1.6, 0.0],
            });
            self.shapes.push(ShapeInstance {
                rect: l.cover.arr(),
                color: [1.0; 4],
                params: [self.art_mix.value.clamp(0.0, 1.0), 0.0, 0.0, 0.0],
                kind: [shape::COVER, radius, 1.0, 0.0],
            });
            if self.duration > 0.0 {
                let glow = self.hover_glow[3].value;
                self.shapes.push(ShapeInstance {
                    rect: l.bar.arr(),
                    color: [1.0, 1.0, 1.0, bar_alpha],
                    params: [self.duration as f32, 0.9, 0.2, glow * 6.0 * s],
                    kind: [shape::PROGRESS, l.bar.h * 0.5, 8.0 * s, 0.0],
                });
            }
            if controls > 0.004 {
                let icons = [
                    shape::PREVIOUS,
                    if self.playing {
                        shape::PAUSE
                    } else {
                        shape::PLAY
                    },
                    shape::NEXT,
                ];
                for (index, (rect, icon)) in l.buttons.iter().zip(icons).enumerate() {
                    let glow = self.hover_glow[index].value;
                    if glow > 0.004 {
                        let ring = rect.grow(rect.w * 0.42);
                        self.shapes.push(ShapeInstance {
                            rect: ring.arr(),
                            color: [1.0, 1.0, 1.0, 0.13 * glow * controls],
                            params: [0.0; 4],
                            kind: [shape::CIRCLE, 0.0, 1.0, 0.0],
                        });
                    }
                    let icon_rect = if index == 1 {
                        rect.grow(-rect.w * 0.18)
                    } else {
                        *rect
                    };
                    self.shapes.push(ShapeInstance {
                        rect: icon_rect.arr(),
                        color: [1.0, 1.0, 1.0, controls * (0.85 + 0.15 * glow)],
                        params: [0.0; 4],
                        kind: [icon, 0.0, 1.0, 0.0],
                    });
                }
            }
        }

        if self.song.synced {
            let d = l.dot;
            for (index, view) in self.interludes.iter().enumerate() {
                let open = view.open.value;
                if open < 0.01 {
                    continue;
                }
                let interlude = self.song.interludes[index];
                let y = view.y.value + (l.dot * 1.6 - d) * 0.5;
                for k in 0..3 {
                    let x = l.column_x + k as f32 * d * 1.7;
                    self.shapes.push(ShapeInstance {
                        rect: [x, y, d, d],
                        color: [1.0; 4],
                        params: [interlude.start as f32, interlude.end as f32, k as f32, open],
                        kind: [shape::DOT, 0.0, d * 0.25, 0.0],
                    });
                }
            }
        }

        self.overlay_from = self.shapes.len();
        let toast = self.label_alpha[SLOT_TOAST].value;
        if toast > 0.004 {
            let (x, y) = self.label_pos[SLOT_TOAST];
            let (w, h) = self.label_size[SLOT_TOAST];
            let pill = Rect::new(x - 16.0 * s, y - 8.0 * s, w + 32.0 * s, h + 16.0 * s);
            self.shapes.push(ShapeInstance {
                rect: pill.arr(),
                color: [0.0, 0.0, 0.0, 0.5 * toast],
                params: [0.0; 4],
                kind: [shape::RECT, pill.h * 0.5, 1.0, 0.0],
            });
        }
        let help = self.label_alpha[SLOT_HELP_KEYS].value;
        if help > 0.004 {
            self.shapes.push(ShapeInstance {
                rect: [0.0, 0.0, self.width, self.height],
                color: [0.0, 0.0, 0.0, 0.35 * help],
                params: [0.0; 4],
                kind: [shape::RECT, 0.0, 0.0, 0.0],
            });
            let (x, y) = self.label_pos[SLOT_HELP_KEYS];
            let (kw, kh) = self.label_size[SLOT_HELP_KEYS];
            let (tx, _) = self.label_pos[SLOT_HELP_TEXT];
            let (tw, _) = self.label_size[SLOT_HELP_TEXT];
            let right = (tx + tw).max(x + kw);
            let panel = Rect::new(
                x - 32.0 * s,
                y - 26.0 * s,
                right - x + 64.0 * s,
                kh + 52.0 * s,
            );
            self.shapes.push(ShapeInstance {
                rect: panel.arr(),
                color: [0.05, 0.05, 0.07, 0.82 * help],
                params: [0.0; 4],
                kind: [shape::RECT, 18.0 * s, 1.0, 0.0],
            });
        }
    }
}

fn clock_text(seconds: i64, prefix: &str) -> String {
    let seconds = seconds.max(0);
    if seconds >= 3600 {
        format!(
            "{prefix}{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{prefix}{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// One line of text, cut short with an ellipsis to fit `width`.
fn fit_line(text: &mut TextEngine, content: &str, style: TextStyle, width: f32) -> TextBlock {
    let block = text.layout(content, style, None);
    if block.width <= width {
        return block;
    }
    let chars: Vec<char> = content.chars().collect();
    let cut = |count: usize| {
        let mut s: String = chars[..count].iter().collect();
        s.truncate(s.trim_end().len());
        s.push('…');
        s
    };
    let (mut low, mut high) = (0usize, chars.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        if text.layout(&cut(mid), style, None).width <= width {
            low = mid;
        } else {
            high = mid;
        }
    }
    text.layout(&cut(low), style, None)
}

/// Glyph instances for one lyric line, each tagged with its word's timing and extent.
fn push_line_glyphs(
    out: &mut Vec<GlyphInstance>,
    block: &TextBlock,
    line: &Line,
    slot: u32,
    karaoke: bool,
) {
    let word_of = |byte: usize| -> Option<usize> {
        let after = line.words.partition_point(|w| w.range.start <= byte);
        let word = line.words.get(after.checked_sub(1)?)?;
        (byte < word.range.end).then_some(after - 1)
    };
    // Extent of each word on each visual line it occupies.
    let mut extents: Vec<(usize, u32, f32, f32)> = Vec::new();
    for glyph in &block.glyphs {
        if let Some(word) = word_of(glyph.byte) {
            match extents
                .iter_mut()
                .find(|e| e.0 == word && e.1 == glyph.visual_line)
            {
                Some(e) => {
                    e.2 = e.2.min(glyph.advance[0]);
                    e.3 = e.3.max(glyph.advance[1]);
                }
                None => extents.push((word, glyph.visual_line, glyph.advance[0], glyph.advance[1])),
            }
        }
    }
    for glyph in &block.glyphs {
        let visual = block.lines[glyph.visual_line as usize];
        let pivot_y = visual.top + visual.height * 0.5;
        let [x, _, w, _] = glyph.rect;
        let found = word_of(glyph.byte).and_then(|word| {
            extents
                .iter()
                .find(|e| e.0 == word && e.1 == glyph.visual_line)
                .map(|e| (word, e.2, e.3))
        });
        let (timing, width, center) = match found {
            Some((word, left, right)) => {
                let word = &line.words[word];
                // Distance into the word, along the reading direction, at the quad's edges.
                let (from, to) = if glyph.rtl {
                    (right - x, right - (x + w))
                } else {
                    (x - left, x + w - left)
                };
                (
                    [word.start as f32, word.end as f32, from, to],
                    (right - left).max(1.0),
                    (left + right) * 0.5,
                )
            }
            None => ([0.0; 4], 1.0, x + w * 0.5),
        };
        let mut flags = 0;
        if glyph.color {
            flags |= FLAG_COLOR;
        }
        if !karaoke {
            flags |= FLAG_STATIC;
        }
        out.push(GlyphInstance {
            rect: glyph.rect,
            uv: glyph.uv,
            word: timing,
            extra: [width, center, glyph.spread, pivot_y],
            meta: [slot, flags, 0, 0],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::LyricLine;

    fn track() -> TrackInfo {
        TrackInfo {
            id: "t".into(),
            title: "A title".into(),
            artist: "An artist".into(),
            album: String::new(),
            duration_ms: 60_000,
        }
    }

    fn lyrics() -> LyricsPayload {
        LyricsPayload {
            track_id: "t".into(),
            status: LyricsStatus::Synced,
            lines: (0..12)
                .map(|i| LyricLine {
                    start_ms: 4000 + i * 3000,
                    end_ms: 0,
                    text: format!("line number {i} goes here"),
                    words: Vec::new(),
                })
                .collect(),
        }
    }

    fn run(scene: &mut Scene, text: &mut TextEngine, from: f64, to: f64) {
        let mut t = from;
        while t < to {
            scene.update(text, t, t, 1.0 / 60.0);
            t += 1.0 / 60.0;
        }
    }

    #[test]
    fn the_current_line_settles_at_the_anchor_and_the_scene_goes_idle() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&lyrics());
        scene.set_playing(true);
        // Line 3 starts at 13 s.
        run(&mut scene, &mut text, 0.0, 14.5);
        assert_eq!(scene.focus, Focus::Line(3));
        let anchor = scene.layout.anchor;
        let y = scene.lines[3].y.value;
        assert!((y - anchor).abs() < 2.0, "{y} vs {anchor}");
        assert!(scene.lines[3].active.value > 0.95);
        assert!(scene.lines[2].y.value < y && scene.lines[4].y.value > y);
        assert_eq!(scene.need(14.5), Need::Full, "words are being sung");
        // Paused and settled: no frames at all.
        scene.set_playing(false);
        run(&mut scene, &mut text, 14.5, 18.0);
        assert_eq!(scene.need(14.5), Need::Idle);
        assert_eq!(scene.wake_at(), None);
    }

    #[test]
    fn controls_hide_when_the_mouse_rests_but_not_while_paused() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_playing(true);
        scene.set_controls_visible(false);
        run(&mut scene, &mut text, 0.0, 3.0);
        assert!(scene.controls.value < 0.01);
        scene.set_playing(false);
        run(&mut scene, &mut text, 3.0, 6.0);
        assert!(
            scene.controls.value > 0.99,
            "a pause brings the controls back"
        );
        scene.set_playing(true);
        run(&mut scene, &mut text, 6.0, 9.0);
        assert!(scene.controls.value < 0.01, "and playing again hides them");
    }

    #[test]
    fn clicks_seek_to_lines_and_buttons_act() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&lyrics());
        run(&mut scene, &mut text, 0.0, 15.0);
        let l = scene.layout.clone();
        let line = &scene.lines[4];
        let y = line.y.value + line.height * 0.5;
        assert_eq!(
            scene.click(l.column_x + 20.0, y),
            Some(Action::SeekLyric(16.0))
        );
        let play = l.buttons[1];
        assert_eq!(
            scene.click(play.x + play.w * 0.5, play.y + play.h * 0.5),
            Some(Action::PlayPause)
        );
        let bar = l.bar;
        match scene.click(bar.x + bar.w * 0.5, bar.y + bar.h * 0.5) {
            Some(Action::Seek(t)) => assert!((t - 30.0).abs() < 0.5, "{t}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn glyphs_carry_their_word_timing() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1200.0, 800.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&lyrics());
        run(&mut scene, &mut text, 0.0, 0.1);
        let first_line: Vec<&GlyphInstance> = scene
            .lyric_glyphs
            .iter()
            .filter(|g| g.meta[0] == UI_SLOTS as u32)
            .collect();
        assert!(!first_line.is_empty());
        // Word start times rise through the line.
        let starts: Vec<f32> = first_line.iter().map(|g| g.word[0]).collect();
        assert!(starts.windows(2).all(|p| p[0] <= p[1]), "{starts:?}");
        assert!((starts[0] - 4.0).abs() < 1e-3);
        for glyph in first_line {
            assert_eq!(glyph.meta[1] & FLAG_STATIC, 0);
            assert!(glyph.extra[0] >= 1.0);
            assert!(glyph.word[2] <= glyph.word[3]);
        }
    }

    #[test]
    fn new_lyrics_rise_in_and_seeks_land_at_once() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        run(&mut scene, &mut text, 0.0, 1.0);
        scene.set_lyrics(&lyrics());
        scene.update(&mut text, 1.0, 1.0, 1.0 / 60.0);
        assert!(
            scene.lines.iter().all(|l| l.opacity.value < 0.05),
            "starts hidden"
        );
        run(&mut scene, &mut text, 1.0, 3.0);
        assert!(scene.lines[0].opacity.value > 0.3);
        // A seek far ahead (line 8 runs from 28 s to 31 s): it reaches the anchor quickly.
        run(&mut scene, &mut text, 29.0, 30.2);
        assert_eq!(scene.focus, Focus::Line(8));
        assert!((scene.lines[8].y.value - scene.layout.anchor).abs() < 6.0);
    }

    #[test]
    fn idle_scenes_still_wake_for_the_loading_message() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        run(&mut scene, &mut text, 0.0, 0.5);
        let at = scene.wake_at().expect("loading message pending");
        assert!((at - LOADING_DELAY).abs() < 1e-9, "{at}");
        run(&mut scene, &mut text, 0.5, 1.5);
        assert_eq!(scene.wake_at(), None);
        assert!(scene.label_alpha[SLOT_MESSAGE].value > 0.4);
    }

    #[test]
    fn layouts_fit_small_and_huge_windows() {
        for (w, h, s) in [
            (420.0, 320.0, 1.0),
            (3840.0, 2160.0, 2.0),
            (1920.0, 1080.0, 1.25),
            (700.0, 1000.0, 1.0),
        ] {
            let l = Layout::compute(w, h, s);
            assert!(
                l.column_x >= 0.0 && l.column_x + l.column_w <= w + 0.5,
                "{w}x{h} {l:?}"
            );
            assert!(
                l.font >= 20.0 * s - 1.0 && l.font <= 62.0 * s + 1.0,
                "{}",
                l.font
            );
            assert!(l.cover.x >= 0.0 && l.cover.y >= 0.0);
            for b in l.buttons {
                assert!(
                    b.x >= 0.0 && b.x + b.w <= w && b.y + b.h <= h,
                    "{w}x{h} {b:?}"
                );
            }
        }
    }
}
