//! What is on screen and how it moves: at the left the sleeve of what plays, standing in the
//! light it throws into the room, with the song's title and its line from end to end; at the
//! right the words, on a wall that curves away above and below the line being sung.
//!
//! The scene owns the springs and the layout; each frame it fills a few hundred bytes of line
//! states and some shapes for the renderer. Glyph instances are rebuilt only when text or
//! layout changes, never per frame.

use std::{f32::consts::PI, sync::Arc};

use cosmic_text::Weight;

use crate::{
    gpu::{
        shape, Globals, GlyphInstance, LineState, ShapeInstance, FLAG_BACKING, FLAG_COLOR,
        FLAG_STATIC, MAX_LINES, UI_SLOTS,
    },
    ipc::{LyricsPayload, LyricsStatus, TrackInfo},
    kinetic::music::{Music, Source},
    light::{lerp, smooth, Light, NIGHT},
    model::{Focus, Line, Song},
    spring::Spring,
    text::{TextBlock, TextEngine, TextStyle, POSTER},
    tongue::Tongue,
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

/// The app's own white, and the ink on it.
const PAPER: [f32; 3] = [0.973, 0.961, 0.941];
const INK: [f32; 3] = [0.043, 0.039, 0.047];
/// How large the lines around the one being sung are, next to it.
const REST: f32 = 0.66;
/// How large a backing voice is set, next to the lead.
const BACKING: f32 = 0.6;
/// Line height of titles, in heights of their letters' size, and how far down in it capitals
/// start.
const TITLE_LEADING: f32 = 0.9;
const TITLE_TOP: f32 = 0.095;

/// How the wall of words is turned for one line after another, radians: the camera never comes
/// back to the same side twice in a row.
const TURNS: [f32; 7] = [-0.10, 0.07, -0.045, 0.11, -0.12, 0.035, 0.09];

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

    fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    fn contains(&self, x: f32, y: f32, slop: f32) -> bool {
        !self.is_empty()
            && x >= self.x - slop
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
    Like,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    None,
    Button(Button),
    /// The progress bar, at a fraction of the track.
    Bar(f32),
    /// The sleeve.
    Cover,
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
    /// Saves the song to the listener's library, or takes it out.
    Like,
    /// Leaves the lyrics: the sleeve closes them as the cover in the player opens them.
    Close,
}

/// What the window around the stage draws over its foot, in pixels. Nothing in a window that has
/// only the stage in it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Foot {
    /// How high the buttons beside the sleeve stand, while the controls show.
    pub beside: f32,
    /// How high the whole player stands in a narrow window, where it takes the sleeve's place.
    pub whole: f32,
}

/// Whether a window of this many pixels, `s` of them to a point, has room for the sleeve beside
/// the words.
pub fn wide(w: f32, h: f32, s: f32) -> bool {
    w >= h * 1.2 && w >= 760.0 * s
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
    /// The window's height, and pixels to a point.
    height: f32,
    scale: f32,
    pub column_x: f32,
    pub column_w: f32,
    /// Where the top of the current line sits.
    pub anchor: f32,
    /// Top of the lyrics area.
    pub top: f32,
    /// The size of the line being sung.
    pub font: f32,
    pub line_height: f32,
    pub gap: f32,
    /// Lines fade in over fade[0]..fade[1] and out over fade[2]..fade[3] (y, pixels).
    pub fade: [f32; 4],
    /// The most blur a distant line gets; kept inside the glyphs' distance-field reach.
    pub max_blur: f32,
    pub cover: Rect,
    pub cover_radius: f32,
    /// Where the title goes, and the largest size and the room it may take.
    pub title: Rect,
    pub title_size: f32,
    pub artist_y: f32,
    pub artist_size: f32,
    pub bar: Rect,
    pub times_y: f32,
    pub time_size: f32,
    pub buttons: [Rect; 3],
    pub heart: Rect,
    pub dot: f32,
    /// How far right the sleeve and its controls go to stand in the middle of the window, when
    /// there are no words to stand beside.
    pub alone: f32,
    /// The song's name, its line and its buttons are here, and not in the window's own foot.
    pub card: bool,
    /// Where the words end while the controls show.
    floor: f32,
}

impl Layout {
    #[cfg(test)]
    pub fn compute(width: f32, height: f32, s: f32) -> Layout {
        Self::compute_scaled(width, height, s, 1.0, Foot::default())
    }

    /// `text` scales the lyrics alone, for the text size setting; `foot` is what the window
    /// draws over them.
    pub fn compute_scaled(width: f32, height: f32, s: f32, text: f32, foot: Foot) -> Layout {
        let (w, h) = (width.max(1.0), height.max(1.0));
        let cinema = wide(w, h, s);
        // A window larger than full HD shows the same picture larger.
        let s = if cinema { (w / 1920.0).min(h / 1080.0).clamp(s, 1.4 * s) } else { s };
        let mut l = Layout {
            cinema,
            card: cinema || foot.whole <= 0.0,
            height: h,
            scale: s,
            time_size: (12.0 * s).round(),
            ..Layout::default()
        };
        if l.cinema {
            // On a very wide screen sleeve and words stay together, in its middle.
            let room = w.min(h * 1.9);
            let left = (w - room) * 0.5;
            let panel = (room * 0.41).clamp(320.0 * s, 760.0 * s);
            // The tallest it gets: under two lines of title, clear of the title bar.
            let cover = (panel - 92.0 * s)
                .min((h - 252.0 * s) / 1.33)
                .min(h * 0.52)
                .max(120.0 * s)
                .round();
            let x = (left + (panel - cover) * 0.5 + 10.0 * s).round();
            l.cover = Rect::new(x, 0.0, cover, cover);
            l.cover_radius = 10.0 * s;
            l.title_size = (cover * 0.185).min(92.0 * s).round();
            l.title = Rect::new(x, 0.0, cover, l.title_size * TITLE_LEADING * 2.0);
            l.artist_size = (cover * 0.042).clamp(14.0 * s, 20.0 * s).round();
            l.bar = Rect::new(x, 0.0, cover, (30.0 * s).round());
            let middle = x + cover * 0.5;
            let (play, side) = (54.0 * s, 24.0 * s);
            let reach = 74.0 * s;
            l.buttons = [
                Rect::new(middle - reach - side * 0.5, 0.0, side, side),
                Rect::new(middle - play * 0.5, 0.0, play, play),
                Rect::new(middle + reach - side * 0.5, 0.0, side, side),
            ];
            let heart = 22.0 * s;
            l.heart = Rect::new(x + cover - heart, 0.0, heart, heart);
            l.alone = (w * 0.5 - middle).round();
            l.column_x = (left + panel + 26.0 * s).round();
            l.column_w = (left + room - l.column_x - 56.0 * s).max(120.0 * s);
            l.anchor = (h * 0.37).round();
            l.top = 0.0;
            l.fade = [h * 0.03, h * 0.19, h * 0.7, h * 0.95];
            l.floor = l.fade[3].min(h - foot.beside);
            l.stand(l.title.h);
        } else if !l.card {
            // The words have all of it down to the player. Without words there is the sleeve.
            let pad = 24.0 * s;
            l.floor = h - foot.whole;
            let side = (w * 0.62).min((l.floor - 56.0 * s) * 0.66).max(80.0 * s).round();
            l.cover = Rect::new(
                ((w - side) * 0.5).round(),
                ((l.floor + 24.0 * s - side) * 0.5).round(),
                side,
                side,
            );
            l.cover_radius = 10.0 * s;
            l.alone = 100.0;
            l.column_x = pad.round();
            l.column_w = (w - 2.0 * l.column_x).max(100.0 * s);
            l.anchor = (h * 0.28).round();
            l.fade = [h * 0.03, h * 0.14, l.floor - h * 0.17, l.floor - 4.0 * s];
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
            l.floor = l.fade[3];
        }
        // Whole steps of 2 px, so resizing a window rarely changes the size of the text.
        let font =
            (l.column_w * 0.092).min(h * 0.096).clamp(24.0 * s, 104.0 * s) * text.clamp(0.6, 1.6);
        l.font = (font * 0.5).round() * 2.0;
        l.line_height = (l.font * 1.1).round();
        l.gap = (l.font * 0.36).round();
        l.dot = (l.font * 0.62).round();
        l.max_blur = 0.6 * crate::text::tile_pad(l.font) as f32;
        l
    }

    /// Stands the sleeve and all that goes under it in the middle of the window's height, for a
    /// title `title` pixels tall.
    fn stand(&mut self, title: f32) {
        if !self.cinema {
            return;
        }
        let s = self.scale;
        let cover = self.cover.h;
        let (above, artist, line, times, play) = (
            32.0 * s,
            self.artist_size * 1.3,
            self.bar.h,
            self.time_size * 1.3,
            self.buttons[1].h,
        );
        let tall = cover + above + title + 13.0 * s + artist + 18.0 * s + line + 6.0 * s + times + 8.0 * s + play;
        let mut y = ((self.height - tall) * 0.5).max(50.0 * s).round();
        self.cover.y = y;
        y += cover + above;
        self.title.y = y.round();
        self.title.h = title;
        y += title + 13.0 * s;
        self.artist_y = y.round();
        self.heart.y = (y + artist * 0.5 - self.heart.h * 0.5).round();
        y += artist + 18.0 * s;
        self.bar.y = y.round();
        y += line + 6.0 * s;
        self.times_y = y.round();
        y += times + 8.0 * s + play * 0.5;
        for b in &mut self.buttons {
            b.y = y - b.h * 0.5;
        }
    }
}

/// The wall the words stand on. The shader works out the same; this is for the pointer.
#[derive(Debug, Clone, Copy)]
struct Wall {
    /// Its upright middle, and the height at which it faces the eye.
    x: f32,
    y: f32,
    turn: f32,
    /// How far off it curves about.
    far: f32,
    eye: [f32; 2],
    /// One over how far the eye is from it.
    near: f32,
}

impl Wall {
    /// Where a point of the wall, given as if it were flat on the glass, is seen.
    fn seen(&self, x: f32, y: f32) -> [f32; 2] {
        let roll = ((y - self.y) / self.far).clamp(-1.35, 1.35);
        let x = x - self.x;
        let z = self.far * (1.0 - roll.cos()) + x * self.turn.sin();
        let w = (1.0 + z * self.near).max(0.2);
        let on = [self.x + x * self.turn.cos(), self.y + self.far * roll.sin()];
        [
            self.eye[0] + (on[0] - self.eye[0]) / w,
            self.eye[1] + (on[1] - self.eye[1]) / w,
        ]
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
    /// How tall it is when it is sung; the others are [`REST`] of that.
    height: f32,
    /// When each word starts and where its middle is, from the line's corner.
    spots: Vec<(f32, [f32; 2])>,
    /// It is read from the right: it stands there, and grows from there.
    leftward: bool,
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
            spots: Vec::new(),
            leftward: false,
            y: Spring::new(0.0, 1.35, 0.74),
            opacity: Spring::new(0.0, 2.2, 1.0),
            blur: Spring::new(0.0, 2.2, 1.0),
            scale: Spring::new(REST, 1.9, 0.72),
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
    foot: Foot,

    track: Option<TrackInfo>,
    duration: f64,
    song: Song,
    /// The language it is in.
    tongue: Tongue,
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
    hover_glow: [Spring; 6],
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

    /// How far the new cover's light has come in.
    art_mix: Spring,
    light: Light,
    light_before: Light,
    /// The light is the app's to say, not the cover's.
    given_light: bool,
    /// The sleeve turning over to the next song's: 0 shows the one before, 1 the one now.
    flip: Spring,
    /// A cover has been shown.
    art_shown: bool,
    /// How far the sleeve and its controls are from their place beside the words.
    shift: Spring,
    /// How far everything has come in since the view was opened.
    arrive: Spring,
    /// The title and the artist sliding in, px still to go.
    rise: Spring,
    /// How the wall of words is turned.
    turn: Spring,
    /// The lamp that follows the voice: where it is and how strong.
    voice: [Spring; 3],
    /// The song from end to end, 0..1, before and now, and how far it has changed over.
    contour: Arc<Vec<f32>>,
    contour_before: Arc<Vec<f32>>,
    contour_mix: Spring,
    /// The beat as it was heard, and how much later than the words' time it runs, seconds.
    music: Option<Arc<Music>>,
    music_shift: f32,
    /// How hard the beat hits right now, and how loud the song is about now.
    beat: f32,
    loud: Spring,
    liked: Option<bool>,
    like_pop: Spring,

    playing: bool,
    /// Seconds into the song at the last frame.
    now: f64,
    wall: f64,
    backdrop_time: f64,
    shown_seconds: (i64, i64),
    animating: bool,
    backdrop_moved: bool,
    /// Its light or its size changed since the last frame.
    relit: bool,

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
            layout: Layout::compute_scaled(width, height, scale, 1.0, Foot::default()),
            foot: Foot::default(),
            text_scale: 1.0,
            center: false,
            width,
            height,
            scale,
            track: None,
            duration: 0.0,
            song: Song::default(),
            tongue: Tongue::English,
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
            hover_glow: std::array::from_fn(|_| fade(0.0)),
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
            art_mix: Spring::new(1.0, 0.7, 1.0),
            light: Light::of(&[]),
            light_before: Light::of(&[]),
            given_light: false,
            flip: Spring::new(1.0, 0.8, 0.62),
            art_shown: false,
            shift: Spring::new(0.0, 0.8, 0.86),
            arrive: Spring::new(1.0, 1.0, 0.8),
            rise: Spring::new(0.0, 1.5, 0.8),
            turn: Spring::new(0.0, 0.42, 1.0),
            voice: [
                Spring::new(width * 0.7, 1.1, 1.0),
                Spring::new(height * 0.4, 1.1, 1.0),
                Spring::new(0.0, 1.2, 1.0),
            ],
            contour: Arc::default(),
            contour_before: Arc::default(),
            contour_mix: Spring::new(1.0, 1.1, 0.7),
            music: None,
            music_shift: 0.0,
            beat: 0.0,
            loud: Spring::new(0.5, 0.6, 1.0),
            liked: None,
            like_pop: Spring::new(0.0, 2.6, 0.45),
            playing: false,
            now: 0.0,
            wall: 0.0,
            backdrop_time: 0.0,
            shown_seconds: (-1, -1),
            animating: true,
            backdrop_moved: true,
            relit: true,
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
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.lay_out();
        self.relit = true;
    }

    /// What the window draws over the foot of the stage.
    pub fn set_foot(&mut self, foot: Foot) {
        if self.foot != foot {
            self.foot = foot;
            self.lay_out();
        }
    }

    fn lay_out(&mut self) {
        let old = (self.layout.font, self.layout.column_w);
        self.layout = Layout::compute_scaled(self.width, self.height, self.scale, self.text_scale, self.foot);
        if (self.layout.font, self.layout.column_w) != old {
            self.lyrics_dirty = true;
        }
        self.dirty = DIRTY_LABELS;
        self.snap = true;
        self.animating = true;
    }

    /// Lyrics text size (1 is the default) and whether lines are centred.
    pub fn set_text_style(&mut self, scale: f32, center: bool) {
        if (scale, center) == (self.text_scale, self.center) {
            return;
        }
        self.text_scale = scale;
        self.center = center;
        self.lyrics_dirty = true;
        self.lay_out();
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
        // The first song is simply there; the next ones slide in.
        if self.track.is_some() && track.is_some() {
            self.rise.snap(26.0 * self.scale);
            self.rise.target = 0.0;
            self.label_alpha[SLOT_TITLE].snap(0.0);
            self.label_alpha[SLOT_ARTIST].snap(0.0);
        }
        self.track = track;
        self.liked = None;
        self.set_music(None, 0.0);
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

    pub fn song(&self) -> &Song {
        &self.song
    }

    pub fn set_lyrics(&mut self, payload: &LyricsPayload) {
        if self.track_id() != Some(payload.track_id.as_str()) {
            return;
        }
        self.song = Song::build(payload.status, &payload.lines, self.duration);
        let tongue = Tongue::of(self.song.lines.iter().map(|l| l.text.as_str()));
        if tongue != self.tongue {
            self.tongue = tongue;
            self.dirty |= DIRTY_TRACK;
        }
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

    /// A new cover: the sleeve turns over to it, and its light comes in.
    pub fn set_art(&mut self, light: Light) {
        if self.art_shown {
            self.flip.snap(0.0);
            self.flip.target = 1.0;
        }
        self.art_shown = true;
        if !self.given_light {
            self.change_light(light);
        }
        self.animating = true;
    }

    /// The light the app has worked out for what plays, in place of the cover's own.
    pub fn set_light(&mut self, light: Light) {
        if !self.given_light || self.light != light {
            let first = !self.given_light;
            self.given_light = true;
            self.change_light(light);
            if first {
                // The room has this light already.
                self.art_mix.snap(1.0);
            }
        }
    }

    fn change_light(&mut self, light: Light) {
        self.light_before = self.mixed_light();
        self.light = light;
        self.art_mix.snap(0.0);
        self.art_mix.target = 1.0;
        self.animating = true;
        self.relit = true;
    }

    fn mixed_light(&self) -> Light {
        self.light_before
            .mix(&self.light, self.art_mix.value.clamp(0.0, 1.0))
    }

    /// The song's shape from end to end, 0..1 each: how loud it is, or how much is sung. Empty
    /// while nothing is known.
    pub fn set_contour(&mut self, contour: &Arc<Vec<f32>>) {
        if Arc::ptr_eq(contour, &self.contour) || contour == &self.contour {
            return;
        }
        self.contour_before = std::mem::replace(&mut self.contour, contour.clone());
        self.contour_mix.snap(0.0);
        self.contour_mix.target = 1.0;
        self.animating = true;
    }

    /// The beat of the song as it was heard, running `shift` seconds later than its words.
    pub fn set_music(&mut self, music: Option<Arc<Music>>, shift: f32) {
        self.music = music;
        self.music_shift = shift;
    }

    /// Whether the song is in the listener's library; `None` hides the heart.
    pub fn set_liked(&mut self, liked: Option<bool>) {
        if self.liked != liked {
            if self.liked == Some(false) && liked == Some(true) {
                self.like_pop.velocity = 9.0;
            }
            self.liked = liked;
            self.animating = true;
        }
    }

    /// The view was opened: everything comes in.
    pub fn enter(&mut self) {
        self.arrive.snap(0.0);
        self.arrive.target = 1.0;
        self.entrance = true;
        self.animating = true;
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
            Target::Button(Button::Like) => Some(Action::Like),
            Target::Cover => Some(Action::Close),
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
            let x = x - self.panel_x();
            // They are where they are, seen or not: a click on a button that has just faded
            // means that button.
            let buttons = [Button::Previous, Button::PlayPause, Button::Next];
            for (rect, button) in l.buttons.iter().zip(buttons) {
                if rect.contains(x, y, 8.0 * s) {
                    return Target::Button(button);
                }
            }
            if l.cinema && self.liked.is_some() && l.heart.contains(x, y, 7.0 * s) {
                return Target::Button(Button::Like);
            }
            if self.duration > 0.0 && l.bar.contains(x, y, 9.0 * s) {
                return Target::Bar(((x - l.bar.x) / l.bar.w).clamp(0.0, 1.0));
            }
            // Only a window with a player of its own can close the lyrics.
            let hosted = self.foot != Foot::default();
            if hosted && (l.card || self.aside() > 0.5) && l.cover.contains(x, y, 0.0) {
                return Target::Cover;
            }
        }
        if self.song.synced && y >= l.fade[0] && y <= l.fade[3] {
            let wall = self.wall_now();
            let (side, gap) = (12.0 * s, l.gap * 0.5);
            for (index, view) in self.lines.iter().enumerate() {
                let top = view.y.value;
                let foot = top + view.height * view.scale.value;
                let from = wall.seen(l.column_x - side, top - gap);
                let to = wall.seen(l.column_x + l.column_w + side, foot + gap);
                if view.opacity.value > 0.05 && x >= from[0] && x <= to[0] && y >= from[1] && y < to[1] {
                    return Target::Line(index);
                }
            }
        }
        Target::None
    }

    /// How far right of its place the sleeve's side of the window is.
    fn panel_x(&self) -> f32 {
        // A narrow window's header stands still, and so does its sleeve.
        if !self.layout.cinema {
            return 0.0;
        }
        self.shift.value - (1.0 - self.arrive.value) * 90.0 * self.scale
    }

    /// How far the sleeve has the window to itself, there being no words, 0..1.
    fn aside(&self) -> f32 {
        (self.shift.value / self.layout.alone.max(1.0)).clamp(0.0, 1.0)
    }

    /// The wall of words as it stands now.
    fn wall_now(&self) -> Wall {
        let l = &self.layout;
        let h = self.height.max(1.0);
        let y = if self.song.synced {
            l.anchor + l.line_height * 0.5
        } else {
            h * 0.5
        };
        let (x, turn, far, eye) = if l.cinema {
            (l.column_x + l.column_w * 0.42, self.turn.value, h * 0.92, h * 1.2)
        } else {
            (l.column_x + l.column_w * 0.5, self.turn.value * 0.4, h, h * 1.6)
        };
        Wall {
            x,
            y,
            turn,
            far,
            eye: [x, y],
            near: 1.0 / eye,
        }
    }

    /// Where the voice is on the glass: the middle of the word being sung.
    fn voice_at(&self, t: f64) -> Option<[f32; 2]> {
        let Focus::Line(index) = self.focus else {
            return None;
        };
        let line = &self.song.lines[index];
        let view = self.lines.get(index)?;
        if t > line.end + 0.5 {
            return None;
        }
        let next = view.spots.partition_point(|(start, _)| *start <= t as f32);
        let (_, at) = view.spots.get(next.saturating_sub(1))?;
        Some(self.wall_now().seen(self.layout.column_x + at[0], view.y.value + at[1]))
    }

    // Frames.

    /// Advances the scene to `song_t` (seconds into the track) at `wall` (seconds since start).
    pub fn update(&mut self, text: &mut TextEngine, wall: f64, song_t: f64, dt: f32) {
        self.wall = wall;
        self.now = song_t;
        let dt = dt.clamp(0.0, 0.1);
        // The room stands still with the song, unless it has another light since the last frame.
        self.backdrop_moved = self.playing || std::mem::take(&mut self.relit);
        if self.playing {
            self.backdrop_time += dt as f64;
        }
        self.listen(song_t, dt);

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

    /// Takes in the beat and the loudness of the moment, as they were heard: a beat that is only
    /// guessed moves nothing.
    fn listen(&mut self, song_t: f64, dt: f32) {
        let t = song_t as f32 + self.music_shift;
        let heard = self
            .music
            .as_ref()
            .filter(|m| self.playing && m.source == Source::Audio);
        let (hit, loud) = heard.map_or((0.0, 0.5), |m| (m.pulse(t), m.energy_at(t)));
        // Up at once, down softly, also when the song stops on a beat.
        self.beat = hit.max(self.beat * (-dt * 10.0).exp());
        if self.beat < 0.004 {
            self.beat = 0.0;
        }
        self.loud.target = loud;
        self.loud.step(dt);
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
        let (w, h) = (self.width.max(1.0), self.height.max(1.0));
        let light = self.mixed_light();
        let [chroma, hue] = light.night();
        let on_plane = |[c, h]: [f32; 2]| {
            let (sin, cos) = h.to_radians().sin_cos();
            [c * cos, c * sin]
        };
        // The lamps wander, and swell with the song.
        let t = (self.backdrop_time % 20_000.0) as f32;
        let loud = 0.9 + 0.2 * self.loud.value;
        let mut lamps = [[0.0; 4]; 12];
        for (i, lamp) in light.lamps().iter().enumerate() {
            let k = i as f32 * 1.9;
            let above = lamp.at[1] < 0.5;
            let half = on_plane(lamp.color(0.5, chroma));
            let full = on_plane(lamp.color(1.0, chroma));
            let strength = lamp.strength * loud * (0.95 + 0.05 * (t * 0.37 + k).sin())
                + self.beat * if above { 0.13 } else { 0.05 };
            lamps[i * 3] = [
                lamp.at[0] + 0.085 * (t * 0.13 + k).sin(),
                lamp.at[1] + 0.06 * (t * 0.10 + k * 1.4).cos(),
                1.0 / lamp.wide[0],
                1.0 / lamp.wide[1],
            ];
            lamps[i * 3 + 1] = [strength, lamp.light, half[0], half[1]];
            lamps[i * 3 + 2] = [full[0], full[1], if above { 0.16 } else { 0.0 }, 0.0];
        }
        let night = on_plane([chroma, hue]);
        let wall = self.wall_now();
        let [vx, vy, voice] = &self.voice;
        let [r, g, b] = light.accent;
        Globals {
            screen: [w, h, 1.0 / w, 1.0 / h],
            time: [t, song_t as f32, 0.0, self.scale],
            fill: [1.0, 1.0, 1.0, 0.4],
            glow: [r, g, b, 0.9],
            bg: [0.14, 0.0, 0.0, 0.0],
            fade: {
                // The words give way to the tabs above them and the buttons below them while
                // those show.
                let shown = self.controls.value.clamp(0.0, 1.0);
                let down = shown * 0.055 * l.height;
                let up = shown * (l.fade[3] - l.floor).max(0.0);
                [l.fade[0] + down, l.fade[1] + down * 0.6, l.fade[2] - up * 0.6, l.fade[3] - up]
            },
            text: [l.font * 0.075, l.font * 0.3, 0.0, l.font * 0.01],
            wall: [wall.x, wall.y, wall.turn, wall.far],
            eye: [wall.eye[0], wall.eye[1], wall.near, self.pivot_x()],
            night: [NIGHT[0], NIGHT[1], night[0], night[1]],
            voice: [vx.value / w, vy.value / h, voice.value * loud, 1.0 / 0.34],
            lamps,
        }
    }

    /// Where in the column lines grow from, x.
    fn pivot_x(&self) -> f32 {
        if self.center {
            self.layout.column_w * 0.5
        } else {
            0.0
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
        text.speak(self.tongue);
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
        self.lyric_glyphs.clear();
        let karaoke = self.song.synced;
        let count = self.song.lines.len().min(MAX_LINES - UI_SLOTS);
        let keep = self.lines.len() == count;
        if !keep {
            self.lines.clear();
        }
        for index in 0..count {
            let line = &self.song.lines[index];
            let slot = (UI_SLOTS + index) as u32;
            let (lead, behind) = voices(&line.text);
            let small = if lead.text.is_empty() { 0.82 } else { BACKING };
            let mut height = 0.0;
            let mut leftward = false;
            let mut spots = Vec::with_capacity(line.words.len());
            for (voice, size, weight, flags) in [
                (lead, 1.0, Weight::BOLD, 0),
                (behind, small, Weight::SEMIBOLD, FLAG_BACKING),
            ] {
                if voice.text.is_empty() {
                    continue;
                }
                let style = TextStyle {
                    size: (l.font * size * 0.5).round() * 2.0,
                    line_height: (l.line_height * size).round(),
                    weight,
                };
                let block = text.layout_verse(&voice.text, style, l.column_w, self.center);
                leftward |= block.leftward && !self.center;
                push_line_glyphs(
                    &mut self.lyric_glyphs,
                    &mut spots,
                    &block,
                    (line, &voice),
                    slot,
                    height,
                    if karaoke { flags } else { flags | FLAG_STATIC },
                );
                height += block.height.max(style.line_height);
            }
            spots.sort_by(|a, b| a.0.total_cmp(&b.0));
            let height = height.max(l.line_height * BACKING);
            if !keep {
                self.lines.push(LineView::new(height));
            }
            self.lines[index].height = height;
            self.lines[index].spots = spots;
            self.lines[index].leftward = leftward;
        }
        if !keep || self.interludes.len() != self.song.interludes.len() {
            self.interludes = self
                .song
                .interludes
                .iter()
                .map(|_| InterludeView {
                    y: Spring::new(0.0, 1.35, 0.74),
                    open: Spring::new(0.0, 1.6, 0.8),
                    release_at: 0.0,
                })
                .collect();
        }
        self.positions.resize(self.lines.len(), 0.0);
        self.interlude_positions.resize(self.interludes.len(), 0.0);
        self.lyrics_changed = true;
    }

    fn layout_labels(&mut self, text: &mut TextEngine, mask: u8) {
        // The title says how tall the sleeve's side is, and so where the rest of it goes.
        if mask & DIRTY_TRACK != 0 {
            self.layout_track(text);
        }
        if mask & (DIRTY_TRACK | DIRTY_TIMES) != 0 {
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
        let Some(track) = self.track.clone().filter(|_| self.layout.card) else {
            self.show(SLOT_TITLE, 0.0);
            self.show(SLOT_ARTIST, 0.0);
            return;
        };
        let l = self.layout.clone();
        let mut room = l.title.w;
        if l.cinema {
            let (title, size) = fit_title(text, &track.title, l.title.w, l.title_size);
            let style = TextStyle {
                size,
                line_height: (size * TITLE_LEADING).round(),
                weight: Weight::BLACK,
            };
            let block = text.layout_in(&title, POSTER, style, None);
            // From the top of its capitals to the foot of its last line.
            let ink = block.height - size * (TITLE_TOP + 0.15);
            self.layout.stand(ink.round());
            let y = self.layout.title.y - size * TITLE_TOP;
            self.place_label(SLOT_TITLE, &block, l.title.x - size * 0.03, y);
            room -= l.heart.w + 14.0 * self.scale;
        } else {
            let style = TextStyle {
                size: l.title_size,
                line_height: (l.title_size * 1.25).round(),
                weight: Weight::BOLD,
            };
            let block = fit_line(text, &track.title, style, room);
            self.place_label(SLOT_TITLE, &block, l.title.x, l.title.y);
        }
        self.show(SLOT_TITLE, 1.0);
        let artist = TextStyle {
            size: l.artist_size,
            line_height: (l.artist_size * 1.3).round(),
            weight: Weight::MEDIUM,
        };
        let block = fit_line(text, &track.artist, artist, room);
        self.place_label(SLOT_ARTIST, &block, l.title.x, self.layout.artist_y);
        self.show(SLOT_ARTIST, 0.72);
    }

    fn layout_times(&mut self, text: &mut TextEngine) {
        let l = self.layout.clone();
        if self.track.is_none() || !l.card || self.duration <= 0.0 || self.shown_seconds.0 < 0 {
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
        let wordless = matches!(
            self.lyrics,
            LyricsState::Nothing | LyricsState::Ready(LyricsStatus::Missing)
        );
        let unsynced = self.lyrics == LyricsState::Ready(LyricsStatus::Unsynced);
        // A word on what there is not stays out of the way of the sleeve, which has the window
        // to itself then.
        let aside = (l.cinema || !l.card) && self.track.is_some() && wordless;
        let size = if aside {
            15.0 * s
        } else if unsynced {
            l.font * 0.4
        } else {
            l.font * 0.7
        };
        let style = TextStyle {
            size: size.round(),
            line_height: (size * 1.2).round(),
            weight: if aside { Weight::MEDIUM } else { Weight::BOLD },
        };
        let block = text.layout(message, style, Some(l.column_w));
        let (x, y) = if aside && !l.card {
            ((self.width - block.width) * 0.5, l.cover.y + l.cover.h + 24.0 * s)
        } else if aside {
            ((self.width - block.width) * 0.5, self.height - 46.0 * s)
        } else if self.track.is_none() {
            ((self.width - block.width) * 0.5, (self.height - block.height) * 0.5)
        } else if unsynced {
            (l.column_x, self.unsynced_top() - block.height - l.gap)
        } else {
            (l.column_x, l.anchor)
        };
        self.place_label(SLOT_MESSAGE, &block, x, y);
        self.show(SLOT_MESSAGE, 0.5);
    }

    /// Where lyrics without times start, y.
    fn unsynced_top(&self) -> f32 {
        let l = &self.layout;
        let clear = if l.cinema || !l.card { 60.0 } else { 8.0 } * self.scale;
        (l.top + clear + l.font * 0.5 + l.gap).round()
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
            Focus::Line(index) => {
                self.anchor = Anchor::Line(index);
                // Every line is seen from a little to another side.
                self.turn.target = TURNS[index % TURNS.len()];
            }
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

        // Interludes open while they are the focus. One that the view comes in on is open
        // already: its dots would stand on the next line until there was room for them.
        let at_once = self.snap || self.entrance;
        for (index, view) in self.interludes.iter_mut().enumerate() {
            view.open.target = if self.focus == Focus::Interlude(index) {
                1.0
            } else {
                0.0
            };
            if at_once {
                view.open.snap(view.open.target);
            }
            view.open.step(dt);
            moving |= !view.open.settle(0.002);
        }

        // Stack everything, open interludes taking room before their line.
        let dot_block = l.dot * 1.2 + l.gap;
        let mut y = 0.0;
        let mut next = 0;
        for (index, view) in self.lines.iter().enumerate() {
            while next < self.interludes.len() && self.song.interludes[next].before == index {
                self.interlude_positions[next] = y;
                y += dot_block * self.interludes[next].open.value.clamp(0.0, 1.0);
                next += 1;
            }
            self.positions[index] = y;
            let size = if self.focus == Focus::Line(index) { 1.0 } else { REST };
            y += view.height * size + l.gap;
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
            self.unsynced_top()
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
                // From either side, so that no line crosses another on the way.
                let from = if (index as f32) < center { -56.0 } else { 110.0 };
                view.y.snap(target_y + from * s);
                view.opacity.snap(0.0);
                view.entering = true;
                view.release_at = wall + (d.min(10.0) * 0.05) as f64;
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
                (if hovered { 1.0 } else { 0.86 }, 0.0, REST)
            } else if active {
                (1.0, 0.0, 1.0)
            } else if hovered {
                (0.85, 0.0, REST * 1.03)
            } else if free {
                (0.55, 0.0, REST)
            } else {
                // What was sung goes first; what comes next can be read ahead.
                let most = if (index as f32) < center { 0.34 } else { 0.5 };
                (
                    most * (-0.13 * (d - 1.0).max(0.0)).exp(),
                    ((d - 1.6).max(0.0) * 0.8 * s).min(l.max_blur),
                    REST,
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

            let across = if view.leftward { l.column_w * (1.0 - view.scale.value) } else { 0.0 };
            self.line_states[UI_SLOTS + index] = LineState {
                a: [
                    l.column_x + across,
                    view.y.value,
                    view.scale.value,
                    view.opacity.value,
                ],
                b: [view.blur.value, view.active.value, view.height, 0.0],
            };
        }
        if snap {
            self.turn.snap(self.turn.target);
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
            Target::Button(Button::Like) => Some(4),
            // It is there to be looked at once the pointer has come to rest.
            Target::Cover if self.controls.target > 0.0 => Some(5),
            _ => None,
        };
        for (index, glow) in self.hover_glow.iter_mut().enumerate() {
            glow.target = if hovered == Some(index) { 1.0 } else { 0.0 };
            glow.step(dt);
            moving |= !glow.settle(0.002);
        }
        self.controls.step(dt);
        moving |= !self.controls.settle(0.002);

        // With no words to stand beside, the sleeve has the window to itself. While the next
        // song's are still on their way it stays where it is.
        if let LyricsState::Ready(status) = self.lyrics {
            self.shift.target = if status == LyricsStatus::Missing {
                self.layout.alone
            } else {
                0.0
            };
        }
        let voice = if self.playing {
            self.voice_at(self.now)
        } else {
            None
        };
        if let Some([x, y]) = voice {
            self.voice[0].target = x;
            self.voice[1].target = y;
        }
        self.voice[2].target = if voice.is_some() { 0.42 } else { 0.0 };
        for (spring, close) in [
            (&mut self.art_mix, 0.002),
            (&mut self.flip, 0.001),
            (&mut self.shift, 0.1),
            (&mut self.arrive, 0.001),
            (&mut self.rise, 0.05),
            (&mut self.turn, 0.0008),
            (&mut self.contour_mix, 0.002),
            (&mut self.like_pop, 0.004),
        ] {
            spring.step(dt);
            moving |= !spring.settle(close);
        }
        // The lamp goes after the voice as long as there is one; that alone asks for no frames.
        for (spring, close) in self.voice.iter_mut().zip([0.5, 0.5, 0.004]) {
            spring.step(dt);
            let lit = !spring.settle(close);
            moving |= lit;
            self.backdrop_moved |= lit;
        }
        moving |= !self.playing && self.beat > 0.0;

        let bar_alpha = 0.45 + 0.55 * self.controls.value;
        let panel = self.panel_x();
        let arrived = self.arrive.value.clamp(0.0, 1.0);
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
            let (mut x, mut y) = self.label_pos[slot];
            if slot <= SLOT_REMAINING {
                x += panel;
                opacity *= arrived;
            }
            match slot {
                SLOT_TITLE => y += self.rise.value,
                SLOT_ARTIST => y += self.rise.value * 1.6,
                _ => {}
            }
            self.line_states[slot] = LineState {
                a: [x, y, 1.0, opacity],
                b: [0.0, 0.0, self.label_size[slot].1, 1.0],
            };
        }
        moving
    }

    fn build_shapes(&mut self) {
        self.shapes.clear();
        if self.track.is_some() {
            if !self.layout.card {
                if self.shift.value > 0.2 {
                    self.push_sleeve(self.aside());
                }
            } else {
                if self.layout.cinema {
                    self.push_sleeve(1.0);
                    self.push_contour();
                    self.push_heart();
                } else {
                    self.push_header();
                }
                self.push_transport();
            }
        }
        if self.song.synced {
            self.push_interludes();
        }
        let s = self.scale;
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

    /// The cover as a thing in the room: it stands in its own light, sways, and turns over to
    /// the next song's.
    fn push_sleeve(&mut self, shown: f32) {
        let l = &self.layout;
        let s = self.scale;
        let shown = shown * self.arrive.value.clamp(0.0, 1.0);
        let over = self.flip.value * PI;
        // Past the edge the other side shows: the new cover, the right way round.
        let (art, turned) = if self.flip.value > 0.5 {
            (1.0, over - PI)
        } else {
            (0.0, over)
        };
        let t = self.backdrop_time as f32;
        let beside = 1.0 - self.aside();
        let sway = 0.085 * (t * 0.46).sin() + 0.04 * (t * 0.27 + 1.3).sin();
        let lean = turned + 0.13 * beside + sway;
        let facing = lean.cos().abs();
        let bump = 1.0 + 0.014 * self.beat;
        let side = l.cover.w * bump;
        let rect = Rect::new(
            l.cover.x + self.panel_x() - (side - l.cover.w) * 0.5,
            l.cover.y - (side - l.cover.h) * 0.5,
            side,
            side,
        );
        let radius = l.cover_radius;
        let reach = side * 0.42;
        self.shapes.push(ShapeInstance {
            rect: rect.arr(),
            color: [1.0, 1.0, 1.0, shown * facing * (0.3 + 0.12 * self.loud.value + 0.26 * self.beat)],
            params: [art, reach, 0.0, 0.0],
            kind: [shape::HALO, radius, reach * 1.05, 0.0],
        });
        let blur = side * 0.13;
        self.shapes.push(ShapeInstance {
            rect: [rect.x, rect.y + side * 0.055, rect.w, rect.h],
            color: [0.0, 0.0, 0.0, 0.62 * shown],
            params: [0.0, blur, 0.0, 0.0],
            kind: [shape::SHADOW, radius, blur * 1.6, lean],
        });
        let edge = turned.sin().abs();
        // Pointed at, it goes dark behind the sign that it closes the lyrics.
        let pointed = self.hover_glow[5].value.clamp(0.0, 1.0);
        let bright = (1.0 - 0.35 * lean.sin().abs()) * (1.0 - 0.52 * pointed);
        self.shapes.push(ShapeInstance {
            rect: rect.arr(),
            color: [1.0, 1.0, 1.0, shown],
            // Where light glides over it, how much, and how bright it is the way it is turned.
            params: [art, 0.42 + lean * 3.4, 0.10 + 0.3 * edge, bright],
            kind: [shape::COVER, radius, 2.0 * s, lean],
        });
        if pointed > 0.004 {
            let size = (side * 0.2).clamp(28.0 * s, 72.0 * s) * (0.86 + 0.14 * pointed);
            let middle = [rect.x + side * 0.5, rect.y + side * 0.5];
            self.shapes.push(ShapeInstance {
                rect: [middle[0] - size * 0.5, middle[1] - size * 0.5, size, size],
                color: [PAPER[0], PAPER[1], PAPER[2], shown * pointed],
                params: [0.0; 4],
                kind: [shape::DOWN, 0.0, 1.0, lean],
            });
        }
    }

    /// The song from end to end, played up to where it is.
    fn push_contour(&mut self) {
        if self.duration <= 0.0 {
            return;
        }
        let l = &self.layout;
        let s = self.scale;
        let shown = self.arrive.value.clamp(0.0, 1.0) * (0.7 + 0.3 * self.controls.value);
        let accent = self.mixed_light().accent;
        let pitch = (5.0 * s).round().max(3.0);
        let thick = (3.0 * s).round().max(2.0);
        let n = ((l.bar.w + pitch - thick) / pitch).floor().max(1.0) as usize;
        let played = (self.now / self.duration).clamp(0.0, 1.0) as f32 * n as f32;
        let pointed = match self.hover {
            Target::Bar(at) => at * n as f32,
            _ => -10.0,
        };
        let hover = self.hover_glow[3].value;
        let x = l.bar.x + self.panel_x();
        let middle = l.bar.y + l.bar.h * 0.5;
        for i in 0..n {
            let k = i as f32;
            // It changes over from the start of the song to its end.
            let mix = (self.contour_mix.value * 1.7 - 0.7 * k / n as f32).clamp(0.0, 1.0);
            let level = lerp(
                level_of(&self.contour_before, i, n),
                level_of(&self.contour, i, n),
                mix,
            );
            let (from, to) = (k - played, k + 0.5 - pointed);
            let lively = 0.5 * self.beat * (-from * from / 30.0).exp() + 0.3 * hover * (-to * to / 14.0).exp();
            let tall = (thick + (l.bar.h - thick) * level) * (1.0 + lively);
            let ([r, g, b], alpha) = if k < played.floor() {
                (accent, 1.0)
            } else if k == played.floor() {
                (PAPER, 1.0)
            } else if k < pointed {
                (PAPER, 0.24 + 0.3 * hover)
            } else {
                (PAPER, 0.24)
            };
            self.shapes.push(ShapeInstance {
                rect: [x + k * pitch, middle - tall * 0.5, thick, tall],
                color: [r, g, b, alpha * shown],
                params: [0.0; 4],
                kind: [shape::RECT, thick * 0.5, 1.0, 0.0],
            });
        }
    }

    fn push_heart(&mut self) {
        let Some(liked) = self.liked else {
            return;
        };
        let l = &self.layout;
        let shown = self.arrive.value.clamp(0.0, 1.0);
        let glow = self.hover_glow[4].value;
        let size = l.heart.w * (1.0 + 0.5 * self.like_pop.value + 0.08 * glow);
        let rect = l.heart.grow((size - l.heart.w) * 0.5);
        let ([r, g, b], alpha) = if liked {
            (self.mixed_light().accent, 1.0)
        } else {
            (PAPER, 0.55 + 0.45 * glow)
        };
        self.shapes.push(ShapeInstance {
            rect: [rect.x + self.panel_x(), rect.y, rect.w, rect.h],
            color: [r, g, b, alpha * shown],
            params: [liked as u8 as f32, 1.0 * self.scale, 0.0, 0.0],
            kind: [shape::HEART, 0.0, 3.0 * self.scale, 0.0],
        });
    }

    /// Narrow windows: a small cover at the top and a plain line at the foot.
    fn push_header(&mut self) {
        let l = &self.layout;
        let s = self.scale;
        let blur = 10.0 * s;
        self.shapes.push(ShapeInstance {
            rect: [l.cover.x, l.cover.y + 3.0 * s, l.cover.w, l.cover.h],
            color: [0.0, 0.0, 0.0, 0.4],
            params: [0.0, blur, 0.0, 0.0],
            kind: [shape::SHADOW, l.cover_radius, blur * 1.6, 0.0],
        });
        let art = if self.flip.value > 0.5 { 1.0 } else { 0.0 };
        let turned = (self.flip.value - art) * PI;
        self.shapes.push(ShapeInstance {
            rect: l.cover.arr(),
            color: [1.0; 4],
            params: [art, 0.5, 0.0, 1.0],
            kind: [shape::COVER, l.cover_radius, 1.5 * s, turned],
        });
        if self.duration > 0.0 {
            let glow = self.hover_glow[3].value;
            self.shapes.push(ShapeInstance {
                rect: l.bar.arr(),
                color: [1.0, 1.0, 1.0, 0.45 + 0.55 * self.controls.value],
                params: [self.duration as f32, 0.9, 0.2, glow * 6.0 * s],
                kind: [shape::PROGRESS, l.bar.h * 0.5, 8.0 * s, 0.0],
            });
        }
    }

    fn push_transport(&mut self) {
        let shown = self.controls.value * self.arrive.value.clamp(0.0, 1.0);
        if shown <= 0.004 {
            return;
        }
        let l = &self.layout;
        let dx = self.panel_x();
        let play = if self.playing {
            shape::PAUSE
        } else {
            shape::PLAY
        };
        for (index, (rect, icon)) in l
            .buttons
            .iter()
            .zip([shape::PREVIOUS, play, shape::NEXT])
            .enumerate()
        {
            let glow = self.hover_glow[index].value;
            let rect = Rect::new(rect.x + dx, rect.y, rect.w, rect.h);
            let disc = index == 1 && l.cinema;
            let ([r, g, b], alpha, icon_rect) = if disc {
                let disc = rect.grow(rect.w * 0.035 * glow);
                self.shapes.push(ShapeInstance {
                    rect: disc.arr(),
                    color: [PAPER[0], PAPER[1], PAPER[2], shown],
                    params: [0.0; 4],
                    kind: [shape::CIRCLE, 0.0, 1.0, 0.0],
                });
                (INK, shown, disc.grow(-disc.w * 0.31))
            } else {
                let grow = if index == 1 { -0.18 } else { -0.04 };
                (PAPER, shown * (0.72 + 0.28 * glow), rect.grow(rect.w * (grow + 0.06 * glow)))
            };
            self.shapes.push(ShapeInstance {
                rect: icon_rect.arr(),
                color: [r, g, b, alpha],
                params: [0.0; 4],
                kind: [icon, 0.0, 1.0, 0.0],
            });
        }
    }

    /// While nobody sings: a row of bars on the wall that move with the song and fill up until
    /// the voice is back.
    fn push_interludes(&mut self) {
        const BARS: usize = 11;
        let l = &self.layout;
        let wall = self.wall_now();
        let accent = self.mixed_light().accent;
        let t = self.now;
        for (index, view) in self.interludes.iter().enumerate() {
            let open = view.open.value;
            if open < 0.01 {
                continue;
            }
            let gap = self.song.interludes[index];
            let through = ((t - gap.start) / (gap.end - gap.start).max(0.01)).clamp(0.0, 1.0) as f32;
            let left = (gap.end - t) as f32;
            let shown = open.min(1.0)
                * self.arrive.value.clamp(0.0, 1.0)
                * smooth(0.0, 0.45, (t - gap.start) as f32)
                * smooth(0.02, 0.4, left);
            let (pitch, thick) = (l.dot * 0.6, l.dot * 0.3);
            // It stands with the line that follows, and fills up the way that is read.
            let leftward = self.lines.get(gap.before).is_some_and(|l| l.leftward);
            let start = l.column_x
                + if self.center {
                    (l.column_w - pitch * BARS as f32) * 0.5
                } else if leftward {
                    l.column_w - pitch * BARS as f32 + thick * 0.7
                } else {
                    thick * 0.3
                };
            let middle = view.y.value + l.dot * 0.6;
            for k in 0..BARS {
                let i = k as f32;
                let at = if leftward { (BARS - 1 - k) as f32 } else { i };
                let swell = 0.5 + 0.5 * ((t * 2.3) as f32 - i * 0.62).sin();
                let ripple = 0.5 + 0.5 * ((t * 3.7) as f32 + i * 1.37).sin();
                let song = 0.35 + 0.65 * self.loud.value;
                let tall = l.dot * (0.26 + song * (0.42 * swell + 0.2 * ripple) + 0.34 * self.beat * ripple);
                let from = wall.seen(start + at * pitch, middle - tall * 0.5);
                let to = wall.seen(start + at * pitch + thick, middle + tall * 0.5);
                let lit = (through * BARS as f32 - i).clamp(0.0, 1.0);
                // The one that is filling has the light's own colour.
                let hot = lit * (1.0 - smooth(0.0, 2.6, through * BARS as f32 - i - 1.0));
                let color: [f32; 3] = std::array::from_fn(|c| lerp(1.0, accent[c], hot));
                self.shapes.push(ShapeInstance {
                    rect: [from[0], from[1], to[0] - from[0], to[1] - from[1]],
                    color: [color[0], color[1], color[2], shown * lerp(0.26, 1.0, lit)],
                    params: [0.0; 4],
                    kind: [shape::RECT, thick * 0.5, 1.0, 0.0],
                });
            }
        }
    }
}

/// How high bar `i` of `n` stands in a song's shape, 0..1.
fn level_of(shape: &[f32], i: usize, n: usize) -> f32 {
    if shape.is_empty() {
        return 0.0;
    }
    let from = i * shape.len() / n;
    let to = ((i + 1) * shape.len() / n).clamp(from + 1, shape.len().max(from + 1));
    let part = &shape[from.min(shape.len() - 1)..to.min(shape.len())];
    part.iter().sum::<f32>() / part.len().max(1) as f32
}

/// The title as posters have it: in capitals, without who else is on it, which the line below
/// says.
fn poster_title(title: &str) -> String {
    let guests = title.char_indices().find(|&(i, c)| {
        i > 0
            && matches!(c, '(' | '[')
            && ["feat", "ft.", "ft ", "with "].iter().any(|word| {
                title[i + 1..]
                    .get(..word.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(word))
            })
    });
    let cut = guests.map_or(title, |(i, _)| &title[..i]).trim();
    if cut.is_empty() { title } else { cut }.to_uppercase()
}

/// A title set as large as `width` lets it be, at most `most`: its text, broken in two where
/// that makes it clearly larger and cut short where even that is too long, and its size.
fn fit_title(text: &mut TextEngine, title: &str, width: f32, most: f32) -> (String, f32) {
    let least = most * 0.44;
    let title = poster_title(title);
    let mut words: Vec<String> = title.split_whitespace().map(str::to_owned).collect();
    let mut size_of = |s: &str| {
        let (_, ems) = text.shape(s, POSTER, false, Weight::BLACK);
        (width / ems.max(0.05)).min(most)
    };
    loop {
        let whole = words.join(" ");
        let one = size_of(&whole);
        let two = (1..words.len())
            .map(|i| {
                let (a, b) = (words[..i].join(" "), words[i..].join(" "));
                (size_of(&a).min(size_of(&b)), format!("{a}\n{b}"))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let (set, size) = match two {
            Some((size, broken)) if one < most * 0.8 && size > one * 1.12 => (broken, size),
            _ => (whole, one),
        };
        if size >= least {
            return (set, size.floor());
        }
        // Too long: a word less, or when there is only one, a letter less.
        if words.len() > 1 {
            words.pop();
        }
        let Some(last) = words.last_mut() else {
            return (set, least);
        };
        let had = last.ends_with('…');
        if had || words_are_one(&set) {
            last.pop();
            last.pop();
        }
        while last.ends_with([',', '-', '(', '&']) {
            last.pop();
        }
        last.push('…');
    }
}

fn words_are_one(set: &str) -> bool {
    !set.contains([' ', '\n'])
}

/// One voice of a line: its text, and where each part of that stands in the line's.
#[derive(Debug, Default, PartialEq)]
struct Voice {
    text: String,
    parts: Vec<(usize, usize)>,
}

impl Voice {
    /// Adds a part of the line, with one space where parts meet.
    fn push(&mut self, part: &str, at: usize) {
        let mut at = at;
        let mut part = part;
        if self.text.is_empty() || self.text.ends_with(char::is_whitespace) {
            let trimmed = part.trim_start();
            at += part.len() - trimmed.len();
            part = trimmed;
        }
        if part.trim().is_empty() {
            return;
        }
        if part.starts_with([',', '.', ';', '!', '?']) {
            self.text.truncate(self.text.trim_end().len());
        }
        self.parts.push((self.text.len(), at));
        self.text.push_str(part);
    }

    /// Where in the line the byte at `byte` of this voice's text is.
    fn source(&self, byte: usize) -> usize {
        let part = self.parts.partition_point(|p| p.0 <= byte).saturating_sub(1);
        self.parts.get(part).map_or(byte, |(from, at)| byte - from + at)
    }
}

/// The lead of a line, and what is sung behind it: the words in brackets, without them.
fn voices(line: &str) -> (Voice, Voice) {
    let mut voices = [Voice::default(), Voice::default()];
    let mut depth = 0;
    let mut from = 0;
    for (i, c) in line.char_indices() {
        let step = match c {
            '(' | '（' => 1,
            ')' | '）' if depth > 0 => -1,
            _ => continue,
        };
        voices[(depth > 0) as usize].push(&line[from..i], from);
        if step > 0 && depth == 0 && !voices[1].text.is_empty() {
            // One thing after another behind the lead.
            voices[1].text.push(' ');
        }
        depth += step;
        from = i + c.len_utf8();
    }
    voices[(depth > 0) as usize].push(&line[from..], from);
    for voice in &mut voices {
        voice.text.truncate(voice.text.trim_end().len());
    }
    let [lead, behind] = voices;
    if lead.text.is_empty() && behind.text.is_empty() {
        // Nothing but brackets: as it was written.
        let whole = Voice {
            text: line.to_owned(),
            parts: vec![(0, 0)],
        };
        return (whole, behind);
    }
    (lead, behind)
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

/// Glyph instances for one voice of a lyric line, `top` pixels down in it, each tagged with its
/// word's timing and extent; and in `spots` where each word is.
fn push_line_glyphs(
    out: &mut Vec<GlyphInstance>,
    spots: &mut Vec<(f32, [f32; 2])>,
    block: &TextBlock,
    (line, voice): (&Line, &Voice),
    slot: u32,
    top: f32,
    flags: u32,
) {
    let word_of = |byte: usize| -> Option<usize> {
        let byte = voice.source(byte);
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
    let middle_of = |visual: u32| {
        let visual = block.lines[visual as usize];
        top + visual.top + visual.height * 0.5
    };
    for &(word, visual, left, right) in &extents {
        spots.push((
            line.words[word].start as f32,
            [(left + right) * 0.5, middle_of(visual)],
        ));
    }
    for glyph in &block.glyphs {
        let [x, y, w, h] = glyph.rect;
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
        let flags = if glyph.color { flags | FLAG_COLOR } else { flags };
        out.push(GlyphInstance {
            rect: [x, y + top, w, h],
            uv: glyph.uv,
            word: timing,
            extra: [width, center, glyph.spread, middle_of(glyph.visual_line)],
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

    /// What Psst draws over the foot of the lyrics, at a scale.
    fn foot(s: f32) -> Foot {
        Foot { beside: 64.0 * s, whole: 96.0 * s }
    }

    #[test]
    fn the_words_end_above_the_player_in_every_window() {
        for s in [1.0f32, 1.25, 1.5, 2.0] {
            for (w, h) in [(900.0, 580.0), (900.0, 1000.0), (960.0, 1040.0), (1320.0, 860.0), (2560.0, 1440.0), (3840.0, 2160.0), (3440.0, 1440.0)] {
                let (w, h) = (w * s, h * s);
                let l = Layout::compute_scaled(w, h, s, 1.0, foot(s));
                assert_eq!(l.card, wide(w, h, s), "{w}×{h}: one of the two says what plays");
                let top = h - if l.card { 64.0 } else { 96.0 } * s;
                assert!(l.floor <= top, "{w}×{h}: {} under {top}", l.floor);
                assert!(l.fade.windows(2).all(|f| f[0] < f[1]), "{w}×{h}: {:?}", l.fade);
                assert!(l.anchor > l.fade[1] && l.anchor + l.font < l.fade[2], "{w}×{h}");
                assert!(l.column_x >= 0.0 && l.column_x + l.column_w <= w, "{w}×{h}");
                assert!(l.cover.x >= 0.0 && l.cover.x + l.cover.w <= w, "{w}×{h}");
                assert!(l.cover.y >= 0.0 && l.cover.y + l.cover.h < l.floor, "{w}×{h}");
            }
        }
    }

    #[test]
    fn a_break_has_its_room_when_the_lyrics_open_in_it() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        let mut lyrics = lyrics();
        for line in &mut lyrics.lines {
            line.start_ms += 8000;
        }
        scene.set_lyrics(&lyrics);
        scene.set_playing(true);
        scene.enter();
        for frame in 0..120 {
            let t = 3.0 + frame as f64 / 60.0;
            scene.update(&mut text, t, t, 1.0 / 60.0);
            assert_eq!(scene.focus, Focus::Interlude(0));
            let dots = scene.interludes[0].y.value + scene.layout.dot * 1.2;
            let line = scene.lines[0].y.value;
            assert!(line >= dots, "frame {frame}: the line at {line}, the dots to {dots}");
        }
    }

    #[test]
    fn a_large_window_shows_the_same_picture_larger() {
        let small = Layout::compute(1920.0, 1080.0, 1.0);
        let large = Layout::compute(2560.0, 1440.0, 1.0);
        let grown = |a: f32, b: f32| (b / a - 4.0 / 3.0).abs() < 0.04;
        assert!(grown(small.cover.w, large.cover.w));
        assert!(grown(small.font, large.font), "{} {}", small.font, large.font);
        assert!(grown(small.column_x, large.column_x));
        assert!(grown(small.title_size, large.title_size));
        // Twice as wide, it stands in the middle.
        let wide = Layout::compute(5120.0, 1440.0, 1.0);
        let aside = wide.column_x + wide.column_w - 2560.0;
        assert!((aside - (2560.0 - wide.cover.x)).abs() < 160.0, "{aside}");
    }

    #[test]
    fn the_sleeve_closes_the_lyrics_only_where_there_is_a_player_to_open_them() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&lyrics());
        scene.set_playing(true);
        run(&mut scene, &mut text, 0.0, 6.0);
        let middle = |scene: &Scene| {
            let cover = scene.layout.cover;
            (cover.x + scene.panel_x() + cover.w * 0.5, cover.y + cover.h * 0.5)
        };
        let (x, y) = middle(&scene);
        assert_eq!(scene.click(x, y), None, "a window with nothing but the lyrics");
        scene.set_foot(foot(1.0));
        run(&mut scene, &mut text, 6.0, 7.0);
        let (x, y) = middle(&scene);
        assert_eq!(scene.click(x, y), Some(Action::Close));
        // In a narrow window the words are where the sleeve would be.
        scene.resize(960.0, 1040.0, 1.0);
        run(&mut scene, &mut text, 7.0, 9.0);
        let (x, y) = middle(&scene);
        assert_ne!(scene.click(x, y), Some(Action::Close));
    }

    #[test]
    fn a_button_that_has_faded_still_works() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&lyrics());
        scene.set_playing(true);
        scene.set_controls_visible(false);
        run(&mut scene, &mut text, 0.0, 6.0);
        assert!(scene.controls.value < 0.01);
        let play = scene.layout.buttons[1];
        let x = play.x + scene.panel_x() + play.w * 0.5;
        assert_eq!(scene.click(x, play.y + play.h * 0.5), Some(Action::PlayPause));
    }

    #[test]
    fn a_paused_room_takes_the_light_it_is_given() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        let still = |scene: &mut Scene, text: &mut TextEngine, frames: usize| {
            for frame in 0..frames {
                scene.update(text, frame as f64 / 60.0, 5.0, 1.0 / 60.0);
            }
        };
        still(&mut scene, &mut text, 200);
        assert!(!scene.backdrop_moved(), "it stands still");
        let mut light = scene.light;
        light.accent = [0.2, 0.7, 0.1];
        assert_ne!(light, scene.light);
        scene.set_light(light);
        still(&mut scene, &mut text, 1);
        assert!(scene.backdrop_moved(), "it is painted in its new light");
        still(&mut scene, &mut text, 200);
        assert!(!scene.backdrop_moved());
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
        for frame in 0..240 {
            scene.update(&mut text, 14.5 + frame as f64 / 60.0, 14.5, 1.0 / 60.0);
        }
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
    fn what_is_sung_behind_goes_apart_and_keeps_its_time() {
        let split = |line: &str| {
            let (lead, behind) = voices(line);
            (lead.text, behind.text)
        };
        let is = |line: &str, lead: &str, behind: &str| {
            assert_eq!(split(line), (lead.to_owned(), behind.to_owned()), "{line}");
        };
        is("Leave it running (running)", "Leave it running", "running");
        is("(Turn around) and go (and go), now", "and go, now", "Turn around and go");
        is("(Ooh, ooh)", "", "Ooh, ooh");
        is("No brackets at all", "No brackets at all", "");
        is("Never closed (so what", "Never closed", "so what");
        is("()", "()", "");
        // Every byte still knows where in the line it came from.
        let line = "Leave (yeah) it on";
        let (lead, behind) = voices(line);
        for voice in [&lead, &behind] {
            for (at, c) in voice.text.char_indices() {
                assert_eq!(line[voice.source(at)..].chars().next(), Some(c));
            }
        }
        assert_eq!(behind.source(0), line.find("yeah").unwrap());
    }

    #[test]
    fn titles_fill_the_width_like_posters() {
        let mut text = TextEngine::new();
        let mut fit = |title: &str| fit_title(&mut text, title, 400.0, 74.0);
        assert_eq!(fit("Dune"), ("DUNE".to_owned(), 74.0));
        assert_eq!(fit("Dune (feat. Somebody Else)").0, "DUNE");
        let (two, size) = fit("Nobody Drives Home Tonight");
        assert_eq!(two, "NOBODY DRIVES\nHOME TONIGHT");
        assert!(size > 60.0, "{size}");
        let (long, size) = fit(&"A Title Without An End ".repeat(8));
        assert!(long.ends_with('…') && long.lines().count() == 2, "{long}");
        assert!(size >= 30.0, "{size}");
        let (word, _) = fit(&"Oh".repeat(90));
        assert!(word.ends_with('…'), "{word}");
    }

    #[test]
    fn the_sleeve_turns_over_to_the_next_song() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        let shown = |scene: &Scene| {
            let cover = scene.shapes.iter().find(|s| s.kind[0] == shape::COVER);
            cover.expect("a sleeve").params[0]
        };
        scene.set_track(Some(track()));
        scene.set_art(Light::of(&[[200, 40, 40]; 16]));
        run(&mut scene, &mut text, 0.0, 1.0);
        assert_eq!(shown(&scene), 1.0, "the first cover is simply there");
        scene.set_track(Some(TrackInfo { id: "u".into(), ..track() }));
        scene.set_art(Light::of(&[[40, 40, 200]; 16]));
        run(&mut scene, &mut text, 1.0, 1.1);
        assert_eq!(shown(&scene), 0.0, "still the old one, turning away");
        run(&mut scene, &mut text, 1.1, 4.0);
        assert_eq!(shown(&scene), 1.0);
        assert!((scene.flip.value - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_song_without_words_has_the_window_to_itself() {
        let mut text = TextEngine::new();
        let mut scene = Scene::new(1600.0, 900.0, 1.0);
        scene.set_track(Some(track()));
        scene.set_lyrics(&LyricsPayload {
            track_id: "t".into(),
            status: LyricsStatus::Missing,
            lines: Vec::new(),
        });
        run(&mut scene, &mut text, 0.0, 3.0);
        let play = scene.layout.buttons[1];
        assert_eq!(scene.click(800.0, play.y + play.h * 0.5), Some(Action::PlayPause));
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
                l.font >= 24.0 * s - 1.0 && l.font <= 104.0 * s + 1.0,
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
