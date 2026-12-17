//! The director: reads a song's words, timing, title and cover once, and plans a film. Chorus
//! lines are found by repetition, emphasis by what a word is and where it sits, the look by
//! the cover's colours and a few words in the title and lyrics.

use std::collections::HashMap;

use super::film::*;
use crate::{
    cover::Cover,
    ipc::{LyricsPayload, LyricsStatus},
};

pub struct FilmInput<'a> {
    pub track_id: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub duration: f32,
    pub lyrics: &'a LyricsPayload,
    pub cover: Option<&'a Cover>,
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

pub(crate) const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "of", "to", "in", "on", "at", "by", "for", "with",
    "from", "up", "down", "out", "is", "am", "are", "was", "were", "be", "been", "it", "its",
    "it's", "i", "i'm", "me", "my", "you", "your", "you're", "we", "us", "our", "they", "them",
    "he", "she", "him", "her", "his", "this", "that", "these", "those", "so", "as", "just", "do",
    "don't", "did", "can", "can't", "will", "would", "could", "should", "oh", "yeah", "ooh", "ah",
    "uh", "na", "la", "da", "got", "get", "gonna", "wanna", "like", "all", "no", "not", "what",
    "when", "where", "who", "how", "there", "here", "then", "than", "too", "into", "i'll", "i've",
    "i'd", "we're", "they're", "ain't", "cause", "'cause", "let", "let's",
];

const STRONG: &[&str] = &[
    "love",
    "never",
    "forever",
    "always",
    "fire",
    "heart",
    "dream",
    "dreams",
    "night",
    "baby",
    "heaven",
    "hell",
    "god",
    "die",
    "alive",
    "money",
    "kill",
    "free",
    "home",
    "wild",
    "crazy",
    "stars",
    "sun",
    "moon",
    "gone",
    "lost",
    "run",
    "rain",
    "cold",
    "gold",
    "high",
    "fly",
    "dance",
    "light",
    "lights",
    "blood",
    "time",
    "world",
    "goodbye",
    "remember",
    "again",
    "mine",
    "nothing",
    "everything",
    "tonight",
    "summer",
    "devil",
    "angel",
    "ghost",
    "king",
    "queen",
];

const NIGHT_WORDS: &[&str] = &[
    "night", "midnight", "neon", "dark", "city", "lights", "moon", "stars", "late", "drive",
    "club", "electric", "glow", "shadow", "dream",
];
const WARM_WORDS: &[&str] = &[
    "summer", "sun", "love", "flower", "flowers", "garden", "sweet", "honey", "beach", "bloom",
];
const ZINE_WORDS: &[&str] = &[
    "paper", "write", "letter", "notes", "punk", "school", "kid", "kids", "skate", "diary",
];
const BLACKLETTER_WORDS: &[&str] = &[
    "god", "heaven", "hell", "king", "queen", "devil", "angel", "holy", "church", "sin", "pray",
    "grave", "crown",
];

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn clean_word(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_lowercase()
}

fn syllables(word: &str) -> f32 {
    let mut count = 0;
    let mut previous = false;
    for c in word.to_lowercase().chars() {
        let vowel = matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
        if vowel && !previous {
            count += 1;
        }
        previous = vowel;
    }
    if word.to_lowercase().ends_with('e') && count > 1 {
        count -= 1;
    }
    // Words without Latin vowels (other scripts) count by characters.
    if count == 0 {
        count = (word.chars().count() / 2).max(1);
    }
    count as f32
}

struct Line {
    start: f32,
    end: f32,
    text: String,
    words: Vec<String>,
    key: String,
}

pub fn direct(input: &FilmInput) -> Film {
    let seed = hash(input.track_id) ^ hash(input.title).rotate_left(17);
    let mut rng = Rng::new(seed);
    let duration = input.duration.max(1.0);

    // Lines with their real extent.
    let synced = input.lyrics.status == LyricsStatus::Synced;
    let mut lines: Vec<Line> = Vec::new();
    if synced {
        let raw: Vec<_> = input
            .lyrics
            .lines
            .iter()
            .filter(|l| {
                let t = l.text.trim();
                !t.is_empty() && t != "♪" && !t.chars().all(|c| !c.is_alphanumeric())
            })
            .collect();
        for (i, line) in raw.iter().enumerate() {
            let start = line.start_ms as f32 / 1000.0;
            let next = raw
                .get(i + 1)
                .map(|n| n.start_ms as f32 / 1000.0)
                .unwrap_or(duration);
            let words: Vec<String> = line.text.split_whitespace().map(String::from).collect();
            let natural = words.len() as f32 * 0.55 + 2.2;
            let end = if line.end_ms > line.start_ms {
                (line.end_ms as f32 / 1000.0).min(next)
            } else {
                next.min(start + natural)
            };
            lines.push(Line {
                start,
                end: end.max(start + 0.4),
                key: normalize(&line.text),
                text: line.text.trim().to_string(),
                words,
            });
        }
    }

    // Repetition marks the chorus.
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for line in &lines {
        if line.words.len() >= 2 {
            *counts.entry(line.key.as_str()).or_default() += 1;
        }
    }
    let chorus: Vec<bool> = lines
        .iter()
        .map(|l| counts.get(l.key.as_str()).copied().unwrap_or(0) >= 2)
        .collect();

    let all_text = format!(
        "{} {} {}",
        input.title,
        input.album,
        lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    )
    .to_lowercase();
    let style = choose_style(input.cover, &all_text, &mut rng);
    let palette = make_palette(input.cover, style, &mut rng);
    let faces = faces_for(style);
    let title_words: Vec<String> = input.title.split_whitespace().map(clean_word).collect();

    let mut shots: Vec<Shot> = Vec::new();
    let first_start = lines.first().map_or(duration, |l| l.start);

    // The title before the first line.
    if first_start > 2.0 || lines.is_empty() {
        let end = if lines.is_empty() {
            duration.min(12.0)
        } else {
            first_start
        };
        shots.push(title_shot(input, 0.0, end, style, &faces, &mut rng));
        if lines.is_empty() {
            // No timed words: the title and names take turns.
            fill_without_lyrics(&mut shots, input, end, duration, style, &faces, &mut rng);
        }
    }

    let mut last_kind_for: HashMap<String, Kind> = HashMap::new();
    let mut recent: Vec<Kind> = Vec::new();
    let mut in_chorus = false;
    let line_count = lines.len().max(1);
    for (i, line) in lines.iter().enumerate() {
        // A pause before this line becomes an interlude.
        let gap_from = shots.last().map_or(0.0, |s| s.end);
        if line.start - gap_from > 3.5 {
            shots.push(interlude(gap_from, line.start, style, &palette, &mut rng));
        } else if let Some(last) = shots.last_mut() {
            // Hold the previous shot until this line starts.
            if line.start > last.end {
                last.end = line.start;
            }
        }

        let is_chorus = chorus[i];
        let chorus_start = is_chorus && !in_chorus;
        in_chorus = is_chorus;
        let progress = i as f32 / line_count as f32;
        let span = (line.end - line.start).max(0.4);
        let density = (line.words.len() as f32 / span / 3.5).min(1.0);
        let shout = line.text.contains('!')
            || line
                .text
                .chars()
                .filter(|c| c.is_alphabetic())
                .all(|c| c.is_uppercase());
        let energy = ((if is_chorus { 0.72 } else { 0.4 })
            + density * 0.18
            + progress * 0.12
            + if shout { 0.15 } else { 0.0 })
        .clamp(0.0, 1.0);

        let words = time_words(line, &title_words);
        let kind = match last_kind_for.get(&line.key) {
            // A repeated line keeps its look, like a motif.
            Some(kind) if is_chorus => *kind,
            _ => choose_kind(&words, style, is_chorus, &recent, &mut rng),
        };
        last_kind_for.insert(line.key.clone(), kind);
        recent.push(kind);
        if recent.len() > 3 {
            recent.remove(0);
        }

        let back = choose_back(style, kind, is_chorus, &mut rng);
        let enter = if chorus_start {
            if rng.chance(0.5) {
                Enter::Flash
            } else {
                Enter::Wipe
            }
        } else if is_chorus && rng.chance(0.3) {
            Enter::Shake
        } else if rng.chance(0.25) {
            Enter::Zoom
        } else {
            Enter::Cut
        };
        let face = face_for(kind, &faces, &words, style, &mut rng);
        let (ink, accent) = slots_for(style, back, is_chorus, &mut rng);
        shots.push(Shot {
            start: line.start,
            end: line.end,
            kind,
            words,
            seed: rng.next_u64() as u32,
            energy,
            chorus: is_chorus,
            back,
            enter,
            face,
            ink,
            accent,
        });
    }

    // After the last line.
    if let Some(last) = shots.last().map(|s| s.end) {
        if synced && duration - last > 3.5 {
            shots.push(interlude(last, duration, style, &palette, &mut rng));
        } else if let Some(shot) = shots.last_mut() {
            shot.end = shot.end.max(duration.min(shot.end + 4.0));
        }
    }

    Film {
        version: FILM_VERSION,
        track_id: input.track_id.to_string(),
        title: input.title.to_string(),
        artist: input.artist.to_string(),
        album: input.album.to_string(),
        duration,
        style,
        palette,
        faces,
        shots,
        synced: synced && !lines.is_empty(),
    }
}

/// Each word's moment, spread over the line by syllables, and which words carry weight.
fn time_words(line: &Line, title_words: &[String]) -> Vec<Word> {
    let span = (line.end - line.start).max(0.3);
    let sung = (span * 0.85).min(line.words.len() as f32 * 0.42 + 0.6);
    let weights: Vec<f32> = line.words.iter().map(|w| syllables(w) + 0.6).collect();
    let total: f32 = weights.iter().sum::<f32>().max(0.001);
    let mut at = line.start;
    let mut words = Vec::with_capacity(line.words.len());
    // Emphasis: up to two words that matter.
    let mut scored: Vec<(usize, f32)> = line
        .words
        .iter()
        .enumerate()
        .map(|(i, raw)| {
            let w = clean_word(raw);
            let mut score = w.chars().count() as f32 * 0.6;
            if STOPWORDS.contains(&w.as_str()) {
                score -= 8.0;
            }
            if STRONG.contains(&w.as_str()) {
                score += 3.0;
            }
            if title_words.contains(&w) {
                score += 2.5;
            }
            if raw.chars().filter(|c| c.is_alphabetic()).count() > 1
                && raw
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .all(|c| c.is_uppercase())
            {
                score += 3.0;
            }
            if line.words.iter().filter(|o| clean_word(o) == w).count() > 1 {
                score += 1.5;
            }
            // The end of a line lands.
            if i + 1 == line.words.len() {
                score += 1.0;
            }
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let picks = if line.words.len() >= 7 { 2 } else { 1 };
    let emphasis: Vec<usize> = scored
        .iter()
        .take(picks)
        .filter(|(_, s)| *s > 0.0)
        .map(|(i, _)| *i)
        .collect();
    for (i, raw) in line.words.iter().enumerate() {
        words.push(Word {
            text: raw.clone(),
            at,
            emphasis: emphasis.contains(&i),
        });
        at += sung * weights[i] / total;
    }
    words
}

fn choose_style(cover: Option<&Cover>, text: &str, rng: &mut Rng) -> Style {
    let (sat, luma) = cover.map(cover_stats).unwrap_or((0.3, 0.3));
    let count = |list: &[&str]| {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| list.contains(w))
            .count() as f32
    };
    let night = count(NIGHT_WORDS).min(6.0);
    let warm = count(WARM_WORDS).min(6.0);
    let zine = count(ZINE_WORDS).min(6.0);
    let mut weights = [
        (Style::CoverWorld, 1.0 + warm * 0.25 + sat * 1.5),
        (Style::TypeOnly, 0.6 + if sat < 0.15 { 2.0 } else { 0.0 }),
        (
            Style::NeonNight,
            0.5 + night * 0.35 + if luma < 0.28 { 1.4 } else { 0.0 },
        ),
        (
            Style::Zine,
            0.35 + zine * 0.4 + if luma > 0.62 { 0.9 } else { 0.0 },
        ),
    ];
    if cover.is_none() {
        weights[0].1 = 0.0;
    }
    rng.weighted(&weights)
}

/// Average saturation and brightness of the cover.
fn cover_stats(cover: &Cover) -> (f32, f32) {
    let image = &cover.backdrop;
    let mut sat: f32 = 0.0;
    let mut n: f32 = 0.0;
    for p in image.pixels() {
        let (_, s, _) = hsv([
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        ]);
        sat += s;
        n += 1.0;
    }
    ((sat / n.max(1.0)).clamp(0.0, 1.0), cover.luma)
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

/// Colours from the cover: a vivid one, a contrasting one, a highlight.
fn make_palette(cover: Option<&Cover>, style: Style, rng: &mut Rng) -> Palette {
    let mut candidates: Vec<([f32; 3], f32)> = Vec::new();
    let mut luma = 0.3;
    if let Some(cover) = cover {
        luma = cover.luma;
        // Bins of hue, saturation and value, weighted toward vivid colours.
        let image = cover
            .mips
            .iter()
            .find(|m| m.width() <= 64)
            .unwrap_or(&cover.backdrop);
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
            let c = [sum[0] / n, sum[1] / n, sum[2] / n];
            candidates.push((c, n));
        }
    }
    let vivid = |c: &[f32; 3], n: f32| {
        let (_, s, v) = hsv(*c);
        n.sqrt() * (0.15 + s * s) * (0.25 + v)
    };
    candidates.sort_by(|a, b| {
        vivid(&b.0, b.1)
            .partial_cmp(&vivid(&a.0, a.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Loud defaults when the cover has no colour to give.
    let fallback = [
        [0.94, 0.48, 0.63],
        [0.24, 0.33, 0.88],
        [0.88, 0.19, 0.17],
        [0.98, 0.84, 0.25],
    ];
    let mut hot = candidates
        .iter()
        .map(|c| c.0)
        .find(|c| hsv(*c).1 > 0.28 && hsv(*c).2 > 0.25)
        .unwrap_or(fallback[rng.below(3)]);
    let (hh, hs, hv) = hsv(hot);
    // Push it to read well as a flat colour.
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
    let pop = if hue_distance(hh, 52.0) > 40.0 {
        from_hsv(52.0 + rng.range(-8.0, 6.0), 0.78, 1.0)
    } else {
        from_hsv(hh + 180.0, 0.5, 1.0)
    };
    let darkest = candidates
        .iter()
        .map(|c| c.0)
        .min_by(|a, b| {
            hsv(*a)
                .2
                .partial_cmp(&hsv(*b).2)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or([0.04, 0.04, 0.05]);
    let (bg, ink, paper) = match style {
        Style::Zine => ([0.93, 0.9, 0.84], [0.07, 0.07, 0.08], [0.98, 0.96, 0.9]),
        Style::TypeOnly => ([0.035, 0.035, 0.04], [0.97, 0.96, 0.94], [0.97, 0.96, 0.94]),
        Style::NeonNight => {
            let (h, s, _) = hsv(darkest);
            (
                from_hsv(h, (s * 0.6).min(0.5), 0.07),
                [0.97, 0.96, 0.95],
                [0.97, 0.95, 0.9],
            )
        }
        Style::CoverWorld => {
            let (h, s, _) = hsv(darkest);
            (
                from_hsv(h, s.min(0.6), 0.1),
                [0.98, 0.97, 0.95],
                [0.97, 0.95, 0.88],
            )
        }
    };
    Palette {
        bg,
        ink,
        paper,
        hot,
        cool,
        pop,
        luma,
    }
}

fn faces_for(style: Style) -> Faces {
    match style {
        Style::CoverWorld => Faces {
            display: Face::Anton,
            label: Face::ArchivoBlack,
            script: Face::Pacifico,
            serif: Face::DmSerifItalic,
            mono: Face::SpaceMono,
        },
        Style::TypeOnly => Faces {
            display: Face::Poppins,
            label: Face::RubikMono,
            script: Face::Sacramento,
            serif: Face::DmSerif,
            mono: Face::SpaceMono,
        },
        Style::NeonNight => Faces {
            display: Face::BarlowCondensed,
            label: Face::Anton,
            script: Face::Sacramento,
            serif: Face::DmSerifItalic,
            mono: Face::SpaceMono,
        },
        Style::Zine => Faces {
            display: Face::Anton,
            label: Face::PermanentMarker,
            script: Face::PermanentMarker,
            serif: Face::YoungSerif,
            mono: Face::SpaceMono,
        },
    }
}

fn choose_kind(words: &[Word], style: Style, chorus: bool, recent: &[Kind], rng: &mut Rng) -> Kind {
    let n = words.len();
    let chars: usize = words.iter().map(|w| w.text.chars().count()).sum();
    let mut options: Vec<(Kind, f32)> = match n {
        0..=2 => vec![(Kind::Giant, 3.0), (Kind::Burst, 1.6), (Kind::Echo, 1.6)],
        3..=5 => vec![
            (Kind::Labels, 2.2),
            (Kind::Scatter, 1.8),
            (Kind::Echo, 1.4),
            (Kind::Giant, if chorus { 1.8 } else { 0.9 }),
            (Kind::Arc, if chars <= 22 { 1.3 } else { 0.0 }),
            (Kind::Neon, 1.0),
            (Kind::Blocks, if chorus { 1.6 } else { 0.5 }),
            (Kind::Burst, if chorus { 1.0 } else { 0.3 }),
            (Kind::Stack, 0.8),
        ],
        6..=9 => vec![
            (Kind::Stack, 2.2),
            (Kind::Labels, 1.4),
            (Kind::Typewriter, if chorus { 0.4 } else { 1.4 }),
            (Kind::Tile, if chorus { 2.0 } else { 0.3 }),
            (Kind::Scatter, 1.0),
            (Kind::Giant, if chorus { 1.0 } else { 0.4 }),
            (Kind::Neon, 0.6),
        ],
        _ => vec![
            (Kind::Stack, 2.4),
            (Kind::Typewriter, 1.6),
            (Kind::Tile, if chorus { 1.0 } else { 0.0 }),
        ],
    };
    for (kind, weight) in options.iter_mut() {
        let favoured = match style {
            Style::CoverWorld => matches!(
                kind,
                Kind::Labels | Kind::Giant | Kind::Scatter | Kind::Echo | Kind::Burst
            ),
            Style::TypeOnly => matches!(
                kind,
                Kind::Labels | Kind::Tile | Kind::Arc | Kind::Blocks | Kind::Giant
            ),
            Style::NeonNight => matches!(kind, Kind::Neon | Kind::Giant | Kind::Echo | Kind::Stack),
            Style::Zine => matches!(
                kind,
                Kind::Scatter | Kind::Typewriter | Kind::Labels | Kind::Stack
            ),
        };
        if favoured {
            *weight *= 1.8;
        }
        // Variety: the last few looks are less likely.
        if let Some(pos) = recent.iter().rev().position(|k| k == kind) {
            *weight *= [0.08, 0.35, 0.7][pos.min(2)];
        }
    }
    rng.weighted(&options)
}

fn choose_back(style: Style, kind: Kind, chorus: bool, rng: &mut Rng) -> Back {
    if kind == Kind::Neon {
        return Back::Night;
    }
    let options: Vec<(Back, f32)> = match style {
        Style::CoverWorld => {
            if chorus {
                vec![
                    (Back::Halftone, 1.5),
                    (Back::Split, 1.0),
                    (Back::Solid, 0.8),
                    (Back::Duotone, 1.2),
                ]
            } else {
                vec![(Back::Cover, 2.0), (Back::Duotone, 1.2), (Back::Solid, 0.5)]
            }
        }
        Style::TypeOnly => {
            if chorus {
                vec![
                    (Back::Solid, 1.6),
                    (Back::Split, 1.0),
                    (Back::Halftone, 0.4),
                ]
            } else {
                vec![(Back::Solid, 3.0), (Back::Split, 0.4)]
            }
        }
        Style::NeonNight => {
            if chorus {
                vec![
                    (Back::Night, 1.0),
                    (Back::Duotone, 1.0),
                    (Back::Halftone, 0.6),
                    (Back::Split, 0.4),
                ]
            } else {
                vec![(Back::Night, 2.0), (Back::Cover, 0.9), (Back::Solid, 0.5)]
            }
        }
        Style::Zine => {
            if chorus {
                vec![
                    (Back::Halftone, 1.4),
                    (Back::Paper, 1.0),
                    (Back::Split, 0.6),
                ]
            } else {
                vec![(Back::Paper, 2.4), (Back::Halftone, 0.6)]
            }
        }
    };
    rng.weighted(&options)
}

fn face_for(kind: Kind, faces: &Faces, words: &[Word], style: Style, rng: &mut Rng) -> Face {
    let gothic = words
        .iter()
        .any(|w| w.emphasis && BLACKLETTER_WORDS.contains(&clean_word(&w.text).as_str()));
    if gothic
        && matches!(style, Style::Zine | Style::NeonNight | Style::CoverWorld)
        && rng.chance(0.7)
    {
        return Face::Fraktur;
    }
    match kind {
        Kind::Giant | Kind::Echo | Kind::Burst | Kind::Blocks | Kind::Tile | Kind::Title => {
            faces.display
        }
        Kind::Labels | Kind::Arc => faces.label,
        Kind::Neon => faces.script,
        Kind::Typewriter => faces.mono,
        Kind::Scatter => {
            if rng.chance(0.5) {
                faces.label
            } else {
                faces.display
            }
        }
        Kind::Stack => {
            if rng.chance(0.6) {
                faces.display
            } else {
                faces.serif
            }
        }
        Kind::Interlude => faces.display,
    }
}

fn slots_for(style: Style, back: Back, chorus: bool, rng: &mut Rng) -> (Slot, Slot) {
    let light_back = matches!(back, Back::Paper);
    // Paper is light in every style; only the Zine's own ink is dark already.
    let ink = if light_back && !matches!(style, Style::Zine) {
        Slot::Bg
    } else {
        Slot::Ink
    };
    let accent = match style {
        Style::TypeOnly => *[Slot::Hot, Slot::Cool, Slot::Pop]
            .get(rng.below(3))
            .unwrap_or(&Slot::Hot),
        Style::NeonNight => {
            if rng.chance(0.5) {
                Slot::Hot
            } else {
                Slot::Cool
            }
        }
        _ => {
            if chorus && rng.chance(0.4) {
                Slot::Pop
            } else if rng.chance(0.6) {
                Slot::Hot
            } else {
                Slot::Cool
            }
        }
    };
    (ink, accent)
}

fn title_shot(
    input: &FilmInput,
    start: f32,
    end: f32,
    style: Style,
    faces: &Faces,
    rng: &mut Rng,
) -> Shot {
    let words: Vec<Word> = input
        .title
        .split_whitespace()
        .enumerate()
        .map(|(i, w)| Word {
            text: w.to_string(),
            at: start + 0.35 + i as f32 * 0.18,
            emphasis: i == 0,
        })
        .collect();
    Shot {
        start,
        end,
        kind: Kind::Title,
        words,
        seed: rng.next_u64() as u32,
        energy: 0.35,
        chorus: false,
        back: match style {
            Style::CoverWorld => Back::Cover,
            Style::NeonNight => Back::Night,
            Style::Zine => Back::Paper,
            Style::TypeOnly => Back::Solid,
        },
        enter: Enter::Cut,
        face: faces.display,
        ink: Slot::Ink,
        accent: Slot::Hot,
    }
}

fn interlude(start: f32, end: f32, style: Style, _palette: &Palette, rng: &mut Rng) -> Shot {
    Shot {
        start,
        end,
        kind: Kind::Interlude,
        words: Vec::new(),
        seed: rng.next_u64() as u32,
        energy: 0.3,
        chorus: false,
        back: match style {
            Style::CoverWorld => Back::Cover,
            Style::NeonNight => Back::Night,
            Style::Zine => Back::Halftone,
            Style::TypeOnly => Back::Solid,
        },
        enter: Enter::Cut,
        face: Face::Anton,
        ink: Slot::Ink,
        accent: Slot::Pop,
    }
}

/// Without timed lyrics: the title, artist and album take turns over the song.
fn fill_without_lyrics(
    shots: &mut Vec<Shot>,
    input: &FilmInput,
    from: f32,
    duration: f32,
    style: Style,
    faces: &Faces,
    rng: &mut Rng,
) {
    let names = [input.title, input.artist, input.album, input.title];
    let kinds = [
        Kind::Giant,
        Kind::Labels,
        Kind::Arc,
        Kind::Echo,
        Kind::Burst,
        Kind::Stack,
    ];
    let mut t = from;
    let mut i = 0;
    while t < duration - 1.0 {
        let span = rng.range(7.0, 11.0).min(duration - t);
        let text = names[i % names.len()];
        let words: Vec<Word> = text
            .split_whitespace()
            .enumerate()
            .map(|(k, w)| Word {
                text: w.to_string(),
                at: t + 0.3 + k as f32 * 0.4,
                emphasis: k == 0,
            })
            .collect();
        if words.is_empty() {
            break;
        }
        let kind = kinds[rng.below(kinds.len())];
        let back = choose_back(style, kind, i % 3 == 2, rng);
        let face = face_for(kind, faces, &words, style, rng);
        let (ink, accent) = slots_for(style, back, false, rng);
        shots.push(Shot {
            start: t,
            end: t + span,
            kind,
            words,
            seed: rng.next_u64() as u32,
            energy: 0.45,
            chorus: i % 3 == 2,
            back,
            enter: if i % 2 == 0 { Enter::Zoom } else { Enter::Wipe },
            face,
            ink,
            accent,
        });
        t += span;
        i += 1;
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
                })
                .collect(),
        }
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
        let input = FilmInput {
            track_id: "abc",
            title: "Love Me Now",
            artist: "Somebody",
            album: "Album",
            duration: 60.0,
            lyrics: &lyrics,
            cover: None,
        };
        let film = direct(&input);
        assert_eq!(film.version, FILM_VERSION);
        assert!(film.synced);
        assert_eq!(film.shots[0].kind, Kind::Title);
        assert!(film.shots.iter().any(|s| s.kind == Kind::Interlude));
        let chorus: Vec<_> = film.shots.iter().filter(|s| s.chorus).collect();
        assert_eq!(chorus.len(), 3);
        // A repeated line keeps its look.
        assert!(chorus.windows(2).all(|w| w[0].kind == w[1].kind));
        // Shots are in order and do not overlap.
        for w in film.shots.windows(2) {
            assert!(w[0].start <= w[1].start);
            assert!(
                w[0].end <= w[1].start + 0.001,
                "{:?} {:?}",
                w[0].end,
                w[1].start
            );
        }
        // Words are timed inside their line.
        for shot in &film.shots {
            for word in &shot.words {
                assert!(word.at >= shot.start - 0.001 && word.at <= shot.end + 0.001);
            }
        }
        // Deterministic.
        let again = direct(&input);
        assert_eq!(
            serde_json::to_string(&film).unwrap(),
            serde_json::to_string(&again).unwrap()
        );
    }

    #[test]
    fn films_without_lyrics_still_fill_the_song() {
        let lyrics = LyricsPayload {
            track_id: "x".into(),
            status: LyricsStatus::Missing,
            lines: Vec::new(),
        };
        let film = direct(&FilmInput {
            track_id: "abc",
            title: "Instrumental",
            artist: "Somebody",
            album: "Album",
            duration: 90.0,
            lyrics: &lyrics,
            cover: None,
        });
        assert!(!film.synced);
        assert!(film.shots.last().unwrap().end > 80.0);
    }
}
