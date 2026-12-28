//! Who made a song and what kind of music it is. That decides how its film looks: its type, its
//! colours, the places it plays in and the things that stand in them, so that a drum and bass
//! record and an indie one never share a set.
//!
//! Spotify names no genres for most artists any more, so this reads what the app has anyway: a
//! table of artists ([`artists.txt`](../artists.txt)), the artist's biography and neighbours,
//! the song's title, the script of its words and, last of all, its sound.

use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};

use super::film::{Face, Look, Mood};

/// A family of music with an identity of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Genre {
    /// Memphis tapes, horrorcore, dark trap.
    Phonk,
    /// Rap from the eighties to the two-thousands, and what still sounds like it.
    Boombap,
    /// Trap, drill, rage, grime.
    Trap,
    /// Soul and R&B.
    Soul,
    /// Emo, post-hardcore, pop punk, emo rap.
    Emo,
    /// Indie and bedroom pop.
    Indie,
    /// Drum and bass, jungle, garage, dubstep.
    Bass,
    /// Vocal synths, J-pop, anime.
    Vocaloid,
    Kpop,
    Hyperpop,
    /// House, techno, trance, big-room.
    Club,
    /// Art pop and trip hop.
    ArtPop,
    /// Shoegaze, dream pop, ambient.
    Dream,
    /// Disco, funk, Motown.
    Disco,
    Punk,
    Metal,
    Rock,
    /// Synthwave, new wave, city pop, vaporwave.
    Synthwave,
    /// Folk and country.
    Folk,
    /// Jazz, blues, crooners.
    Jazz,
    /// Classical, film scores, musicals.
    Score,
    Pop,
    Latin,
    /// Reggae, dancehall, afrobeats.
    Sun,
}

/// Things that can stand in a song's sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Thing {
    Amp,
    Arcade,
    Barrier,
    Boombox,
    Cactus,
    Candles,
    Car,
    Cassette,
    Cone,
    Crate,
    Deck,
    Drums,
    Flowers,
    Graves,
    Guitar,
    Heart,
    Horn,
    Keys,
    Mic,
    MirrorBall,
    Pads,
    Palm,
    Parasol,
    Phone,
    Photos,
    Pole,
    /// One of the band of a house that has one: see `show/crew.rs`.
    Robot,
    Speakers,
    Television,
    Tree,
    Vending,
}

/// What a film's picture was shot on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stock {
    #[default]
    Clean,
    /// A worn tape: scan lines, blacks that never close.
    Tape,
    /// Printed paper: a dot screen in the midtones.
    Print,
    /// Old film: warm, faded.
    Film,
    /// Close to black and white.
    Mono,
    /// Hazy, low contrast, cool.
    Haze,
    /// A hard flash: bright, clean, contrasty.
    Flash,
}

/// Where a family of music puts its stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Wherever the cover's own light says.
    Cover,
    Dark,
    /// Printed on paper.
    Light,
    /// Flat and loud.
    Loud,
    /// Loud for one song, paper for another.
    Print,
}

/// A family's colours, set round the cover's own.
#[derive(Clone, Copy, Debug)]
pub struct Tint {
    pub ground: Ground,
    /// Added to how much colour the song wants, 0..1.
    pub vivid: f32,
    /// The hues that go with the cover's, in OKLCH degrees, the most typical first.
    pub hues: [f32; 3],
}

/// A family's type: what the loud words, the key words, the small words and asides are set in.
pub struct Type {
    pub big: &'static [Face],
    pub key: &'static [Face],
    pub small: &'static [Face],
    pub flair: Face,
}

impl Genre {
    pub const ALL: [Genre; 24] = [
        Genre::Phonk,
        Genre::Boombap,
        Genre::Trap,
        Genre::Soul,
        Genre::Emo,
        Genre::Indie,
        Genre::Bass,
        Genre::Vocaloid,
        Genre::Kpop,
        Genre::Hyperpop,
        Genre::Club,
        Genre::ArtPop,
        Genre::Dream,
        Genre::Disco,
        Genre::Punk,
        Genre::Metal,
        Genre::Rock,
        Genre::Synthwave,
        Genre::Folk,
        Genre::Jazz,
        Genre::Score,
        Genre::Pop,
        Genre::Latin,
        Genre::Sun,
    ];

    /// The family called `name` in the table of artists.
    pub fn named(name: &str) -> Option<Genre> {
        Self::ALL.into_iter().find(|g| format!("{g:?}").eq_ignore_ascii_case(name.trim()))
    }

    /// The art directions that suit it.
    pub fn looks(self) -> &'static [(Look, f32)] {
        use Look::*;
        match self {
            Genre::Phonk => &[(Gothic, 2.0), (Street, 1.0)],
            Genre::Boombap => &[(Poster, 1.2), (Street, 1.2), (Zine, 0.4)],
            Genre::Trap => &[(Street, 2.0), (Poster, 0.7), (Chrome, 0.4)],
            Genre::Soul => &[(Neon, 1.2), (Retro, 0.9), (Dream, 0.4)],
            Genre::Emo => &[(Zine, 2.0), (Street, 0.6), (Film, 0.3)],
            Genre::Indie => &[(Retro, 1.0), (Zine, 1.0), (Cover, 1.0), (Film, 0.3)],
            Genre::Bass => &[(Street, 1.2), (Swiss, 1.2), (Chrome, 0.5)],
            Genre::Vocaloid => &[(Poster, 1.4), (Chrome, 1.2), (Cover, 0.4)],
            Genre::Kpop => &[(Chrome, 1.4), (Poster, 1.0)],
            Genre::Hyperpop => &[(Chrome, 2.0), (Street, 0.5)],
            Genre::Club => &[(Swiss, 1.4), (Neon, 1.2)],
            Genre::ArtPop => &[(Dream, 1.0), (Cover, 0.9), (Swiss, 0.5), (Editorial, 0.4)],
            Genre::Dream => &[(Dream, 2.0), (Film, 0.4)],
            Genre::Disco => &[(Retro, 2.0), (Poster, 0.4)],
            Genre::Punk => &[(Zine, 2.0), (Street, 0.5)],
            Genre::Metal => &[(Gothic, 2.0), (Street, 0.5)],
            Genre::Rock => &[(Zine, 1.0), (Poster, 1.0), (Film, 0.3)],
            Genre::Synthwave => &[(Neon, 2.0), (Retro, 0.4)],
            Genre::Folk => &[(Film, 1.6), (Editorial, 0.5)],
            Genre::Jazz => &[(Editorial, 1.2), (Film, 1.0)],
            Genre::Score => &[(Editorial, 2.0), (Film, 0.4)],
            Genre::Pop => &[(Poster, 1.2), (Cover, 1.0), (Chrome, 0.5)],
            Genre::Latin => &[(Poster, 1.2), (Retro, 1.0)],
            Genre::Sun => &[(Retro, 1.2), (Poster, 1.0)],
        }
    }

    /// What it is set in. Each family has a voice of its own: no two share all four faces.
    pub fn typo(self) -> Type {
        use Face::*;
        let of = |big, key, small, flair| Type { big, key, small, flair };
        match self {
            Genre::Phonk => of(&[Anton], &[Pirata, Pirata, Fraktur], &[DmSerifItalic, SpecialElite], Pirata),
            Genre::Boombap => of(&[Anton, ArchivoBlack], &[PermanentMarker, ArchivoBlack], &[Playfair], PermanentMarker),
            Genre::Trap => of(&[BarlowCondensed, Anton], &[Anton], &[SpaceMono], PermanentMarker),
            Genre::Soul => of(&[DmSerif], &[Abril], &[Inter, DmSerifItalic], Sacramento),
            Genre::Emo => of(&[BarlowCondensed], &[PermanentMarker], &[SpecialElite], Caveat),
            Genre::Indie => of(&[Abril, Shrikhand, Poppins], &[Shrikhand], &[DmSerifItalic, SpecialElite], Pacifico),
            Genre::Bass => of(&[Unbounded, BarlowCondensed], &[RubikGlitch, Unbounded], &[SpaceMono], Vt323),
            Genre::Vocaloid => of(&[RubikMono, RubikMono, Poppins], &[Bangers], &[Poppins], Bangers),
            Genre::Kpop => of(&[Unbounded], &[Syne], &[Poppins], Pacifico),
            Genre::Hyperpop => of(&[Syne, Unbounded], &[RubikWet, RubikGlitch], &[BarlowCondensed], RubikGlitch),
            Genre::Club => of(&[ArchivoBlack, Unbounded], &[Unbounded], &[SpaceMono, Inter], Monoton),
            Genre::ArtPop => of(&[Syne], &[Syne], &[DmSerifItalic], Caveat),
            Genre::Dream => of(&[DmSerif], &[DmSerifItalic], &[Inter], Sacramento),
            Genre::Disco => of(&[Shrikhand, Poppins], &[Shrikhand], &[Poppins], Monoton),
            Genre::Punk => of(&[Anton], &[PermanentMarker, RubikGlitch], &[SpecialElite], PermanentMarker),
            Genre::Metal => of(&[Cinzel, Anton], &[Fraktur, Pirata], &[Cinzel], Fraktur),
            Genre::Rock => of(&[Anton, Abril], &[Abril], &[SpecialElite, DmSerifItalic], PermanentMarker),
            Genre::Synthwave => of(&[Unbounded], &[Monoton, Unbounded], &[SpaceMono], Pacifico),
            Genre::Folk => of(&[YoungSerif, Abril], &[Abril], &[SpecialElite, DmSerifItalic], Caveat),
            Genre::Jazz => of(&[Abril, Playfair], &[Playfair], &[DmSerifItalic], Sacramento),
            Genre::Score => of(&[Cinzel], &[Playfair], &[DmSerifItalic], Sacramento),
            Genre::Pop => of(&[Poppins, Anton], &[Shrikhand, Poppins], &[Playfair, Inter], Pacifico),
            Genre::Latin => of(&[Shrikhand, Anton], &[Bangers, Shrikhand], &[Poppins], Pacifico),
            Genre::Sun => of(&[Poppins, Shrikhand], &[Shrikhand], &[Inter], PermanentMarker),
        }
    }

    pub fn tint(self) -> Tint {
        use Ground::*;
        let of = |ground, vivid, hues| Tint { ground, vivid, hues };
        match self {
            Genre::Phonk => of(Dark, -0.25, [25.0, 295.0, 140.0]),
            Genre::Boombap => of(Cover, 0.05, [80.0, 30.0, 145.0]),
            Genre::Trap => of(Dark, 0.0, [25.0, 300.0, 145.0]),
            Genre::Soul => of(Dark, -0.05, [20.0, 345.0, 65.0]),
            Genre::Emo => of(Cover, 0.0, [15.0, 250.0, 340.0]),
            Genre::Indie => of(Print, 0.25, [85.0, 200.0, 15.0]),
            Genre::Bass => of(Dark, 0.3, [128.0, 55.0, 300.0]),
            Genre::Vocaloid => of(Loud, 0.35, [195.0, 350.0, 100.0]),
            Genre::Kpop => of(Loud, 0.3, [320.0, 200.0, 100.0]),
            Genre::Hyperpop => of(Loud, 0.3, [330.0, 125.0, 200.0]),
            Genre::Club => of(Dark, 0.25, [265.0, 195.0, 330.0]),
            Genre::ArtPop => of(Cover, 0.05, [200.0, 60.0, 330.0]),
            Genre::Dream => of(Cover, 0.0, [300.0, 230.0, 15.0]),
            Genre::Disco => of(Loud, 0.25, [60.0, 25.0, 330.0]),
            Genre::Punk => of(Light, -0.1, [25.0, 100.0, 255.0]),
            Genre::Metal => of(Dark, -0.3, [25.0, 230.0, 85.0]),
            Genre::Rock => of(Cover, 0.0, [40.0, 25.0, 220.0]),
            Genre::Synthwave => of(Dark, 0.15, [340.0, 200.0, 300.0]),
            Genre::Folk => of(Light, -0.1, [60.0, 130.0, 30.0]),
            Genre::Jazz => of(Dark, -0.1, [80.0, 250.0, 25.0]),
            Genre::Score => of(Cover, -0.2, [75.0, 25.0, 250.0]),
            Genre::Pop => of(Loud, 0.2, [350.0, 200.0, 95.0]),
            Genre::Latin => of(Loud, 0.3, [35.0, 345.0, 100.0]),
            Genre::Sun => of(Loud, 0.3, [145.0, 95.0, 27.0]),
        }
    }

    pub fn stock(self) -> Stock {
        match self {
            Genre::Phonk | Genre::Bass => Stock::Tape,
            Genre::Indie | Genre::Punk | Genre::Emo => Stock::Print,
            Genre::Folk | Genre::Rock | Genre::Soul | Genre::Disco | Genre::Boombap => Stock::Film,
            Genre::Jazz | Genre::Score | Genre::Metal => Stock::Mono,
            Genre::Dream | Genre::Synthwave | Genre::ArtPop => Stock::Haze,
            Genre::Hyperpop | Genre::Kpop => Stock::Flash,
            Genre::Trap | Genre::Vocaloid | Genre::Club | Genre::Pop | Genre::Latin | Genre::Sun => Stock::Clean,
        }
    }

    /// The mood its colours keep to. Sad words over a bright record are the point of much indie
    /// pop and of most of what a vocal synth sings: there the record decides, unless it sounds as
    /// dark as it reads.
    pub fn temper(self, mood: Mood, sounds_dark: bool) -> Mood {
        if mood.dark() && !sounds_dark && self.tint().vivid >= 0.15 {
            Mood::Neutral
        } else {
            mood
        }
    }

    /// How fast it cuts between places and angles, beside other music.
    pub fn pace(self) -> f32 {
        match self {
            Genre::Hyperpop => 1.4,
            Genre::Bass => 1.35,
            Genre::Vocaloid => 1.3,
            Genre::Kpop => 1.25,
            Genre::Club | Genre::Punk => 1.2,
            Genre::Trap | Genre::Metal => 1.15,
            Genre::Phonk | Genre::Latin => 1.1,
            Genre::Pop | Genre::Disco => 1.05,
            Genre::Boombap | Genre::Rock | Genre::Emo => 1.0,
            Genre::Sun => 0.95,
            Genre::Indie | Genre::Synthwave => 0.85,
            Genre::Soul | Genre::ArtPop => 0.75,
            Genre::Jazz => 0.65,
            Genre::Folk => 0.6,
            Genre::Dream => 0.55,
            Genre::Score => 0.5,
        }
    }

    /// What stands in its sets, the most typical first.
    pub fn things(self) -> &'static [Thing] {
        use Thing::*;
        match self {
            Genre::Phonk => &[Car, Cassette, Graves, Candles, Speakers, Television],
            Genre::Boombap => &[Boombox, Deck, Crate, Pads, Speakers, Cassette, Mic],
            Genre::Trap => &[Speakers, Car, Pads, Television],
            Genre::Soul => &[Mic, Deck, Heart, Candles, Keys],
            Genre::Emo => &[Amp, Guitar, Television, Photos, Mic, Drums],
            Genre::Indie => &[Television, Deck, Photos, Phone, Flowers, Cassette, Guitar],
            Genre::Bass => &[Speakers, Barrier, Cone, Pads, Deck],
            Genre::Vocaloid => &[Arcade, Television, Vending, Keys, Heart, Speakers],
            Genre::Kpop => &[Heart, Arcade, MirrorBall, Vending, Phone, Mic],
            Genre::Hyperpop => &[Television, Heart, Arcade, Pads, Phone],
            Genre::Club => &[MirrorBall, Speakers, Deck, Pads],
            Genre::ArtPop => &[Keys, Flowers, Tree, Photos, Phone],
            Genre::Dream => &[Flowers, Tree, Candles, Television],
            Genre::Disco => &[MirrorBall, Deck, Speakers, Flowers, Heart],
            Genre::Punk => &[Amp, Guitar, Drums, Barrier, Cone, Mic],
            Genre::Metal => &[Graves, Amp, Candles, Drums, Guitar],
            Genre::Rock => &[Amp, Guitar, Drums, Mic],
            Genre::Synthwave => &[Car, Arcade, Palm, Cassette, Keys, Television],
            Genre::Folk => &[Guitar, Cactus, Tree, Pole, Flowers, Crate],
            Genre::Jazz => &[Keys, Horn, Mic, Drums, Deck],
            Genre::Score => &[Keys, Candles, Tree],
            Genre::Pop => &[Heart, Flowers, Mic, MirrorBall, Phone, Photos],
            Genre::Latin => &[Palm, Speakers, Car, Flowers, Parasol, Boombox],
            Genre::Sun => &[Speakers, Palm, Deck, Parasol, Boombox],
        }
    }
}

impl Thing {
    pub const ALL: [Thing; 31] = [
        Thing::Amp,
        Thing::Arcade,
        Thing::Barrier,
        Thing::Boombox,
        Thing::Cactus,
        Thing::Candles,
        Thing::Car,
        Thing::Cassette,
        Thing::Cone,
        Thing::Crate,
        Thing::Deck,
        Thing::Drums,
        Thing::Flowers,
        Thing::Graves,
        Thing::Guitar,
        Thing::Heart,
        Thing::Horn,
        Thing::Keys,
        Thing::Mic,
        Thing::MirrorBall,
        Thing::Pads,
        Thing::Palm,
        Thing::Parasol,
        Thing::Phone,
        Thing::Photos,
        Thing::Pole,
        Thing::Robot,
        Thing::Speakers,
        Thing::Television,
        Thing::Tree,
        Thing::Vending,
    ];

    /// The things any song may have about: its own pictures on a screen, and what plays music.
    pub const PLAIN: &[Thing] = &[Thing::Television, Thing::Speakers, Thing::Deck, Thing::Mic];

    pub fn named(name: &str) -> Option<Thing> {
        Self::ALL.into_iter().find(|t| format!("{t:?}").eq_ignore_ascii_case(name.trim()))
    }

    /// The thing a word means and can mean nothing else: a phone is a phone, but a record may be
    /// a tape or a crime and a heart is hardly ever one.
    pub fn meant(word: &str) -> Option<Thing> {
        Some(match word {
            "tv" | "tvs" | "television" | "televisions" => Thing::Television,
            "phone" | "phones" | "telephone" | "payphone" | "cellphone" => Thing::Phone,
            "radio" | "boombox" | "stereo" => Thing::Boombox,
            "cassette" | "cassettes" | "mixtape" => Thing::Cassette,
            "turntable" | "turntables" | "vinyl" => Thing::Deck,
            "guitar" | "guitars" => Thing::Guitar,
            "amp" | "amps" => Thing::Amp,
            "piano" | "pianos" => Thing::Keys,
            "trumpet" | "saxophone" | "sax" => Thing::Horn,
            "microphone" => Thing::Mic,
            "speakers" | "subwoofer" | "subwoofers" => Thing::Speakers,
            "arcade" => Thing::Arcade,
            "car" | "cars" | "whip" | "coupe" | "cadillac" | "chevy" | "mustang" | "impala" | "camaro" => Thing::Car,
            "candle" | "candles" => Thing::Candles,
            "flower" | "flowers" | "rose" | "roses" | "daisies" | "tulips" => Thing::Flowers,
            "grave" | "graves" | "graveyard" | "cemetery" | "tombstone" => Thing::Graves,
            "tree" | "trees" => Thing::Tree,
            "cactus" => Thing::Cactus,
            "photograph" | "photographs" | "polaroid" | "polaroids" | "photo" | "photos" => Thing::Photos,
            "disco" => Thing::MirrorBall,
            _ => return None,
        })
    }
}

/// What the app knows about who made a song, beside the name on it.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// Everyone on the song, the main artist first.
    pub artists: Vec<String>,
    /// The main artist's biography.
    pub bio: String,
    /// Artists their listeners also play.
    pub related: Vec<String>,
    /// The main artist's records, the best known first.
    pub records: Vec<String>,
}

/// Someone nothing is known of.
pub static NOBODY: About = About {
    artists: Vec::new(),
    bio: String::new(),
    related: Vec::new(),
    records: Vec::new(),
};

/// What a song sounds like, as far as its family can be told from it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sound {
    pub heard: bool,
    pub tempo: f32,
    pub energy: f32,
    /// Sung words a minute.
    pub words: f32,
}

/// Everything the family of a song is read from.
pub struct Clues<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    /// What Spotify calls it, when it says.
    pub genres: &'a [String],
    pub about: &'a About,
    /// A stretch of the song's words, for their script and language.
    pub words: &'a str,
    pub sound: Sound,
}

/// Who a song is, once told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    /// The main artist, as they write it.
    pub name: String,
    pub genre: Option<Genre>,
    /// Words that belong to the artist, in capitals: for posters and signs.
    pub refs: Vec<String>,
    /// Things of the artist's own.
    pub gear: Vec<Thing>,
    /// How it was told, for the log.
    pub by: &'static str,
}

struct Known {
    genre: Genre,
    refs: Vec<&'static str>,
    gear: Vec<Thing>,
}

/// The table of artists.
struct Table {
    names: HashMap<String, Known>,
    /// Names that only count letter for letter.
    exact: HashMap<&'static str, Known>,
}

const ARTISTS: &str = include_str!("artists.txt");

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Table {
            names: HashMap::with_capacity(4096),
            exact: HashMap::new(),
        };
        let mut genre = None;
        for line in ARTISTS.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                genre = Genre::named(name);
                continue;
            }
            let Some(genre) = genre else { continue };
            for entry in line.split('|') {
                let (name, about) = entry.trim().split_once(": ").unwrap_or((entry.trim(), ""));
                let mut known = Known {
                    genre,
                    refs: Vec::new(),
                    gear: Vec::new(),
                };
                for item in about.split(';').map(str::trim).filter(|i| !i.is_empty()) {
                    match item.strip_prefix('+') {
                        Some(thing) => known.gear.extend(Thing::named(thing)),
                        None => known.refs.push(item),
                    }
                }
                match name.strip_prefix('=') {
                    Some(name) => {
                        table.exact.entry(name).or_insert(known);
                    }
                    None => {
                        table.names.entry(fold(name)).or_insert(known);
                    }
                }
            }
        }
        table
    })
}

/// The artist called `name`, however it is capitalised or accented, with or without its "The".
fn known(name: &str) -> Option<&'static Known> {
    let table = table();
    if let Some(known) = table.exact.get(name.trim()) {
        return Some(known);
    }
    let key = fold(name);
    if key.is_empty() {
        return None;
    }
    table
        .names
        .get(&key)
        .or_else(|| table.names.get(key.strip_prefix("the").filter(|k| !k.is_empty())?))
        .or_else(|| table.names.get(&format!("the{key}")))
}

/// A Latin letter without its accents, as the letters it stands for; `None` for any other.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'α' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ð' | 'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | '€' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' | '$' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | '¥' => "y",
        'ź' | 'ż' | 'ž' => "z",
        '&' => "and",
        _ => return None,
    })
}

/// A name with only what tells it from another: small letters and digits, no accents, no
/// spaces or marks. Letters of other scripts stay as they are.
pub(super) fn fold(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars().flat_map(char::to_lowercase) {
        match plain(c) {
            Some(letters) => out.push_str(letters),
            None if c.is_alphanumeric() => out.push(c),
            None => {}
        }
    }
    // A name of nothing but marks ("!!!") keeps them.
    if out.is_empty() {
        out.extend(name.chars().filter(|c| !c.is_whitespace()));
    }
    out
}

/// A text as plain small words with single spaces: "Drum'n'Bass" and "drum & bass" both come out
/// as "drum and bass", "Hip-Hop" as "hip hop".
pub(super) fn words_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut close = |word: &mut String| {
        if !word.is_empty() {
            let w = std::mem::take(word);
            out.push(if w == "n" { "and".to_string() } else { w });
        }
    };
    for c in text.chars().flat_map(char::to_lowercase) {
        if c == '&' {
            close(&mut word);
            word.push_str("and");
            close(&mut word);
            continue;
        }
        match plain(c) {
            Some(letters) if c != '$' => word.push_str(letters),
            _ if c.is_alphanumeric() => word.push(c),
            _ => close(&mut word),
        }
    }
    close(&mut word);
    out
}

/// Names of music and the family each belongs to, with how surely it says so. Those marked
/// `false` are everyday words too, and in running text only count beside a word about music.
const TERMS: &[(&str, Genre, f32, bool)] = {
    use Genre::*;
    &[
        ("phonk", Phonk, 4.0, true),
        ("drift phonk", Phonk, 4.0, true),
        ("memphis rap", Phonk, 4.0, true),
        ("memphis phonk", Phonk, 4.0, true),
        ("horrorcore", Phonk, 4.0, true),
        ("dark trap", Phonk, 4.0, true),
        ("trap metal", Phonk, 3.0, true),
        ("devil trap", Phonk, 3.0, true),
        ("boom bap", Boombap, 4.0, true),
        ("old school hip hop", Boombap, 4.0, true),
        ("old school rap", Boombap, 4.0, true),
        ("golden age hip hop", Boombap, 4.0, true),
        ("hardcore hip hop", Boombap, 4.0, true),
        ("east coast hip hop", Boombap, 4.0, true),
        ("west coast hip hop", Boombap, 4.0, true),
        ("west coast rap", Boombap, 4.0, true),
        ("east coast rap", Boombap, 4.0, true),
        ("gangster rap", Boombap, 4.0, true),
        ("gangsta rap", Boombap, 4.0, true),
        ("g funk", Boombap, 4.0, true),
        ("conscious hip hop", Boombap, 4.0, true),
        ("conscious rap", Boombap, 4.0, true),
        ("alternative hip hop", Boombap, 3.0, true),
        ("underground hip hop", Boombap, 3.0, true),
        ("abstract hip hop", Boombap, 3.0, true),
        ("jazz rap", Boombap, 4.0, true),
        ("southern hip hop", Boombap, 2.0, true),
        ("dirty south", Boombap, 3.0, true),
        ("crunk", Boombap, 3.0, true),
        ("turntablism", Boombap, 3.0, true),
        ("hip hop", Boombap, 1.5, true),
        ("rap", Trap, 1.2, false),
        ("rapper", Trap, 1.5, true),
        ("trap", Trap, 2.5, false),
        ("trap music", Trap, 3.0, true),
        ("melodic rap", Trap, 3.0, true),
        ("pop rap", Trap, 2.5, true),
        ("rage rap", Trap, 4.0, true),
        ("plugg", Trap, 4.0, true),
        ("pluggnb", Trap, 3.0, true),
        ("drill", Trap, 3.0, false),
        ("uk drill", Trap, 4.0, true),
        ("chicago drill", Trap, 4.0, true),
        ("brooklyn drill", Trap, 4.0, true),
        ("uk rap", Trap, 3.0, true),
        ("uk hip hop", Trap, 3.0, true),
        ("grime", Trap, 3.0, true),
        ("r and b", Soul, 3.0, true),
        ("rnb", Soul, 3.0, true),
        ("rhythm and blues", Soul, 3.0, true),
        ("contemporary r and b", Soul, 4.0, true),
        ("alternative r and b", Soul, 4.0, true),
        ("neo soul", Soul, 4.0, true),
        ("soul", Soul, 2.5, false),
        ("quiet storm", Soul, 3.0, true),
        ("new jack swing", Soul, 4.0, true),
        ("gospel", Soul, 2.0, true),
        ("emo", Emo, 3.0, true),
        ("emo rap", Emo, 4.0, true),
        ("midwest emo", Emo, 4.0, true),
        ("screamo", Emo, 4.0, true),
        ("skramz", Emo, 4.0, true),
        ("post hardcore", Emo, 4.0, true),
        ("pop punk", Emo, 4.0, true),
        ("indie pop", Indie, 4.0, true),
        ("indie rock", Indie, 3.5, true),
        ("indie", Indie, 2.5, true),
        ("bedroom pop", Indie, 4.0, true),
        ("bedroom producer", Indie, 1.5, true),
        ("jangle pop", Indie, 4.0, true),
        ("twee pop", Indie, 4.0, true),
        ("indietronica", Indie, 3.0, true),
        ("lo fi pop", Indie, 3.0, true),
        ("anti folk", Indie, 3.0, true),
        ("surf rock", Indie, 3.0, true),
        ("college rock", Indie, 3.0, true),
        ("alternative pop", Indie, 2.0, true),
        ("alt pop", Indie, 2.0, true),
        ("drum and bass", Bass, 5.0, true),
        ("dnb", Bass, 5.0, true),
        ("d and b", Bass, 5.0, true),
        ("liquid funk", Bass, 5.0, true),
        ("neurofunk", Bass, 5.0, true),
        ("jump up", Bass, 2.0, false),
        ("jungle", Bass, 3.0, false),
        ("jungle music", Bass, 4.0, true),
        ("dubstep", Bass, 4.0, true),
        ("brostep", Bass, 4.0, true),
        ("uk garage", Bass, 4.0, true),
        ("ukg", Bass, 4.0, true),
        ("2 step", Bass, 3.0, false),
        ("speed garage", Bass, 4.0, true),
        ("breakbeat", Bass, 3.0, true),
        ("breakcore", Bass, 4.0, true),
        ("big beat", Bass, 3.0, true),
        ("bass music", Bass, 4.0, true),
        ("uk bass", Bass, 4.0, true),
        ("bassline", Bass, 2.0, false),
        ("footwork", Bass, 3.0, false),
        ("idm", Bass, 3.0, true),
        ("vocaloid", Vocaloid, 5.0, true),
        ("vocal synth", Vocaloid, 5.0, true),
        ("utau", Vocaloid, 4.0, true),
        ("utaite", Vocaloid, 5.0, true),
        ("j pop", Vocaloid, 4.0, true),
        ("jpop", Vocaloid, 4.0, true),
        ("j rock", Vocaloid, 4.0, true),
        ("jrock", Vocaloid, 4.0, true),
        ("j core", Vocaloid, 4.0, true),
        ("anime", Vocaloid, 3.0, true),
        ("denpa", Vocaloid, 4.0, true),
        ("kawaii future bass", Vocaloid, 4.0, true),
        ("kawaii metal", Metal, 3.0, true),
        ("touhou", Vocaloid, 4.0, true),
        ("japanese pop", Vocaloid, 3.0, true),
        ("japanese idol", Vocaloid, 4.0, true),
        ("nightcore", Vocaloid, 3.0, true),
        ("k pop", Kpop, 5.0, true),
        ("kpop", Kpop, 5.0, true),
        ("korean pop", Kpop, 4.0, true),
        ("k rap", Kpop, 3.0, true),
        ("south korean", Kpop, 2.5, true),
        ("hyperpop", Hyperpop, 5.0, true),
        ("digicore", Hyperpop, 5.0, true),
        ("pc music", Hyperpop, 4.0, true),
        ("glitchcore", Hyperpop, 4.0, true),
        ("bubblegum bass", Hyperpop, 5.0, true),
        ("deconstructed club", Hyperpop, 4.0, true),
        ("cloud rap", Hyperpop, 2.5, true),
        ("sigilkore", Hyperpop, 3.0, true),
        ("electroclash", Hyperpop, 2.5, true),
        ("house", Club, 3.0, false),
        ("deep house", Club, 4.0, true),
        ("tech house", Club, 4.0, true),
        ("electro house", Club, 4.0, true),
        ("french house", Club, 4.0, true),
        ("progressive house", Club, 4.0, true),
        ("tropical house", Club, 4.0, true),
        ("future house", Club, 4.0, true),
        ("bass house", Club, 4.0, true),
        ("afro house", Club, 4.0, true),
        ("house music", Club, 4.0, true),
        ("techno", Club, 4.0, true),
        ("trance", Club, 3.0, false),
        ("psytrance", Club, 4.0, true),
        ("edm", Club, 4.0, true),
        ("electronic dance", Club, 4.0, true),
        ("dance music", Club, 3.0, true),
        ("big room", Club, 3.0, true),
        ("hardstyle", Club, 4.0, true),
        ("happy hardcore", Club, 4.0, true),
        ("gabber", Club, 4.0, true),
        ("eurodance", Club, 4.0, true),
        ("jersey club", Club, 4.0, true),
        ("future bass", Club, 3.0, true),
        ("melodic bass", Club, 3.0, true),
        ("complextro", Club, 3.0, true),
        ("electronic", Club, 1.5, true),
        ("electronica", Club, 1.5, true),
        ("electro", Club, 1.5, true),
        ("trip hop", ArtPop, 5.0, true),
        ("downtempo", ArtPop, 3.0, true),
        ("art pop", ArtPop, 5.0, true),
        ("art rock", ArtPop, 3.0, true),
        ("avant pop", ArtPop, 4.0, true),
        ("avant garde", ArtPop, 2.0, true),
        ("experimental pop", ArtPop, 4.0, true),
        ("baroque pop", ArtPop, 3.0, true),
        ("chamber pop", ArtPop, 3.0, true),
        ("krautrock", ArtPop, 3.0, true),
        ("folktronica", ArtPop, 3.0, true),
        ("shoegaze", Dream, 5.0, true),
        ("nu gaze", Dream, 4.0, true),
        ("dream pop", Dream, 5.0, true),
        ("ambient", Dream, 3.0, true),
        ("post rock", Dream, 4.0, true),
        ("slowcore", Dream, 4.0, true),
        ("chillwave", Dream, 4.0, true),
        ("ethereal wave", Dream, 4.0, true),
        ("lo fi hip hop", Dream, 4.0, true),
        ("lofi hip hop", Dream, 4.0, true),
        ("lo fi beats", Dream, 4.0, true),
        ("lofi beats", Dream, 4.0, true),
        ("chillhop", Dream, 4.0, true),
        ("new age", Dream, 3.0, true),
        ("drone", Dream, 2.0, false),
        ("disco", Disco, 3.5, true),
        ("nu disco", Disco, 4.0, true),
        ("funk", Disco, 3.0, true),
        ("motown", Disco, 4.0, true),
        ("boogie", Disco, 3.0, false),
        ("philly soul", Disco, 3.0, true),
        ("punk", Punk, 3.0, true),
        ("punk rock", Punk, 4.0, true),
        ("hardcore punk", Punk, 5.0, true),
        ("post punk", Punk, 3.5, true),
        ("riot grrrl", Punk, 5.0, true),
        ("garage punk", Punk, 4.0, true),
        ("ska", Punk, 3.0, true),
        ("ska punk", Punk, 4.0, true),
        ("egg punk", Punk, 4.0, true),
        ("no wave", Punk, 3.0, true),
        ("metal", Metal, 3.5, false),
        ("heavy metal", Metal, 5.0, true),
        ("black metal", Metal, 5.0, true),
        ("death metal", Metal, 5.0, true),
        ("doom metal", Metal, 5.0, true),
        ("thrash metal", Metal, 5.0, true),
        ("nu metal", Metal, 5.0, true),
        ("alternative metal", Metal, 4.0, true),
        ("progressive metal", Metal, 5.0, true),
        ("power metal", Metal, 5.0, true),
        ("folk metal", Metal, 4.0, true),
        ("symphonic metal", Metal, 5.0, true),
        ("gothic metal", Metal, 5.0, true),
        ("industrial metal", Metal, 5.0, true),
        ("glam metal", Rock, 4.0, true),
        ("metalcore", Metal, 4.0, true),
        ("deathcore", Metal, 5.0, true),
        ("djent", Metal, 5.0, true),
        ("grindcore", Metal, 5.0, true),
        ("sludge", Metal, 3.0, false),
        ("industrial rock", Metal, 3.0, true),
        ("rock", Rock, 1.5, false),
        ("rock band", Rock, 2.5, true),
        ("rock and roll", Rock, 3.0, true),
        ("rock music", Rock, 2.0, true),
        ("classic rock", Rock, 5.0, true),
        ("hard rock", Rock, 4.0, true),
        ("grunge", Rock, 4.0, true),
        ("alternative rock", Rock, 2.5, true),
        ("blues rock", Rock, 4.0, true),
        ("psychedelic rock", Rock, 4.0, true),
        ("britpop", Rock, 4.0, true),
        ("southern rock", Rock, 4.0, true),
        ("progressive rock", Rock, 4.0, true),
        ("glam rock", Rock, 4.0, true),
        ("garage rock", Rock, 3.0, true),
        ("arena rock", Rock, 4.0, true),
        ("stoner rock", Rock, 4.0, true),
        ("funk rock", Rock, 3.0, true),
        ("rockabilly", Rock, 4.0, true),
        ("post grunge", Rock, 4.0, true),
        ("synthwave", Synthwave, 5.0, true),
        ("retrowave", Synthwave, 5.0, true),
        ("vaporwave", Synthwave, 5.0, true),
        ("future funk", Synthwave, 4.0, true),
        ("city pop", Synthwave, 5.0, true),
        ("synth pop", Synthwave, 3.0, true),
        ("synthpop", Synthwave, 3.0, true),
        ("new wave", Synthwave, 3.0, true),
        ("new romantic", Synthwave, 4.0, true),
        ("darkwave", Synthwave, 4.0, true),
        ("coldwave", Synthwave, 4.0, true),
        ("italo disco", Synthwave, 4.0, true),
        ("gothic rock", Synthwave, 3.0, true),
        ("folk", Folk, 3.0, true),
        ("indie folk", Folk, 4.0, true),
        ("folk rock", Folk, 4.0, true),
        ("country", Folk, 3.5, false),
        ("country music", Folk, 5.0, true),
        ("country pop", Folk, 4.0, true),
        ("country rock", Folk, 4.0, true),
        ("alt country", Folk, 4.0, true),
        ("outlaw country", Folk, 5.0, true),
        ("honky tonk", Folk, 4.0, true),
        ("americana", Folk, 4.0, true),
        ("bluegrass", Folk, 5.0, true),
        ("singer songwriter", Folk, 1.2, true),
        ("acoustic", Folk, 1.5, true),
        ("jazz", Jazz, 3.5, true),
        ("vocal jazz", Jazz, 5.0, true),
        ("bebop", Jazz, 5.0, true),
        ("hard bop", Jazz, 5.0, true),
        ("big band", Jazz, 3.0, true),
        ("swing", Jazz, 2.5, false),
        ("electro swing", Jazz, 4.0, true),
        ("bossa nova", Jazz, 3.0, true),
        ("blues", Jazz, 3.0, true),
        ("delta blues", Jazz, 5.0, true),
        ("crooner", Jazz, 4.0, true),
        ("traditional pop", Jazz, 3.0, true),
        ("chanson", Jazz, 3.0, true),
        ("classical", Score, 3.0, true),
        ("modern classical", Score, 5.0, true),
        ("neoclassical", Score, 4.0, true),
        ("neo classical", Score, 4.0, true),
        ("classical music", Score, 5.0, true),
        ("orchestral", Score, 3.0, true),
        ("orchestra", Score, 2.0, true),
        ("opera", Score, 3.0, true),
        ("soundtrack", Score, 2.0, true),
        ("film score", Score, 4.0, true),
        ("film scores", Score, 4.0, true),
        ("film composer", Score, 5.0, true),
        ("composer", Score, 1.5, true),
        ("symphony", Score, 2.0, true),
        ("show tunes", Score, 4.0, true),
        ("broadway", Score, 2.0, true),
        ("musical theatre", Score, 3.0, true),
        ("musical theater", Score, 3.0, true),
        ("pop", Pop, 2.0, false),
        ("pop star", Pop, 3.0, true),
        ("pop music", Pop, 2.5, true),
        ("teen pop", Pop, 4.0, true),
        ("dance pop", Pop, 3.5, true),
        ("electropop", Pop, 3.0, true),
        ("europop", Pop, 4.0, true),
        ("pop rock", Pop, 2.5, true),
        ("soft pop", Pop, 3.0, true),
        ("boy band", Pop, 4.0, true),
        ("girl group", Pop, 2.0, true),
        ("adult contemporary", Pop, 3.0, true),
        ("reggaeton", Latin, 5.0, true),
        ("latin", Latin, 3.0, true),
        ("latin pop", Latin, 5.0, true),
        ("latin trap", Latin, 5.0, true),
        ("trap latino", Latin, 5.0, true),
        ("urbano latino", Latin, 5.0, true),
        ("bachata", Latin, 5.0, true),
        ("salsa", Latin, 5.0, true),
        ("cumbia", Latin, 5.0, true),
        ("merengue", Latin, 5.0, true),
        ("dembow", Latin, 5.0, true),
        ("corrido", Latin, 5.0, true),
        ("corridos", Latin, 5.0, true),
        ("corridos tumbados", Latin, 5.0, true),
        ("regional mexican", Latin, 5.0, true),
        ("musica mexicana", Latin, 5.0, true),
        ("norteno", Latin, 5.0, true),
        ("mariachi", Latin, 5.0, true),
        ("ranchera", Latin, 5.0, true),
        ("vallenato", Latin, 5.0, true),
        ("flamenco", Latin, 5.0, true),
        ("tango", Latin, 3.0, true),
        ("samba", Latin, 5.0, true),
        ("sertanejo", Latin, 5.0, true),
        ("mpb", Latin, 4.0, true),
        ("tropicalia", Latin, 4.0, true),
        ("funk carioca", Latin, 5.0, true),
        ("baile funk", Latin, 5.0, true),
        ("brazilian funk", Latin, 5.0, true),
        ("rock en espanol", Latin, 4.0, true),
        ("reggae", Sun, 5.0, true),
        ("roots reggae", Sun, 5.0, true),
        ("reggae rock", Sun, 4.0, true),
        ("lovers rock", Sun, 4.0, true),
        ("dancehall", Sun, 5.0, true),
        ("dub", Sun, 2.5, false),
        ("rocksteady", Sun, 5.0, true),
        ("afrobeats", Sun, 5.0, true),
        ("afrobeat", Sun, 5.0, true),
        ("afropop", Sun, 5.0, true),
        ("afrofusion", Sun, 4.0, true),
        ("afroswing", Sun, 4.0, true),
        ("alte", Sun, 2.0, false),
        ("amapiano", Sun, 5.0, true),
        ("gqom", Sun, 5.0, true),
        ("highlife", Sun, 5.0, true),
        ("soca", Sun, 5.0, true),
        ("calypso", Sun, 5.0, true),
        ("zouk", Sun, 4.0, true),
        ("kizomba", Sun, 4.0, true),
    ]
};

/// Words that show the one beside them is about music.
const MUSICAL: &[&str] = &[
    "act", "album", "albums", "artist", "artists", "band", "bands", "beats", "collective",
    "composer", "crossover", "diva", "dj", "duo", "ensemble", "genre", "genres", "group", "guitarist",
    "hit", "hits", "icon", "label", "legend", "legends", "mixtape", "music", "musician", "musicians",
    "outfit", "pianist", "pioneer", "pioneers", "producer", "producers", "project", "quartet",
    "quintet", "rapper", "record", "records", "revival", "scene", "singer", "singers", "single",
    "singles", "song", "songs", "songwriter", "sound", "sounds", "star", "stars", "superstar",
    "trio", "tunes", "veteran", "veterans", "vocalist",
];

/// Words after which a biography speaks of other people's music.
const ELSEWHERE: &[&str] = &[
    "admired", "cites", "citing", "compared", "covered", "fan", "fans", "grew", "influence",
    "influenced", "influences", "inspiration", "inspirations", "inspired", "listened", "listening",
    "loved", "loves", "remixed", "reminiscent", "sampled", "sampling", "supported", "supporting",
];

type Terms = HashMap<&'static str, (Genre, f32, bool)>;

fn terms() -> &'static Terms {
    static TERMS_BY_NAME: OnceLock<Terms> = OnceLock::new();
    TERMS_BY_NAME.get_or_init(|| TERMS.iter().map(|&(t, g, w, sure)| (t, (g, w, sure))).collect())
}

/// Every name of music in `words`, longest first and each word used once: what it is, how surely,
/// and at which word it stands.
fn music_in(words: &[String], sure_only: bool) -> Vec<(Genre, f32, usize)> {
    let terms = terms();
    let mut found = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut step = 1;
        for n in (1..=4.min(words.len() - i)).rev() {
            let phrase = words[i..i + n].join(" ");
            let Some(&(genre, weight, sure)) = terms.get(phrase.as_str()) else { continue };
            step = n;
            let musical = |k: usize| words.get(k).is_some_and(|w| MUSICAL.contains(&w.as_str()) || terms.get(w.as_str()).is_some_and(|t| t.2));
            if sure || !sure_only || musical(i + n) || i > 0 && musical(i - 1) {
                found.push((genre, weight, i));
            }
            break;
        }
        i += step;
    }
    found
}

/// The family a title says outright: a remix, a version, a voice bank credited in it.
fn titled(title: &str) -> Option<Genre> {
    let words = words_of(title);
    let text = format!(" {} ", words.join(" "));
    let says = |phrase: &str| text.contains(&format!(" {phrase} "));
    // Only what stands beside the name of the song: "(... Remix)", "- Acoustic", "feat. ...".
    let lower = title.to_lowercase();
    let aside = lower.find(['(', '[', '-']).map(|at| &lower[at..]).unwrap_or("");
    let aside_words = words_of(aside);
    let aside_text = format!(" {} ", aside_words.join(" "));
    let beside = |phrase: &str| aside_text.contains(&format!(" {phrase} "));
    const VOICES: &[&str] = &[
        "hatsune miku", "kasane teto", "kagamine rin", "kagamine len", "megurine luka", "gumi",
        "v flower", "yuzuki yukari", "adachi rei", "初音ミク", "重音テト", "鏡音リン", "鏡音レン",
        "可不", "結月ゆかり",
    ];
    if VOICES.iter().any(|v| says(v)) {
        return Some(Genre::Vocaloid);
    }
    let version = ["remix", "mix", "version", "vip", "edit", "cover", "flip", "bootleg", "rework"].iter().any(|v| beside(v));
    if version || says("phonk") || says("amapiano") {
        if let Some(&(genre, ..)) = music_in(&aside_words, false).iter().max_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(genre);
        }
        if beside("club mix") || beside("extended mix") {
            return Some(Genre::Club);
        }
        if says("phonk") {
            return Some(Genre::Phonk);
        }
        if says("amapiano") {
            return Some(Genre::Sun);
        }
    }
    if beside("acoustic") || beside("unplugged") || beside("stripped") {
        return Some(Genre::Folk);
    }
    if beside("piano version") || beside("orchestral") {
        return Some(Genre::Score);
    }
    None
}

/// What the script and the language of the words lean towards.
fn written(words: &str) -> Option<(Genre, f32)> {
    let (mut kana, mut hangul, mut letters) = (0, 0, 0);
    for c in words.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        match c {
            '\u{3040}'..='\u{30ff}' => kana += 1,
            '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}' => hangul += 1,
            _ => {}
        }
    }
    if letters < 40 {
        return None;
    }
    if kana * 8 > letters {
        return Some((Genre::Vocaloid, 3.0));
    }
    if hangul * 8 > letters {
        return Some((Genre::Kpop, 3.5));
    }
    // Spanish and Portuguese, by the little words no other language here has.
    const LATIN: &[&str] = &[
        "que", "de", "la", "el", "tu", "mi", "por", "una", "los", "las", "con", "para", "como",
        "pero", "yo", "te", "se", "es", "en", "voce", "nao", "um", "uma", "com", "eu", "meu",
        "minha", "quiero", "porque", "cuando", "donde", "esta", "amor", "mas",
    ];
    let words = words_of(words);
    let hits = words.iter().filter(|w| LATIN.contains(&w.as_str())).count();
    (words.len() >= 30 && hits * 4 > words.len()).then_some((Genre::Latin, 2.6))
}

/// What the sound alone leans towards. Only two kinds of music can be told by it: a fast,
/// loud beat with few words over it is drum and bass, a loud march of a hundred and
/// twenty-odd with few words a club record.
fn sounds(sound: &Sound) -> Option<(Genre, f32)> {
    if !sound.heard || sound.energy < 0.55 {
        return None;
    }
    let near = |a: f32, b: f32| (a..=b).contains(&sound.tempo);
    if sound.words < 45.0 && (near(168.0, 179.0) || near(84.0, 89.5)) && sound.energy > 0.6 {
        Some((Genre::Bass, 2.6))
    } else if sound.words < 50.0 && near(119.0, 131.0) {
        Some((Genre::Club, 2.6))
    } else {
        None
    }
}

/// How sure the clues must be together before a song counts as told.
const SURE: f32 = 2.5;

/// Tells who a song is.
pub fn identify(clues: &Clues) -> Identity {
    let mut names: Vec<&str> = clues.about.artists.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    if names.is_empty() {
        let line = clues.artist.trim();
        let first = leading(line);
        names.push(first);
        names.extend(line[first.len()..].split(APART).map(str::trim).filter(|n| !n.is_empty()));
    }
    let main = names.iter().find_map(|n| known(n));
    let (genre, by) = tell(clues, &names);

    let mut refs: Vec<String> = Vec::new();
    let own = [clues.title, clues.artist, clues.album].map(fold);
    let mut add = |text: &str| {
        let Some(text) = sign(text) else { return };
        let key = fold(&text);
        if !own.contains(&key) && !names.iter().any(|n| fold(n) == key) && !refs.iter().any(|r| fold(r) == key) {
            refs.push(text);
        }
    };
    // The artist's own words first, then the names of their records.
    if let Some(known) = names.first().and_then(|n| known(n)) {
        known.refs.iter().for_each(|r| add(r));
    }
    clues.about.records.iter().take(12).for_each(|r| add(r));
    refs.truncate(10);

    let mut gear: Vec<Thing> = main.map(|k| k.gear.clone()).unwrap_or_default();
    // A thing the artist is named after.
    for name in names.iter().take(1) {
        for thing in words_of(name).iter().filter_map(|w| Thing::meant(w)) {
            if !gear.contains(&thing) {
                gear.push(thing);
            }
        }
    }
    Identity {
        name: names[0].to_string(),
        genre,
        refs,
        gear,
        by,
    }
}

/// What stands between several artists on one line, as local songs and files have them.
const APART: [char; 3] = [',', ';', '/'];

/// The first artist on such a line: the longest beginning that is known as one, for a name may
/// have a comma of its own, else what comes before the first comma.
fn leading(line: &str) -> &str {
    let mut ends: Vec<usize> = line.match_indices(APART).map(|(i, _)| i).collect();
    ends.push(line.len());
    let upto = |i: usize| line[..i].trim_end();
    ends.iter().rev().map(|&i| upto(i)).find(|n| known(n).is_some()).unwrap_or_else(|| upto(ends[0]))
}

fn tell(clues: &Clues, names: &[&str]) -> (Option<Genre>, &'static str) {
    if let Some(genre) = titled(clues.title) {
        return (Some(genre), "the title");
    }
    if let Some(known) = names.iter().find_map(|n| known(n)) {
        return (Some(known.genre), "the artist");
    }
    let mut score: HashMap<Genre, f32> = HashMap::new();
    let mut lead: (f32, &'static str) = (0.0, "nothing");
    let mut add = |genre: Genre, weight: f32, by: &'static str| {
        *score.entry(genre).or_default() += weight;
        if weight > lead.0 {
            lead = (weight, by);
        }
    };
    for g in clues.genres {
        for (genre, weight, _) in music_in(&words_of(g), false) {
            add(genre, weight * 1.6, "its genres");
        }
    }
    // A biography says what the artist is in its first lines, and whom they like further down.
    let mut seen: HashSet<(Genre, bool)> = HashSet::new();
    let mut read = 0;
    for sentence in clues.about.bio.split(['.', '!', '?', '\n']) {
        let words = words_of(sentence);
        let early = read < 50;
        read += words.len();
        let others = words.iter().position(|w| ELSEWHERE.contains(&w.as_str())).unwrap_or(usize::MAX);
        for (genre, weight, at) in music_in(&words, true) {
            let again = !seen.insert((genre, early));
            let mut weight = weight * if early { 1.0 } else { 0.35 };
            if again {
                weight *= 0.3;
            }
            if at > others {
                weight *= 0.2;
            }
            add(genre, weight, "the biography");
        }
    }
    // The company the artist keeps.
    let mut votes: HashMap<Genre, f32> = HashMap::new();
    let mut told = 0;
    for name in &clues.about.related {
        if let Some(known) = known(name) {
            *votes.entry(known.genre).or_default() += 1.0;
            told += 1;
        }
    }
    for (genre, n) in votes {
        if n >= 2.0 || told == 1 {
            add(genre, (n * 1.6).min(8.0), "similar artists");
        }
    }
    for (genre, weight, _) in music_in(&words_of(clues.album), true) {
        add(genre, weight * 0.7, "the album");
    }
    if let Some((genre, weight)) = written(clues.words) {
        add(genre, weight, "the language");
    }
    if let Some((genre, weight)) = sounds(&clues.sound) {
        add(genre, weight, "the sound");
    }
    // Rap is told apart by its beat when nothing else says which kind it is.
    let rap = |g: Genre| matches!(g, Genre::Boombap | Genre::Trap);
    let (mut boombap, mut trap) = (score.get(&Genre::Boombap).copied().unwrap_or(0.0), score.get(&Genre::Trap).copied().unwrap_or(0.0));
    if boombap > 0.0 || trap > 0.0 {
        let total = boombap + trap;
        if clues.sound.heard && (76.0..108.0).contains(&clues.sound.tempo) {
            boombap += 0.75;
        } else if clues.sound.heard {
            trap += 0.75;
        }
        score.retain(|g, _| !rap(*g));
        score.insert(if boombap >= trap { Genre::Boombap } else { Genre::Trap }, total);
    }
    let mut best: Vec<(Genre, f32)> = score.into_iter().collect();
    best.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    match best.first() {
        Some(&(genre, score)) if score >= SURE => (Some(genre), lead.1),
        _ => (None, "nothing"),
    }
}

/// `text` as it can stand on a sign: in capitals, without what is in brackets, and short.
pub fn sign(mut text: &str) -> Option<String> {
    for mark in [" (", " [", " - ", " – "] {
        if let Some(at) = text.find(mark) {
            text = &text[..at];
        }
    }
    let text = text.trim().to_uppercase();
    let n = text.chars().count();
    ((2..=24).contains(&n) && text.chars().any(char::is_alphanumeric)).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(title: &str, artist: &str, genres: &[&str], bio: &str, related: &[&str]) -> Identity {
        let genres: Vec<String> = genres.iter().map(|g| g.to_string()).collect();
        let about = About {
            artists: vec![artist.into()],
            bio: bio.into(),
            related: related.iter().map(|r| r.to_string()).collect(),
            records: Vec::new(),
        };
        identify(&Clues {
            title,
            artist,
            album: "",
            genres: &genres,
            about: &about,
            words: "",
            sound: Sound::default(),
        })
    }

    #[test]
    fn the_table_is_whole() {
        let mut genre = None;
        let mut seen: HashMap<String, String> = HashMap::new();
        let mut twice = Vec::new();
        let mut count = 0;
        let mut families = HashSet::new();
        for line in ARTISTS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(name) = line.strip_prefix('[') {
                genre = Genre::named(name.trim_end_matches(']'));
                assert!(genre.is_some(), "no family called {name}");
                assert!(families.insert(genre), "{name} stands twice");
                continue;
            }
            for entry in line.split('|').map(str::trim) {
                let (name, about) = entry.split_once(": ").unwrap_or((entry, ""));
                assert!(!name.is_empty(), "an entry without a name in {genre:?}");
                assert!(!name.ends_with(':') && !name.contains(';'), "{name:?} is not a name");
                count += 1;
                for item in about.split(';').map(str::trim) {
                    match item.strip_prefix('+') {
                        Some(thing) => assert!(Thing::named(thing).is_some(), "{name}: no thing called {thing}"),
                        None => assert!(item.is_empty() || sign(item).as_deref() == Some(item), "{name}: {item:?} does not fit a sign"),
                    }
                }
                let key = if name.starts_with('=') { name.to_string() } else { fold(name) };
                if let Some(before) = seen.insert(key, format!("{name} in {genre:?}")) {
                    twice.push(format!("{name} in {genre:?}, first as {before}"));
                }
            }
        }
        assert!(twice.is_empty(), "these stand twice:\n{}", twice.join("\n"));
        assert_eq!(families.len(), Genre::ALL.len());
        assert!(count > 3000, "{count} artists");
    }

    #[test]
    fn names_are_found_however_they_are_written() {
        for (name, genre) in [
            ("TV Girl", Genre::Indie),
            ("tv girl", Genre::Indie),
            ("$uicideboy$", Genre::Phonk),
            ("$UICIDEBOY$", Genre::Phonk),
            ("Chase & Status", Genre::Bass),
            ("Chase and Status", Genre::Bass),
            ("Beyonce", Genre::Pop),
            ("Tiesto", Genre::Club),
            ("Weeknd", Genre::Synthwave),
            ("The Pixies", Genre::Rock),
            ("初音ミク", Genre::Vocaloid),
            ("LISA", Genre::Kpop),
            ("LiSA", Genre::Vocaloid),
            ("Jamie Paige", Genre::Vocaloid),
            ("Imogen Heap", Genre::ArtPop),
            ("Static Dress", Genre::Emo),
        ] {
            assert_eq!(known(name).map(|k| k.genre), Some(genre), "{name}");
        }
        assert!(known("Nobody Anyone Has Heard Of").is_none());
        assert!(known("").is_none());
        assert!(known("Lisa").is_none(), "only their own spellings");
    }

    #[test]
    fn a_known_artist_brings_their_own_things() {
        let tv = told("A Song", "TV Girl", &[], "", &[]);
        assert_eq!(tv.genre, Some(Genre::Indie));
        assert!(tv.refs.contains(&"FRENCH EXIT".to_string()));
        assert_eq!(tv.gear[..2], [Thing::Television, Thing::Phone]);
        let grey = told("A Song", "$uicideboy$", &[], "", &[]);
        assert_eq!(grey.refs[0], "GREY59");
        // A record is not named on its own film twice.
        let about = About {
            artists: vec!["Some Band".into()],
            records: vec!["First Record (Deluxe Edition)".into(), "This Album".into(), "first record".into()],
            ..About::default()
        };
        let own = identify(&Clues {
            title: "This Song",
            artist: "Some Band",
            album: "This Album",
            genres: &[],
            about: &about,
            words: "",
            sound: Sound::default(),
        });
        assert_eq!(own.refs, ["FIRST RECORD"]);
        assert_eq!(own.genre, None);
    }

    #[test]
    fn a_name_is_never_cut_in_two() {
        for (line, first) in [
            ("Chase & Status", "Chase & Status"),
            ("Tyler, The Creator", "Tyler, The Creator"),
            ("Tyler, The Creator, Kali Uchis", "Tyler, The Creator"),
            ("$uicideboy$, Getter", "$uicideboy$"),
            ("AC/DC", "AC/DC"),
            ("Some Band, Another Band", "Some Band"),
            ("Mum & Dad", "Mum & Dad"),
            ("", ""),
        ] {
            assert_eq!(leading(line), first);
            let about = About::default();
            let clues = Clues {
                title: "A Song",
                artist: line,
                album: "",
                genres: &[],
                about: &about,
                words: "",
                sound: Sound::default(),
            };
            assert_eq!(identify(&clues).name, first);
        }
        // What the app says goes before what a line of names looks like.
        assert_eq!(told("A Song", "Foo, Bar", &[], "", &[]).name, "Foo, Bar");
    }

    #[test]
    fn strangers_are_told_by_what_is_said_of_them() {
        let bio = "Night Bus is a drum & bass producer and DJ from Leeds, who grew up on jazz and soul records.";
        assert_eq!(told("A Song", "Night Bus", &[], bio, &[]).genre, Some(Genre::Bass));
        let bio = "Formed in a bedroom in Ohio, the indie pop duo write small songs about big feelings. Their influences run from classic rock to house.";
        assert_eq!(told("A Song", "Two Friends Somewhere", &[], bio, &[]).genre, Some(Genre::Indie));
        assert_eq!(
            told("A Song", "A Stranger", &[], "", &["Netsky", "High Contrast", "Sub Focus", "Rudimental", "Dua Lipa"]).genre,
            Some(Genre::Bass)
        );
        assert_eq!(told("A Song", "A Stranger", &["dream pop", "shoegaze"], "", &[]).genre, Some(Genre::Dream));
        // Everyday words are not music on their own.
        let bio = "They moved house twice, saw the country, and have the soul of a rock.";
        assert_eq!(told("A Song", "A Stranger", &[], bio, &[]).genre, None);
        assert_eq!(told("A Song", "A Stranger", &[], "", &[]).genre, None);
    }

    #[test]
    fn a_title_can_say_it_outright() {
        assert_eq!(told("A Song (Drum & Bass Remix)", "TV Girl", &[], "", &[]).genre, Some(Genre::Bass));
        assert_eq!(told("A Song (feat. Kasane Teto)", "A Stranger", &[], "", &[]).genre, Some(Genre::Vocaloid));
        assert_eq!(told("A Song - Acoustic", "Paramore", &[], "", &[]).genre, Some(Genre::Folk));
        // The name of the song itself says nothing: a song called "Jazz" may be anything.
        assert_eq!(told("Punk Rock Song", "TV Girl", &[], "", &[]).genre, Some(Genre::Indie));
        assert_eq!(told("House of Metal", "A Stranger", &[], "", &[]).genre, None);
        assert_eq!(told("Remix to Ignition (Remix)", "TV Girl", &[], "", &[]).genre, Some(Genre::Indie));
    }

    #[test]
    fn script_and_sound_speak_last() {
        let about = About::default();
        let clue = |words: &'static str, sound: Sound| Clues {
            title: "A Song",
            artist: "A Stranger",
            album: "",
            genres: &[],
            about: &about,
            words,
            sound,
        };
        let kana = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろ";
        assert_eq!(identify(&clue(kana, Sound::default())).genre, Some(Genre::Vocaloid));
        let jungle = Sound { heard: true, tempo: 174.0, energy: 0.8, words: 20.0 };
        assert_eq!(identify(&clue("", jungle)).genre, Some(Genre::Bass));
        // The same beat under a rapper is not drum and bass.
        assert_eq!(identify(&clue("", Sound { words: 160.0, ..jungle })).genre, None);
    }

    #[test]
    fn no_two_families_are_set_alike() {
        let mut seen = HashSet::new();
        for g in Genre::ALL {
            let t = g.typo();
            // Letters of a few dots are nothing to read when they are small.
            assert!(!t.small.contains(&Face::Vt323), "{g:?} has its small words in dots");
            let key = format!("{:?}{:?}{:?}{:?}", t.big, t.key, t.small, t.flair);
            assert!(seen.insert(key), "{g:?} is set like another");
            assert!(!g.things().is_empty() && !g.looks().is_empty());
        }
    }
}
