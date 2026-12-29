//! The director: reads a song's words, timing, sound, genres, title and pictures once, and
//! plans a film.
//!
//! The song is cut into sections (verses, choruses, a bridge, breaks) and each section gets a
//! scene: a backdrop, a colour tone, particles and a motif. Every sung line becomes a shot
//! whose layout follows how fast it is sung and what it says; fast passages become pages that
//! build up instead of flashing past. A line that comes back keeps the design it had, and a
//! chorus that comes back keeps its whole scene.

use std::{borrow::Cow, collections::HashMap};

use super::{
    film::*,
    genre::{self, About, Clues, Genre, Identity, Sound},
    lexicon::{self, Idea, Voice},
    hearing::Hearing,
    music::{self, Analysis, Feel, HeardSection, Music, Source},
    theme::{Hints, Theme},
    voices::{sit_out, Singer},
};
use crate::{
    cover::Cover,
    ipc::{LyricsPayload, LyricsStatus},
    tongue::{self, Tongue},
};

pub struct FilmInput<'a> {
    pub track_id: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub duration: f32,
    pub lyrics: &'a LyricsPayload,
    pub cover: Option<&'a Cover>,
    /// Spotify's audio analysis of the recording, when it could be had.
    pub analysis: Option<&'a Analysis>,
    /// What Psst heard of the song as it played, when it has.
    pub hearing: Option<&'a Hearing>,
    /// The artists' genres, as Spotify names them.
    pub genres: &'a [String],
    /// What else is known of the artists.
    pub about: &'a About,
    /// Pictures beside the cover.
    pub pictures: &'a [PictureInput],
    /// A look to use instead of the one the song suggests.
    pub look: Option<Look>,
    /// Whether whoever published it calls its words explicit.
    pub explicit: bool,
}

/// A picture handed to the director: what it is, where it is kept, and how it looks.
pub struct PictureInput {
    pub kind: PictureKind,
    pub file: String,
    pub luma: f32,
    /// Width over height.
    pub aspect: f32,
}

/// A small, fast generator; films must come out the same every time for a song.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0..1
    pub fn f(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }

    /// Picks from `(item, weight)`.
    pub fn weighted<T: Copy>(&mut self, items: &[(T, f32)]) -> T {
        let total: f32 = items.iter().map(|(_, w)| w.max(0.0)).sum();
        let mut x = self.f() * total;
        for (item, w) in items {
            let w = w.max(0.0);
            if x < w {
                return *item;
            }
            x -= w;
        }
        items[items.len() - 1].0
    }
}

pub fn hash(text: &str) -> u64 {
    // FNV-1a: stable across runs and platforms, unlike the std hasher.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub(crate) fn clean_word(word: &str) -> String {
    lexicon::bare(word)
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn syllables(word: &str) -> f32 {
    if let Some(beats) = tongue::beats(word) {
        return beats;
    }
    let lower = lexicon::bare(word);
    let mut count = 0;
    let mut previous = false;
    for c in lower.chars() {
        let vowel = matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'à'..='æ' | 'è'..='ï' | 'ò'..='ö' | 'ø'..='ý' | 'ÿ' | 'ā' | 'ă' | 'ą' | 'ē' | 'ė' | 'ę' | 'ě' | 'ī' | 'ı' | 'ō' | 'ő' | 'œ' | 'ū' | 'ů' | 'ű' | 'ơ' | 'ư' | '\u{1ea0}'..='\u{1ef9}');
        if vowel && !previous {
            count += 1;
        }
        previous = vowel;
    }
    if lower.ends_with('e') && !lower.ends_with("le") && count > 1 {
        count -= 1;
    }
    // Numbers are said in words; other scripts count by characters.
    if lower.chars().any(|c| c.is_ascii_digit()) {
        count = lower.chars().filter(|c| c.is_ascii_digit()).count().max(1);
    }
    if count == 0 {
        count = (lower.chars().count() / 2).max(1);
    }
    count as f32
}

/// One sung line, as read from the lyrics.
struct Line {
    start: f32,
    /// When the next line starts (or the song ends).
    next: f32,
    text: String,
    words: Vec<String>,
    /// Per word: what to ask the word lists about, which are English.
    keys: Vec<String>,
    /// Per word: it joins others and goes small beside them.
    small: Vec<bool>,
    /// Per word: how it follows the one before.
    ties: Vec<Tie>,
    aside: Vec<bool>,
    /// Per word: which word spelled out it is a letter of, counting from 1; 0 for none.
    spelled: Vec<u8>,
    /// The whole line is thrown in: ad-libs or a backing vocal.
    adlib: bool,
    key: String,
    syllables: f32,
    /// Seconds the line takes to sing.
    sung: f32,
    /// Seconds the line stays up before the next one.
    span: f32,
    /// Per word: when it was heard sung, where the lyrics were timed from the song itself.
    heard: Vec<Option<f32>>,
    /// The line hits hard: what it says weighs more than the rest of the song.
    heavy: bool,
}

impl Line {
    /// Syllables per second.
    fn pace(&self) -> f32 {
        self.syllables / self.sung.max(0.25)
    }

    fn end(&self) -> f32 {
        self.start + self.span
    }

    /// Its words `r` as a line of their own, sung from `start` until `next`: by the backing
    /// vocal, all of it, when it `answers`.
    fn part(&self, r: std::ops::Range<usize>, start: f32, next: f32, answers: bool) -> Line {
        let words = self.words[r.clone()].to_vec();
        let text = words.join(" ");
        Line {
            start,
            next,
            key: normalize(&text),
            text,
            keys: self.keys[r.clone()].to_vec(),
            small: self.small[r.clone()].to_vec(),
            ties: self.ties[r.clone()].to_vec(),
            aside: self.aside[r.clone()].iter().map(|&a| a || answers).collect(),
            spelled: self.spelled[r.clone()].to_vec(),
            adlib: false,
            syllables: words.iter().map(|w| length(w)).sum(),
            words,
            sung: 0.0,
            span: 0.0,
            heard: self.heard[r].to_vec(),
            heavy: false,
        }
    }
}

/// What a line means and how it is to be shown.
#[derive(Clone)]
struct Meaning {
    /// Per word: the idea and the word's own pictogram.
    ideas: Vec<Option<(Idea, Option<char>)>>,
    /// The strongest idea of the line and its weight.
    main: Option<(Idea, f32)>,
    icon: Option<char>,
    /// The word the pictogram comes from.
    icon_at: Option<usize>,
    shout: bool,
}

/// A stretch of the song: the lines it holds and what it is.
#[derive(Clone)]
struct Section {
    start: f32,
    end: f32,
    lines: std::ops::Range<usize>,
    role: Role,
    /// Choruses with the same words share a group.
    group: Option<usize>,
    energy: f32,
}

/// The design a line got the first time, kept for when it comes back.
#[derive(Clone)]
struct Design {
    layout: Layout,
    seed: u32,
    face: Face,
    ink: Slot,
    accent: Slot,
    icon: Option<char>,
    back: Option<Back>,
    picture: u8,
    enter: Enter,
    times: u8,
}

pub fn direct(input: &FilmInput) -> Film {
    let seed = hash(input.track_id) ^ hash(input.title).rotate_left(17);
    let mut rng = Rng::new(seed);
    let duration = input.duration.max(1.0);

    let synced = input.lyrics.status == LyricsStatus::Synced;
    let tongue = if input.lyrics.lines.is_empty() {
        Tongue::named_in(input.title)
    } else {
        Tongue::of(input.lyrics.lines.iter().map(|l| l.text.as_str()))
    };
    let mut lines = if synced {
        read_lines(input.lyrics, duration, tongue)
    } else {
        Vec::new()
    };
    // Lines that are all ad-libs ride over the shot before. When most lines look like that,
    // the parentheses mean something else.
    let calls = lines.iter().filter(|l| l.adlib).count();
    let mut adlib_lines = Vec::new();
    if calls > 0 && calls * 5 <= lines.len() * 2 {
        let (thrown, sung): (Vec<Line>, Vec<Line>) = lines.into_iter().partition(|l| l.adlib);
        adlib_lines = thrown;
        lines = sung;
        for i in 0..lines.len() {
            let next = lines.get(i + 1).map_or(duration, |n| n.start);
            lines[i].next = next.max(lines[i].start + 0.3);
        }
    }
    // Where the beat comes in, when the song was heard: before it, an intro.
    let intro_end = input
        .hearing
        .filter(|h| h.coverage * duration >= 30.0 || h.coverage >= 0.6)
        .and_then(|h| h.intro_end)
        .filter(|&e| e > 2.5 && e < duration * 0.5);

    // The beat and loudness: heard as it played, from Spotify's analysis, or guessed from the
    // lines. A hearing without a clear beat still knows the loudness and the sections.
    // Half a minute heard with a clear beat is enough: songs keep their tempo, and the
    // beat is carried on over the parts not heard yet.
    let heard_enough = |h: &Hearing| h.coverage * duration >= 30.0 || h.coverage >= 0.6;
    let (mut music, feel, heard) = match (input.hearing, input.analysis) {
        (Some(h), _) if heard_enough(h) && h.clarity >= 0.45 => {
            (h.music.clone(), h.feel, h.sections.clone())
        }
        (_, Some(a)) => a.hear(duration),
        (Some(h), None) if heard_enough(h) => {
            let mut m = h.music.clone();
            m.source = Source::None;
            m.tempo = 0.0;
            m.beats.clear();
            m.downbeats.clear();
            m.strength.clear();
            (m, h.feel, h.sections.clone())
        }
        _ => (Music::default(), Feel::default(), Vec::new()),
    };
    if music.source != Source::Audio && !lines.is_empty() {
        let onsets: Vec<f32> = lines.iter().map(|l| l.start).collect();
        if let Some((period, origin)) = music::guess_beat(&onsets) {
            let (beats, downbeats) = music::grid(period, origin, duration);
            music.source = Source::Lyrics;
            music.tempo = 60.0 / period;
            music.beats = beats;
            music.downbeats = downbeats;
        }
    }
    let mut lines = part_answers(lines, &music, tongue);
    time_lines(&mut lines, &music);
    time_lines(&mut adlib_lines, &music);

    let meanings: Vec<Meaning> = lines.iter().map(meaning).collect();
    let title_words: Vec<String> = tongue.split(input.title).into_iter().map(|(w, _)| clean_word(w)).collect();

    // Repetition: lines that come back, and the choruses they make.
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for line in &lines {
        if !line.key.is_empty() {
            *counts.entry(line.key.as_str()).or_default() += 1;
        }
    }
    let hook: Vec<bool> = lines
        .iter()
        .map(|l| counts.get(l.key.as_str()).copied().unwrap_or(0) >= 2)
        .collect();

    let mut sections = find_sections(&lines, &hook, &heard, intro_end, duration);
    rate_sections(&mut sections, &lines, &heard, &music);
    mark_heavy(&mut lines, &sections, tongue);
    let who = identify(input, &lines, &feel);
    let dark = feel.heard && feel.minor && feel.energy < 0.42;
    let mood = mood_of(&lines, &meanings);
    let mood = who.genre.map_or(mood, |g| g.temper(mood, dark));

    if music.energy.is_empty() {
        music.energy = energy_from_words(&lines, &sections, duration);
    }
    if music.source != Source::Audio {
        music.hits = sections
            .iter()
            .filter(|s| s.role == Role::Chorus && s.lines.start < lines.len())
            .map(|s| lines[s.lines.start].start)
            .collect();
    }
    // The beat coming in after the intro hits.
    if let Some(e) = intro_end {
        if !music.hits.iter().any(|&h| (h - e).abs() < 1.5) {
            let at = music.hits.partition_point(|&h| h < e);
            music.hits.insert(at, e);
        }
    }

    let cover_stats = input.cover.map(cover_stats);
    let vivid = vividness(input.genres, who.genre, &feel, &meanings, cover_stats, mood);
    let chosen = choose_look(input, who.genre, tongue, &lines, &meanings, &feel, cover_stats, &mut rng);
    let look = input.look.unwrap_or(chosen);
    let palette = make_palette(input.cover, look, &mut rng);
    let faces = faces_for(look, &mut rng);
    let pictures: Vec<Picture> = input
        .pictures
        .iter()
        .map(|p| Picture {
            kind: p.kind,
            file: p.file.clone(),
            luma: p.luma,
            aspect: p.aspect,
        })
        .collect();
    let has_cover = input.cover.is_some();

    let mut director = Director {
        look,
        faces,
        rng,
        has_cover,
        // Only photographs of the artists: other records' covers stay on the walls.
        pictures: pictures.iter().take_while(|p| p.kind != PictureKind::Release).count(),
        scenes: Vec::new(),
        shots: Vec::new(),
        designs: HashMap::new(),
        chorus_scenes: HashMap::new(),
        recent: Vec::new(),
        next_picture: 0,
        title_words,
        tongue,
        held_last: false,
    };
    director.plan(input, &lines, &meanings, &sections, &music, intro_end, duration);
    director.fill_pauses(&music);

    let (theme, voices) = made_about(input, &lines);
    let mut film = Film {
        version: FILM_VERSION,
        track_id: input.track_id.to_string(),
        title: input.title.to_string(),
        artist: input.artist.to_string(),
        album: input.album.to_string(),
        duration,
        synced: synced && !lines.is_empty(),
        look,
        palette,
        faces,
        music,
        scenes: director.scenes,
        shots: director.shots,
        pictures,
        scheme: Scheme::default(),
        typo: Typo::default(),
        mood,
        schemes: Vec::new(),
        worlds: Vec::new(),
        by: who.name,
        genre: who.genre,
        refs: who.refs,
        gear: who.gear,
        tongue,
        theme,
        voices,
    };
    tidy(&mut film);
    attach_adlibs(&mut film, &adlib_lines);
    super::art::dress(&mut film, input.cover, seed, vivid);
    thin_icons(&mut film.shots);
    film
}

/// What the song is made about, when that has a place of its own; and who sings it, when that is
/// somebody who can be on stage for it.
fn made_about(input: &FilmInput, lines: &[Line]) -> (Option<Theme>, Vec<Singer>) {
    let mut words = String::new();
    for w in lines.iter().flat_map(|l| &l.words) {
        words.push_str(w);
        words.push(' ');
    }
    let hints = Hints {
        track_id: input.track_id,
        title: input.title,
        artist: input.artist,
        artists: &input.about.artists,
        album: input.album,
        genres: input.genres,
        words: &words,
    };
    if let Some((theme, by)) = Theme::of(&hints) {
        log::info!("Dynamic Lyrics: {} plays in {theme:?}, by {by}", input.title);
        return (Some(theme), Vec::new());
    }
    let (voices, by) = Singer::of(&hints);
    if voices.is_empty() {
        return (None, voices);
    }
    if sit_out(&words, input.explicit) {
        log::info!("Dynamic Lyrics: {voices:?} sit {} out, for its words", input.title);
        return (None, Vec::new());
    }
    log::info!("Dynamic Lyrics: {} is sung by {voices:?}, by {by}", input.title);
    (None, voices)
}

/// Who the song is by and what kind of music it is.
fn identify(input: &FilmInput, lines: &[Line], feel: &Feel) -> Identity {
    let mut words = String::new();
    let mut sung = 0usize;
    for line in lines {
        sung += line.words.len();
        if words.len() < 4000 {
            for w in &line.words {
                words.push_str(w);
                words.push(' ');
            }
        }
    }
    let who = genre::identify(&Clues {
        title: input.title,
        artist: input.artist,
        album: input.album,
        genres: input.genres,
        about: input.about,
        words: &words,
        sound: Sound {
            heard: feel.heard,
            tempo: feel.tempo,
            energy: feel.energy,
            words: sung as f32 / (input.duration.max(1.0) / 60.0),
        },
    });
    match who.genre {
        Some(g) => log::info!("Dynamic Lyrics: {} is {g:?}, by {}", input.title, who.by),
        None => log::info!("Dynamic Lyrics: nothing says what kind of music {} is", input.title),
    }
    who
}

/// Pictograms are a treat: one every twelve seconds at most, beside the sung word that
/// calls for it, on a page with room for one, and the same one not again within half a
/// minute. A chorus may bring its picture back on the line it was first on, after twenty.
fn thin_icons(shots: &mut [Shot]) {
    let mut last = f32::MIN;
    // Each picture: when it was last shown, and the look of the line it was on.
    let mut seen: HashMap<char, (f32, u32)> = HashMap::new();
    for shot in shots.iter_mut() {
        let hosted = !matches!(
            shot.page.page,
            Page::Title | Page::Outro | Page::Break | Page::Ring | Page::Heavy | Page::Spell | Page::Punch
        );
        let first = shot.words.iter().position(|w| w.icon);
        let keep = match (shot.icon, first) {
            (Some(icon), Some(_)) if hosted => {
                let before = seen.get(&icon).copied();
                let gap = match before {
                    Some((_, seed)) if shot.repeat > 0 && seed == shot.seed => 20.0,
                    _ => 30.0,
                };
                shot.start - last >= 9.0 && before.is_none_or(|(t, _)| shot.start - t >= gap)
            }
            _ => false,
        };
        for (i, w) in shot.words.iter_mut().enumerate() {
            w.icon = keep && Some(i) == first;
        }
        for w in shot.adlibs.iter_mut() {
            w.icon = false;
        }
        match shot.icon {
            Some(icon) if keep => {
                last = shot.start;
                seen.insert(icon, (shot.start, shot.seed));
            }
            _ => shot.icon = None,
        }
    }
}

/// The lines worth showing, with when each starts and how long it has.
fn read_lines(lyrics: &LyricsPayload, duration: f32, tongue: Tongue) -> Vec<Line> {
    let raw: Vec<_> = lyrics
        .lines
        .iter()
        .filter(|l| {
            let t = l.text.trim();
            !t.is_empty()
                && t != "♪"
                && t.chars().any(|c| c.is_alphanumeric())
                && !(t.starts_with('[') && t.ends_with(']'))
        })
        .collect();
    let mut lines = Vec::with_capacity(raw.len());
    for (i, line) in raw.iter().enumerate() {
        let start = line.start_ms as f32 / 1000.0;
        let next = raw
            .get(i + 1)
            .map(|n| n.start_ms as f32 / 1000.0)
            .unwrap_or(duration)
            .max(start + 0.3);
        let mut words = Vec::new();
        let mut ties = Vec::new();
        let mut aside = Vec::new();
        let mut spelled: Vec<u8> = Vec::new();
        let mut heard: Vec<Option<f32>> = Vec::new();
        let mut depth = 0i32;
        let tokens = line.text.split_whitespace().enumerate().flat_map(|(t, token)| {
            let at = line.words.get(t).copied().flatten().map(|ms| ms as f32 / 1000.0);
            bracketed(token).into_iter().enumerate().map(move |(k, part)| (part, at.filter(|_| k == 0)))
        });
        for (token, at) in tokens {
            let token = token.as_ref();
            let opens = token.matches('(').count() as i32;
            let closes = token.matches(')').count() as i32;
            let inside = depth > 0 || opens > 0;
            depth = (depth + opens - closes).max(0);
            if token.chars().any(|c| c.is_alphanumeric() || "$#%&@".contains(c)) {
                // A word spelled out, G-R-E-Y or U.S.A., is sung a letter at a time.
                match spelled_out(token) {
                    Some(letters) => {
                        let group = spelled.iter().copied().max().unwrap_or(0).saturating_add(1);
                        for (k, letter) in letters.into_iter().enumerate() {
                            words.push(letter);
                            ties.push(Tie::Free);
                            aside.push(inside);
                            spelled.push(group);
                            heard.push(if k == 0 { at } else { None });
                        }
                    }
                    // Without spaces it is several words, of which the first was heard.
                    None => {
                        for (k, (word, tie)) in tongue.split(token).into_iter().enumerate() {
                            words.push(word.to_string());
                            ties.push(tie);
                            aside.push(inside);
                            spelled.push(0);
                            heard.push(at.filter(|_| k == 0));
                        }
                    }
                }
            }
        }
        if words.is_empty() {
            continue;
        }
        letter_runs(&words, &mut spelled);
        trailing_calls(&words, &mut aside, tongue);
        let adlib = aside.iter().all(|&a| a) && !says_something(&words, tongue) || words.iter().all(|w| tongue.call(w));
        let syllables = words.iter().map(|w| length(w)).sum();
        lines.push(Line {
            start,
            next,
            text: line.text.trim().to_string(),
            key: normalize(&line.text),
            keys: words.iter().map(|w| tongue.key(w).to_string()).collect(),
            small: words.iter().map(|w| tongue.small(w)).collect(),
            words,
            ties,
            aside,
            spelled,
            adlib,
            syllables,
            sung: 0.0,
            span: 0.0,
            heard,
            heavy: false,
        });
    }
    lines
}

/// `token` in parts where brackets open and close in it, as they do in scripts without spaces,
/// which have wide ones of their own.
fn bracketed(token: &str) -> Vec<Cow<'_, str>> {
    let wide = |c: char| matches!(c, '（' | '）');
    if !token.contains(|c| wide(c) || matches!(c, '(' | ')')) || !token.contains(|c| wide(c) || tongue::unspaced(c)) {
        return vec![Cow::Borrowed(token)];
    }
    let mut out = vec![String::new()];
    for c in token.chars() {
        let last = out.len() - 1;
        match c {
            '(' | '（' => {
                if !out[last].is_empty() {
                    out.push(String::new());
                }
                let last = out.len() - 1;
                out[last].push('(');
            }
            ')' | '）' => {
                out[last].push(')');
                out.push(String::new());
            }
            _ => out[last].push(c),
        }
    }
    out.into_iter().filter(|p| !p.is_empty()).map(Cow::Owned).collect()
}

/// How many syllables a word takes to sing, more when it is written drawn out.
fn length(word: &str) -> f32 {
    syllables(word) + if lexicon::drawn_out(word) { 2.0 } else { 0.0 }
}

/// Whether words in brackets are a line of their own rather than "yeah" or the end of the
/// line once more.
fn says_something(words: &[String], tongue: Tongue) -> bool {
    words.len() >= 5 && words.iter().filter(|w| !tongue.call(w)).count() >= 4
}

/// A backing vocal that answers at length has a line to itself, from when it is sung: set
/// round the words it answers there would be no room for it.
fn part_answers(lines: Vec<Line>, music: &Music, tongue: Tongue) -> Vec<Line> {
    /// The least time an answer is worth a line for, and the words left beside one.
    const ANSWER: f32 = 1.1;
    const REST: f32 = 0.6;
    let mut out = Vec::with_capacity(lines.len());
    for mut line in lines {
        let n = line.words.len();
        let mut starts = vec![0];
        let mut answers = Vec::new();
        let mut k = 0;
        while k < n {
            let stop = (k..n).find(|&i| line.aside[i] != line.aside[k]).unwrap_or(n);
            if line.aside[k] && says_something(&line.words[k..stop], tongue) && stop - k < n {
                // A single word before or after it is not worth a line, and goes with it.
                if k - starts[starts.len() - 1] >= 2 {
                    starts.push(k);
                }
                answers.extend(starts.last());
                if n - stop >= 2 {
                    starts.push(stop);
                }
            }
            k = stop;
        }
        if starts.len() < 2 {
            if !answers.is_empty() {
                line.aside.fill(true);
            }
            out.push(line);
            continue;
        }
        time_lines(std::slice::from_mut(&mut line), music);
        let times = time_words(&line, music);
        let begins = |i: usize| if i == 0 { line.start } else { times[i].0 };
        let parts: Vec<(usize, usize, f32, f32)> = (0..starts.len())
            .map(|p| match starts.get(p + 1) {
                Some(&to) => (starts[p], to, begins(starts[p]), begins(to)),
                None => (starts[p], n, begins(starts[p]), line.next),
            })
            .collect();
        if parts.iter().any(|&(a, _, from, to)| to - from < if answers.contains(&a) { ANSWER } else { REST }) {
            out.push(line);
            continue;
        }
        out.extend(parts.into_iter().map(|(a, b, from, to)| line.part(a..b, from, to, answers.contains(&a))));
    }
    out
}

/// The letters of a word spelled out with dashes or dots: G-R-E-Y, U.S.A.
fn spelled_out(token: &str) -> Option<Vec<String>> {
    let core = token.trim_matches(|c: char| !c.is_alphanumeric());
    if !core.contains(['-', '.']) {
        return None;
    }
    let parts: Vec<&str> = core.split(['-', '.']).collect();
    let letters = parts.len() >= 2
        && parts
            .iter()
            .all(|p| p.chars().count() == 1 && p.chars().all(char::is_alphanumeric));
    letters.then(|| parts.iter().map(|p| p.to_uppercase()).collect())
}

/// Single capitals in a row spell a word too: G R E Y.
fn letter_runs(words: &[String], spelled: &mut [u8]) {
    let letter = |w: &str| {
        let core = w.trim_matches(|c: char| !c.is_alphanumeric());
        core.chars().count() == 1 && core.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    let mut i = 0;
    while i < words.len() {
        let mut j = i;
        while j < words.len() && spelled[j] == 0 && letter(&words[j]) {
            j += 1;
        }
        if j - i >= 3 {
            let group = spelled.iter().copied().max().unwrap_or(0).saturating_add(1);
            spelled[i..j].fill(group);
        }
        i = j.max(i + 1);
    }
}

/// Calls thrown in around a line, set off by a comma, are ad-libs: "..., yeah" at its end,
/// "Uh, ..." at its start. Only when the line still has words of its own.
fn trailing_calls(words: &[String], aside: &mut [bool], tongue: Tongue) {
    let n = words.len();
    let tail = words.iter().rev().take_while(|w| tongue.call(w)).count();
    if tail > 0 && n - tail >= 2 && words[n - tail - 1].ends_with(',') {
        aside[n - tail..].fill(true);
    }
    let head = words.iter().take_while(|w| tongue.call(w)).count();
    if head > 0 && n - head >= 2 && words[head - 1].ends_with(',') {
        aside[..head].fill(true);
    }
}

/// Splits off a shot line's ad-libs: asides at its end, or at its start, while words are left
/// to sing. Asides in the middle stay where they are sung.
fn split_adlibs(mut words: Vec<Word>) -> (Vec<Word>, Vec<Word>) {
    let tail = words.iter().rev().take_while(|w| w.aside).count();
    let mut adlibs = Vec::new();
    if tail > 0 && words.len() - tail >= 2 {
        adlibs = words.split_off(words.len() - tail);
    }
    let head = words.iter().take_while(|w| w.aside).count();
    if head > 0 && words.len() - head >= 2 {
        let rest = words.split_off(head);
        let mut lead = std::mem::replace(&mut words, rest);
        lead.append(&mut adlibs);
        adlibs = lead;
    }
    (words, adlibs)
}

/// Lines that are all ad-libs ride over the shot up when they are sung rather than taking
/// the screen from the line they answer.
fn attach_adlibs(film: &mut Film, calls: &[Line]) {
    for line in calls {
        if film.shots.is_empty() {
            return;
        }
        let i = super::show::current_shot(&film.shots, line.start);
        let shot = &mut film.shots[i];
        let weights: Vec<f32> = line.words.iter().map(|w| syllables(w) + 0.45).collect();
        let total: f32 = weights.iter().sum::<f32>().max(0.001);
        let span = (line.next - line.start).clamp(0.3, (line.syllables * 0.24).max(0.5));
        let mut at = line.start;
        for (k, w) in line.words.iter().enumerate() {
            let hold = span * weights[k] / total;
            shot.adlibs.push(Word {
                text: w.clone(),
                at: at.clamp(shot.start, shot.end),
                hold: hold.max(0.05),
                emphasis: false,
                fx: Fx::None,
                tint: lexicon::tint(&line.keys[k]),
                aside: true,
                rhyme: 0,
                icon: false,
                spelled: line.spelled[k],
                small: line.small[k],
                tie: line.ties[k],
            });
            at += hold;
        }
    }
}

/// How long each line takes to sing and how long it stays up. Singers mostly sing until the
/// next line, less a breath; a gap longer than the slowest singing means an instrumental follows.
fn time_lines(lines: &mut [Line], music: &Music) {
    // A syllable takes about an eighth note.
    let syllable = if music.tempo > 0.0 {
        (music.beat_len() * 0.5).clamp(0.12, 0.32)
    } else {
        0.21
    };
    for line in lines.iter_mut() {
        let gap = (line.next - line.start).max(0.3);
        let slowest = line.syllables * 0.55 + 0.8;
        let (sung, span) = if gap <= slowest {
            (gap * 0.88, gap)
        } else {
            let sung = (line.syllables * syllable * 1.3).clamp(0.3, slowest);
            (sung, gap.min(sung * 1.6 + 2.4))
        };
        line.sung = sung.min(span);
        line.span = span;
    }
}

/// Each word's moment and hold, spread over the line by syllables and pulled onto the beat.
fn time_words(line: &Line, music: &Music) -> Vec<(f32, f32)> {
    let weights: Vec<f32> = line.words.iter().map(|w| length(w) + 0.45).collect();
    let total: f32 = weights.iter().sum::<f32>().max(0.001);
    let mut at = line.start;
    let mut times = Vec::with_capacity(line.words.len());
    for w in &weights {
        times.push(at);
        at += line.sung * w / total;
    }
    let known = line.heard.iter().filter(|t| t.is_some()).count();
    if known > 0 && line.heard.len() == times.len() {
        // Words heard sung keep their moment; the others share out the time between them.
        place_between_heard(&mut times, &line.heard, &weights, line.start, line.start + line.sung);
    } else {
        // On the recording's own grid, sung words land on eighths or sixteenths.
        music.snap_words(&mut times, line.pace() > 4.5, 0.0);
    }
    let end = line.end();
    pace_letters(line, &mut times, music, end);
    (0..times.len())
        .map(|i| {
            let next = times.get(i + 1).copied().unwrap_or(end);
            let hold = (next - times[i]).clamp(0.05, 4.0);
            (times[i], hold)
        })
        .collect()
}

/// A word spelled out is chanted to the beat: its letters not heard one by one go on an even
/// step from its first letter, a beat or a half or a quarter apart, the longest that fits
/// before the next word, rather than smeared over whatever gap follows.
fn pace_letters(line: &Line, times: &mut [f32], music: &Music, end: f32) {
    let n = times.len().min(line.spelled.len());
    let mut i = 0;
    while i < n {
        let group = line.spelled[i];
        if group == 0 {
            i += 1;
            continue;
        }
        let stop = (i..n).find(|&k| line.spelled[k] != group).unwrap_or(n);
        let count = stop - i;
        let heard_after = (i + 1..stop).any(|k| line.heard.get(k).copied().flatten().is_some());
        if count >= 2 && !heard_after {
            let start = times[i];
            let limit = times.get(stop).copied().unwrap_or(end).max(start + 0.1);
            let room = (limit - start) / count as f32;
            let beat = music.beat_len();
            let heard = !music.beats.is_empty();
            let step = if heard {
                [beat, beat * 0.5, beat * 0.25]
                    .into_iter()
                    .find(|&s| s <= room && s >= 0.09)
                    .unwrap_or(room)
            } else {
                room.min(0.42)
            };
            for (j, t) in times[i..stop].iter_mut().enumerate() {
                *t = start + step * j as f32;
            }
        }
        i = stop;
    }
}

/// Fills `times` from the words heard sung, spreading those not heard by `weights` between
/// the nearest heard ones, or the line's `start` and `end` at its ends.
fn place_between_heard(times: &mut [f32], heard: &[Option<f32>], weights: &[f32], start: f32, end: f32) {
    let n = times.len().min(heard.len()).min(weights.len());
    let mut k = 0;
    while k < n {
        if let Some(at) = heard[k] {
            times[k] = at;
            k += 1;
            continue;
        }
        // A run of words not heard, up to the next heard word or the end of the line.
        let stop = (k..n).find(|&i| heard[i].is_some()).unwrap_or(n);
        let count = (stop - k) as f32;
        let next = heard.get(stop).copied().flatten();
        // The heard word before the run is still being sung, so it shares the room.
        let (from, before) = match k {
            0 => (start.min(next.unwrap_or(end) - 0.15 * count), 0.0),
            _ => (times[k - 1], weights[k - 1]),
        };
        let to = match next {
            Some(at) => at,
            None => end.max(from + 0.2 * (count + 1.0)),
        };
        let share = before + weights[k..stop].iter().sum::<f32>();
        let mut done = before;
        for i in k..stop {
            times[i] = from + (to - from) * done / share.max(0.001);
            done += weights[i];
        }
        k = stop;
    }
    for i in 1..n {
        times[i] = times[i].max(times[i - 1] + 0.03);
    }
}

fn meaning(line: &Line) -> Meaning {
    let mut ideas: Vec<Option<(Idea, Option<char>)>> =
        line.keys.iter().map(|w| lexicon::idea(w)).collect();
    // Only a word that is the thing itself brings a pictogram.
    let mut pictures: Vec<Option<char>> = line.keys.iter().map(|w| lexicon::icon_for(w)).collect();
    for (i, idea, icon) in lexicon::phrase_ideas(&line.keys) {
        ideas[i] = Some((idea, icon));
        pictures[i] = icon.or_else(|| {
            lexicon::pictorial(idea)
                .then(|| lexicon::treatment(idea).icons.first().copied())
                .flatten()
        });
        if i + 1 < ideas.len() {
            ideas[i + 1] = None;
            pictures[i + 1] = None;
        }
    }
    // "Low key" is no key, and "oh my god" no cross.
    for i in 0..line.words.len() {
        if lexicon::idiom_at(&line.keys, i) {
            ideas[i] = None;
            pictures[i] = None;
        }
    }
    let mut scores: HashMap<Idea, f32> = HashMap::new();
    let mut icon = None;
    let mut icon_at = None;
    let mut best_icon_score = 0.0;
    for (k, entry) in ideas.iter().enumerate() {
        let Some((idea, _)) = entry else { continue };
        let t = lexicon::treatment(*idea);
        // Later words land harder; the last word of a line most.
        let place = 0.8 + 0.4 * (k as f32 + 1.0) / line.words.len() as f32;
        let score = t.weight * place;
        *scores.entry(*idea).or_default() += score;
        let pic = pictures[k];
        if pic.is_some() && score > best_icon_score {
            best_icon_score = score;
            icon = pic;
            icon_at = Some(k);
        }
    }
    let main = scores
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| format!("{:?}", a.0).cmp(&format!("{:?}", b.0))));
    let letters: Vec<char> = line.text.chars().filter(|c| c.is_alphabetic()).collect();
    let shout = line.text.contains('!')
        || (letters.len() > 3 && letters.iter().all(|c| c.is_uppercase()));
    Meaning {
        ideas,
        main,
        icon: if best_icon_score >= 0.55 { icon } else { None },
        icon_at: if best_icon_score >= 0.55 { icon_at } else { None },
        shout,
    }
}

/// Marks the lines that hit hardest: a word of pain, loss or death that the line turns on,
/// more so said in the first person, landing late in the line, or closing a passage. A few
/// a song and well apart, so they stay a shock; a line that comes back hits again.
fn mark_heavy(lines: &mut [Line], sections: &[Section], tongue: Tongue) {
    let n = lines.len();
    if n == 0 {
        return;
    }
    let ends: Vec<usize> = sections
        .iter()
        .filter(|s| s.lines.end > s.lines.start)
        .map(|s| s.lines.end - 1)
        .collect();
    let mut scored: Vec<(f32, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.adlib || line.words.len() < 2 || line.spelled.iter().any(|&s| s > 0) {
            continue;
        }
        let sung: Vec<usize> = (0..line.words.len()).filter(|&k| !line.aside[k]).collect();
        let weights: Vec<f32> = sung.iter().map(|&k| lexicon::gravity(&line.keys[k])).collect();
        let strongest = weights.iter().copied().fold(0.0, f32::max);
        let phrase = lexicon::grave_phrase(&line.keys);
        if strongest < 1.0 && phrase == 0.0 {
            continue;
        }
        let mut score = weights.iter().sum::<f32>().min(2.5) + phrase;
        if sung.iter().any(|&k| tongue.me(&line.words[k])) {
            score += 0.4;
        }
        if let Some(at) = weights.iter().rposition(|&g| g >= 1.0) {
            if at + 3 >= weights.len() {
                score += 0.3;
            }
        }
        if ends.contains(&i) || line.next - line.end() > 0.8 {
            score += 0.35;
        }
        match sung.len() {
            3..=10 => score += 0.25,
            15.. => score -= 0.5,
            _ => {}
        }
        if score >= 1.6 {
            scored.push((score, i));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let most = (n / 8).clamp(1, 6);
    let mut keys: Vec<String> = Vec::new();
    let mut marked: Vec<f32> = Vec::new();
    for (_, i) in scored {
        if keys.len() >= most {
            break;
        }
        let t = lines[i].start;
        if keys.contains(&lines[i].key) || marked.iter().any(|&m| (m - t).abs() < 14.0) {
            continue;
        }
        keys.push(lines[i].key.clone());
        marked.push(t);
    }
    // Every time a chosen line is sung, unless it comes round again straight away.
    let mut last: HashMap<String, f32> = HashMap::new();
    for line in lines.iter_mut() {
        if line.key.is_empty() || !keys.contains(&line.key) {
            continue;
        }
        if last.get(&line.key).is_some_and(|&t| line.start - t < 10.0) {
            continue;
        }
        line.heavy = true;
        last.insert(line.key.clone(), line.start);
    }
}

/// What the song's words are about, as far as its colours go.
fn mood_of(lines: &[Line], meanings: &[Meaning]) -> Mood {
    if lines.is_empty() {
        return Mood::Neutral;
    }
    let (mut grim, mut bleak, mut hype, mut lust) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (line, m) in lines.iter().zip(meanings) {
        let (mut g, mut b, mut h, mut x) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for (word, idea) in line.keys.iter().zip(&m.ideas) {
            match idea.map(|(i, _)| i) {
                Some(
                    Idea::Death
                    | Idea::Blood
                    | Idea::Weapon
                    | Idea::Devil
                    | Idea::Anger
                    | Idea::Explode
                    | Idea::Drugs
                    | Idea::Chains,
                ) => g += 1.0,
                Some(Idea::Sad | Idea::Tears | Idea::Heartbreak | Idea::Ghost | Idea::Ice | Idea::Rain | Idea::Dark) => {
                    b += 1.0
                }
                Some(
                    Idea::Money
                    | Idea::Diamond
                    | Idea::Win
                    | Idea::Royal
                    | Idea::Party
                    | Idea::Dance
                    | Idea::Drink
                    | Idea::Car
                    | Idea::Speed
                    | Idea::Happy
                    | Idea::Sun,
                ) => h += 1.0,
                Some(Idea::Kiss) => x += 1.0,
                _ => {}
            }
            let weight = lexicon::gravity(word);
            if weight >= 1.0 {
                b += 0.6;
                g += 0.3;
            } else if weight > 0.0 {
                b += 0.25;
            }
            if lexicon::sensual(word) {
                x += 1.0;
            }
        }
        grim += g.min(2.0);
        bleak += b.min(2.0);
        hype += h.min(2.0);
        lust += x.min(2.0);
    }
    let n = lines.len() as f32;
    let (grim, bleak, hype, lust) = (grim / n, bleak / n, hype / n, lust / n);
    let dark = grim + bleak;
    if dark >= 0.35 && dark >= hype * 1.4 && dark >= lust * 1.3 {
        if grim >= bleak * 0.8 {
            Mood::Grim
        } else {
            Mood::Bleak
        }
    } else if lust >= 0.3 && lust >= hype {
        Mood::Sensual
    } else if hype >= 0.3 {
        Mood::Hype
    } else {
        Mood::Neutral
    }
}

/// How much colour a song wants, 0..1: bright pop, dance and anime songs, loud and major
/// and quick, want flat loud stages in several colours; dark songs want almost none.
fn vividness(
    genres: &[String],
    genre: Option<Genre>,
    feel: &Feel,
    meanings: &[Meaning],
    cover: Option<(f32, f32)>,
    mood: Mood,
) -> f32 {
    const BRIGHT: &[&str] = &[
        "pop", "vocaloid", "utaite", "utau", "anime", "denpa", "kawaii", "bubblegum", "dance",
        "edm", "disco", "funk", "city pop", "house", "electro", "eurobeat", "j-core",
        "happy hardcore", "nightcore", "synth", "latin", "reggaeton", "afrobeat", "party",
        "future bass", "j-rock", "idol", "hyper", "k-pop", "j-pop", "breakcore", "drum and bass",
    ];
    const SOMBRE: &[&str] = &[
        "metal", "goth", "dark", "horrorcore", "phonk", "doom", "emo", "sad", "drill",
        "witch house", "deathcore", "industrial", "post-punk", "shoegaze", "slowcore", "grunge",
    ];
    let mut v = 0.35;
    let mut from_genres = 0.0f32;
    for g in genres {
        let g = g.to_lowercase();
        if BRIGHT.iter().any(|b| g.contains(b)) {
            from_genres += 0.18;
        }
        if SOMBRE.iter().any(|d| g.contains(d)) {
            from_genres -= 0.2;
        }
    }
    v += genre.map_or(from_genres.clamp(-0.4, 0.4), |g| g.tint().vivid);
    if feel.heard {
        v += (feel.energy - 0.5) * 0.6 + (feel.bright - 0.5) * 0.5;
        v += if feel.minor { -0.05 } else { 0.08 };
        if feel.tempo > 118.0 {
            v += 0.08;
        }
    }
    let glad = meanings
        .iter()
        .filter(|m| {
            matches!(
                m.main,
                Some((Idea::Happy | Idea::Party | Idea::Dance | Idea::Sun | Idea::Love | Idea::Money | Idea::Win, _))
            )
        })
        .count() as f32
        / meanings.len().max(1) as f32;
    v += glad * 0.5;
    if let Some((sat, luma)) = cover {
        v += (sat - 0.3) * 0.5 + (luma - 0.45) * 0.2;
    }
    v += match mood {
        Mood::Grim => -0.45,
        Mood::Bleak => -0.35,
        Mood::Hype => 0.15,
        Mood::Sensual => 0.05,
        Mood::Neutral => 0.0,
    };
    v.clamp(0.0, 1.0)
}

/// Cuts the song into sections at long pauses, where choruses begin and end, and where the
/// recording itself changes.
fn find_sections(
    lines: &[Line],
    hook: &[bool],
    heard: &[HeardSection],
    intro_end: Option<f32>,
    duration: f32,
) -> Vec<Section> {
    let mut sections = Vec::new();
    if lines.is_empty() {
        return sections;
    }
    let mut cuts = vec![0usize];
    for i in 1..lines.len() {
        let prev = &lines[i - 1];
        let pause = lines[i].start - prev.end() > 3.0;
        let turn = hook[i] != hook[i - 1];
        let heard_cut = heard.iter().any(|s| {
            s.start > prev.start + 0.5 && s.start <= lines[i].start + 0.3 && s.start > 1.0
        });
        if pause || turn || heard_cut {
            cuts.push(i);
        }
    }
    // Lines before the beat comes in are the intro, a section of their own.
    let in_intro = |k: usize| intro_end.is_some_and(|e| lines[k].start < e - 0.3);
    let intro = (0..lines.len()).take_while(|&k| in_intro(k)).count();
    if intro > 0 && intro < lines.len() && !cuts.contains(&intro) {
        cuts.push(intro);
        cuts.sort_unstable();
    }
    cuts.push(lines.len());
    let mut ranges: Vec<std::ops::Range<usize>> =
        cuts.windows(2).map(|w| w[0]..w[1]).filter(|r| !r.is_empty()).collect();

    // Fold one-line scraps into a neighbour unless a pause sets them apart.
    let mut i = 0;
    while i < ranges.len() {
        if ranges.len() > 1 && ranges[i].len() < 2 {
            let r = ranges[i].clone();
            // The intro stays apart, however short.
            if intro > 0 && (r.end == intro || r.start == intro) {
                i += 1;
                continue;
            }
            let pause_before = r.start > 0 && lines[r.start].start - lines[r.start - 1].end() > 3.0;
            let pause_after =
                r.end < lines.len() && lines[r.end].start - lines[r.end - 1].end() > 3.0;
            if i > 0 && !pause_before {
                ranges[i - 1].end = r.end;
                ranges.remove(i);
                continue;
            } else if i + 1 < ranges.len() && !pause_after {
                ranges[i + 1].start = r.start;
                ranges.remove(i);
                continue;
            }
        }
        i += 1;
    }
    // Long verses split in two so the world changes now and then.
    let mut split = Vec::new();
    for r in ranges {
        if r.len() > 14 {
            let mid = r.start + r.len() / 2;
            split.push(r.start..mid);
            split.push(mid..r.end);
        } else {
            split.push(r);
        }
    }

    // Choruses: sections made mostly of repeated lines; the same words make the same group.
    let mut groups: Vec<String> = Vec::new();
    for r in split {
        let repeated = r.clone().filter(|&k| hook[k]).count();
        let chorus = repeated * 2 > r.len();
        let group = if chorus {
            let signature = lines[r.start].key.clone();
            Some(match groups.iter().position(|g| *g == signature) {
                Some(g) => g,
                None => {
                    groups.push(signature);
                    groups.len() - 1
                }
            })
        } else {
            None
        };
        let role = if r.end <= intro {
            Role::Intro
        } else if chorus {
            Role::Chorus
        } else {
            Role::Verse
        };
        sections.push(Section {
            start: lines[r.start].start,
            end: lines[r.end - 1].end(),
            lines: r,
            role,
            group,
            energy: 0.5,
        });
    }
    // A short unrepeated stretch after the second chorus is the bridge.
    let mut choruses = 0;
    for s in sections.iter_mut() {
        if s.role == Role::Chorus {
            choruses += 1;
        } else if choruses >= 2 && s.lines.len() <= 6 {
            s.role = Role::Bridge;
        }
    }
    // Sections run up to the next one.
    for k in 0..sections.len() {
        let next = sections.get(k + 1).map_or(duration, |n| n.start);
        sections[k].end = sections[k].end.min(next).max(sections[k].start + 0.5);
    }
    sections
}

/// How hard each section hits: from the recording when heard, else from the words.
fn rate_sections(sections: &mut [Section], lines: &[Line], heard: &[HeardSection], music: &Music) {
    for s in sections.iter_mut() {
        let pace: f32 = lines[s.lines.clone()].iter().map(|l| l.pace()).sum::<f32>()
            / s.lines.len().max(1) as f32;
        let mut energy = match s.role {
            Role::Chorus => 0.75,
            Role::Bridge => 0.42,
            Role::Intro => 0.32,
            _ => 0.52,
        } + ((pace - 3.0) / 6.0).clamp(-0.1, 0.15);
        if music.source == Source::Audio && !music.energy.is_empty() {
            let steps = 12;
            let mut sum = 0.0;
            for k in 0..steps {
                let t = s.start + (s.end - s.start) * (k as f32 + 0.5) / steps as f32;
                sum += music.energy_at(t);
            }
            energy = energy * 0.35 + (sum / steps as f32) * 0.65;
        } else if !heard.is_empty() {
            let louder = heard
                .iter()
                .filter(|h| h.start < s.end && h.end > s.start)
                .map(|h| h.loudness)
                .fold(f32::MIN, f32::max);
            if louder > f32::MIN {
                energy += (louder / 12.0).clamp(-0.2, 0.2);
            }
        }
        s.energy = energy.clamp(0.05, 1.0);
    }
}

/// Loudness from the words when the recording was not heard: fast and repeated lines are loud,
/// pauses quiet.
fn energy_from_words(lines: &[Line], sections: &[Section], duration: f32) -> Vec<u8> {
    let n = (duration / music::ENERGY_STEP).ceil() as usize + 1;
    let mut raw = vec![0.22f32; n];
    for s in sections {
        for line in &lines[s.lines.clone()] {
            let level = (s.energy * 0.8 + (line.pace() / 9.0).min(0.3)).clamp(0.1, 1.0);
            let a = (line.start / music::ENERGY_STEP) as usize;
            let b = ((line.end() / music::ENERGY_STEP) as usize).min(n);
            for v in raw.iter_mut().take(b).skip(a) {
                *v = level;
            }
        }
    }
    let radius = 8usize;
    (0..n)
        .map(|i| {
            let a = i.saturating_sub(radius);
            let b = (i + radius + 1).min(n);
            let v = raw[a..b].iter().sum::<f32>() / (b - a) as f32;
            (v.clamp(0.0, 1.0) * 255.0) as u8
        })
        .collect()
}

/// Average saturation and brightness of the cover.
fn cover_stats(cover: &Cover) -> (f32, f32) {
    let image = &cover.soft;
    let mut sat: f32 = 0.0;
    let mut n: f32 = 0.0;
    for p in image.pixels() {
        let (_, s, v) = hsv([
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        ]);
        // Near-black pixels have no real colour.
        sat += s * v.min(0.4) / 0.4;
        n += 1.0;
    }
    ((sat / n.max(1.0)).clamp(0.0, 1.0), cover.luma)
}

const GENRES: &[(&str, &[(Look, f32)])] = &[
    ("phonk", &[(Look::Gothic, 2.0), (Look::Street, 1.0)]),
    ("dark trap", &[(Look::Gothic, 2.4), (Look::Street, 0.6)]),
    ("horrorcore", &[(Look::Gothic, 2.5)]),
    ("memphis", &[(Look::Gothic, 1.6), (Look::Street, 0.8)]),
    ("underground hip hop", &[(Look::Gothic, 0.8), (Look::Zine, 0.6)]),
    ("metal", &[(Look::Gothic, 2.0), (Look::Street, 0.6)]),
    ("metalcore", &[(Look::Gothic, 1.4), (Look::Street, 1.0)]),
    ("deathcore", &[(Look::Gothic, 2.0)]),
    ("goth", &[(Look::Gothic, 2.0)]),
    ("darkwave", &[(Look::Gothic, 1.4), (Look::Neon, 1.0)]),
    ("witch house", &[(Look::Gothic, 1.8)]),
    ("emo rap", &[(Look::Gothic, 1.2), (Look::Film, 0.6), (Look::Street, 0.6)]),
    ("emo", &[(Look::Zine, 1.2), (Look::Gothic, 0.6)]),
    ("cloud rap", &[(Look::Dream, 1.0), (Look::Neon, 0.8)]),
    ("drill", &[(Look::Street, 2.0)]),
    ("rage", &[(Look::Street, 1.6), (Look::Chrome, 0.8)]),
    ("trap", &[(Look::Street, 1.4), (Look::Poster, 0.6)]),
    ("hip hop", &[(Look::Street, 1.0), (Look::Poster, 1.0)]),
    ("rap", &[(Look::Street, 1.0), (Look::Poster, 0.8)]),
    ("grime", &[(Look::Street, 1.4), (Look::Zine, 0.5)]),
    ("hyperpop", &[(Look::Chrome, 2.2)]),
    ("digicore", &[(Look::Chrome, 1.8)]),
    ("glitchcore", &[(Look::Chrome, 1.6), (Look::Street, 0.6)]),
    ("bubblegum", &[(Look::Chrome, 1.4), (Look::Retro, 0.6)]),
    ("k-pop", &[(Look::Chrome, 1.2), (Look::Poster, 1.0)]),
    ("j-pop", &[(Look::Chrome, 1.0), (Look::Poster, 0.8)]),
    ("synthwave", &[(Look::Neon, 2.2), (Look::Retro, 0.6)]),
    ("retrowave", &[(Look::Neon, 2.0)]),
    ("vaporwave", &[(Look::Neon, 1.2), (Look::Chrome, 1.0)]),
    ("r&b", &[(Look::Neon, 1.2), (Look::Dream, 0.8)]),
    ("soul", &[(Look::Retro, 1.4), (Look::Editorial, 0.6)]),
    ("funk", &[(Look::Retro, 2.0)]),
    ("disco", &[(Look::Retro, 2.0), (Look::Chrome, 0.5)]),
    ("motown", &[(Look::Retro, 1.8)]),
    ("boogie", &[(Look::Retro, 1.4)]),
    ("city pop", &[(Look::Retro, 1.4), (Look::Neon, 0.8)]),
    ("punk", &[(Look::Zine, 2.2)]),
    ("pop punk", &[(Look::Zine, 1.8), (Look::Poster, 0.6)]),
    ("garage", &[(Look::Zine, 1.2)]),
    ("grunge", &[(Look::Zine, 1.8), (Look::Film, 0.6)]),
    ("indie", &[(Look::Zine, 0.8), (Look::Film, 0.8), (Look::Cover, 0.6)]),
    ("alternative", &[(Look::Zine, 0.8), (Look::Film, 0.6)]),
    ("shoegaze", &[(Look::Dream, 2.0)]),
    ("dream pop", &[(Look::Dream, 2.2)]),
    ("ambient", &[(Look::Dream, 1.8), (Look::Swiss, 0.6)]),
    ("bedroom pop", &[(Look::Dream, 1.2), (Look::Film, 0.8)]),
    ("chillwave", &[(Look::Dream, 1.2), (Look::Neon, 0.8)]),
    ("lo-fi", &[(Look::Film, 1.6), (Look::Dream, 0.6)]),
    ("lofi", &[(Look::Film, 1.6), (Look::Dream, 0.6)]),
    ("folk", &[(Look::Film, 1.8), (Look::Editorial, 0.6)]),
    ("acoustic", &[(Look::Film, 1.4)]),
    ("singer-songwriter", &[(Look::Film, 1.4), (Look::Editorial, 0.8)]),
    ("country", &[(Look::Film, 1.4), (Look::Retro, 0.8)]),
    ("americana", &[(Look::Film, 1.6)]),
    ("bluegrass", &[(Look::Film, 1.4)]),
    ("jazz", &[(Look::Editorial, 1.8), (Look::Retro, 0.6)]),
    ("classical", &[(Look::Editorial, 2.2)]),
    ("opera", &[(Look::Editorial, 2.0)]),
    ("soundtrack", &[(Look::Editorial, 1.2), (Look::Film, 1.0)]),
    ("orchestral", &[(Look::Editorial, 1.6)]),
    ("piano", &[(Look::Editorial, 1.0), (Look::Film, 0.6)]),
    ("techno", &[(Look::Swiss, 2.0)]),
    ("house", &[(Look::Swiss, 1.2), (Look::Retro, 0.6)]),
    ("minimal", &[(Look::Swiss, 1.6)]),
    ("idm", &[(Look::Swiss, 1.8)]),
    ("electronic", &[(Look::Swiss, 1.0), (Look::Chrome, 0.6)]),
    ("electronica", &[(Look::Swiss, 1.0), (Look::Dream, 0.6)]),
    ("edm", &[(Look::Chrome, 1.0), (Look::Poster, 0.8)]),
    ("trance", &[(Look::Neon, 1.0), (Look::Chrome, 0.8)]),
    ("drum and bass", &[(Look::Street, 1.0), (Look::Swiss, 0.8)]),
    ("dubstep", &[(Look::Street, 1.4), (Look::Chrome, 0.6)]),
    ("dance pop", &[(Look::Poster, 1.2), (Look::Chrome, 0.8)]),
    ("electropop", &[(Look::Chrome, 1.0), (Look::Poster, 0.8)]),
    ("pop", &[(Look::Poster, 0.8), (Look::Cover, 0.8)]),
    ("rock", &[(Look::Zine, 1.0), (Look::Poster, 0.6)]),
    ("hard rock", &[(Look::Zine, 1.0), (Look::Street, 0.6)]),
    ("classic rock", &[(Look::Retro, 1.0), (Look::Zine, 0.8)]),
    ("blues", &[(Look::Film, 1.0), (Look::Editorial, 0.6)]),
    ("reggae", &[(Look::Retro, 1.2)]),
    ("latin", &[(Look::Retro, 1.0), (Look::Poster, 0.8)]),
    ("reggaeton", &[(Look::Poster, 1.2), (Look::Street, 0.6)]),
    ("afrobeats", &[(Look::Retro, 1.0), (Look::Poster, 1.0)]),
    ("gospel", &[(Look::Editorial, 1.2), (Look::Gothic, 0.3)]),
];

fn genre_scores(genres: &[String]) -> HashMap<Look, f32> {
    let mut scores: HashMap<Look, f32> = HashMap::new();
    if genres.is_empty() {
        return scores;
    }
    for genre in genres {
        let g = format!(" {} ", genre.to_lowercase());
        // Every key the genre names counts, but a key inside a longer one that matched does
        // not: "emo rap" counts once, as emo rap; "indie folk" counts as indie and as folk.
        let found: Vec<(&str, &[(Look, f32)])> = GENRES
            .iter()
            .filter(|(key, _)| g.contains(&format!(" {key} ")) || g.contains(&format!(" {key}")) && key.len() > 4)
            .map(|(key, looks)| (*key, *looks))
            .collect();
        for (key, looks) in &found {
            if found.iter().any(|(other, _)| other.len() > key.len() && other.contains(key)) {
                continue;
            }
            for (look, w) in looks.iter() {
                *scores.entry(*look).or_default() += w;
            }
        }
    }
    let n = genres.len() as f32;
    for v in scores.values_mut() {
        *v /= n.sqrt();
    }
    scores
}

#[allow(clippy::too_many_arguments)]
fn choose_look(
    input: &FilmInput,
    genre: Option<Genre>,
    tongue: Tongue,
    lines: &[Line],
    meanings: &[Meaning],
    feel: &Feel,
    cover: Option<(f32, f32)>,
    rng: &mut Rng,
) -> Look {
    let mut score: HashMap<Look, f32> = Look::ALL.iter().map(|&l| (l, 0.3)).collect();
    let mut add = |look: Look, w: f32| *score.entry(look).or_default() += w;

    // The genre says most about how a song should look, when it is known.
    for (look, w) in genre_scores(input.genres) {
        add(look, w * 2.2);
    }

    // The words: every idea leans toward some looks.
    let mut leanings: HashMap<Look, f32> = HashMap::new();
    let mut total = 0.0;
    for m in meanings {
        for (idea, _) in m.ideas.iter().flatten() {
            let t = lexicon::treatment(*idea);
            for (look, w) in t.looks {
                *leanings.entry(*look).or_default() += w * t.weight;
            }
            total += t.weight;
        }
    }
    let title = format!("{} {}", input.title, input.album);
    for (word, _) in tongue.split(&title) {
        if let Some((idea, _)) = lexicon::idea(tongue.key(word)) {
            let t = lexicon::treatment(idea);
            for (look, w) in t.looks {
                *leanings.entry(*look).or_default() += w * 3.0;
            }
            total += 3.0;
        }
    }
    // A few words lean the look, but never outweigh the genre.
    if total > 0.0 {
        for (look, w) in leanings {
            add(look, (w / total.sqrt() * 0.9).min(0.8));
        }
    }

    // The sound.
    if feel.heard {
        let e = feel.energy;
        add(Look::Street, (e - 0.55).max(0.0) * 2.0 + feel.punch * 0.4);
        add(Look::Poster, (e - 0.45).max(0.0) * 1.2);
        add(Look::Chrome, (feel.bright - 0.55).max(0.0) * 1.5 + (feel.tempo - 135.0).max(0.0) / 60.0);
        add(Look::Retro, if !feel.minor && (100.0..130.0).contains(&feel.tempo) { 0.5 } else { 0.0 });
        add(Look::Dream, (0.45 - e).max(0.0) * 2.0);
        add(Look::Film, (0.5 - e).max(0.0) * 1.2);
        add(Look::Editorial, (0.35 - e).max(0.0) * 1.6);
        if feel.minor {
            add(Look::Gothic, 0.3 + (0.45 - feel.bright).max(0.0));
            add(Look::Neon, 0.3);
        }
    }
    // How fast it is sung: rap pages read best in a few looks.
    let fast = lines.iter().filter(|l| l.pace() > 4.6).count() as f32 / lines.len().max(1) as f32;
    add(Look::Street, fast * 0.8);
    add(Look::Poster, fast * 0.4);

    // The cover.
    match cover {
        Some((sat, luma)) => {
            add(Look::Cover, sat * 1.6);
            add(Look::Poster, sat * 0.6);
            add(Look::Retro, sat * 0.4 * luma);
            add(Look::Neon, (0.3 - luma).max(0.0) * 2.0);
            add(Look::Gothic, (0.25 - luma).max(0.0) * 1.5 + (0.15 - sat).max(0.0) * 1.5);
            add(Look::Swiss, (0.12 - sat).max(0.0) * 3.0);
            add(Look::Editorial, (0.12 - sat).max(0.0) * 2.0 + (luma - 0.6).max(0.0));
            add(Look::Zine, (luma - 0.6).max(0.0) * 1.5);
        }
        None => {
            score.insert(Look::Cover, 0.0);
        }
    }

    // Once the family is known the film takes one of its art directions; the words, the sound
    // and the cover only choose between them.
    if let Some(genre) = genre {
        let most = score.values().fold(0.1f32, |a, &b| a.max(b));
        let options: Vec<(Look, f32)> = genre
            .looks()
            .iter()
            .map(|&(look, w)| (look, w * w * (0.4 + 0.6 * score.get(&look).copied().unwrap_or(0.0) / most)))
            .collect();
        return rng.weighted(&options);
    }

    // A little chance, so a whole album does not look the same.
    let mut options: Vec<(Look, f32)> = score.into_iter().collect();
    options.sort_by(|a, b| b.1.total_cmp(&a.1).then((a.0 as u8).cmp(&(b.0 as u8))));
    let top = options[0].1;
    let close: Vec<(Look, f32)> = options
        .into_iter()
        .filter(|(_, s)| *s >= top * 0.88)
        .map(|(l, s)| (l, s * s))
        .collect();
    rng.weighted(&close)
}

pub fn hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let h = if d < 1e-5 {
        0.0
    } else if max == c[0] {
        60.0 * (((c[1] - c[2]) / d).rem_euclid(6.0))
    } else if max == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

fn hue_distance(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// Colours from the cover, bent to the look: a vivid one, a contrasting one, a highlight.
fn make_palette(cover: Option<&Cover>, look: Look, rng: &mut Rng) -> Palette {
    let mut candidates: Vec<([f32; 3], f32)> = Vec::new();
    let mut luma = 0.3;
    if let Some(cover) = cover {
        luma = cover.luma;
        let image = cover
            .mips
            .iter()
            .find(|m| m.width() <= 64)
            .unwrap_or(&cover.soft);
        let mut bins: HashMap<(u32, u32, u32), ([f32; 3], f32)> = HashMap::new();
        for p in image.pixels() {
            let c = [
                p[0] as f32 / 255.0,
                p[1] as f32 / 255.0,
                p[2] as f32 / 255.0,
            ];
            let (h, s, v) = hsv(c);
            let key = (
                (h / 20.0) as u32,
                (s * 3.0).min(2.0) as u32,
                (v * 3.0).min(2.0) as u32,
            );
            let entry = bins.entry(key).or_insert(([0.0; 3], 0.0));
            for (sum, value) in entry.0.iter_mut().zip(c) {
                *sum += value;
            }
            entry.1 += 1.0;
        }
        for (_, (sum, n)) in bins {
            candidates.push(([sum[0] / n, sum[1] / n, sum[2] / n], n));
        }
    }
    let vivid = |c: &[f32; 3], n: f32| {
        let (_, s, v) = hsv(*c);
        n.sqrt() * (0.15 + s * s) * (0.25 + v)
    };
    candidates.sort_by(|a, b| {
        vivid(&b.0, b.1)
            .total_cmp(&vivid(&a.0, a.1))
            .then(a.0[0].total_cmp(&b.0[0]))
    });

    // Each look has colours of its own for covers with none to give.
    let fallback: &[[f32; 3]] = match look {
        Look::Gothic => &[[0.78, 0.06, 0.09], [0.6, 0.05, 0.1]],
        Look::Neon => &[[1.0, 0.2, 0.6], [0.2, 0.9, 1.0]],
        Look::Dream => &[[0.95, 0.62, 0.78], [0.62, 0.7, 1.0]],
        Look::Swiss => &[[0.95, 0.24, 0.12], [0.1, 0.35, 0.95]],
        Look::Chrome => &[[0.55, 0.4, 1.0], [1.0, 0.35, 0.8]],
        Look::Retro => &[[0.98, 0.5, 0.15], [0.95, 0.75, 0.2]],
        Look::Film => &[[0.85, 0.55, 0.3], [0.5, 0.62, 0.55]],
        Look::Street => &[[0.92, 0.12, 0.12], [0.98, 0.84, 0.1]],
        _ => &[[0.94, 0.48, 0.63], [0.24, 0.33, 0.88], [0.88, 0.19, 0.17]],
    };
    let mut hot = candidates
        .iter()
        .map(|c| c.0)
        .find(|c| hsv(*c).1 > 0.28 && hsv(*c).2 > 0.25)
        .unwrap_or(fallback[rng.below(fallback.len())]);
    if look == Look::Gothic {
        // Gothic keeps to blood and bone whatever the cover says, unless it is red already.
        let (h, s, _) = hsv(hot);
        if hue_distance(h, 0.0) > 30.0 || s < 0.4 {
            hot = [0.8, 0.07, 0.1];
        }
    }
    let (hh, hs, hv) = hsv(hot);
    hot = from_hsv(hh, hs.clamp(0.62, 0.95), hv.max(0.78));
    let cool = candidates
        .iter()
        .map(|c| c.0)
        .find(|c| {
            let (h, s, v) = hsv(*c);
            s > 0.25 && v > 0.2 && hue_distance(h, hh) > 70.0
        })
        .map(|c| {
            let (h, s, v) = hsv(c);
            from_hsv(h, s.max(0.55), v.max(0.7))
        })
        .unwrap_or_else(|| from_hsv(hh + 165.0 + rng.range(-20.0, 20.0), 0.7, 0.85));
    let pop = match look {
        Look::Neon | Look::Chrome => from_hsv(hh + 150.0, 0.65, 1.0),
        Look::Gothic => [0.95, 0.93, 0.88],
        _ if hue_distance(hh, 52.0) > 40.0 => from_hsv(52.0 + rng.range(-8.0, 6.0), 0.78, 1.0),
        _ => from_hsv(hh + 180.0, 0.5, 1.0),
    };
    let deep = from_hsv(hh, (hs + 0.1).min(0.9), 0.3);
    let darkest = candidates
        .iter()
        .map(|c| c.0)
        .min_by(|a, b| hsv(*a).2.total_cmp(&hsv(*b).2))
        .unwrap_or([0.04, 0.04, 0.05]);
    let (dh, ds, _) = hsv(darkest);
    let (bg, ink, paper) = match look {
        Look::Zine => ([0.93, 0.9, 0.84], [0.07, 0.07, 0.08], [0.98, 0.96, 0.9]),
        Look::Editorial => ([0.95, 0.93, 0.89], [0.08, 0.08, 0.09], [0.99, 0.98, 0.96]),
        Look::Swiss => ([0.94, 0.94, 0.92], [0.06, 0.06, 0.07], [0.99, 0.99, 0.98]),
        Look::Gothic => ([0.03, 0.025, 0.03], [0.93, 0.91, 0.86], [0.93, 0.91, 0.86]),
        Look::Poster | Look::Street => {
            ([0.035, 0.035, 0.04], [0.97, 0.96, 0.94], [0.97, 0.96, 0.94])
        }
        Look::Dream => (
            from_hsv(dh, (ds * 0.5).min(0.35), 0.16),
            [0.98, 0.97, 0.98],
            [0.98, 0.95, 0.96],
        ),
        Look::Retro => (
            from_hsv(hh + 20.0, 0.45, 0.16),
            [0.99, 0.95, 0.86],
            [0.99, 0.93, 0.8],
        ),
        Look::Film => (
            from_hsv(dh, ds.min(0.3), 0.08),
            [0.96, 0.93, 0.86],
            [0.95, 0.92, 0.84],
        ),
        _ => (
            from_hsv(dh, ds.min(0.6), 0.08),
            [0.98, 0.97, 0.95],
            [0.97, 0.95, 0.88],
        ),
    };
    Palette {
        bg,
        ink,
        paper,
        hot,
        cool,
        pop,
        deep,
        luma,
    }
}

fn faces_for(look: Look, rng: &mut Rng) -> Faces {
    use Face::*;
    let pick = |rng: &mut Rng, options: &[Face]| options[rng.below(options.len())];
    match look {
        Look::Poster => Faces {
            display: pick(rng, &[Anton, ArchivoBlack, Anton]),
            label: ArchivoBlack,
            script: Pacifico,
            serif: Abril,
            mono: SpaceMono,
            shout: Bangers,
        },
        Look::Neon => Faces {
            display: BarlowCondensed,
            label: Anton,
            script: Sacramento,
            serif: DmSerifItalic,
            mono: SpaceMono,
            shout: Monoton,
        },
        Look::Zine => Faces {
            display: pick(rng, &[Anton, ArchivoBlack]),
            label: SpecialElite,
            script: PermanentMarker,
            serif: YoungSerif,
            mono: SpecialElite,
            shout: PermanentMarker,
        },
        Look::Gothic => Faces {
            display: pick(rng, &[Pirata, Anton]),
            label: Anton,
            script: Fraktur,
            serif: Cinzel,
            mono: SpecialElite,
            shout: RubikWet,
        },
        Look::Dream => Faces {
            display: pick(rng, &[Playfair, DmSerifItalic]),
            label: DmSerif,
            script: Sacramento,
            serif: DmSerifItalic,
            mono: SpaceMono,
            shout: Playfair,
        },
        Look::Swiss => Faces {
            display: pick(rng, &[Inter, Syne]),
            label: RubikMono,
            script: Syne,
            serif: DmSerif,
            mono: SpaceMono,
            shout: Unbounded,
        },
        Look::Chrome => Faces {
            display: pick(rng, &[Unbounded, RubikMono]),
            label: RubikMono,
            script: Pacifico,
            serif: Playfair,
            mono: Vt323,
            shout: RubikGlitch,
        },
        Look::Retro => Faces {
            display: Shrikhand,
            label: Poppins,
            script: Pacifico,
            serif: DmSerifItalic,
            mono: SpaceMono,
            shout: Shrikhand,
        },
        Look::Film => Faces {
            display: pick(rng, &[DmSerif, YoungSerif]),
            label: SpecialElite,
            script: Caveat,
            serif: YoungSerif,
            mono: SpecialElite,
            shout: Abril,
        },
        Look::Street => Faces {
            display: pick(rng, &[Anton, Anton, Unbounded]),
            label: ArchivoBlack,
            script: PermanentMarker,
            serif: Abril,
            mono: SpaceMono,
            shout: RubikGlitch,
        },
        Look::Cover => Faces {
            display: Anton,
            label: ArchivoBlack,
            script: Pacifico,
            serif: DmSerifItalic,
            mono: SpaceMono,
            shout: Bangers,
        },
        Look::Editorial => Faces {
            display: Playfair,
            label: DmSerif,
            script: Sacramento,
            serif: YoungSerif,
            mono: SpaceMono,
            shout: Abril,
        },
    }
}

/// The typeface a voice speaks in under a look.
fn voice_face(voice: Voice, look: Look, faces: &Faces) -> Face {
    match voice {
        Voice::Gothic => match look {
            Look::Editorial | Look::Dream => Face::Cinzel,
            Look::Gothic => Face::Fraktur,
            _ => Face::Pirata,
        },
        Voice::Script => faces.script,
        Voice::Mono => faces.mono,
        Voice::Shout => faces.shout,
        Voice::Glitch => Face::RubikGlitch,
        Voice::Drip => Face::RubikWet,
        Voice::Screen => Face::Vt323,
    }
}

/// Backdrops a look uses for verses and for choruses, with weights.
fn backs_for(look: Look, chorus: bool) -> &'static [(Back, f32)] {
    use Back::*;
    match (look, chorus) {
        (Look::Poster, false) => &[(Solid, 2.0), (Split, 1.2), (Image, 0.8), (Halftone, 0.8), (Stripes, 0.6)],
        (Look::Poster, true) => &[(Solid, 1.0), (Halftone, 1.2), (Rays, 1.0), (Split, 1.0), (Stripes, 0.8)],
        (Look::Neon, false) => &[(Blur, 2.0), (Smoke, 1.0), (Stars, 0.8), (Grid, 0.6)],
        (Look::Neon, true) => &[(Blur, 1.0), (Tunnel, 1.0), (Stars, 0.6), (Screen, 0.6), (Grid, 0.8)],
        (Look::Zine, false) => &[(Paper, 2.0), (Xerox, 1.4), (Halftone, 1.0), (Collage, 0.8)],
        (Look::Zine, true) => &[(Halftone, 1.4), (Xerox, 1.0), (Collage, 1.0), (Paper, 0.8)],
        (Look::Gothic, false) => &[(Xerox, 1.4), (Smoke, 1.4), (Blur, 1.0), (Solid, 0.6)],
        (Look::Gothic, true) => &[(Xerox, 1.0), (Smoke, 1.0), (Screen, 0.8), (Duotone, 1.0)],
        (Look::Dream, false) => &[(Aura, 2.0), (Blur, 1.4), (Image, 0.6), (Stars, 0.5)],
        (Look::Dream, true) => &[(Aura, 1.4), (Image, 1.0), (Duotone, 0.8), (Rays, 0.4)],
        (Look::Swiss, false) => &[(Solid, 1.6), (Grid, 1.6), (Split, 0.6), (Duotone, 0.6)],
        (Look::Swiss, true) => &[(Solid, 1.0), (Grid, 1.0), (Stripes, 1.0), (Checker, 0.5)],
        (Look::Chrome, false) => &[(Aura, 1.0), (Tunnel, 0.8), (Stars, 1.0), (Blur, 0.8), (Checker, 0.5)],
        (Look::Chrome, true) => &[(Tunnel, 1.2), (Rays, 1.0), (Stars, 0.8), (Duotone, 0.8)],
        (Look::Retro, false) => &[(Rays, 1.2), (Stripes, 1.2), (Duotone, 1.0), (Poster, 0.8), (Solid, 0.6)],
        (Look::Retro, true) => &[(Rays, 1.6), (Stripes, 1.0), (Checker, 0.8), (Poster, 1.0)],
        (Look::Film, false) => &[(Image, 1.6), (Blur, 1.0), (Duotone, 0.8), (Collage, 0.6)],
        (Look::Film, true) => &[(Image, 1.0), (Poster, 0.6), (Halftone, 0.6), (Blur, 0.8)],
        (Look::Street, false) => &[(Xerox, 1.0), (Blur, 1.0), (Solid, 0.8), (Screen, 0.8), (Smoke, 0.8)],
        (Look::Street, true) => &[(Halftone, 1.0), (Duotone, 1.0), (Tunnel, 0.8), (Screen, 1.0), (Solid, 0.8)],
        (Look::Cover, false) => &[(Image, 2.0), (Duotone, 1.0), (Split, 1.0), (Blur, 0.6)],
        (Look::Cover, true) => &[(Halftone, 1.4), (Split, 1.0), (Duotone, 1.0), (Poster, 1.0), (Rays, 0.6)],
        (Look::Editorial, false) => &[(Solid, 1.6), (Paper, 1.0), (Image, 0.8), (Duotone, 0.6)],
        (Look::Editorial, true) => &[(Solid, 1.0), (Duotone, 1.0), (Image, 0.6)],
    }
}

/// How a look feels about each layout: above 1 it likes it, below 1 it avoids it.
fn layout_bias(look: Look, layout: Layout) -> f32 {
    use Layout::*;
    let (likes, avoids): (&[Layout], &[Layout]) = match look {
        Look::Poster => (&[Labels, Blocks, Giant, Split, Burst, Stack, Cutout], &[Typewriter, Neon]),
        Look::Neon => (&[Neon, Echo, Giant, Stack, Marquee], &[Labels, Ransom, Blocks, Grid]),
        Look::Zine => (&[Ransom, Scatter, Labels, Typewriter, Stack], &[Neon, Arc]),
        Look::Gothic => (&[Stack, Echo, Giant, Typewriter, Cutout, Neon], &[Labels, Bubbles, Burst, Blocks]),
        Look::Dream => (&[Neon, Echo, Stack, Typewriter, Arc], &[Blocks, Burst, Ransom, Labels, Grid]),
        Look::Swiss => (&[Grid, Stack, Marquee, Split, Giant], &[Scatter, Ransom, Neon, Burst]),
        Look::Chrome => (&[Giant, Echo, Arc, Burst, Tile, Labels], &[Typewriter, Ransom]),
        Look::Retro => (&[Arc, Labels, Blocks, Burst, Tile, Stack], &[Typewriter, Grid]),
        Look::Film => (&[Typewriter, Stack, Poster, Marquee, Echo], &[Burst, Blocks, Ransom, Labels]),
        Look::Street => (&[Giant, Blocks, Split, Burst, Scatter, Tile], &[Neon, Typewriter, Arc]),
        Look::Cover => (&[Labels, Giant, Scatter, Echo, Burst, Cutout, Poster], &[Grid]),
        Look::Editorial => (&[Stack, Typewriter, Marquee, Split, Cutout], &[Burst, Scatter, Labels, Ransom]),
    };
    if likes.contains(&layout) {
        1.8
    } else if avoids.contains(&layout) {
        0.3
    } else {
        1.0
    }
}

struct Director {
    look: Look,
    faces: Faces,
    rng: Rng,
    has_cover: bool,
    pictures: usize,
    scenes: Vec<Scene>,
    shots: Vec<Shot>,
    /// A line's design, by its words.
    designs: HashMap<String, Design>,
    /// A chorus's scene, by its group.
    chorus_scenes: HashMap<usize, Scene>,
    recent: Vec<Layout>,
    next_picture: usize,
    title_words: Vec<String>,
    tongue: Tongue,
    /// The last line laid out ended on a held, stretched word.
    held_last: bool,
}

impl Director {
    #[allow(clippy::too_many_arguments)]
    fn plan(
        &mut self,
        input: &FilmInput,
        lines: &[Line],
        meanings: &[Meaning],
        sections: &[Section],
        music: &Music,
        intro_end: Option<f32>,
        duration: f32,
    ) {
        let first = lines.first().map_or(duration, |l| l.start);

        // Before the first line: the title, then the world waiting.
        if lines.is_empty() {
            let scene = self.scene_for(Role::Intro, 0.0, duration, 0.4, None, &[], None);
            self.scenes.push(scene);
            let end = duration.min(bar_near(music, TITLE, 1.4).unwrap_or(TITLE));
            self.title(input, 0.0, end);
            self.without_lyrics(input, end, duration, music);
            return;
        }
        if first > 1.0 {
            let scene = self.scene_for(Role::Intro, 0.0, first, 0.35, None, &[], None);
            self.scenes.push(scene);
            if first > 2.0 {
                // The title holds until the beat comes in, when that was heard.
                let title_end = match intro_end {
                    Some(e) if e >= 3.0 && e < first - 1.0 => e,
                    _ if first > 16.0 => 9.0,
                    _ => first,
                };
                // Long enough to be read, and then on to something else.
                let hold = if title_end > TITLE + 1.6 { bar_near(music, TITLE, 1.4).unwrap_or(TITLE) } else { title_end };
                self.title(input, 0.0, hold);
                self.interlude(hold, title_end, 0.3, music);
                if title_end < first {
                    let energy = if intro_end == Some(title_end) { 0.65 } else { 0.3 };
                    self.interlude(title_end, first, energy, music);
                }
            }
        }

        for (k, section) in sections.iter().enumerate() {
            // A long pause before the section is a break of its own.
            let previous_end = if k == 0 {
                first
            } else {
                lines[sections[k - 1].lines.end - 1].end()
            };
            if section.start - previous_end > 6.0 {
                let scene =
                    self.scene_for(Role::Break, previous_end, section.start, 0.35, None, &[], None);
                self.scenes.push(scene);
                self.interlude(previous_end, section.start, 0.35, music);
            }
            let section_meanings = &meanings[section.lines.clone()];
            let main = dominant(section_meanings);
            let scene = self.scene_for(
                section.role,
                section.start,
                section.end,
                section.energy,
                section.group,
                section_meanings,
                main,
            );
            self.scenes.push(scene);
            self.section_shots(section, lines, meanings, music);
        }

        // The first shot once the beat is in lands hard.
        if let Some(e) = intro_end {
            if let Some(shot) = self
                .shots
                .iter_mut()
                .filter(|s| s.start >= e - 0.35)
                .min_by(|a, b| a.start.total_cmp(&b.start))
            {
                shot.enter = if shot.energy > 0.6 { Enter::Flash } else { Enter::Punch };
            }
        }

        // After the last line.
        let last_end = lines.last().map_or(0.0, |l| l.end());
        if duration - last_end > 3.5 {
            let scene = self.scene_for(Role::Outro, last_end, duration, 0.3, None, &[], None);
            self.scenes.push(scene);
            let credits = if duration - last_end > TITLE + 2.5 { TITLE } else { duration - last_end };
            self.interlude(last_end, duration - credits, 0.3, music);
            self.outro(input, duration - credits, duration);
        }
    }

    /// A pause of more than a few seconds between sung lines becomes an interlude rather than
    /// the last line left standing.
    fn fill_pauses(&mut self, music: &Music) {
        self.shots.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut pauses = Vec::new();
        for pair in self.shots.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if b.start - a.end >= 3.5 && !matches!(a.layout, Layout::Interlude | Layout::Title) {
                pauses.push((a.end, b.start));
            }
        }
        for (start, end) in pauses {
            let energy = music.energy_at((start + end) * 0.5).clamp(0.2, 0.6);
            self.interlude(start, end, energy, music);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scene_for(
        &mut self,
        role: Role,
        start: f32,
        end: f32,
        energy: f32,
        group: Option<usize>,
        meanings: &[Meaning],
        main: Option<(Idea, f32)>,
    ) -> Scene {
        // A chorus that comes back comes back as it was, a little louder.
        if let (Role::Chorus, Some(g)) = (role, group) {
            if let Some(scene) = self.chorus_scenes.get_mut(&g) {
                scene.repeat = scene.repeat.saturating_add(1);
                let mut again = scene.clone();
                again.start = start;
                again.end = end;
                again.energy = (energy + 0.05 * again.repeat as f32).min(1.0);
                return again;
            }
        }
        let look = self.look;
        let chorus = role == Role::Chorus;
        let mut options: Vec<(Back, f32)> = backs_for(look, chorus).to_vec();
        if matches!(role, Role::Break | Role::Intro | Role::Outro) {
            options.extend_from_slice(&[(Back::Tunnel, 0.5), (Back::Collage, 0.5)]);
        }
        // What the section is about can call for its own world.
        if let Some((idea, weight)) = main {
            if let Some(back) = lexicon::treatment(idea).back {
                options.push((back, 1.2 * weight.min(2.0)));
            }
        }
        let has_picture = self.has_cover || self.pictures > 0;
        options.retain(|(b, _)| has_picture || !b.pictured());
        if options.is_empty() {
            options.push((Back::Solid, 1.0));
        }
        // Avoid repeating the scene just before.
        if let Some(prev) = self.scenes.last() {
            for (b, w) in options.iter_mut() {
                if *b == prev.back {
                    *w *= 0.25;
                }
            }
        }
        let back = self.rng.weighted(&options);
        let picture = if back.pictured() && self.pictures > 0 {
            let photo_looks = matches!(
                look,
                Look::Poster | Look::Street | Look::Gothic | Look::Film | Look::Zine | Look::Neon
            );
            let use_photo = match role {
                Role::Verse | Role::Bridge => photo_looks && self.rng.chance(0.55),
                Role::Break | Role::Outro => self.rng.chance(0.6),
                _ => photo_looks && self.rng.chance(0.25),
            };
            if use_photo || !self.has_cover {
                self.next_picture = self.next_picture % self.pictures + 1;
                self.next_picture as u8
            } else {
                0
            }
        } else {
            0
        };
        let tone = match (role, look) {
            (Role::Chorus, Look::Poster | Look::Street | Look::Swiss) => {
                self.rng.weighted(&[(Tone::Hot, 1.4), (Tone::Base, 1.0), (Tone::Deep, 0.6)])
            }
            (Role::Chorus, Look::Zine | Look::Editorial) => {
                self.rng.weighted(&[(Tone::Inverse, 1.0), (Tone::Base, 1.0), (Tone::Hot, 0.6)])
            }
            (Role::Chorus, Look::Gothic) => {
                self.rng.weighted(&[(Tone::Deep, 1.0), (Tone::Mono, 1.0), (Tone::Base, 0.6)])
            }
            (Role::Chorus, _) => {
                self.rng.weighted(&[(Tone::Base, 1.0), (Tone::Deep, 0.7), (Tone::Cool, 0.5)])
            }
            (Role::Bridge, _) => {
                self.rng.weighted(&[(Tone::Mono, 1.0), (Tone::Cool, 0.8), (Tone::Inverse, 0.6)])
            }
            _ => Tone::Base,
        };
        // Particles: what the words call for, else what the look likes.
        let mut particles = Particles::None;
        let mut motif = None;
        if let Some((idea, weight)) = main {
            let t = lexicon::treatment(idea);
            if weight >= 0.9 && t.particles != Particles::None {
                particles = t.particles;
            }
            if weight >= 0.8 && lexicon::pictorial(idea) {
                motif = meanings.iter().rev().find_map(|m| match m.main {
                    Some((i, _)) if i == idea => m.icon,
                    _ => None,
                });
                motif = motif.or_else(|| t.icons.first().copied());
            }
        }
        if particles == Particles::None {
            particles = match (look, role) {
                (Look::Gothic, _) => Particles::Ash,
                (Look::Dream, _) | (Look::Film, _) | (Look::Neon, _) => Particles::Dust,
                (Look::Chrome, Role::Chorus) => Particles::Sparkles,
                (Look::Retro, Role::Chorus) | (Look::Poster, Role::Chorus) => Particles::Confetti,
                (Look::Street, Role::Chorus) => Particles::Embers,
                _ => Particles::None,
            };
        }
        if particles == Particles::Icons && motif.is_none() {
            particles = Particles::Sparkles;
        }
        let enter = match role {
            Role::Intro => Transition::Cut,
            Role::Chorus => self.rng.weighted(match look {
                Look::Gothic | Look::Street => &[(Transition::Glitch, 1.4), (Transition::Flash, 1.0), (Transition::Zoom, 0.6)],
                Look::Swiss => &[(Transition::Blinds, 1.2), (Transition::Push, 1.0), (Transition::Wipe, 0.6)],
                Look::Retro => &[(Transition::Iris, 1.2), (Transition::Wipe, 1.0), (Transition::Blinds, 0.6)],
                Look::Zine => &[(Transition::Dots, 1.2), (Transition::Wipe, 1.0), (Transition::Push, 0.6)],
                Look::Dream | Look::Editorial => &[(Transition::Dots, 1.0), (Transition::Iris, 1.0)],
                Look::Film => &[(Transition::Flash, 1.0), (Transition::Cut, 1.0)],
                _ => &[(Transition::Wipe, 1.0), (Transition::Flash, 1.0), (Transition::Zoom, 0.8), (Transition::Iris, 0.5)],
            }),
            _ => self.rng.weighted(match look {
                Look::Swiss => &[(Transition::Push, 1.0), (Transition::Blinds, 0.8), (Transition::Cut, 0.6)],
                Look::Dream | Look::Editorial | Look::Film => &[(Transition::Dots, 0.8), (Transition::Cut, 1.0)],
                Look::Gothic | Look::Street => &[(Transition::Glitch, 1.0), (Transition::Cut, 1.0)],
                _ => &[(Transition::Cut, 1.0), (Transition::Push, 0.6), (Transition::Wipe, 0.6), (Transition::Dots, 0.5)],
            }),
        };
        let scene = Scene {
            start,
            end,
            role,
            back,
            picture,
            tone,
            particles,
            motif,
            energy,
            seed: self.rng.next_u64() as u32,
            enter,
            repeat: 0,
        };
        if let (Role::Chorus, Some(g)) = (role, group) {
            self.chorus_scenes.insert(g, scene.clone());
        }
        scene
    }

    fn section_shots(&mut self, section: &Section, lines: &[Line], meanings: &[Meaning], music: &Music) {
        // Each section starts fresh, so a chorus comes out the same every time.
        self.held_last = false;
        if section.role == Role::Intro {
            for i in section.lines.clone() {
                self.intro_shot(section, &lines[i], &meanings[i], music);
            }
            return;
        }
        let range = section.lines.clone();
        let section_lines = &lines[range.clone()];
        let mut paces: Vec<f32> = section_lines.iter().map(|l| l.pace()).collect();
        paces.sort_by(f32::total_cmp);
        let median = paces[paces.len() / 2];
        let wordy = section_lines.iter().map(|l| l.words.len()).sum::<usize>() as f32
            / section_lines.len() as f32;
        // Fast and wordy: pages that build up rather than a new look every line.
        let paged = median >= 4.6 || (wordy >= 9.0 && median >= 3.8);
        if paged {
            self.pages(section, lines, meanings, music);
            return;
        }
        let mut i = range.start;
        while i < range.end {
            let j = short_run(lines, i, range.end);
            if j - i >= 2 {
                self.group_shot(section, lines, meanings, music, i..j);
            } else {
                self.line_shot(section, i, &lines[i], &meanings[i], music, false);
            }
            i = j;
        }
    }

    /// A line sung over the intro, before the beat comes in: small and letterboxed, like a
    /// film's opening, so the song proper lands harder when it starts.
    fn intro_shot(&mut self, section: &Section, line: &Line, meaning: &Meaning, music: &Music) {
        let (words, adlibs) = split_adlibs(self.words_of(line, meaning, music, Layout::Subtitle));
        let (ink, accent) = self.slots(false);
        self.shots.push(Shot {
            start: line.start,
            end: line.end(),
            layout: Layout::Subtitle,
            words,
            breaks: Vec::new(),
            seed: self.rng.next_u64() as u32,
            energy: section.energy.min(0.4),
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: self.reading_face(),
            ink,
            accent,
            icon: None,
            back: None,
            picture: 0,
            adlibs,
            page: PagePlan::default(),
            heavy: false,
        });
    }

    /// Short lines sung in quick succession, shown together one under another, each coming in
    /// as it is sung: a hook keeps one screen instead of flashing past a word at a time, and
    /// keeps the same screen each time it comes back.
    fn group_shot(
        &mut self,
        section: &Section,
        lines: &[Line],
        meanings: &[Meaning],
        music: &Music,
        range: std::ops::Range<usize>,
    ) {
        let chorus = section.role == Role::Chorus;
        let group = &lines[range.clone()];
        let key = group.iter().map(|l| l.key.as_str()).collect::<Vec<_>>().join("/");
        let shout = meanings[range.clone()].iter().any(|m| m.shout);
        let energy = (section.energy + if shout { 0.15 } else { 0.0 }).min(1.0);
        let design = match self.designs.get_mut(&key) {
            Some(design) => {
                design.times = design.times.saturating_add(1);
                design.clone()
            }
            None => {
                let short = group.iter().all(|l| l.words.len() <= 2);
                let design = self.group_design(chorus, energy, short, &meanings[range.clone()]);
                self.designs.insert(key, design.clone());
                design
            }
        };
        let mut words = Vec::new();
        let mut breaks = Vec::new();
        let mut adlibs = Vec::new();
        let mut sung_icon = None;
        for k in range.clone() {
            if k > range.start {
                breaks.push(words.len() as u16);
            }
            let (sung, thrown) = split_adlibs(self.words_of(&lines[k], &meanings[k], music, design.layout));
            if sung_icon.is_none() && sung.iter().any(|w| w.icon) {
                sung_icon = meanings[k].icon;
            }
            words.extend(sung);
            adlibs.extend(thrown);
        }
        let enter = if range.start == section.lines.start {
            Enter::Cut
        } else {
            design.enter
        };
        self.recent.push(design.layout);
        if self.recent.len() > 4 {
            self.recent.remove(0);
        }
        self.shots.push(Shot {
            start: group[0].start,
            end: group[group.len() - 1].end(),
            layout: design.layout,
            words,
            breaks,
            seed: design.seed,
            energy,
            chorus,
            repeat: design.times,
            enter,
            face: design.face,
            ink: design.ink,
            accent: design.accent,
            icon: design.icon.and(sung_icon),
            back: design.back,
            picture: design.picture,
            adlibs,
            page: PagePlan::default(),
            heavy: false,
        });
    }

    /// A screen for a run of short lines sung as one: bands, a stack or a wall, with a word
    /// a line. A chant of single words is nearly always bands, a word to a band.
    fn group_design(&mut self, chorus: bool, energy: f32, short: bool, meanings: &[Meaning]) -> Design {
        use Layout::*;
        let look = self.look;
        let blocks = match (short, energy > 0.6) {
            (true, _) => 12.0,
            (false, true) => 5.0,
            (false, false) => 3.0,
        };
        let mut options = vec![
            (Blocks, blocks),
            (Stack, 1.2),
            (Wall, if matches!(look, Look::Poster | Look::Street | Look::Swiss) { 1.6 } else { 0.6 }),
            (Grid, if look == Look::Swiss { 2.5 } else { 0.4 }),
        ];
        for (layout, w) in options.iter_mut() {
            *w *= layout_bias(look, *layout);
            if short && *layout == Blocks {
                continue;
            }
            if let Some(pos) = self.recent.iter().rev().position(|k| k == layout) {
                *w *= [0.3, 0.6, 0.85, 0.95][pos.min(3)];
            }
        }
        options.retain(|(_, w)| *w > 0.0);
        let layout = if options.is_empty() {
            Blocks
        } else {
            self.rng.weighted(&options)
        };
        let faces = self.faces;
        let loud = faces.shout;
        let face = match layout {
            Blocks if energy > 0.7 && !loud.delicate() && !loud.ornate() => loud,
            Grid => faces.label,
            _ => faces.display,
        };
        let (ink, accent) = self.slots(chorus);
        let main = dominant(meanings);
        let icon = meanings
            .iter()
            .find_map(|m| m.icon)
            .filter(|_| main.is_some_and(|m| m.1 >= 0.75));
        let enter = if energy > 0.7 {
            self.rng
                .weighted(&[(Enter::Cut, 1.0), (Enter::Punch, 0.8), (Enter::Shake, 0.5)])
        } else {
            Enter::Cut
        };
        Design {
            layout,
            seed: self.rng.next_u64() as u32,
            face,
            ink,
            accent,
            icon,
            back: None,
            picture: 0,
            enter,
            times: 0,
        }
    }

    /// A typeface that reads at length, for pages of lines.
    fn reading_face(&self) -> Face {
        let f = self.faces;
        let reads = |face: Face| !face.ornate() && !face.wide() && !face.script();
        let order = match self.look {
            Look::Dream | Look::Editorial | Look::Film => [f.serif, f.label, f.display],
            _ => [f.display, f.label, f.serif],
        };
        order.into_iter().find(|&face| reads(face)).unwrap_or(Face::Inter)
    }

    /// Pages of fast lines: a line or two each, as few pages as the limits allow, with the
    /// lines shared out evenly between them. More would leave the screen sitting still.
    fn pages(&mut self, section: &Section, lines: &[Line], meanings: &[Meaning], music: &Music) {
        let look = self.look;
        let wall = matches!(look, Look::Swiss | Look::Street | Look::Poster) && self.rng.chance(0.35);
        let layout = if wall { Layout::Wall } else { Layout::Flow };
        // A line heard before keeps its own design, even inside a fast verse.
        let own = |director: &Self, k: usize| {
            lines[k].spelled.iter().any(|&s| s > 0)
                || lines[k].heavy
                || director
                    .designs
                    .get(&lines[k].key)
                    .is_some_and(|d| d.layout != Layout::Flow && d.layout != Layout::Wall)
        };
        let fits = |a: usize, b: usize| {
            let words: usize = lines[a..b].iter().map(|l| l.words.len()).sum();
            b - a == 1 || (b - a <= 2 && words <= 14 && lines[b - 1].end() - lines[a].start <= 5.5)
        };
        let mut i = section.lines.start;
        while i < section.lines.end {
            if own(self, i) {
                self.line_shot(section, i, &lines[i], &meanings[i], music, true);
                i += 1;
                continue;
            }
            let mut end = i + 1;
            while end < section.lines.end && !own(self, end) {
                end += 1;
            }
            let mut count = 0;
            let mut k = i;
            while k < end {
                let mut j = k + 1;
                while j < end && fits(k, j + 1) {
                    j += 1;
                }
                count += 1;
                k = j;
            }
            let per = (end - i).div_ceil(count.max(1));
            let mut k = i;
            while k < end {
                let mut j = k + 1;
                while j < end && j - k < per && fits(k, j + 1) {
                    j += 1;
                }
                self.page(section, lines, meanings, music, k..j, layout);
                k = j;
            }
            i = end;
        }
    }

    fn page(
        &mut self,
        section: &Section,
        lines: &[Line],
        meanings: &[Meaning],
        music: &Music,
        range: std::ops::Range<usize>,
        layout: Layout,
    ) {
        let (i, j) = (range.start, range.end);
        let start = lines[i].start;
        let end = lines[j - 1].end();
        let mut all = Vec::new();
        let mut breaks = Vec::new();
        let mut adlibs = Vec::new();
        let mut icon = None;
        for k in i..j {
            if k > i {
                breaks.push(all.len() as u16);
            }
            let (sung, thrown) = split_adlibs(self.words_of(&lines[k], &meanings[k], music, layout));
            if icon.is_none() && sung.iter().any(|w| w.icon) {
                icon = meanings[k].icon;
            }
            all.extend(sung);
            adlibs.extend(thrown);
        }
        rhyme(&mut all, &breaks);
        let energy = section.energy;
        let main = dominant(&meanings[i..j]);
        let face = self.reading_face();
        let (ink, accent) = self.slots(section.role == Role::Chorus);
        // Each new page arrives with a move of its own.
        let enter = if i == section.lines.start {
            Enter::Cut
        } else {
            self.rng.weighted(&[
                (Enter::Cut, 1.0),
                (Enter::Whip, 0.5 + energy),
                (Enter::Zoom, 0.8),
                (Enter::Punch, energy * 1.2),
            ])
        };
        let shot = Shot {
            start,
            end,
            layout,
            words: all,
            breaks,
            seed: self.rng.next_u64() as u32,
            energy,
            chorus: section.role == Role::Chorus,
            repeat: 0,
            enter,
            face,
            ink,
            accent,
            icon: icon.filter(|_| main.is_some_and(|m| m.1 >= 0.8)),
            back: None,
            picture: 0,
            adlibs,
            page: PagePlan::default(),
            heavy: false,
        };
        for line in &lines[i..j] {
            self.designs.entry(line.key.clone()).or_insert(Design {
                layout,
                seed: shot.seed,
                face,
                ink,
                accent,
                icon: shot.icon,
                back: None,
                picture: 0,
                enter: Enter::Cut,
                times: 0,
            });
        }
        self.recent.push(layout);
        if self.recent.len() > 4 {
            self.recent.remove(0);
        }
        self.shots.push(shot);
    }

    fn line_shot(
        &mut self,
        section: &Section,
        index: usize,
        line: &Line,
        meaning: &Meaning,
        music: &Music,
        in_page: bool,
    ) {
        let chorus = section.role == Role::Chorus;
        let energy = (section.energy + if meaning.shout { 0.15 } else { 0.0 }).min(1.0);
        let first_in_section = index == section.lines.start;

        let design = match self.designs.get_mut(&line.key) {
            Some(design) if !line.key.is_empty() => {
                design.times = design.times.saturating_add(1);
                design.clone()
            }
            _ => {
                let design = self.design(line, meaning, chorus, energy, in_page);
                if !line.key.is_empty() {
                    self.designs.insert(line.key.clone(), design.clone());
                }
                design
            }
        };
        let (mut words, adlibs) = split_adlibs(self.words_of(line, meaning, music, design.layout));
        // No picture for a word thrown in as an ad-lib.
        let icon = design.icon.filter(|_| words.iter().any(|w| w.icon));
        if design.layout == Layout::Flow {
            rhyme(&mut words, &[]);
        }
        let enter = if first_in_section {
            Enter::Cut
        } else {
            design.enter
        };
        self.recent.push(design.layout);
        if self.recent.len() > 4 {
            self.recent.remove(0);
        }
        self.shots.push(Shot {
            start: line.start,
            end: line.end(),
            layout: design.layout,
            words,
            breaks: Vec::new(),
            seed: design.seed,
            energy,
            chorus,
            repeat: design.times,
            enter,
            face: design.face,
            ink: design.ink,
            accent: design.accent,
            icon,
            back: design.back,
            picture: design.picture,
            adlibs,
            page: PagePlan::default(),
            heavy: line.heavy,
        });
    }

    /// A fresh design for a line: its layout, typeface, colours and extras.
    fn design(&mut self, line: &Line, meaning: &Meaning, chorus: bool, energy: f32, in_page: bool) -> Design {
        let look = self.look;
        let n = line.words.len();
        let chars: usize = line.words.iter().map(|w| tongue::length(w)).sum();
        let per_word = line.sung / n.max(1) as f32;
        let slow = per_word >= 0.32;
        let pictured = self.has_cover || self.pictures > 0;
        use Layout::*;
        // A word spelled out gets its letters stamped on, one by one.
        let spelling = line.spelled.iter().filter(|&&s| s > 0).count() >= 2;
        let mut options: Vec<(Layout, f32)> = match n {
            _ if spelling => vec![(Spell, 1.0)],
            0..=2 => vec![
                (Giant, 3.0),
                (Neon, 1.2),
                (Echo, 1.2),
                (Burst, if meaning.shout { 1.6 } else { 0.6 }),
                (Cutout, if pictured { 1.4 } else { 0.0 }),
                (Stack, 0.4),
            ],
            3..=5 => vec![
                (Labels, 2.0),
                (Scatter, 1.3),
                (Echo, 1.0),
                (Giant, if slow { 1.4 } else { 0.4 }),
                (Arc, if chars <= 22 { 1.0 } else { 0.0 }),
                (Neon, 1.0),
                (Blocks, 1.6),
                (Burst, if meaning.shout { 1.2 } else { 0.4 }),
                (Stack, 1.0),
                (Split, 1.2),
                (Cutout, if pictured && chars <= 18 { 1.0 } else { 0.0 }),
                (Ransom, if matches!(look, Look::Zine | Look::Gothic) { 1.4 } else { 0.2 }),
                (Grid, if look == Look::Swiss { 1.6 } else { 0.3 }),
                (Poster, if pictured { 0.8 } else { 0.0 }),
            ],
            6..=9 => vec![
                (Stack, 2.0),
                (Labels, 1.1),
                (Typewriter, 1.2),
                (Tile, if chorus { 1.4 } else { 0.2 }),
                (Scatter, 0.8),
                (Blocks, 1.4),
                (Split, 1.3),
                (Marquee, 1.0),
                (Poster, if pictured { 1.0 } else { 0.0 }),
                (Grid, if look == Look::Swiss { 1.2 } else { 0.2 }),
                (Echo, 0.5),
                (Neon, 0.6),
                (Flow, 0.6),
            ],
            _ => vec![
                (Stack, 2.0),
                (Typewriter, 1.5),
                (Marquee, 1.2),
                (Flow, 2.2),
                (Blocks, 0.7),
                (Poster, if pictured { 0.7 } else { 0.0 }),
            ],
        };
        // Words that ask for a layout get it more often than not.
        if let Some((idea, weight)) = meaning.main {
            if let Some(layout) = lexicon::treatment(idea).layout {
                let fits = match layout {
                    Burst | Giant => n <= 5,
                    Arc => chars <= 24,
                    Tile => n <= 9,
                    _ => true,
                };
                if fits {
                    match options.iter_mut().find(|(l, _)| *l == layout) {
                        Some(o) => o.1 += 3.0 * weight.min(1.5),
                        None => options.push((layout, 3.0 * weight.min(1.5))),
                    }
                }
            }
        }
        for (layout, w) in options.iter_mut() {
            *w *= layout_bias(look, *layout);
            // Typing out and word-at-a-time need time per word.
            if matches!(layout, Typewriter) && line.sung / chars.max(1) as f32 * 1.0 < 0.035 {
                *w *= 0.2;
            }
            if matches!(layout, Giant) && !slow {
                *w *= 0.35;
            }
            // Loud moments get loud layouts.
            if energy > 0.7 && matches!(layout, Blocks | Burst | Giant | Split | Tile) {
                *w *= 1.4;
            }
            if energy < 0.4 && matches!(layout, Neon | Typewriter | Stack | Echo) {
                *w *= 1.3;
            }
            if let Some(pos) = self.recent.iter().rev().position(|k| k == layout) {
                if !spelling {
                    *w *= [0.06, 0.3, 0.65, 0.85][pos.min(3)];
                }
            }
            if in_page && !matches!(layout, Flow | Stack | Blocks | Giant | Split | Tile) {
                *w *= 0.4;
            }
        }
        options.retain(|(_, w)| *w > 0.0);
        let layout = if options.is_empty() {
            Stack
        } else {
            self.rng.weighted(&options)
        };

        let face = self.face_for(layout, line, meaning);
        let (ink, accent) = self.slots(chorus);
        let icon = meaning.icon.filter(|_| {
            meaning.main.is_some_and(|(_, w)| w >= 0.75)
                && !matches!(layout, Typewriter | Marquee | Wall)
        });
        let picture = if matches!(layout, Poster | Cutout) {
            if self.pictures > 0 && (self.rng.chance(0.6) || !self.has_cover) {
                self.next_picture = self.next_picture % self.pictures + 1;
                self.next_picture as u8
            } else {
                0
            }
        } else {
            0
        };
        // A line starts at its own time, so its entrance can hit hard.
        let enter = if energy > 0.75 {
            self.rng.weighted(&[
                (Enter::Cut, 0.8),
                (Enter::Punch, 0.8),
                (Enter::Whip, 0.6),
                (Enter::Shake, 0.5),
                (Enter::Flash, 0.25),
            ])
        } else if energy > 0.5 {
            self.rng.weighted(&[(Enter::Cut, 1.0), (Enter::Zoom, 0.8), (Enter::Whip, 0.6), (Enter::Punch, 0.4)])
        } else {
            self.rng.weighted(&[(Enter::Cut, 1.2), (Enter::Zoom, 0.8), (Enter::Whip, 0.3)])
        };
        Design {
            layout,
            seed: self.rng.next_u64() as u32,
            face,
            ink,
            accent,
            icon,
            back: None,
            picture,
            enter,
            times: 0,
        }
    }

    fn face_for(&mut self, layout: Layout, line: &Line, meaning: &Meaning) -> Face {
        let faces = self.faces;
        let look = self.look;
        // A voice the words call for, when the line is short enough to carry it.
        let voiced = meaning
            .main
            .filter(|(_, w)| *w >= 0.9)
            .and_then(|(idea, _)| lexicon::treatment(idea).voice)
            .map(|v| voice_face(v, look, &faces));
        let chars: usize = line.words.iter().map(|w| tongue::length(w)).sum();
        if let Some(face) = voiced {
            let fits = if face.ornate() { chars <= 26 } else { chars <= 48 };
            if fits && self.rng.chance(0.7) && !matches!(layout, Typewriter | Bubbles | Grid) {
                return face;
            }
        }
        use Layout::*;
        match layout {
            Giant | Echo | Blocks | Tile | Split | Cutout | Marquee | Wall | Spell => faces.display,
            Flow | Subtitle => self.reading_face(),
            Burst => {
                if meaning.main.is_some_and(|(i, _)| matches!(i, Idea::Sound | Idea::Explode)) {
                    faces.shout
                } else {
                    faces.display
                }
            }
            Labels | Arc | Grid => faces.label,
            Neon => {
                if chars > 30 && faces.script.ornate() {
                    faces.serif
                } else {
                    faces.script
                }
            }
            Typewriter | Bubbles => faces.mono,
            Scatter | Ransom => faces.label,
            Stack | Poster => {
                if self.rng.chance(0.6) {
                    faces.display
                } else {
                    faces.serif
                }
            }
            Title | Interlude | Outro => faces.display,
        }
    }

    fn slots(&mut self, chorus: bool) -> (Slot, Slot) {
        let accent = match self.look {
            Look::Swiss | Look::Editorial | Look::Zine => Slot::Hot,
            Look::Gothic => {
                if self.rng.chance(0.8) {
                    Slot::Hot
                } else {
                    Slot::Pop
                }
            }
            Look::Neon | Look::Chrome => {
                if self.rng.chance(0.5) {
                    Slot::Pop
                } else {
                    Slot::Cool
                }
            }
            _ => {
                if chorus && self.rng.chance(0.4) {
                    Slot::Pop
                } else if self.rng.chance(0.6) {
                    Slot::Hot
                } else {
                    Slot::Cool
                }
            }
        };
        (Slot::Ink, accent)
    }

    /// The words of a line with their moments, weight, effects and colours.
    fn words_of(&mut self, line: &Line, meaning: &Meaning, music: &Music, layout: Layout) -> Vec<Word> {
        let times = time_words(line, music);
        let n = line.words.len();
        let answers = line.aside.iter().all(|&a| a);
        // Emphasis: the words that matter, by what they are and where they sit.
        let mut scored: Vec<(usize, f32)> = line
            .words
            .iter()
            .enumerate()
            .map(|(i, raw)| {
                let w = clean_word(raw);
                let mut score = tongue::length(&w) as f32 * 0.5;
                if line.small[i] {
                    score -= 8.0;
                }
                if let Some((idea, _)) = meaning.ideas[i] {
                    score += 2.5 * lexicon::treatment(idea).weight;
                }
                if self.title_words.contains(&w) {
                    score += 2.5;
                }
                let letters: Vec<char> = raw.chars().filter(|c| c.is_alphabetic()).collect();
                if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
                    score += 3.0;
                }
                if line.words.iter().filter(|o| clean_word(o) == w).count() > 1 {
                    score += 1.5;
                }
                if i + 1 == n {
                    score += 1.0;
                }
                if line.aside[i] && !answers {
                    score -= 4.0;
                }
                (i, score)
            })
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let picks = if n >= 7 { 2 } else { 1 };
        let emphasis: Vec<usize> = scored
            .iter()
            .take(picks)
            .filter(|(_, s)| *s > 0.0)
            .map(|(i, _)| *i)
            .collect();

        // At most two words do something of their own, the strongest first.
        let mut fx_slots = if matches!(layout, Layout::Wall) { 1 } else { 2 };
        let mut fx = vec![Fx::None; n];
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            let wa = meaning.ideas[a].map_or(0.0, |(i, _)| lexicon::treatment(i).weight);
            let wb = meaning.ideas[b].map_or(0.0, |(i, _)| lexicon::treatment(i).weight);
            wb.total_cmp(&wa).then(a.cmp(&b))
        });
        for i in order {
            if fx_slots == 0 {
                break;
            }
            let raw = &line.words[i];
            // A last word that hangs on into a rest is held; not two lines running, or the
            // effect stops meaning anything.
            let slack = line.next - (line.start + line.sung);
            let held = i + 1 == n && times[i].1 > 1.2 && slack > 0.7 && !self.held_last;
            let effect = if lexicon::drawn_out(raw) || held {
                Fx::Stretch
            } else if let Some((idea, _)) = meaning.ideas[i] {
                let t = lexicon::treatment(idea);
                if t.weight >= 0.55 && !line.small[i] {
                    t.fx
                } else {
                    Fx::None
                }
            } else {
                Fx::None
            };
            if effect != Fx::None {
                fx[i] = effect;
                fx_slots -= 1;
            }
        }
        self.held_last = n > 0 && fx[n - 1] == Fx::Stretch && !lexicon::drawn_out(&line.words[n - 1]);

        line.words
            .iter()
            .enumerate()
            .map(|(i, raw)| Word {
                text: raw.clone(),
                at: times[i].0,
                hold: times[i].1,
                // Each letter of a word spelled out lands on its own.
                emphasis: emphasis.contains(&i) || line.spelled[i] > 0,
                fx: if line.spelled[i] > 0 { Fx::None } else { fx[i] },
                tint: lexicon::tint(&line.keys[i]),
                aside: line.aside[i],
                rhyme: 0,
                icon: meaning.icon.is_some() && meaning.icon_at == Some(i),
                spelled: line.spelled[i],
                small: line.small[i],
                tie: line.ties[i],
            })
            .collect()
    }

    /// The words of a name, each with its moment and how long it is on from `when`.
    fn plain(&self, text: &str, when: impl Fn(usize) -> (f32, f32)) -> Vec<Word> {
        let words = self.tongue.split(text).into_iter().enumerate();
        words
            .map(|(k, (w, tie))| {
                let (at, hold) = when(k);
                Word::plain(w, tie, self.tongue.small(w), at, hold)
            })
            .collect()
    }

    fn title(&mut self, input: &FilmInput, start: f32, end: f32) {
        let mut words: Vec<Word> = self.plain(input.title, |i| (start + 0.35 + i as f32 * 0.18, 0.5));
        if let Some(first) = words.first_mut() {
            first.emphasis = true;
        }
        let seed = self.rng.next_u64() as u32;
        self.shots.push(Shot {
            start,
            end,
            layout: Layout::Title,
            words,
            breaks: Vec::new(),
            seed,
            energy: 0.35,
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: self.faces.display,
            ink: Slot::Ink,
            accent: Slot::Hot,
            icon: None,
            back: None,
            picture: 0,
            adlibs: Vec::new(),
            page: PagePlan::default(),
            heavy: false,
        });
    }

    /// A stretch without words: cut on the bars from one take to the next, the louder the
    /// music the faster, as a music video is.
    fn interlude(&mut self, start: f32, end: f32, energy: f32, music: &Music) {
        if end - start < 0.5 {
            return;
        }
        let heard = music.source == Source::Audio;
        let bar = music.beat_len() * 4.0;
        let mut from = start;
        let mut quick = 0;
        loop {
            let loud = if heard { music.energy_at(from + 1.0) } else { energy };
            // About as long as a take holds, in bars or halves of one.
            let want = 4.4 - 2.4 * loud;
            let unit = if music.beats.is_empty() { want } else { [0.5, 1.0, 2.0, 4.0].map(|k| k * bar).into_iter().min_by(|a, b| (a / want).ln().abs().total_cmp(&(b / want).ln().abs())).unwrap_or(want) };
            // Now and then one twice as long, or two quick ones.
            let len = if quick > 0 {
                quick -= 1;
                unit * 0.5
            } else {
                let two = if unit * 0.5 >= 1.6 {
                    0.7
                } else if loud > 0.45 && unit * 0.5 >= 0.8 {
                    0.5
                } else {
                    0.0
                };
                let k = self.rng.weighted(&[(1.0, 1.0), (2.0, if unit * 2.0 < 5.0 { 0.35 } else { 0.0 }), (0.5, two)]);
                quick = i32::from(k < 1.0);
                unit * k
            };
            let to = beat_near(music, from + len, bar).unwrap_or(from + len);
            if end - to < (unit * 0.45).clamp(0.9, 1.6) {
                break;
            }
            self.take(from, to, if heard { loud } else { energy });
            from = to;
        }
        self.take(from, end, energy);
    }

    fn take(&mut self, start: f32, end: f32, energy: f32) {
        let seed = self.rng.next_u64() as u32;
        let picture = if self.pictures > 0 && self.rng.chance(0.5) {
            self.next_picture = self.next_picture % self.pictures + 1;
            self.next_picture as u8
        } else {
            0
        };
        self.shots.push(Shot {
            start,
            end,
            layout: Layout::Interlude,
            words: Vec::new(),
            breaks: Vec::new(),
            seed,
            energy,
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: self.faces.display,
            ink: Slot::Ink,
            accent: Slot::Pop,
            icon: None,
            back: None,
            picture,
            adlibs: Vec::new(),
            page: PagePlan::default(),
            heavy: false,
        });
    }

    fn outro(&mut self, input: &FilmInput, start: f32, end: f32) {
        let words: Vec<Word> = self.plain(input.title, |_| (start + 0.4, 1.0));
        let seed = self.rng.next_u64() as u32;
        self.shots.push(Shot {
            start,
            end,
            layout: Layout::Outro,
            words,
            breaks: Vec::new(),
            seed,
            energy: 0.3,
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: self.faces.display,
            ink: Slot::Ink,
            accent: Slot::Hot,
            icon: None,
            back: None,
            picture: 0,
            adlibs: Vec::new(),
            page: PagePlan::default(),
            heavy: false,
        });
    }

    /// Without timed lyrics: the title, artist and album take turns over the song.
    fn without_lyrics(&mut self, input: &FilmInput, from: f32, duration: f32, music: &Music) {
        let names = [input.title, input.artist, input.album, input.title];
        let kinds = [
            Layout::Giant,
            Layout::Labels,
            Layout::Arc,
            Layout::Echo,
            Layout::Burst,
            Layout::Stack,
            Layout::Cutout,
            Layout::Marquee,
        ];
        let mut t = from;
        let mut i = 0;
        while t < duration - 1.0 {
            // A page of its name, and then a run of takes.
            if i > 0 || from > 1.0 {
                let on = (t + self.rng.range(9.0, 14.0)).min(duration);
                let on = if duration - on < 4.0 { duration } else { on };
                self.interlude(t, on, 0.45, music);
                t = on;
                if t >= duration - 1.0 {
                    break;
                }
            }
            let span = self.rng.range(4.5, 6.5).min(duration - t);
            let text = names[i % names.len()];
            let mut words: Vec<Word> = self.plain(text, |k| (t + 0.3 + k as f32 * 0.4, 0.4));
            let Some(first) = words.first_mut() else { break };
            first.emphasis = true;
            let layout = kinds[self.rng.below(kinds.len())];
            let face = match layout {
                Layout::Labels | Layout::Arc => self.faces.label,
                _ => self.faces.display,
            };
            let (ink, accent) = self.slots(i % 3 == 2);
            let seed = self.rng.next_u64() as u32;
            self.shots.push(Shot {
                start: t,
                end: t + span,
                layout,
                words,
                breaks: Vec::new(),
                seed,
                energy: 0.45,
                chorus: i % 3 == 2,
                repeat: 0,
                enter: if i % 2 == 0 { Enter::Zoom } else { Enter::Cut },
                face,
                ink,
                accent,
                icon: None,
                back: None,
                picture: 0,
                adlibs: Vec::new(),
                page: PagePlan::default(),
                heavy: false,
            });
            t += span;
            i += 1;
        }
    }
}

/// The idea a group of lines is most about.
fn dominant(meanings: &[Meaning]) -> Option<(Idea, f32)> {
    let mut scores: HashMap<Idea, f32> = HashMap::new();
    for m in meanings {
        if let Some((idea, w)) = m.main {
            *scores.entry(idea).or_default() += w;
        }
    }
    scores
        .into_iter()
        .filter(|(idea, _)| !matches!(idea, Idea::Number | Idea::Small | Idea::Up | Idea::Down))
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| format!("{:?}", b.0).cmp(&format!("{:?}", a.0))))
}

/// Gives rhyming line endings (and strong words) the same group, so a page can colour them.
fn rhyme(words: &mut [Word], breaks: &[u16]) {
    let mut ends: Vec<usize> = breaks
        .iter()
        .filter_map(|&b| (b as usize).checked_sub(1))
        .collect();
    if !words.is_empty() {
        ends.push(words.len() - 1);
    }
    let mut candidates: Vec<usize> = ends.clone();
    for (i, w) in words.iter().enumerate() {
        if w.emphasis && !candidates.contains(&i) {
            candidates.push(i);
        }
    }
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for &i in &candidates {
        if let Some(key) = lexicon::rhyme_key(&words[i].text) {
            groups.entry(key).or_default().push(i);
        }
    }
    let mut keyed: Vec<(String, Vec<usize>)> =
        groups.into_iter().filter(|(_, v)| v.len() >= 2).collect();
    keyed.sort_by(|a, b| a.1[0].cmp(&b.1[0]));
    for (g, (_, members)) in keyed.into_iter().enumerate() {
        for i in members {
            words[i].rhyme = (g % 3) as u8 + 1;
        }
    }
}

/// How long the song's name is on before something else is, in seconds.
const TITLE: f32 = 5.2;

/// The start of a bar near `t`, no farther off than `reach`.
fn bar_near(music: &Music, t: f32, reach: f32) -> Option<f32> {
    let near = |x: &f32| (x - t).abs();
    music.downbeats.iter().filter_map(|&d| music.beats.get(d as usize)).copied().filter(|x| near(x) <= reach).min_by(|a, b| near(a).total_cmp(&near(b)))
}

/// Where to cut near `t`: on the start of a bar, or else on a beat.
fn beat_near(music: &Music, t: f32, bar: f32) -> Option<f32> {
    bar_near(music, t, bar * 0.3).or_else(|| {
        let i = music.beats.partition_point(|b| *b < t);
        let near = [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|k| music.beats.get(k)).copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))?;
        ((near - t).abs() < bar * 0.25).then_some(near)
    })
}

/// Shots in order, never overlapping, words inside their shots; scenes cover the song.
/// Where a run of short lines sung in quick succession, starting at line `i`, ends; `i + 1`
/// when there is no such run.
fn short_run(lines: &[Line], i: usize, end: usize) -> usize {
    let short = |l: &Line| (1..=3).contains(&l.words.len()) && !l.spelled.iter().any(|&s| s > 0) && !l.heavy;
    if !short(&lines[i]) {
        return i + 1;
    }
    let mut j = i + 1;
    let mut words = lines[i].words.len();
    while j < end
        && j - i < 6
        && short(&lines[j])
        && lines[j].start - lines[j - 1].start <= 1.8
        && words + lines[j].words.len() <= 12
    {
        words += lines[j].words.len();
        j += 1;
    }
    j
}

fn tidy(film: &mut Film) {
    film.shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    let duration = film.duration;
    let n = film.shots.len();
    for i in 0..n {
        let next = film.shots.get(i + 1).map_or(duration, |s| s.start);
        let shot = &mut film.shots[i];
        // Hold each shot until the next unless a gap is meant for an interlude.
        if next - shot.end < 3.5 || i + 1 == n {
            shot.end = next.max(shot.end.min(next));
        }
        shot.end = shot.end.min(next).max(shot.start + 0.05);
        for w in shot.words.iter_mut() {
            w.at = w.at.clamp(shot.start, shot.end);
        }
    }
    film.scenes.sort_by(|a, b| a.start.total_cmp(&b.start));
    if let Some(first) = film.scenes.first_mut() {
        first.start = 0.0;
    }
    let m = film.scenes.len();
    for i in 0..m {
        let next = film.scenes.get(i + 1).map_or(duration, |s| s.start);
        film.scenes[i].end = next.max(film.scenes[i].start);
    }
    if film.scenes.is_empty() {
        film.scenes.push(Scene {
            start: 0.0,
            end: duration,
            role: Role::Intro,
            back: Back::Solid,
            picture: 0,
            tone: Tone::Base,
            particles: Particles::None,
            motif: None,
            energy: 0.4,
            seed: 1,
            enter: Transition::Cut,
            repeat: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::LyricLine;

    fn payload(lines: &[(u64, &str)]) -> LyricsPayload {
        LyricsPayload {
            track_id: "x".into(),
            status: LyricsStatus::Synced,
            lines: lines
                .iter()
                .map(|(ms, text)| LyricLine {
                    start_ms: *ms,
                    end_ms: 0,
                    text: text.to_string(),
                    words: Vec::new(),
                })
                .collect(),
        }
    }

    fn input<'a>(lyrics: &'a LyricsPayload, duration: f32) -> FilmInput<'a> {
        FilmInput {
            track_id: "abc",
            title: "Love Me Now",
            artist: "Somebody",
            album: "Album",
            duration,
            lyrics,
            cover: None,
            analysis: None,
            hearing: None,
            genres: &[],
            about: &genre::NOBODY,
            pictures: &[],
            look: None,
            explicit: false,
        }
    }

    #[test]
    fn whoever_sings_is_only_seen_where_that_is_for_them() {
        // Words of mine, no song's.
        let sweet = payload(&[(8_000, "paper satellites over the harbour"), (12_000, "wave until the morning"), (16_000, "every window is a star")]);
        let grim = payload(&[(8_000, "murder them all"), (12_000, "slit every throat and dismember the corpse"), (16_000, "behead the king, entrails on the floor")]);
        let seen = |lyrics: &LyricsPayload, title: &str, artist: &str| {
            let film = direct(&FilmInput { title, artist, ..input(lyrics, 40.0) });
            (film.voices, film.theme)
        };
        assert_eq!(seen(&sweet, "Paper Satellite", "Somebody, Hatsune Miku"), (vec![Singer::Miku], None));
        assert_eq!(seen(&sweet, "Paper Satellite", "Hatsune Miku, Kasane Teto"), (vec![Singer::Miku, Singer::Teto], None));
        assert_eq!(seen(&sweet, "Paper Satellite", "Somebody"), (Vec::new(), None));
        // Such words are not theirs to sing, and the pizzeria has a band of its own.
        assert_eq!(seen(&grim, "Paper Satellite", "Somebody, Hatsune Miku"), (Vec::new(), None));
        assert_eq!(seen(&sweet, "Paper Satellite (FNAF Song)", "Somebody, Hatsune Miku"), (Vec::new(), Some(Theme::NightShift)));
    }

    #[test]
    fn plans_a_film_with_chorus_title_and_interludes() {
        let lyrics = payload(&[
            (8_000, "I been runnin' through the city lights"),
            (11_000, "Never stoppin' for the red"),
            (14_000, "Love me now"),
            (17_000, "Love me now"),
            (40_000, "Every night I think about you"),
            (43_000, "Love me now"),
        ]);
        let film = direct(&input(&lyrics, 60.0));
        assert_eq!(film.version, FILM_VERSION);
        assert!(film.synced);
        assert_eq!(film.shots[0].layout, Layout::Title);
        assert!(film.shots.iter().any(|s| s.layout == Layout::Interlude));
        let chorus: Vec<_> = film
            .shots
            .iter()
            .filter(|s| s.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>() == ["Love", "me", "now"])
            .collect();
        assert_eq!(chorus.len(), 3);
        // A repeated line keeps its design.
        assert!(chorus.windows(2).all(|w| w[0].layout == w[1].layout && w[0].seed == w[1].seed));
        assert_eq!(chorus[2].repeat, 2);
        // Shots are in order and do not overlap; words are timed inside their shots.
        for w in film.shots.windows(2) {
            assert!(w[0].start <= w[1].start);
            assert!(w[0].end <= w[1].start + 0.001, "{:?} {:?}", w[0].end, w[1].start);
        }
        for shot in &film.shots {
            for word in &shot.words {
                assert!(word.at >= shot.start - 0.001 && word.at <= shot.end + 0.001);
            }
        }
        // The time nobody sings is cut into takes, one straight after the other.
        let quiet: Vec<_> = film.shots.iter().filter(|s| s.layout == Layout::Interlude && s.start > 18.0 && s.end <= 40.0).collect();
        assert!(quiet.len() >= 3, "{} takes", quiet.len());
        assert!(quiet.iter().all(|s| (0.8..7.5).contains(&(s.end - s.start))), "{:?}", quiet.iter().map(|s| s.end - s.start).collect::<Vec<_>>());
        assert!(quiet.windows(2).all(|w| (w[1].start - w[0].end).abs() < 0.01 && w[0].seed != w[1].seed));
        assert!((quiet.last().unwrap().end - 40.0).abs() < 0.3);
        // Scenes cover the song.
        assert_eq!(film.scenes[0].start, 0.0);
        assert!((film.scenes.last().unwrap().end - 60.0).abs() < 1e-3);
        // Deterministic.
        let again = direct(&input(&lyrics, 60.0));
        assert_eq!(
            serde_json::to_string(&film).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[test]
    fn cuts_fall_on_bars() {
        let music = Music {
            beats: (0..64).map(|i| 1.0 + i as f32 * 0.5).collect(),
            downbeats: (0..16).map(|i| i * 4).collect(),
            ..Music::default()
        };
        // A bar where one is near, else a beat, else nothing.
        assert_eq!(beat_near(&music, 5.3, 2.0), Some(5.0));
        assert_eq!(beat_near(&music, 6.1, 2.0), Some(6.0));
        assert_eq!(beat_near(&music, 80.0, 2.0), None);
        assert_eq!(bar_near(&music, 6.2, 0.9), Some(7.0));
        assert_eq!(beat_near(&Music::default(), 5.0, 2.0), None);
    }

    #[test]
    fn fast_verses_become_pages_and_choruses_keep_their_scene() {
        let mut lines = Vec::new();
        let verses = [
            [
                "I been movin through the city with the fire in my chest and a monster on my back",
                "Every second on the clock is a reminder that the money never sleeps and neither do I",
                "Ten toes on the pavement and I'm racing every shadow that I ever left behind",
                "Pull up with the thunder in the trunk and the lightning in the rearview mirror",
            ],
            [
                "Second verse and I'm still standing on the corner where they told me I would fall",
                "Counting every single blessing like a gambler with a pocket full of dice and a prayer",
                "Midnight on the freeway and the radio is playing every record that we made",
                "Never looking back because the past is just a ghost that only whispers when I'm tired",
            ],
        ];
        let mut t = 5_000u64;
        for (round, verse) in verses.iter().enumerate() {
            for &line in verse {
                lines.push((t, line));
                t += 3_000;
            }
            for _ in 0..2 {
                lines.push((t, "Fire, monster, fire, thunder"));
                t += 2_500;
                lines.push((t, "Burn it down tonight"));
                t += 2_500;
            }
            t += 1_000 * round as u64;
        }
        let lyrics = payload(&lines);
        let film = direct(&input(&lyrics, t as f32 / 1000.0 + 10.0));
        let pages: Vec<_> = film
            .shots
            .iter()
            .filter(|s| matches!(s.layout, Layout::Flow | Layout::Wall))
            .collect();
        assert!(!pages.is_empty(), "fast lines make pages");
        // Lines this long get a page each, so the screen keeps moving.
        assert!(pages.iter().all(|p| p.breaks.is_empty()), "a long line is a page of its own");
        // The chorus scene comes back as it was.
        let choruses: Vec<_> = film.scenes.iter().filter(|s| s.role == Role::Chorus).collect();
        assert!(choruses.len() >= 2);
        assert_eq!(choruses[0].back, choruses[1].back);
        assert_eq!(choruses[0].seed, choruses[1].seed);
        assert_eq!(choruses[1].repeat, 1);
        // The fire line brought a pictogram along.
        let hook = film
            .shots
            .iter()
            .find(|s| s.words.first().is_some_and(|w| w.text.starts_with("Fire")))
            .unwrap();
        assert!(hook.words.iter().any(|w| w.fx != Fx::None));
    }

    #[test]
    fn films_without_lyrics_still_fill_the_song() {
        let lyrics = LyricsPayload {
            track_id: "x".into(),
            status: LyricsStatus::Missing,
            lines: Vec::new(),
        };
        let film = direct(&input(&lyrics, 90.0));
        assert!(!film.synced);
        assert!(film.shots.last().unwrap().end > 80.0);
        assert!(!film.scenes.is_empty());
    }

    #[test]
    fn genres_steer_the_look() {
        let lyrics = payload(&[(5_000, "Grave digger in the dark")]);
        let genres = vec!["dark trap".to_string(), "underground hip hop".to_string()];
        let mut gothic = 0;
        for id in 0..12 {
            let id = format!("track{id}");
            let film = direct(&FilmInput {
                track_id: &id,
                genres: &genres,
                ..input(&lyrics, 30.0)
            });
            if film.look == Look::Gothic {
                gothic += 1;
            }
        }
        assert!(gothic >= 9, "{gothic}");
    }

    #[test]
    fn asides_and_word_timing() {
        let lyrics = payload(&[(1_000, "Run it back (run it back) one more time"), (6_000, "end")]);
        let film = direct(&input(&lyrics, 10.0));
        let shot = film.shots.iter().find(|s| s.words.len() == 9).unwrap();
        let asides: Vec<bool> = shot.words.iter().map(|w| w.aside).collect();
        assert_eq!(asides, [false, false, false, true, true, true, false, false, false]);
        for w in shot.words.windows(2) {
            assert!(w[1].at > w[0].at);
        }
    }

    #[test]
    fn brackets_are_found_in_scripts_without_spaces() {
        assert_eq!(bracketed("夜の街（夜の街）"), ["夜の街", "(夜の街)"]);
        assert_eq!(bracketed("雨(雨)が"), ["雨", "(雨)", "が"]);
        assert_eq!(bracketed("（ねえ、ねえ）歌ってよ"), ["(ねえ、ねえ)", "歌ってよ"]);
        assert_eq!(bracketed("word(s)"), ["word(s)"]);
        assert_eq!(bracketed("「雨」"), ["「雨」"]);
        let lyrics = payload(&[(1_000, "窓の明かりが揺れて（揺れて）消えない"), (6_000, "おやすみ")]);
        let film = direct(&input(&lyrics, 10.0));
        let shot = &film.shots.iter().find(|s| s.words.len() > 3).unwrap();
        let aside: String = shot.words.iter().filter(|w| w.aside).map(|w| w.text.as_str()).collect();
        assert_eq!(aside, "(揺れて)");
        assert!(!shot.words[0].aside && !shot.words[shot.words.len() - 1].aside);
    }

    #[test]
    fn a_long_answer_has_a_line_of_its_own() {
        let mut lyrics = payload(&[
            (1_000, "Paper boats, are you coming over? (Easy now, I only have to find the other shoe)"),
            (9_000, "Out along the gutter (gutter) and away (and away)"),
            (13_000, "(I can see you from the kitchen window)"),
            (17_000, "Hey (never going to let you out of my sight) hey hey"),
            (23_000, "end of it all"),
        ]);
        let film = direct(&input(&lyrics, 30.0));
        let at = |film: &Film, first: &str| film.shots.iter().find(|s| s.words.first().is_some_and(|w| w.text.contains(first))).cloned().unwrap_or_else(|| panic!("no line begins with {first}"));
        let (asks, says) = (at(&film, "Paper"), at(&film, "Easy"));
        assert_eq!((asks.words.len(), says.words.len()), (6, 9 + 1));
        assert!(!asks.answers() && says.answers() && asks.adlibs.is_empty());
        assert!(asks.start == 1.0 && says.start > 2.5 && says.start < 5.0, "{}", says.start);
        assert!((asks.end - says.start).abs() < 0.01 && says.words.iter().all(|w| w.at >= says.start && w.at < 9.0));
        assert!(says.words.iter().any(|w| w.emphasis), "it has words that matter");
        assert_eq!(says.lead().count(), says.words.len());
        // The end of a line once more stays with it.
        let echo = at(&film, "Out");
        assert_eq!(echo.lead().count() + echo.words.iter().filter(|w| w.aside).count() + echo.adlibs.len(), 9);
        assert_eq!(echo.lead().count(), 6);
        // A line all in brackets is one, not something thrown in over the line before.
        assert!(at(&film, "(I").answers());
        // A single word before it goes with it.
        let hey = at(&film, "Hey");
        assert!(hey.answers() && hey.words.len() == 10, "{:?}", hey.words);
        assert_eq!(at(&film, "hey").words.len(), 2);

        // Where the song itself was heard, it begins when it is sung.
        lyrics.lines[0].words = vec![None; 15];
        lyrics.lines[0].words[6] = Some(5_200);
        let film = direct(&input(&lyrics, 30.0));
        assert!((at(&film, "Easy").start - 5.2).abs() < 0.01);
        // Not when there is no time for it.
        let quick = payload(&[(1_000, "Paper boats are over (easy now I only have to find)"), (2_500, "end of it all")]);
        let film = direct(&input(&quick, 10.0));
        assert!(film.shots.iter().all(|s| !s.answers()));
    }

    #[test]
    fn words_heard_sung_keep_their_moment() {
        let mut lyrics = payload(&[(1_000, "Paper boats along the gutter run"), (7_000, "end")]);
        // Heard: "Paper" late, "gutter" much later than an even spread would put it, "run" not heard.
        lyrics.lines[0].words = vec![Some(1_400), None, Some(2_100), None, Some(4_600), None];
        let film = direct(&input(&lyrics, 10.0));
        let shot = film.shots.iter().find(|s| s.words.iter().any(|w| w.text == "gutter")).unwrap();
        let at: Vec<f32> = shot.words.iter().map(|w| w.at).collect();
        assert!((at[0] - 1.4).abs() < 0.01, "{at:?}");
        assert!((at[2] - 2.1).abs() < 0.01, "{at:?}");
        assert!((at[4] - 4.6).abs() < 0.01, "{at:?}");
        assert!(at[1] > at[0] && at[1] < at[2], "{at:?}");
        assert!(at[3] > at[2] && at[3] < at[4], "{at:?}");
        assert!(at[5] > at[4], "{at:?}");
        // Words before the first heard one end at it.
        let mut times = vec![0.0; 3];
        place_between_heard(&mut times, &[None, None, Some(2.0)], &[1.0, 1.0, 1.0], 2.0, 4.0);
        assert!(times[0] < times[1] && times[1] < 2.0 && times[2] == 2.0, "{times:?}");
    }

    #[test]
    fn adlibs_ride_over_the_line_they_answer() {
        let lyrics = payload(&[
            (1_000, "I been walking with the dead since seventeen (yeah)"),
            (4_000, "(Ayy, ayy)"),
            (5_000, "Uh, every single dollar came at twice the cost"),
            (9_000, "Hood up in the rain, nobody see me"),
            (13_000, "end of it all"),
        ]);
        let film = direct(&input(&lyrics, 20.0));
        let first = film
            .shots
            .iter()
            .find(|s| s.words.first().is_some_and(|w| w.text == "I"))
            .unwrap();
        // The bracketed call left the line for the ad-libs, and so did the line of calls.
        assert!(first.words.iter().all(|w| !w.text.contains("yeah")));
        let calls: Vec<&str> = first.adlibs.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(calls, ["(yeah)", "(Ayy,", "ayy)"]);
        assert!(film.shots.iter().all(|s| s.words.first().is_none_or(|w| !w.text.starts_with("(Ayy"))));
        // A call before a comma at the start of a line goes too.
        let dollar = film
            .shots
            .iter()
            .find(|s| s.words.iter().any(|w| w.text == "dollar"))
            .unwrap();
        assert_eq!(dollar.words[0].text, "every");
        assert_eq!(dollar.adlibs[0].text, "Uh,");
    }

    #[test]
    fn words_spelled_out_come_a_letter_at_a_time() {
        let lyrics = payload(&[
            (1_000, "G-R-E-Y, G-R-E-Y"),
            (5_000, "G R E Y, we the ones they fear"),
            (9_000, "Talking to the night like it owes me"),
        ]);
        let film = direct(&input(&lyrics, 15.0));
        let chant = &film.shots.iter().find(|s| (s.start - 1.0).abs() < 0.01).unwrap();
        assert_eq!(chant.layout, Layout::Spell);
        let letters: String = chant.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(letters, "GREYGREY");
        let groups: Vec<u8> = chant.words.iter().map(|w| w.spelled).collect();
        assert_eq!(groups, [1, 1, 1, 1, 2, 2, 2, 2]);
        for w in chant.words.windows(2) {
            assert!(w[1].at > w[0].at, "each letter has its own moment");
        }
        let spaced = &film.shots.iter().find(|s| (s.start - 5.0).abs() < 0.01).unwrap();
        assert_eq!(spaced.layout, Layout::Spell);
        assert_eq!(spaced.words.iter().filter(|w| w.spelled == 1).count(), 4);
        assert_eq!(spaced.words.iter().filter(|w| w.spelled == 0).count(), 5);
        // Plain capitals are not spelling.
        assert_eq!(spelled_out("I'M"), None);
        assert_eq!(spelled_out("x-ray"), None);
        assert_eq!(spelled_out("U.S.A."), Some(vec!["U".into(), "S".into(), "A".into()]));
    }

    #[test]
    fn an_intro_is_set_apart_and_the_beat_lands() {
        let lyrics = payload(&[
            (1_500, "They told me the city sleeps but it never does"),
            (6_000, "It just waits for the ones who stay up"),
            (11_000, "I been walking with the dead since seventeen"),
            (14_000, "Hood up in the rain nobody see me"),
            (17_000, "Candles in the window for the ones I lost"),
        ]);
        let mut music = Music {
            source: Source::Audio,
            tempo: 120.0,
            ..Music::default()
        };
        let (beats, downbeats) = music::grid(0.5, 0.0, 30.0);
        music.beats = beats;
        music.downbeats = downbeats;
        let hearing = Hearing {
            music,
            feel: Feel::default(),
            sections: Vec::new(),
            key: None,
            clarity: 0.9,
            intro_end: Some(10.6),
            coverage: 1.0,
        };
        let film = direct(&FilmInput {
            hearing: Some(&hearing),
            ..input(&lyrics, 30.0)
        });
        let sung: Vec<&Shot> = film.shots.iter().filter(|s| !s.words.is_empty() && s.start > 1.0).collect();
        assert_eq!(sung[0].layout, Layout::Subtitle);
        assert_eq!(sung[1].layout, Layout::Subtitle);
        assert_ne!(sung[2].layout, Layout::Subtitle);
        assert!(matches!(sung[2].enter, Enter::Flash | Enter::Punch));
        assert!(film.music.hits.iter().any(|&h| (h - 10.6).abs() < 0.01));
        assert!(film.scenes.iter().any(|s| s.role == Role::Intro));
    }

    #[test]
    fn pictograms_come_from_things_not_turns_of_phrase() {
        let lyrics = payload(&[
            (1_000, "I see the time slipping up and down again"),
            (5_000, "Set the whole world on fire"),
            (9_000, "Lone wolf running through the night"),
        ]);
        let film = direct(&input(&lyrics, 15.0));
        let shot_of = |word: &str| {
            film.shots
                .iter()
                .find(|s| s.words.iter().any(|w| w.text == word))
                .unwrap()
        };
        assert_eq!(shot_of("slipping").icon, None);
        assert_eq!(lexicon::icon_for("fire"), Some('🔥'));
        assert_eq!(lexicon::icon_for("burning"), None);
        assert_eq!(lexicon::icon_for("see"), None);
        assert_eq!(lexicon::icon_for("time"), None);
        assert!(lexicon::icon_for("wolf").is_some());
    }

    #[test]
    fn pictures_stay_with_their_word_and_keep_their_distance() {
        let lyrics = payload(&[
            (1_000, "Got your heart in my hands tonight"),
            (5_000, "With your heart in my hands tonight"),
            (9_000, "Got your heart in my hands tonight"),
            (13_000, "With your heart in my hands tonight"),
            (17_000, "Thank god I never lost the key"),
            (21_000, "Low key I kept the diamonds anyway"),
        ]);
        let film = direct(&input(&lyrics, 30.0));
        let shown: Vec<&Shot> = film.shots.iter().filter(|s| s.icon.is_some()).collect();
        assert!(!shown.is_empty());
        for s in &shown {
            assert_eq!(s.words.iter().filter(|w| w.icon).count(), 1);
        }
        for pair in shown.windows(2) {
            assert!(pair[1].start - pair[0].start >= 12.0);
        }
        let words = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert!(lexicon::idiom_at(&words("Thank god I never lost the key"), 1));
        assert!(lexicon::idiom_at(&words("Low key I kept the diamonds"), 0));
        assert!(lexicon::idiom_at(&words("Low key I kept the diamonds"), 1));
        assert!(!lexicon::idiom_at(&words("I never lost the key"), 4));
        let low_key = film.shots.iter().find(|s| s.words.iter().any(|w| w.text == "diamonds")).unwrap();
        assert!(!low_key.words.iter().any(|w| w.icon && w.text == "key"));
    }
}
