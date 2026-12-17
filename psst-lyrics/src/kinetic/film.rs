//! A Dynamic Lyrics film: the plan the director writes once per song and the player reads
//! every frame. Saved as JSON next to the song's cover.

use serde::{Deserialize, Serialize};

/// Bumped whenever the director changes enough that old films should be rebuilt.
pub const FILM_VERSION: u32 = 3;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Film {
    pub version: u32,
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f32,
    pub style: Style,
    pub palette: Palette,
    pub faces: Faces,
    pub shots: Vec<Shot>,
    /// Whether the song had timed lyrics; without them the film runs on the title alone.
    pub synced: bool,
}

/// The overall look, picked from the cover and the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// The cover art is the world: type sits on it, cut from it, stuck onto it.
    CoverWorld,
    /// Black stage, bold geometric type in a few loud colours.
    TypeOnly,
    /// Dark, glowing script and condensed caps over a dim, blurred cover.
    NeonNight,
    /// Paper, marker and serif, like a photocopied zine.
    Zine,
}

/// Colours, as sRGB 0..1.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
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
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot {
    Bg,
    Ink,
    Paper,
    Hot,
    Cool,
    Pop,
}

/// The typefaces a film uses, by role.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Faces {
    /// Huge words.
    pub display: Face,
    /// Sticker labels and stacked words.
    pub label: Face,
    /// Handwritten and neon lines.
    pub script: Face,
    /// Editorial small words.
    pub serif: Face,
    /// Typewriter.
    pub mono: Face,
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
        }
    }

    pub fn weight(self) -> u16 {
        match self {
            Face::BarlowCondensed | Face::Poppins => 800,
            Face::SpaceMono | Face::Inter => 700,
            _ => 400,
        }
    }

    pub fn italic(self) -> bool {
        self == Face::DmSerifItalic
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
        )
    }

    /// Handwriting and script: no outlines, glows suit them.
    pub fn script(self) -> bool {
        matches!(
            self,
            Face::Pacifico | Face::Sacramento | Face::PermanentMarker
        )
    }
}

/// The font files behind every [`Face`].
pub static FONT_FILES: [&[u8]; 13] = [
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
];

/// One stretch of the film, usually one sung line.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shot {
    /// Seconds into the song.
    pub start: f32,
    pub end: f32,
    pub kind: Kind,
    pub words: Vec<Word>,
    pub seed: u32,
    /// How hard this moment hits, 0..1.
    pub energy: f32,
    pub chorus: bool,
    pub back: Back,
    pub enter: Enter,
    pub face: Face,
    pub ink: Slot,
    pub accent: Slot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    /// When it is sung, seconds into the song.
    pub at: f32,
    pub emphasis: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// The song's name, before the first line.
    Title,
    /// Words on coloured stickers, stacked.
    Labels,
    /// One word at a time, filling the frame.
    Giant,
    /// Words thrown across the frame at angles.
    Scatter,
    /// The line with trailing echoes behind each word.
    Echo,
    /// The line bent around a circle.
    Arc,
    /// Glowing script.
    Neon,
    /// The line repeated in sliding rows.
    Tile,
    /// Typed out a letter at a time.
    Typewriter,
    /// A word on a spinning starburst.
    Burst,
    /// Colour blocks sweep across; the words ride them.
    Blocks,
    /// A centred stack of mixed sizes.
    Stack,
    /// Between lines: the world moves, no words.
    Interlude,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Back {
    Solid,
    Cover,
    Duotone,
    Halftone,
    Split,
    Paper,
    Night,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Enter {
    Cut,
    Flash,
    Wipe,
    Zoom,
    Shake,
}
