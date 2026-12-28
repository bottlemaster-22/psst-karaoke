//! A Dynamic Lyrics film: the plan the director writes once per song and the player reads
//! every frame. Saved as JSON next to the song's pictures.
//!
//! A film is a list of scenes (the song's sections: what the world looks like) and a list of
//! shots (the sung lines: how the words are set), plus the song's beat and loudness.

use serde::{Deserialize, Serialize};

pub use super::music::Music;
use super::{
    genre::{Genre, Thing},
    theme::Theme,
    voices::Singer,
};
use crate::tongue::Tongue;

/// Bumped whenever the director changes enough that old films should be rebuilt.
pub const FILM_VERSION: u32 = 18;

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
    /// The film's colours: a flat stage, its ink and two accents.
    #[serde(default)]
    pub scheme: Scheme,
    /// The film's type: one face for the words that matter, one for the rest, one for asides.
    #[serde(default)]
    pub typo: Typo,
    /// What the song is about, as far as its colour goes.
    #[serde(default)]
    pub mood: Mood,
    /// More colour worlds for a song that wants several, beside `scheme`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<Scheme>,
    /// Per scene, which of `schemes` it plays in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worlds: Vec<u8>,
    /// The main artist by name, where `artist` may list several.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// The family of music it belongs to, when that could be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<Genre>,
    /// Words that belong to the artist, in capitals: for posters and signs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// Things of the artist's own, for the sets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<Thing>,
    /// The language it is sung in.
    #[serde(default)]
    pub tongue: Tongue,
    /// What the song is made about, when that has a place of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// The virtual singers it is sung by, who are on stage for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voices: Vec<Singer>,
}

/// The feeling of a song's words, which its colours keep to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mood {
    #[default]
    Neutral,
    /// Loneliness, pain, the cold: ash and steel, no candy colours.
    Bleak,
    /// Death, blood, violence and rage: black, bone and a deep red.
    Grim,
    /// Money, parties, winning: loud and gold.
    Hype,
    /// Lust and late nights: deep reds and magentas.
    Sensual,
}

impl Mood {
    /// A dark mood: no bright stages, no pastel accents.
    pub fn dark(self) -> bool {
        matches!(self, Mood::Bleak | Mood::Grim)
    }
}

impl Film {
    /// How many of `pictures` are photographs of the artists. They come first.
    pub fn photos(&self) -> usize {
        self.pictures.iter().take_while(|p| p.kind != PictureKind::Release).count()
    }

    /// Who plays it, as a sign has it: one name.
    pub fn player(&self) -> &str {
        if self.by.is_empty() {
            &self.artist
        } else {
            &self.by
        }
    }

    /// The pictures of the artist's other records, as layers beside the cover's 0.
    pub fn sleeves(&self) -> std::ops::Range<usize> {
        self.photos() + 1..self.pictures.len() + 1
    }

    /// The scene playing at `t`: the last one that has started.
    pub fn scene_at(&self, t: f32) -> usize {
        self.scenes
            .partition_point(|s| s.start <= t)
            .saturating_sub(1)
    }

    /// The colours of the scene playing at `t`.
    pub fn scheme_at(&self, t: f32) -> &Scheme {
        if self.schemes.is_empty() || self.scenes.is_empty() {
            return &self.scheme;
        }
        let world = self.worlds.get(self.scene_at(t)).copied().unwrap_or(0) as usize;
        self.schemes.get(world).unwrap_or(&self.scheme)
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Face {
    #[default]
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
    /// The narrow face of the app's own titles, which has Cyrillic and Greek.
    Sofia,
    // Japanese: a heavy one, a serif, a rough one, one made of dots.
    Dela,
    Kaisei,
    Reggae,
    DotGothic,
    // Korean, heavy and serif.
    BlackHan,
    SongMyung,
    // Arabic.
    Lalezar,
    Rakkas,
    /// Hebrew.
    Secular,
    /// Thai.
    Kanit,
    /// Devanagari.
    Rozha,
    /// The system's own bold face for characters none of these has: Chinese.
    Han,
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
            Face::Inter | Face::Han => crate::text::FAMILY,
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
            Face::Sofia => crate::text::POSTER,
            Face::Dela => "Dela Gothic One",
            Face::Kaisei => "Kaisei Tokumin",
            Face::Reggae => "Reggae One",
            Face::DotGothic => "DotGothic16",
            Face::BlackHan => "Black Han Sans",
            Face::SongMyung => "Song Myung",
            Face::Lalezar => "Lalezar",
            Face::Rakkas => "Rakkas",
            Face::Secular => "Secular One",
            Face::Kanit => "Kanit",
            Face::Rozha => "Rozha One",
        }
    }

    /// The font file it is in.
    fn file(self) -> &'static [u8] {
        let n = match self {
            Face::Inter | Face::Han => return crate::text::DISPLAY_FACE,
            Face::Sofia => return crate::text::POSTER_FACE,
            Face::Anton => 0,
            Face::ArchivoBlack => 1,
            Face::BarlowCondensed => 2,
            Face::DmSerif => 3,
            Face::DmSerifItalic => 4,
            Face::Pacifico => 5,
            Face::PermanentMarker => 6,
            Face::Poppins => 7,
            Face::RubikMono => 8,
            Face::Sacramento => 9,
            Face::SpaceMono => 10,
            Face::Fraktur => 11,
            Face::YoungSerif => 12,
            Face::Abril => 13,
            Face::Bangers => 14,
            Face::Caveat => 15,
            Face::Cinzel => 16,
            Face::Monoton => 17,
            Face::Pirata => 18,
            Face::Playfair => 19,
            Face::RubikGlitch => 20,
            Face::RubikWet => 21,
            Face::Shrikhand => 22,
            Face::SpecialElite => 23,
            Face::Syne => 24,
            Face::Unbounded => 25,
            Face::Vt323 => 26,
            Face::Emoji => 27,
            Face::Dela => 28,
            Face::Kaisei => 29,
            Face::Reggae => 30,
            Face::DotGothic => 31,
            Face::BlackHan => 32,
            Face::SongMyung => 33,
            Face::Lalezar => 34,
            Face::Rakkas => 35,
            Face::Secular => 36,
            Face::Kanit => 37,
            Face::Rozha => 38,
        };
        FONT_FILES[n]
    }

    /// How many of the letters in `text` it has, 0..1.
    pub fn covers(self, text: &str) -> f32 {
        let Ok(font) = ttf_parser::Face::parse(self.file(), 0) else { return 0.0 };
        let (mut all, mut has) = (0, 0);
        for c in text.chars().filter(|c| c.is_alphanumeric()) {
            all += 1;
            has += font.glyph_index(c).is_some() as usize;
        }
        if all == 0 {
            1.0
        } else {
            has as f32 / all as f32
        }
    }

    /// It, or where it lacks letters of `text` the most alike of the faces that have them:
    /// heavy for heavy, a serif for a serif. None of them has simplified Chinese, for one:
    /// that is left to the system's own fonts, which [`Face::Inter`] falls back on.
    pub fn speaking(self, text: &str) -> Face {
        use Face::*;
        // A rare letter missing is no reason to change the type of a whole song.
        const ENOUGH: f32 = 0.985;
        if text.is_ascii() || matches!(self, Emoji | Han) || self.covers(text) >= ENOUGH {
            return self;
        }
        const HEAVY: &[Face] = &[Sofia, Anton, Dela, BlackHan, Lalezar, RubikMono, Kanit, Poppins];
        const ROUND: &[Face] = &[Poppins, Unbounded, Dela, BlackHan, Lalezar, RubikMono, Kanit];
        const SERIF: &[Face] = &[Playfair, Kaisei, SongMyung, Rakkas, Secular, Kanit, Rozha];
        const HAND: &[Face] = &[Caveat, Pacifico, Reggae, SongMyung, Rakkas, Secular, Kanit, Rozha];
        const ROUGH: &[Face] = &[RubikWet, Reggae, BlackHan, Rakkas, Kanit, Rozha];
        const TYPED: &[Face] = &[SpaceMono, DotGothic, Playfair, SongMyung, Rakkas, Secular, Kanit, Rozha];
        let list = match self {
            Anton | BarlowCondensed | Bangers | Sofia => HEAVY,
            ArchivoBlack | Poppins | Syne | Unbounded | RubikMono | Dela | BlackHan | Lalezar | Kanit => ROUND,
            Playfair | DmSerif | DmSerifItalic | YoungSerif | Abril | SpecialElite | Cinzel | Kaisei | SongMyung | Rakkas | Secular | Rozha => SERIF,
            Pacifico | PermanentMarker | Caveat | Sacramento => HAND,
            Shrikhand | Monoton => &[Pacifico, Reggae, BlackHan, Lalezar, RubikMono, Kanit, Rozha],
            Pirata | Fraktur | RubikGlitch | RubikWet | Reggae => ROUGH,
            SpaceMono | Vt323 | DotGothic => TYPED,
            Inter | Emoji | Han => &[Kaisei, SongMyung, Rakkas, Secular, Kanit, Poppins],
        };
        let other = if text.chars().any(crate::tongue::broad) { Han } else { Inter };
        list.iter().copied().find(|f| f.covers(text) >= ENOUGH).unwrap_or(other)
    }

    /// Its letters fill a square each and stand a little below the line: Japanese and Korean.
    pub fn square(self) -> bool {
        matches!(self, Face::Dela | Face::Kaisei | Face::Reggae | Face::DotGothic | Face::BlackHan | Face::SongMyung | Face::Han)
    }

    /// Whether the gaps in its letters are so narrow that light in the strokes would close them.
    pub fn dense(self) -> bool {
        self.square() || matches!(self, Face::RubikMono | Face::RubikWet | Face::RubikGlitch | Face::Fraktur | Face::Pirata | Face::Monoton)
    }

    pub fn weight(self) -> u16 {
        match self {
            Face::BarlowCondensed | Face::Poppins | Face::Syne => 800,
            Face::SpaceMono | Face::Inter | Face::Caveat => 700,
            Face::Cinzel | Face::Playfair | Face::Unbounded => 900,
            Face::Emoji => 500,
            Face::Sofia | Face::Kanit => 900,
            Face::Kaisei => 800,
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
                | Face::Sofia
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
pub static FONT_FILES: [&[u8]; 39] = [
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
    include_bytes!("../../assets/fonts/dynamic/DelaGothicOne-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/KaiseiTokumin-ExtraBold.ttf"),
    include_bytes!("../../assets/fonts/dynamic/ReggaeOne-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/DotGothic16-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/BlackHanSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/SongMyung-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Lalezar-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Rakkas-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/SecularOne-Regular.ttf"),
    include_bytes!("../../assets/fonts/dynamic/Kanit-Black.ttf"),
    include_bytes!("../../assets/fonts/dynamic/RozhaOne-Regular.ttf"),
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
    /// How the page is set.
    #[serde(default)]
    pub page: PagePlan,
    /// The line hits hard: it weighs more than the rest of the song.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heavy: bool,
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

    /// Whether all of it is sung from behind: a backing vocal with something to say.
    pub fn answers(&self) -> bool {
        !self.words.is_empty() && self.words.iter().all(|w| w.aside)
    }

    /// The words the line is set with, and which they are: those of the lead, or of the
    /// backing vocal where nobody else sings. What is thrown in between them is set apart.
    pub fn lead(&self) -> impl Iterator<Item = (usize, &Word)> {
        let all = self.answers();
        self.words.iter().enumerate().filter(move |(_, w)| all || !w.aside)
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
    /// It joins others rather than saying something itself, and goes small beside them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub small: bool,
    #[serde(default, skip_serializing_if = "Tie::is_free")]
    pub tie: Tie,
}

/// How a word follows the one before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tie {
    /// After a space.
    #[default]
    Free,
    /// Without one: the script has none.
    Joined,
    /// As part of it, as a particle does.
    Tail,
}

impl Word {
    /// A word that is not sung, such as one of the song's name.
    pub fn plain(text: &str, tie: Tie, small: bool, at: f32, hold: f32) -> Self {
        Self {
            text: text.to_string(),
            at,
            hold,
            emphasis: false,
            fx: Fx::None,
            tint: None,
            aside: false,
            rhyme: 0,
            icon: false,
            spelled: 0,
            small,
            tie,
        }
    }
}

impl Tie {
    fn is_free(&self) -> bool {
        *self == Tie::Free
    }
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

/// The colours of a film: a flat stage, the ink on it and two accents, all from one designed
/// set, picked to sit with the cover.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scheme {
    pub bg: [f32; 3],
    pub ink: [f32; 3],
    pub accent: [f32; 3],
    pub accent2: [f32; 3],
}

impl Default for Scheme {
    fn default() -> Self {
        Self {
            bg: [0.02, 0.02, 0.02],
            ink: [0.95, 0.95, 0.95],
            accent: [1.0, 0.84, 0.0],
            accent2: [0.9, 0.2, 0.18],
        }
    }
}

impl Scheme {
    pub fn get(&self, swatch: Swatch) -> [f32; 3] {
        match swatch {
            Swatch::Bg => self.bg,
            Swatch::Ink => self.ink,
            Swatch::Accent => self.accent,
            Swatch::Accent2 => self.accent2,
        }
    }

    /// Whether the stage is dark.
    pub fn dark(&self) -> bool {
        luma(self.bg) < 0.4
    }
}

/// One of a scheme's four colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Swatch {
    #[default]
    Bg,
    Ink,
    Accent,
    Accent2,
}

impl Swatch {
    pub const ALL: [Swatch; 4] = [Swatch::Bg, Swatch::Ink, Swatch::Accent, Swatch::Accent2];
}

/// The type of a film.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Typo {
    /// The words that matter, set big.
    pub big: Face,
    /// The one word a line is built on: mostly the same face, now and then one of its own.
    #[serde(default)]
    pub key: Face,
    /// Small words, chips and captions.
    pub small: Face,
    /// Asides and the odd word set apart.
    pub flair: Face,
    /// Words glow on the stage.
    pub glow: bool,
}

impl Default for Typo {
    fn default() -> Self {
        Self {
            big: Face::Anton,
            key: Face::Anton,
            small: Face::Inter,
            flair: Face::Caveat,
            glow: false,
        }
    }
}

/// How a page sets its words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    /// A poster: rows of words, each as wide as the block, the words that matter huge and
    /// the small ones tucked beside them. Builds as it is sung.
    #[default]
    Stack,
    /// The song's name.
    Title,
    /// One word at a time, filling the frame.
    Punch,
    /// One word under the other, small and wide, down the middle.
    Column,
    /// The line over a wall of its strongest word.
    Wall,
    /// The strongest word huge with its copies stacked behind it, the rest small.
    Extrude,
    /// Big words, with the small ones on labels.
    Chips,
    /// A small line in the middle, word by word.
    Quiet,
    /// The line round and round on turning rings, its strongest word in the middle.
    Ring,
    /// Messages, one bubble per line.
    Bubbles,
    /// No words: shapes on the beat.
    Break,
    /// After the last line.
    Outro,
    /// A line that hits hard: the stage goes black, the words come quietly and the one
    /// that carries the line slams in huge.
    Heavy,
    /// A word spelled out, a letter on a tile at a time.
    Spell,
    /// An artist's photo beside or behind the line.
    Portrait,
}

/// How the camera moves over a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cam {
    /// From word to word as they are sung.
    #[default]
    Follow,
    /// The whole page in frame, a slow push.
    Wide,
    /// In close on the first word, pulling back as the page fills.
    Reveal,
    /// A steady slide across the page.
    Drift,
}

/// How a page comes on after the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trans {
    /// A hard cut.
    #[default]
    Cut,
    /// The camera whips off sideways and the new page swings in.
    Whip,
    /// Through the old page into the new.
    Zoom,
    /// A band of colour sweeps across.
    Wipe,
    /// A disc of colour closes in and opens out.
    Iris,
    /// Shutters close and open.
    Blinds,
}

/// How one shot is set: chosen once per film by the art direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PagePlan {
    pub page: Page,
    /// The page's stage colour.
    pub ground: Swatch,
    /// A flash on the cut into the page.
    pub flash: bool,
    /// The block hangs from the left rather than the middle.
    pub left: bool,
    /// The stage changes colour with each word.
    pub strobe: bool,
    /// The word the page is built on, for walls, rings and extrusions.
    pub key: u8,
    /// How the camera moves.
    #[serde(default)]
    pub cam: Cam,
    /// The page turned, in degrees.
    #[serde(default)]
    pub tilt: i8,
    /// How it comes on.
    #[serde(default)]
    pub trans: Trans,
    /// The picture of a portrait page, counting the cover as 0.
    #[serde(default)]
    pub picture: u8,
}
