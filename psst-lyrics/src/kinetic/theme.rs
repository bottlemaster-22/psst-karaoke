//! What a song is made about, when that is a place of its own: such a song plays there from
//! beginning to end, whatever kind of music it is.

use serde::{Deserialize, Serialize};

use super::genre::{fold, words_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Theme {
    /// The night watch in a pizzeria whose band of robots does not keep still: the songs people
    /// make about the games Five Nights at Freddy's.
    NightShift,
}

/// What there is to tell it by.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hints<'a> {
    pub track_id: &'a str,
    pub title: &'a str,
    /// Everybody on the song, on one line and one by one.
    pub artist: &'a str,
    pub artists: &'a [String],
    pub album: &'a str,
    /// What kinds of music its artists are known for, where that is known.
    pub genres: &'a [String],
    /// Everything that is sung.
    pub words: &'a str,
}

/// Songs known by their number.
const TRACKS: &[&str] = &["463r5bsN1VqGXtaMctn4Rr"];

/// What the games are called, as [`words_of`] leaves it. A name with a letter after it counts
/// as well: "freddys", "fnaf2".
const NAMES: &[&str] = &[
    "fnaf",
    "five nights at freddy",
    "5 nights at freddy",
    "five nights with freddy",
    "cinco noches con freddy",
    "cinco noites com freddy",
    "freddy fazbear",
    "fazbear",
    "fredbear",
    "springtrap",
    "фнаф",
    "пять ночей с фредди",
    "5 ночей с фредди",
];

/// Who makes such songs, and the ones that do not say so in their names.
const SONGS: &[(&str, &[&str])] = &[
    ("The Living Tombstone", &["It's Been So Long", "I Got No Time", "Die In A Fire", "This Comes From Inside"]),
    (
        "JT Music",
        &["Another Five Nights", "Five Long Nights", "Five More Nights", "Join Us For A Bite", "Now Hiring at Freddy's", "You Belong Here", "We Don't Bite"],
    ),
    (
        "TryHardNinja",
        &["It's Me", "Dance to Forget", "The Puppet Song", "Puppet Song", "Dream Your Dream", "Circus of the Dead", "Don't Come Crying", "Follow Me", "Break the Cycle", "Disconnected"],
    ),
    ("DAGames", &["It's Time to Die", "Break My Mind", "I'm the Purple Guy", "Left Behind", "Not Here All Night"]),
    ("MandoPony", &["Survive the Night", "Just Gold", "Noticed", "Balloons"]),
    ("CK9C", &["You Can't Hide", "Do You Even", "Funtime Dance Floor"]),
    ("CG5", &["Labyrinth", "Like It or Not"]),
    ("DHeusta", &["Into the Pit"]),
    ("Dawko", &["Into the Pit", "Like It or Not"]),
    ("Griffinilla", &["Stay Calm", "Below the Surface"]),
    ("Fandroid", &["Stay Calm"]),
    ("Shadrow", &["Never Be Alone"]),
    ("NateWantsToBattle", &["Mangled", "Salvaged"]),
    ("KryFuZe", &["Afton Family"]),
    ("APAngryPiggy", &["Afton Family", "Another Round"]),
    ("Aviators", &["Mechanical Instinct"]),
];

/// Words of the games, and how much each says when it is sung. `3` is as good as the name.
const TELLING: &[(&str, f32)] = &[
    ("fazbear", 3.0),
    ("fredbear", 3.0),
    ("springtrap", 3.0),
    ("ballora", 3.0),
    ("circus baby", 2.0),
    ("golden freddy", 2.0),
    ("animatronic", 2.0),
    ("animatronics", 2.0),
    ("afton", 1.5),
    ("five nights", 1.5),
    ("purple guy", 1.5),
    ("night guard", 1.5),
    ("nightguard", 1.5),
    ("pizzeria", 1.5),
    ("endoskeleton", 1.5),
    ("freddy", 1.0),
    ("security guard", 1.0),
    ("night shift", 1.0),
    ("foxy", 0.75),
    ("bonnie", 0.75),
    ("chica", 0.75),
    ("mangle", 0.75),
    ("6 am", 0.75),
    ("six am", 0.75),
    ("cameras", 0.5),
    ("puppet", 0.5),
];
/// How much they have to say together, and how many of them there have to be.
const SURE: f32 = 3.0;

/// Whether a text names the games.
fn named(text: &str) -> bool {
    let text = format!(" {}", words_of(text).join(" "));
    NAMES.iter().any(|name| text.contains(&format!(" {name}")))
}

/// The name of a song without what stands beside it: "(Remix)", "- Acoustic", "feat. ...".
pub(super) fn bare(title: &str) -> &str {
    let lower = title.to_lowercase();
    let ends = ["(", "[", " - ", " feat", " ft."].iter().filter_map(|m| lower.find(m)).filter(|&at| at > 0).min();
    // Where small letters take as much room as capitals, and only there, both have the same places.
    match ends {
        Some(at) if lower.len() == title.len() && title.is_char_boundary(at) => title[..at].trim(),
        _ => title.trim(),
    }
}

impl Theme {
    /// What the song is made about, and what told.
    pub fn of(hints: &Hints) -> Option<(Theme, &'static str)> {
        let by = if !hints.track_id.is_empty() && TRACKS.iter().any(|id| hints.track_id.ends_with(id)) {
            "the song itself"
        } else if named(hints.title) {
            "its title"
        } else if named(hints.artist) {
            "its artist"
        } else if named(hints.album) && !words_of(hints.album).iter().any(|w| w == "playlist") {
            "its album"
        } else if listed(hints) {
            "its title and artist"
        } else if telling(hints.words) {
            "its words"
        } else {
            return None;
        };
        Some((Theme::NightShift, by))
    }
}

/// Whether it is one of the songs in the table, by who made it or by somebody else who makes
/// such songs when its name is long enough to be no other's.
fn listed(hints: &Hints) -> bool {
    let title = fold(bare(hints.title));
    let line = [hints.artist.to_string()];
    let split: Vec<String> = hints.artist.split([',', ';', '/', '&']).map(str::to_string).collect();
    let names: Vec<String> = hints.artists.iter().chain(&line).chain(&split).map(|n| fold(n)).collect();
    let makes = |maker: &str| names.contains(&fold(maker));
    if !SONGS.iter().any(|(maker, _)| makes(maker)) {
        return false;
    }
    SONGS.iter().any(|(maker, songs)| {
        let own = makes(maker);
        songs.iter().any(|song| (own || song.split(' ').count() >= 4) && fold(song) == title)
    })
}

/// Whether what is sung gives it away.
fn telling(words: &str) -> bool {
    let text = format!(" {} ", words_of(words).join(" "));
    let said: Vec<f32> = TELLING.iter().filter(|(w, _)| text.contains(&format!(" {w} "))).map(|t| t.1).collect();
    said.iter().any(|&w| w >= SURE) || said.len() >= 2 && said.iter().sum::<f32>() >= SURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(title: &str, artist: &str, album: &str, words: &str) -> Option<&'static str> {
        Theme::of(&Hints { title, artist, album, words, ..Hints::default() }).map(|t| t.1)
    }

    #[test]
    fn knows_the_songs_people_make_about_the_games() {
        // By its number, whatever else is known of it.
        let one = Hints { track_id: "463r5bsN1VqGXtaMctn4Rr", ..Hints::default() };
        assert_eq!(Theme::of(&one), Some((Theme::NightShift, "the song itself")));
        assert_eq!(Theme::of(&Hints { track_id: "spotify:track:463r5bsN1VqGXtaMctn4Rr", ..one }).map(|t| t.1), Some("the song itself"));
        // By name and maker, also in another version or by another of them.
        for (title, artist) in [
            ("It's Been So Long", "The Living Tombstone"),
            ("Its Been So Long (Remastered)", "the living tombstone"),
            ("It’s Been So Long - Instrumental", "The Living Tombstone, CG5"),
            ("Join Us For A Bite", "JT Music, Andrea Storm Kaden"),
            ("Join Us For a Bite", "NateWantsToBattle"),
            ("Into the Pit", "Dawko; DHeusta"),
        ] {
            assert_eq!(of(title, artist, "", ""), Some("its title and artist"), "{title} by {artist}");
        }
        for title in ["Five Nights at Freddy's", "FNAF 2 Rap", "It's Me (FNAF Song)", "Five Nights At Freddys 1 Song", "Freddy Fazbear's Pizza", "ФНАФ рэп"] {
            assert_eq!(of(title, "Somebody", "", ""), Some("its title"), "{title}");
        }
        assert_eq!(of("Main Theme", "The Newton Brothers", "Five Nights at Freddy's (Original Motion Picture Soundtrack)", ""), Some("its album"));
        // By what is sung, in words of my own.
        assert_eq!(of("Overtime", "Nobody", "", "the animatronics are walking / I am the night guard and it is not 6 AM"), Some("its words"));
        assert_eq!(of("Overtime", "Nobody", "", "they say old Fazbear walks"), Some("its words"));
    }

    #[test]
    fn leaves_everybody_else_alone() {
        for (title, artist, album) in [
            ("Déjenme llorar", "Los Freddy's", "Antología. . . Los Freddy's"),
            ("Wandering Eye", "Fat Freddy's Drop", "Based on a True Story"),
            ("What It Is", "Freddy Fresh", "Badder Badder Schwing"),
            ("Beginning of the End", "Spineshank", "Freddy vs. Jason (Soundtrack)"),
            // An album that borrows the name to be found.
            ("I Only Rewind", "Tubeway Army", "Help Wanted Five Nights At Freddy's The Ultimate Fantasy Playlist"),
            // The same names on other people's songs, and other songs of the same people.
            ("It's Been So Long", "Benny Goodman", ""),
            ("Follow Me", "Uncle Kracker", ""),
            ("Follow Me", "NateWantsToBattle", ""),
            ("My Ordinary Life", "The Living Tombstone", ""),
            ("Labyrinth", "Taylor Swift", "Midnights"),
        ] {
            assert_eq!(of(title, artist, album, ""), None, "{title} by {artist}");
        }
        // One name of theirs is not enough, nor two that others have.
        assert_eq!(of("Corridos", "Alguien", "", "ay mi chica tan foxy la chica"), None);
        assert_eq!(of("Horrorcore", "Someone", "", "like Freddy and Jason in the night, cameras on me"), None);
        assert_eq!(of("Ride or Die", "Someone", "", "Bonnie and Clyde, foxy on my side"), None);
        assert_eq!(of("", "", "", ""), None);
    }
}
