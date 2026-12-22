//! Word timings for karaoke lyrics.
//!
//! Spotify times whole lines, not words. Each line's singing is estimated from its syllables and
//! the time until the next line, then spread across its words. Long gaps become interludes.

use std::ops::Range;

use crate::ipc::{LyricLine, LyricsStatus};

/// A gap at least this long (seconds) between lines shows the interlude dots.
const MIN_INTERLUDE: f64 = 4.0;
/// The intro shows dots when the first line starts at least this late.
const MIN_INTRO: f64 = 2.5;
/// The finished line stays lit this long before the dots take over.
const LINGER: f64 = 0.8;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// Byte range in the line's text.
    pub range: Range<usize>,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub start: f64,
    /// When the singing of the line ends.
    pub end: f64,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interlude {
    pub start: f64,
    pub end: f64,
    /// Index of the line that follows the interlude.
    pub before: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Nothing is being sung (or the lyrics have no times).
    None,
    Line(usize),
    Interlude(usize),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Song {
    pub lines: Vec<Line>,
    pub interludes: Vec<Interlude>,
    pub synced: bool,
}

impl Song {
    /// `duration` is the track length in seconds, 0 when unknown.
    pub fn build(status: LyricsStatus, raw: &[LyricLine], duration: f64) -> Song {
        let synced = status == LyricsStatus::Synced && raw.iter().any(|line| line.start_ms > 0);
        let mut entries: Vec<&LyricLine> = raw.iter().collect();
        if synced {
            entries.sort_by_key(|line| line.start_ms);
        }

        let mut song = Song {
            synced,
            ..Song::default()
        };
        if !synced {
            for entry in entries {
                let text = entry.text.trim();
                if text.is_empty() {
                    continue;
                }
                let words = tokenize(text)
                    .into_iter()
                    .map(|token| Word {
                        range: token.range,
                        start: 0.0,
                        end: 0.0,
                    })
                    .collect();
                song.lines.push(Line {
                    text: text.to_string(),
                    start: 0.0,
                    end: 0.0,
                    words,
                });
            }
            return song;
        }

        let last_start = entries
            .last()
            .map_or(0.0, |line| line.start_ms as f64 / 1000.0);
        let song_end = if duration > last_start {
            duration
        } else {
            last_start + 8.0
        };

        for (index, entry) in entries.iter().enumerate() {
            let text = entry.text.trim();
            if is_marker(text) {
                continue;
            }
            let start = entry.start_ms as f64 / 1000.0;
            // Any following entry, marker or not, closes this line's window.
            let window_end = entries[index + 1..]
                .first()
                .map_or(song_end, |next| next.start_ms as f64 / 1000.0)
                .max(start + 0.1);
            let window = window_end - start;
            let tokens = tokenize(text);
            let syllables: f64 = tokens.iter().map(|token| token.weight).sum();
            let given_end = entry.end_ms as f64 / 1000.0;
            let sung = if given_end > start {
                (given_end - start).min(window)
            } else {
                estimate_sung(window, syllables)
            };
            let words = distribute(&tokens, start, sung);
            song.lines.push(Line {
                text: text.to_string(),
                start,
                end: start + sung,
                words,
            });
        }

        if let Some(first) = song.lines.first() {
            if first.start >= MIN_INTRO {
                song.interludes.push(Interlude {
                    start: 0.0,
                    end: first.start,
                    before: 0,
                });
            }
        }
        for index in 1..song.lines.len() {
            let previous = &song.lines[index - 1];
            let next = &song.lines[index];
            if next.start - previous.end >= MIN_INTERLUDE {
                song.interludes.push(Interlude {
                    start: previous.end + LINGER,
                    end: next.start,
                    before: index,
                });
            }
        }
        song
    }

    pub fn focus_at(&self, t: f64) -> Focus {
        if !self.synced || self.lines.is_empty() {
            return Focus::None;
        }
        if let Some(index) = self
            .interludes
            .iter()
            .position(|interlude| t >= interlude.start && t < interlude.end)
        {
            return Focus::Interlude(index);
        }
        let after = self.lines.partition_point(|line| line.start <= t);
        if after == 0 {
            return Focus::None;
        }
        let index = after - 1;
        let line = &self.lines[index];
        // Past the last line's singing, nothing is current.
        if index == self.lines.len() - 1 && t > line.end + 3.0 {
            return Focus::None;
        }
        Focus::Line(index)
    }
}

/// Lines that only mark an instrumental part.
fn is_marker(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '♪' | '♫'
                    | '♬'
                    | '♩'
                    | '🎵'
                    | '🎶'
                    | '…'
                    | '.'
                    | '·'
                    | '•'
                    | '-'
                    | '–'
                    | '—'
                    | '~'
            )
    })
}

/// How long a line is sung, given the time until the next line and its syllables.
fn estimate_sung(window: f64, syllables: f64) -> f64 {
    let natural = 0.3 + 0.24 * syllables.max(1.0);
    let sung = if window <= natural * 1.5 {
        window * 0.94
    } else {
        // Slow lines and held notes stretch past the natural pace, but a long silence after
        // the line is a break, not singing.
        (natural * 1.3 + (window - natural * 1.3) * 0.35).min(natural * 2.6 + 1.0)
    };
    sung.min(window * 0.94).max(0.05)
}

#[derive(Debug, Clone, PartialEq)]
struct Token {
    range: Range<usize>,
    /// Roughly the syllables in the token: 0 for punctuation.
    weight: f64,
}

/// Splits a line into timed units: words, or single characters in scripts without spaces.
fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word_start: Option<usize> = None;
    let japanese = text.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
    let char_token = |text: &str, range: Range<usize>| char_token(text, range, japanese);
    let push_word = |tokens: &mut Vec<Token>, range: Range<usize>| {
        let word = &text[range.clone()];
        if word.chars().any(is_syllabic_char) {
            // Each character is its own unit; marks and punctuation stick to the one before.
            let mut current: Option<Range<usize>> = None;
            for (offset, c) in word.char_indices() {
                let at = range.start + offset;
                let end = at + c.len_utf8();
                let joins = !c.is_alphanumeric() || is_combining(c);
                match current.as_mut() {
                    Some(unit) if joins => unit.end = end,
                    _ => {
                        if let Some(unit) = current.take() {
                            tokens.push(char_token(text, unit));
                        }
                        current = Some(at..end);
                    }
                }
            }
            if let Some(unit) = current {
                tokens.push(char_token(text, unit));
            }
        } else {
            tokens.push(Token {
                weight: syllables(word),
                range,
            });
        }
    };
    for (index, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(start) = word_start.take() {
                push_word(&mut tokens, start..index);
            }
        } else if word_start.is_none() {
            word_start = Some(index);
        }
    }
    if let Some(start) = word_start {
        push_word(&mut tokens, start..text.len());
    }
    tokens
}

fn char_token(text: &str, range: Range<usize>, japanese: bool) -> Token {
    let unit = &text[range.clone()];
    let weight = if unit.chars().any(char::is_alphanumeric) {
        // Small kana are sung with the one before them.
        if unit
            .chars()
            .all(|c| "ぁぃぅぇぉゃゅょっァィゥェォャュョッ".contains(c))
        {
            0.4
        } else if japanese && unit.chars().any(|c| matches!(c, '\u{3400}'..='\u{9fff}')) {
            // The Japanese mostly read a Han character as two: yo-ru, ma-chi.
            1.7
        } else {
            1.0
        }
    } else {
        0.0
    };
    Token { range, weight }
}

/// Characters sung one at a time: Han, kana, Hangul, Thai and similar scripts.
fn is_syllabic_char(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xAC00..=0xD7AF // Hangul syllables
        | 0x1100..=0x11FF // Hangul jamo
        | 0x0E00..=0x0E7F // Thai
        | 0x0E80..=0x0EFF // Lao
        | 0x1780..=0x17FF // Khmer
        | 0x20000..=0x2FA1F
    )
}

fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x3099..=0x309C | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E)
}

/// Vowel groups in a word: a rough syllable count for alphabetic scripts.
fn syllables(word: &str) -> f64 {
    const VOWELS: &str = "aeiouyàáâãäåæèéêëìíîïòóôõöøùúûüýÿœıаеёиоуыэюяіїєαεηιουωάέήίόύώ";
    let lower = word.to_lowercase();
    let letters: Vec<char> = lower.chars().filter(|c| c.is_alphanumeric()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    let digits = letters.iter().filter(|c| c.is_ascii_digit()).count();
    let mut groups = 0usize;
    let mut in_vowel = false;
    for c in &letters {
        let vowel = VOWELS.contains(*c);
        if vowel && !in_vowel {
            groups += 1;
        }
        in_vowel = vowel;
    }
    // English silent e ("time", "love"), but not "-le" ("little").
    if groups > 1 && lower.ends_with('e') && !lower.ends_with("le") && !lower.ends_with("ee") {
        groups -= 1;
    }
    let groups = (groups + digits).max(1) as f64;
    // Longer words take a little longer.
    groups + letters.len() as f64 * 0.03
}

/// Spreads `sung` seconds from `start` across the tokens by weight; the last one is held longer.
fn distribute(tokens: &[Token], start: f64, sung: f64) -> Vec<Word> {
    let count = tokens.len();
    let weights: Vec<f64> = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| {
            if token.weight <= 0.0 {
                0.0
            } else {
                let base = token.weight + 0.3;
                if index + 1 == count {
                    base * 1.3
                } else {
                    base
                }
            }
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let mut t = start;
    tokens
        .iter()
        .zip(weights)
        .map(|(token, weight)| {
            let length = if total > 0.0 {
                sung * weight / total
            } else {
                0.0
            };
            let word = Word {
                range: token.range.clone(),
                start: t,
                end: t + length,
            };
            t += length;
            word
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u64, text: &str) -> LyricLine {
        LyricLine {
            start_ms,
            end_ms: 0,
            text: text.to_string(),
            words: Vec::new(),
        }
    }

    #[test]
    fn words_cover_each_line_in_order() {
        let raw = vec![
            line(1000, "Under a paper moon tonight"),
            line(3500, "we were running"),
            line(6000, "out of time"),
        ];
        let song = Song::build(LyricsStatus::Synced, &raw, 30.0);
        assert!(song.synced);
        assert_eq!(song.lines.len(), 3);
        for line in &song.lines {
            let words: Vec<&str> = line
                .words
                .iter()
                .map(|w| &line.text[w.range.clone()])
                .collect();
            assert_eq!(words.join(" "), line.text);
            assert!((line.words[0].start - line.start).abs() < 1e-9);
            assert!((line.words.last().unwrap().end - line.end).abs() < 1e-6);
            for pair in line.words.windows(2) {
                assert!((pair[0].end - pair[1].start).abs() < 1e-9);
                assert!(pair[0].start <= pair[0].end);
            }
        }
        // Lines never run into the next one.
        assert!(song.lines[0].end < 3.5);
        assert!(song.lines[1].end < 6.0);
    }

    #[test]
    fn long_gaps_and_markers_become_interludes() {
        let raw = vec![
            line(4000, "first words here"),
            line(7000, "♪"),
            line(20000, "back again"),
            line(22000, ""),
            line(23000, "and gone"),
        ];
        let song = Song::build(LyricsStatus::Synced, &raw, 40.0);
        assert_eq!(song.lines.len(), 3, "markers are not lines");
        // Intro, and the instrumental marked by the note.
        assert_eq!(song.interludes.len(), 2, "{:?}", song.interludes);
        assert_eq!(song.interludes[0].before, 0);
        assert_eq!(song.interludes[1].before, 1);
        assert!(song.lines[0].end <= 7.0);
        assert_eq!(song.focus_at(1.0), Focus::Interlude(0));
        assert_eq!(song.focus_at(4.5), Focus::Line(0));
        assert_eq!(song.focus_at(12.0), Focus::Interlude(1));
        assert_eq!(song.focus_at(20.5), Focus::Line(1));
        assert_eq!(song.focus_at(23.1), Focus::Line(2));
        assert_eq!(song.focus_at(39.0), Focus::None);
    }

    #[test]
    fn a_short_line_far_from_the_next_is_not_stretched_over_the_gap() {
        let raw = vec![line(1000, "oh"), line(21000, "next")];
        let song = Song::build(LyricsStatus::Synced, &raw, 30.0);
        let first = &song.lines[0];
        assert!(first.end - first.start < 3.5, "{first:?}");
        assert!(song.interludes.iter().any(|i| i.before == 1));
    }

    #[test]
    fn provider_end_times_win() {
        let raw = vec![
            LyricLine {
                start_ms: 1000,
                end_ms: 2500,
                text: "exact timing".into(),
                words: Vec::new(),
            },
            line(9000, "next"),
        ];
        let song = Song::build(LyricsStatus::Synced, &raw, 20.0);
        assert!((song.lines[0].end - 2.5).abs() < 1e-9);
    }

    #[test]
    fn scripts_without_spaces_are_timed_per_character() {
        let raw = vec![line(1000, "夜空に、星"), line(5000, "사랑해 너를")];
        let song = Song::build(LyricsStatus::Synced, &raw, 10.0);
        let units: Vec<&str> = song.lines[0]
            .words
            .iter()
            .map(|w| &song.lines[0].text[w.range.clone()])
            .collect();
        assert_eq!(units, vec!["夜", "空", "に、", "星"]);
        let korean: Vec<&str> = song.lines[1]
            .words
            .iter()
            .map(|w| &song.lines[1].text[w.range.clone()])
            .collect();
        assert_eq!(korean, vec!["사", "랑", "해", "너", "를"]);
    }

    #[test]
    fn unsynced_lyrics_have_no_focus() {
        let raw = vec![line(0, "plain"), line(0, "text")];
        let song = Song::build(LyricsStatus::Synced, &raw, 10.0);
        assert!(!song.synced, "all-zero times are not synced");
        assert_eq!(song.lines.len(), 2);
        assert_eq!(song.focus_at(5.0), Focus::None);
    }

    #[test]
    fn syllable_counts_are_plausible() {
        assert_eq!(syllables("time").floor(), 1.0);
        assert_eq!(syllables("little").floor(), 2.0);
        assert_eq!(syllables("beautiful").floor(), 3.0);
        assert_eq!(syllables("...").floor(), 0.0);
        assert_eq!(syllables("любовь").floor(), 2.0);
    }
}
