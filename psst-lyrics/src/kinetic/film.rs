//! A Dynamic Lyrics film: the plan the director writes once per song and the player reads
//! every frame. Saved as JSON next to the song's pictures.
//!
//! A film is a list of scenes (the song's sections: what the world looks like) and a list of
//! shots (the sung lines: how the words are set), plus the song's beat and loudness.

use serde::{Deserialize, Serialize};

pub use super::music::Music;

/// Bumped whenever the director changes enough that old films should be rebuilt.
pub const FILM_VERSION: u32 = 6;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Film {
    pub version: u32,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f32,
    /// Whether the song had timed lyrics; without them the film runs on the title alone.
    pub synced: bool,
    pub look: Look,
    pub palette: Palette,
    pub faces: Faces,
    pub music: Music,
    pub scenes: Vec<Scene>,
    pub shots: Vec<Shot>,
    /// Pictures beside the cover. Picture 0 is always the cover; these follow it.
    pub pictures: Vec<Picture>,
}

impl Film {
    /// The scene playing at `t`: the last one that has started.
    pub fn scene_at(&self, t: f32) -> usize {
        self.scenes
            .partition_point(|s| s.start <= t)
            .saturating_sub(1)
    }
}

/// The art direction of the whole film, picked from the song's genres, sound, words and cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Look {
    /// Loud flat colour, huge condensed capitals, hard shadows and stickers.
    Poster,
    /// Dark rooms, glowing tubes, script and condensed capitals.
    Neon,
    /// Photocopies, paper, marker and tape.
    Zine,
    /// Blackletter, grain, red on black, candle flicker.
    Gothic,
    /// Soft serif italics, haze and slow colour.
    Dream,
    /// A strict grid, one typeface, rules and numbers.
    Swiss,
    /// Chrome type, sparkles and wide faces.
    Chrome,
    /// Warm seventies colour, sunbursts and fat italics.
    Retro,
    /// Grain, letterbox, typewriter captions and photographs.
    Film,
    /// Aggressive capitals, flashes, glitches and shake.
    Street,
    /// The cover art is the world: type sits on it, cut from it, stuck onto it.
    Cover,
    /// Quiet editorial serif, lots of space.
    Editorial,
}

impl Look {
    pub const ALL: [Look; 12] = [
        Look::Poster,
        Look::Neon,
        Look::Zine,
        Look::Gothic,
        Look::Dream,
        Look::Swiss,
        Look::Chrome,
        Look::Retro,
        Look::Film,
        Look::Street,
        Look::Cover,
        Look::Editorial,
    ];

    /// How much things move and hit, 0.5 to 1.4.
    pub fn motion(self) -> f32 {
        match self {
            Look::Street => 1.35,
            Look::Poster | Look::Chrome => 1.15,
            Look::Cover | Look::Zine | Look::Retro => 1.0,
            Look::Neon | Look::Gothic => 0.9,
            Look::Film => 0.75,
            Look::Swiss => 0.7,
            Look::Dream | Look::Editorial => 0.6,
        }
    }

    /// Whether the stage is usually light (paper) rather than dark.
    pub fn light(self) -> bool {
        matches!(self, Look::Zine | Look::Editorial | Look::Swiss)
    }
}

/// Colours, as sRGB 0..1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    /// The stage colour.
    pub bg: [f32; 3],
    /// Main text colour on the stage.
    pub ink: [f32; 3],
    /// A light colour for stickers and paper.
    pub paper: [f32; 3],
    /// The loudest colour from the cover.
    pub hot: [f32; 3],
    /// A contrasting second colour.
    pub cool: [f32; 3],
    /// A bright highlight (starbursts, neon).
    pub pop: [f32; 3],
    /// A deep shade of the hot colour, for shadows and bands.
    pub deep: [f32; 3],
    /// How bright the cover is overall.
    pub luma: f32,
}

impl Palette {
    pub fn get(&self, slot: Slot) -> [f32; 3] {
        match slot {
            Slot::Bg => self.bg,
            Slot::Ink => self.ink,
            Slot::Paper => self.paper,
            Slot::Hot => self.hot,
            Slot::Cool => self.cool,
            Slot::Pop => self.pop,
            Slot::Deep => self.deep,
        }
    }

    /// The palette as a scene's tone shifts it: the stage takes another colour and the inks
    /// follow so they still read.
    pub fn toned(&self, tone: Tone) -> Palette {
        let mut p = *self;
        match tone {
            Tone::Base => {}
            Tone::Inverse => {
                p.bg = self.paper;
                p.paper = self.bg;
                p.ink = darkest(self.bg, self.ink);
            }
            Tone::Hot => {
                p.bg = self.hot;
                p.hot = self.paper;
                p.deep = self.deep;
                p.ink = readable_on(self.hot, self.paper, self.bg);
            }
            Tone::Cool => {
                p.bg = self.cool;
                p.cool = self.hot;
                p.hot = self.pop;
                p.ink = readable_on(self.cool, self.paper, self.bg);
            }
            Tone::Mono => {
                p.bg = [0.02, 0.02, 0.025];
                p.ink = [0.97, 0.97, 0.96];
                p.paper = [0.97, 0.97, 0.96];
                p.cool = [0.55, 0.55, 0.56];
            }
            Tone::Deep => {
                p.bg = self.deep;
                p.ink = readable_on(self.deep, self.paper, self.bg);
            }
        }
        p
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn darkest(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    if luma(a) <= luma(b) {
        a
    } else {
        b
    }
}

fn readable_on(stage: [f32; 3], light: [f32; 3], dark: [f32; 3]) -> [f32; 3] {
    if (luma(light) - luma(stage)).abs() >= (luma(dark) - luma(stage)).abs() {
        light
    } else {
        dark
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Slot {
    Bg,
    Ink,
    Paper,
    Hot,
    Cool,
    Pop,
    Deep,
}

/// The typefaces a film uses, by role.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Faces {
    /// Huge words.
    pub display: Face,
    /// Sticker labels and stacked words.
    pub label: Face,
    /// Handwritten and neon lines.
    pub script: Face,
    /// Editorial words.
    pub serif: Face,
    /// Captions and typewriter.
    pub mono: Face,
    /// Bangs, booms and shouts.
    pub shout: Face,
}

impl Faces {
    pub fn all(&self) -> [Face; 6] {
        [
            self.display,
            self.label,
            self.script,
            self.serif,
            self.mono,
            self.shout,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Face {
    Anton,
    ArchivoBlack,
    BarlowCondensed,
    DmSerif,
    DmSerifItalic,
    Pacifico,
    PermanentMarker,
    Poppins,
    RubikMono,
    Sacramento,
    SpaceMono,
    Fraktur,
    YoungSerif,
    Inter,
    Abril,
    Bangers,
    Caveat,
    Cinzel,
    Monoton,
    Pirata,
    Playfair,
    RubikGlitch,
    RubikWet,
    Shrikhand,
    SpecialElite,
    Syne,
    Unbounded,
    Vt323,
    /// Pictograms.
    Emoji,
}

impl Face {
    pub fn family(self) -> &'static str {
        match self {
            Face::Anton => "Anton",
            Face::ArchivoBlack => "Archivo Black",
            Face::BarlowCondensed => "Barlow Condensed",
            Face::DmSerif | Face::DmSerifItalic => "DM Serif Display",
            Face::Pacifico => "Pacifico",
            Face::PermanentMarker => "Permanent Marker",
            Face::Poppins => "Poppins",
            Face::RubikMono => "Rubik Mono One",
            Face::Sacramento => "Sacramento",
            Face::SpaceMono => "Space Mono",
            Face::Fraktur => "UnifrakturMaguntia",
            Face::YoungSerif => "Young Serif",
            Face::Inter => crate::text::FAMILY,
            Face::Abril => "Abril Fatface",
            Face::Bangers => "Bangers",
            Face::Caveat => "Caveat",
            Face::Cinzel => "Cinzel Decorative Black",
            Face::Monoton => "Monoton",
            Face::Pirata => "Pirata One",
            Face::Playfair => "Playfair Display",
            Face::RubikGlitch => "Rubik Glitch",
            Face::RubikWet => "Rubik Wet Paint",
            Face::Shrikhand => "Shrikhand",
            Face::SpecialElite => "Special Elite",
            Face::Syne => "Syne",
            Face::Unbounded => "Unbounded",
            Face::Vt323 => "VT323",
            Face::Emoji => "Noto Emoji",
        }
    }

    pub fn weight(self) -> u16 {
        match self {
            Face::BarlowCondensed | Face::Poppins | Face::Syne => 800,
            Face::SpaceMono | Face::Inter | Face::Caveat => 700,
            Face::Cinzel | Face::Playfair | Face::Unbounded => 900,
            Face::Emoji => 500,
            _ => 400,
        }
    }

    pub fn italic(self) -> bool {
        matches!(self, Face::DmSerifItalic | Face::Playfair)
    }

    /// Set in capitals.
    pub fn caps(self) -> bool {
        matches!(
            self,
            Face::Anton
                | Face::ArchivoBlack
                | Face::BarlowCondensed
                | Face::RubikMono
                | Face::Poppins
                | Face::Bangers
                | Face::Unbounded
                | Face::Monoton
                | Face::Cinzel
                | Face::RubikGlitch
        )
    }

    /// Handwriting and script: no outlines, glows suit them.
    pub fn script(self) -> bool {
        matches!(
            self,
            Face::Pacifico | Face::Sacramento | Face::PermanentMarker | Face::Caveat
        )
    }

    /// Strokes too thin or too busy for an outline or a heavy shadow.
    pub fn delicate(self) -> bool {
        self.script()
            || matches!(
                self,
                Face::Monoton | Face::RubikGlitch | Face::Vt323 | Face::Fraktur | Face::Emoji
            )
    }

    /// Extended faces: a line in them takes a lot of room.
    pub fn wide(self) -> bool {
        matches!(
            self,
            Face::Unbounded | Face::Syne | Face::RubikMono | Face::Monoton | Face::Cinzel
        )
    }

    /// Blackletter and other faces that only read when large.
    pub fn ornate(self) -> bool {
        matches!(
            self,
            Face::Fraktur | Face::Pirata | Face::Monoton | Face::Sacramento | Face::RubikWet
        )
    }
}

/// The font files behind every [`Face`].
pub static FONT_FILES: [&[u8]; 28] = [
    include_bytes!("../../assets/fonts/dynamic/Anton-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/ArchivoBlack-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/BarlowCondensed-ExtraBold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/DMSerifDisplay-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/DMSerifDisplay-Italic.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Pacifico-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/PermanentMarker-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Poppins-ExtraBold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/RubikMonoOne-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Sacramento-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/SpaceMono-Bold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/UnifrakturMaguntia-Book.ttf"),
    include_bytes!("../../assets/fonts/dynamic/YoungSerif-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/AbrilFatface-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Bangers-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Caveat-Bold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/CinzelDecorative-Black.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Monoton-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/PirataOne-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/PlayfairDisplay-BlackItalic.ttf"),
    include_bytes!("../../assets/fonts/dynamic/RubikGlitch-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/RubikWetPaint-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Shrikhand-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/SpecialElite-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Syne-ExtraBold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Unbounded-Black.ttf"),
    include_bytes!("../../assets/fonts/dynamic/VT323-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/NotoEmoji-Medium.ttf"),
];

/// A picture the film can show besides the cover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub kind: PictureKind,
    /// Where the picture is kept, relative to the Dynamic Lyrics folder.
    pub file: String,
    /// Average brightness, 0 to 1.
    pub luma: f32,
    /// Width over height.
    #[serde(default = "square")]
    pub aspect: f32,
}

fn square() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureKind {
    /// A photo of one of the song's artists.
    Artist,
    /// Another photo of the main artist.
    Gallery,
    /// Another release's cover.
    Release,
}

/// One section of the song and the world it plays in.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene {
    pub start: f32,
    pub end: f32,
    pub role: Role,
    pub back: Back,
    /// Which picture the backdrop shows: 0 is the cover.
    pub picture: u8,
    pub tone: Tone,
    pub particles: Particles,
    /// The pictogram particles use, and the scene's big motif.
    pub motif: Option<char>,
    /// How hard the section hits, 0..1.
    pub energy: f32,
    pub seed: u32,
    pub enter: Transition,
    /// Sections heard before (a chorus coming back): 0 the first time.
    pub repeat: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Intro,
    Verse,
    Chorus,
    Bridge,
    Break,
    Outro,
}

/// What fills the frame behind the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Back {
    /// Flat colour with a faint fall of light.
    Solid,
    /// The picture, drifting.
    Image,
    /// The picture in two colours.
    Duotone,
    /// The picture in printed dots.
    Halftone,
    /// The picture photocopied: hard black and white.
    Xerox,
    /// The picture in a few flat colours.
    Poster,
    /// The picture far out of focus, dimmed.
    Blur,
    /// The picture and a slab of colour across it.
    Split,
    /// Ruled paper.
    Paper,
    /// A turning sunburst.
    Rays,
    /// Soft clouds of colour drifting.
    Aura,
    /// Sliding bands.
    Stripes,
    /// Graph-paper grid.
    Grid,
    /// A night sky.
    Stars,
    /// Checkerboard.
    Checker,
    /// Prints of the pictures stuck about.
    Collage,
    /// Rings rushing outward on the beat.
    Tunnel,
    /// The picture on an old screen: scanlines and colour fringes.
    Screen,
    /// Smoke drifting through the dark.
    Smoke,
}

impl Back {
    /// Whether the backdrop shows a picture.
    pub fn pictured(self) -> bool {
        matches!(
            self,
            Back::Image
                | Back::Duotone
                | Back::Halftone
                | Back::Xerox
                | Back::Poster
                | Back::Blur
                | Back::Split
                | Back::Collage
                | Back::Screen
        )
    }
}

/// How a scene colours the palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tone {
    Base,
    /// Light and dark swap.
    Inverse,
    /// The stage takes the loudest colour.
    Hot,
    /// The stage takes the second colour.
    Cool,
    /// Black and white with one colour.
    Mono,
    /// A deep shade of the loudest colour.
    Deep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Particles {
    None,
    Rain,
    Snow,
    Embers,
    Sparkles,
    Bubbles,
    Ash,
    Petals,
    Confetti,
    Dust,
    /// The scene's motif, falling or floating.
    Icons,
}

/// How a new scene takes over the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Transition {
    Cut,
    /// Bars of colour sweep across.
    Wipe,
    /// A circle opens from the middle.
    Iris,
    /// Stripes close like blinds.
    Blinds,
    /// Printed dots grow and give way.
    Dots,
    /// White, then the new scene.
    Flash,
    /// The frame tears into slices.
    Glitch,
    /// The old scene is pushed off.
    Push,
    /// The camera flies through.
    Zoom,
}

/// One stretch of words on screen: one sung line, or a page of fast lines.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shot {
    /// Seconds into the song.
    pub start: f32,
    pub end: f32,
    pub layout: Layout,
    pub words: Vec<Word>,
    /// Where each sung line after the first starts in `words`, for pages of several lines.
    #[serde(default)]
    pub breaks: Vec<u16>,
    pub seed: u32,
    /// How hard this moment hits, 0..1.
    pub energy: f32,
    pub chorus: bool,
    /// How many times this line came before: repeats keep their design.
    pub repeat: u8,
    pub enter: Enter,
    pub face: Face,
    pub ink: Slot,
    pub accent: Slot,
    /// A pictogram that goes with the line.
    pub icon: Option<char>,
    /// A backdrop of its own over the scene's.
    pub back: Option<Back>,
    /// The picture the layout uses, when it uses one.
    pub picture: u8,
    /// Ad-libs and backing vocals over the shot: set small, around its words rather than
    /// among them, each as it is sung.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adlibs: Vec<Word>,
}

impl Shot {
    /// The sung lines of the shot, as ranges of `words`.
    pub fn lines(&self) -> Vec<std::ops::Range<usize>> {
        let mut out = Vec::with_capacity(self.breaks.len() + 1);
        let mut start = 0;
        for &b in &self.breaks {
            let b = (b as usize).min(self.words.len());
            if b > start {
                out.push(start..b);
                start = b;
            }
        }
        if start < self.words.len() || out.is_empty() {
            out.push(start..self.words.len());
        }
        out
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    /// When it is sung, seconds into the song.
    pub at: f32,
    /// How long it is held, seconds.
    pub hold: f32,
    pub emphasis: bool,
    pub fx: Fx,
    /// A colour the word names, sRGB.
    pub tint: Option<[f32; 3]>,
    /// Sung aside, in parentheses: an ad-lib or a backing vocal.
    pub aside: bool,
    /// Words of a shot that rhyme share a group; 0 is none.
    pub rhyme: u8,
    /// The word that brings the shot's pictogram.
    #[serde(default)]
    pub icon: bool,
    /// A letter of a word spelled out, G-R-E-Y, which comes on by itself: which such word of
    /// its line it belongs to, counting from 1. 0 for a word sung whole.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spelled: u8,
}

/// What a word does on its own, from what it means or how it is sung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fx {
    None,
    /// Letters drop in from above and bounce.
    Fall,
    /// Letters float up into place.
    Rise,
    /// Letters tremble.
    Shake,
    /// The word turns in.
    Spin,
    /// The word stretches over a held note.
    Stretch,
    /// Slices of the word jump aside, colours split.
    Glitch,
    /// The word sputters on like a failing light.
    Flicker,
    /// The word sags and drips.
    Melt,
    /// The word glows hot and sheds sparks.
    Burn,
    /// The word frosts over and stops dead.
    Freeze,
    /// The letters blow apart after the word lands.
    Explode,
    /// Letters ride a wave.
    Wave,
    /// Set bigger than its neighbours.
    Big,
    /// Set smaller than its neighbours.
    Small,
    /// Trailing copies.
    Echo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Layout {
    /// The song's name, before the first line.
    Title,
    /// One word at a time, filling the frame, the line along the foot.
    Giant,
    /// A word on a starburst.
    Burst,
    /// Glowing script.
    Neon,
    /// The line with trailing echoes behind each word.
    Echo,
    /// Words on coloured stickers, stacked.
    Labels,
    /// A centred stack of mixed sizes.
    Stack,
    /// Full-width bands of colour, one word or phrase each.
    Blocks,
    /// Words thrown across the frame at angles.
    Scatter,
    /// The line bent around a disc.
    Arc,
    /// The line repeated in sliding rows.
    Tile,
    /// Typed out a letter at a time.
    Typewriter,
    /// The line rolls across in huge type.
    Marquee,
    /// Two rows sliding in from either side.
    Split,
    /// A picture in a frame with the line as its headline.
    Poster,
    /// Words dealt into a grid of cells.
    Grid,
    /// Messages on a phone, one bubble per line.
    Bubbles,
    /// Huge words cut out of the picture.
    Cutout,
    /// Letters cut from different magazines.
    Ransom,
    /// A word spelled out, its letters stamped on one by one.
    Spell,
    /// A line over the intro, before the beat comes in: letterboxed, like a film's opening.
    Subtitle,
    /// A page of fast lines that builds up as they are sung.
    Flow,
    /// A wall of words lighting up as they are sung.
    Wall,
    /// Between lines: the world moves, no words.
    Interlude,
    /// After the last line: the credits.
    Outro,
}

impl Layout {
    /// Every layout that sets sung words.
    pub const SUNG: [Layout; 22] = [
        Layout::Giant,
        Layout::Burst,
        Layout::Neon,
        Layout::Echo,
        Layout::Labels,
        Layout::Stack,
        Layout::Blocks,
        Layout::Scatter,
        Layout::Arc,
        Layout::Tile,
        Layout::Typewriter,
        Layout::Marquee,
        Layout::Split,
        Layout::Poster,
        Layout::Grid,
        Layout::Bubbles,
        Layout::Cutout,
        Layout::Ransom,
        Layout::Flow,
        Layout::Wall,
        Layout::Spell,
        Layout::Subtitle,
    ];
}

/// How a shot starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Enter {
    Cut,
    Flash,
    Zoom,
    Shake,
    /// The camera slams in from close.
    Punch,
    /// The frame whips sideways.
    Whip,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}
