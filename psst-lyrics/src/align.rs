//! Lyric timing from the song itself: the words a speech recogniser heard sung, matched to the
//! words of the lyrics, retime each line and say when each of its words starts.
//!
//! Spotify's lyrics give when a line starts, often a little off and never when its words do.
//! A recogniser hears most sung words, some wrongly, and adds a few that aren't there (ad-libs,
//! backing vocals, sounds it took for words). The two are matched in order, each word only to
//! one heard near where the lyrics put it, the way two texts are lined up for a diff; a line
//! then starts when its first word was heard, or moves by as much as its heard words did, and
//! each word heard keeps its time. Words not heard are left for the director to spread out.

use serde::{Deserialize, Serialize};

use crate::ipc::LyricLine;

/// A word a recogniser heard sung, with when it starts and ends in seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeardWord {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

/// Lyrics retimed from what was heard.
#[derive(Clone, Debug, PartialEq)]
pub struct Aligned {
    pub lines: Vec<LyricLine>,
    /// Words of the lyrics matched to a heard word, out of all of them.
    pub matched: usize,
    pub total: usize,
    /// Lines whose start moved by more than a tenth of a second.
    pub moved: usize,
}

/// How far from where the lyrics put a word it may be heard, in seconds.
const REACH: f32 = 6.0;
/// The most a line may move: Spotify's timing is rarely further out than this, and a bigger
/// move means the words were matched to the wrong place.
const MOST_MOVE: f32 = 3.0;
/// What leaving a word unmatched costs, on either side.
const GAP: f32 = 0.08;

/// The lyrics `lines` retimed from `heard`, or `None` when too little of them was heard for
/// the match to be trusted.
pub fn align(lines: &[LyricLine], heard: &[HeardWord]) -> Option<Aligned> {
    align_within(lines, heard, &[(f32::MIN, f32::MAX)])
}

/// As [`align`], where only the stretches `spans` of the song, `(from, to)` in seconds, were
/// listened to: the lines starting in them are matched and judged by what was heard there,
/// and the rest keep their timing, or move with heard neighbours that agree.
pub fn align_within(lines: &[LyricLine], heard: &[HeardWord], spans: &[(f32, f32)]) -> Option<Aligned> {
    let span_of = |at: f32| spans.iter().position(|&(a, b)| a <= at && at < b);
    // The lyric words, each with where its line puts it.
    struct Want {
        line: usize,
        token: usize,
        norm: String,
        expected: f32,
        span: usize,
    }
    let mut wants: Vec<Want> = Vec::new();
    let mut expected: Vec<Vec<f32>> = vec![Vec::new(); lines.len()];
    for (l, line) in lines.iter().enumerate() {
        let start = line.start_ms as f32 / 1000.0;
        let Some(span_index) = span_of(start) else {
            continue;
        };
        let next = lines
            .get(l + 1)
            .map(|n| n.start_ms as f32 / 1000.0)
            .unwrap_or(start + 4.0)
            .max(start + 0.3);
        let tokens: Vec<&str> = line.text.split_whitespace().collect();
        // Words spread over the line's first few seconds: lines are sung from their start.
        let span = (next - start).min(tokens.len() as f32 * 0.4 + 0.5);
        expected[l] = (0..tokens.len())
            .map(|k| start + span * k as f32 / tokens.len().max(1) as f32)
            .collect();
        for (k, token) in tokens.iter().enumerate() {
            let norm = normalize(token);
            if norm.is_empty() {
                continue;
            }
            wants.push(Want {
                line: l,
                token: k,
                norm,
                expected: expected[l][k],
                span: span_index,
            });
        }
    }
    let heard: Vec<(String, f32)> = heard
        .iter()
        .map(|w| (normalize(&w.text), w.start))
        .filter(|(n, _)| !n.is_empty())
        .collect();
    let (n, m) = (wants.len(), heard.len());
    if n == 0 || m == 0 {
        return None;
    }

    // The best order-keeping match, by dynamic programming over (lyric word, heard word).
    let width = m + 1;
    let mut score = vec![0.0f32; (n + 1) * width];
    let mut step = vec![0u8; (n + 1) * width];
    for i in 1..=n {
        score[i * width] = -(i as f32) * GAP;
        step[i * width] = 1;
    }
    for j in 1..=m {
        score[j] = -(j as f32) * GAP;
        step[j] = 2;
    }
    for i in 1..=n {
        let want = &wants[i - 1];
        for j in 1..=m {
            let skip_want = score[(i - 1) * width + j] - GAP;
            let skip_heard = score[i * width + j - 1] - GAP;
            let (mut best, mut how) = if skip_want >= skip_heard {
                (skip_want, 1u8)
            } else {
                (skip_heard, 2u8)
            };
            let (text, at) = &heard[j - 1];
            let off = at - want.expected;
            if off.abs() <= REACH {
                let sim = similarity(&want.norm, text);
                if sim > 0.0 {
                    // Nearer where the lyrics put it is better, by a little.
                    let near = 1.0 - 0.3 * (off / REACH).powi(2);
                    let v = score[(i - 1) * width + j - 1] + sim * near;
                    if v > best {
                        best = v;
                        how = 3;
                    }
                }
            }
            score[i * width + j] = best;
            step[i * width + j] = how;
        }
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        match step[i * width + j] {
            3 => {
                pairs.push((i - 1, j - 1));
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    pairs.reverse();
    // Each stretch listened to is judged by itself: where too few of its words were made out,
    // what was heard there was something else (a solo, a crowd, words not in the lyrics), and
    // none of it is trusted.
    let mut asked = vec![0usize; spans.len()];
    let mut got = vec![0usize; spans.len()];
    for want in &wants {
        asked[want.span] += 1;
    }
    for &(w, _) in &pairs {
        got[wants[w].span] += 1;
    }
    pairs.retain(|&(w, _)| {
        let s = wants[w].span;
        got[s] as f32 >= asked[s] as f32 * 0.3
    });
    if pairs.is_empty() {
        return None;
    }

    // Each line's words as heard, and how far the line moves.
    let mut word_times: Vec<Vec<Option<f32>>> = lines
        .iter()
        .map(|l| vec![None; l.text.split_whitespace().count()])
        .collect();
    for &(w, h) in &pairs {
        let want = &wants[w];
        let at = heard[h].1;
        word_times[want.line][want.token] = Some(at);
    }
    // A word heard well outside its line's stretch of the song, as far as the line may move,
    // was matched to the wrong place; and a line's words come in order.
    for (l, times) in word_times.iter_mut().enumerate() {
        let start = lines[l].start_ms as f32 / 1000.0;
        let next = lines
            .get(l + 1)
            .map(|n| n.start_ms as f32 / 1000.0)
            .unwrap_or(start + 2.0 + times.len() as f32 * 0.6)
            .max(start + 0.5);
        let (from, to) = (start - MOST_MOVE - 0.5, next + MOST_MOVE + 0.5);
        let mut last = f32::MIN;
        for t in times.iter_mut() {
            if let Some(at) = *t {
                if at < from || at > to || at <= last + 0.02 {
                    *t = None;
                } else {
                    last = at;
                }
            }
        }
    }
    // Where each line starts as heard: when its first word was. Otherwise by as much as its
    // words heard say it moved, where two or more agree, or a lone one early in the line
    // says it moved a little; a lone word further on is as likely the same word sung
    // elsewhere, and says nothing.
    let heard_start: Vec<Option<f32>> = word_times
        .iter()
        .enumerate()
        .map(|(l, times)| {
            if let Some(Some(at)) = times.first() {
                return Some(*at);
            }
            let original = lines[l].start_ms as f32 / 1000.0;
            let mut moves: Vec<f32> = times
                .iter()
                .zip(&expected[l])
                .filter_map(|(t, e)| t.map(|t| t - e))
                .collect();
            moves.sort_by(f32::total_cmp);
            let first = times.iter().position(Option::is_some)?;
            let shift = match moves.len() {
                0 => return None,
                1 if first <= 2 && moves[0].abs() <= 1.0 => moves[0],
                1 => return None,
                n => {
                    let mid = moves[n / 2];
                    let agree = moves.iter().filter(|m| (*m - mid).abs() <= 0.6).count();
                    if agree >= 2 && agree * 2 >= n {
                        mid
                    } else {
                        return None;
                    }
                }
            };
            Some(original + shift)
        })
        .collect();
    let shifts: Vec<Option<f32>> = heard_start
        .iter()
        .zip(lines)
        .map(|(s, line)| s.map(|s| s - line.start_ms as f32 / 1000.0))
        .collect();
    let mut out = Vec::with_capacity(lines.len());
    let mut moved = 0;
    let mut last_start = 0u64;
    for (l, line) in lines.iter().enumerate() {
        let original = line.start_ms as f32 / 1000.0;
        let times = &word_times[l];
        // A line none of whose words were heard moves with its neighbours, where they agree:
        // lyrics that are out tend to be out by the same for a while.
        let start = match heard_start[l] {
            Some(at) => at,
            None => {
                let near = |k: usize| {
                    let gap = (lines[k].start_ms as f32 / 1000.0 - original).abs();
                    shifts[k].filter(|_| gap < 12.0)
                };
                let before = (0..l).rev().find_map(|k| shifts[k].map(|_| k)).and_then(near);
                let after = (l + 1..lines.len()).find_map(|k| shifts[k].map(|_| k)).and_then(near);
                match (before, after) {
                    (Some(a), Some(b)) if (a - b).abs() < 0.4 => original + (a + b) / 2.0,
                    _ => original,
                }
            }
        };
        let start = start.clamp(original - MOST_MOVE, original + MOST_MOVE).max(0.0);
        let mut start_ms = (start * 1000.0).round() as u64;
        // Lines keep their order.
        if l > 0 && start_ms <= last_start {
            start_ms = line.start_ms.max(last_start + 1);
        }
        last_start = start_ms;
        if (start_ms as i64 - line.start_ms as i64).abs() > 100 {
            moved += 1;
        }
        let words: Vec<Option<u64>> = times
            .iter()
            .map(|t| t.filter(|&at| at * 1000.0 >= start_ms as f32 - 1.0).map(|at| (at * 1000.0).round() as u64))
            .collect();
        out.push(LyricLine {
            start_ms,
            end_ms: line.end_ms,
            text: line.text.clone(),
            words: if words.iter().any(Option::is_some) { words } else { Vec::new() },
        });
    }
    let matched = word_times.iter().flatten().filter(|t| t.is_some()).count();
    Some(Aligned {
        lines: out,
        matched,
        total: n,
        moved,
    })
}

/// A word as it is compared: lower case letters and digits, nothing else.
pub fn normalize(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// How alike two words are, 0..1: the same, or nearly, as a recogniser mishears.
fn similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    let long = la.max(lb);
    if la.min(lb) >= 3 && (a.starts_with(b) || b.starts_with(a)) {
        return 0.75;
    }
    if long < 3 {
        return 0.0;
    }
    let d = edit_distance(a, b);
    if d == 1 && long >= 4 {
        0.8
    } else if d <= 2 && long >= 7 {
        0.6
    } else if long >= 4 && consonants(a) == consonants(b) {
        0.5
    } else {
        0.0
    }
}

fn consonants(w: &str) -> String {
    w.chars().filter(|c| !"aeiouy".contains(*c)).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let sub = prev[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            cur[j] = sub.min(prev[j] + 1).min(cur[j - 1] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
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

    fn heard(words: &[(&str, f32)]) -> Vec<HeardWord> {
        words
            .iter()
            .map(|&(t, s)| HeardWord {
                text: t.to_string(),
                start: s,
                end: s + 0.2,
            })
            .collect()
    }

    #[test]
    fn lines_move_to_where_their_words_were_heard() {
        let lines = vec![
            line(10_000, "Paper boats along the river"),
            line(14_000, "Carry every word I gave you"),
            line(18_000, "Paper boats along the river"),
        ];
        // Sung 0.6 s later than the lyrics say, with a misheard word and a word not there.
        let h = heard(&[
            ("paper", 10.6),
            ("boats", 11.0),
            ("along", 11.5),
            ("the", 11.9),
            ("rivers", 12.1),
            ("carry", 14.6),
            ("every", 15.0),
            ("yeah", 15.2),
            ("word", 15.4),
            ("i", 15.7),
            ("gave", 15.9),
            ("you", 16.3),
            ("paper", 18.6),
            ("boats", 19.0),
            ("along", 19.5),
            ("the", 19.9),
            ("river", 20.1),
        ]);
        let a = align(&lines, &h).expect("aligned");
        assert_eq!(a.total, 16);
        assert_eq!(a.matched, 16);
        assert_eq!(a.lines[0].start_ms, 10_600);
        assert_eq!(a.lines[1].start_ms, 14_600);
        assert_eq!(a.lines[2].start_ms, 18_600);
        assert_eq!(a.lines[1].words[4], Some(15_900));
        assert_eq!(a.lines[0].words[4], Some(12_100));
    }

    #[test]
    fn repeated_lines_match_the_right_repeat() {
        // The same line twice, 8 s apart: each must take the words heard near it.
        let lines = vec![line(5_000, "Hold on hold on"), line(13_000, "Hold on hold on")];
        let h = heard(&[
            ("hold", 5.2),
            ("on", 5.5),
            ("hold", 5.9),
            ("on", 6.2),
            ("hold", 13.3),
            ("on", 13.6),
            ("hold", 14.0),
            ("on", 14.3),
        ]);
        let a = align(&lines, &h).unwrap();
        assert_eq!(a.lines[0].start_ms, 5_200);
        assert_eq!(a.lines[1].start_ms, 13_300);
    }

    #[test]
    fn too_little_heard_is_not_trusted() {
        let lines = vec![line(1_000, "One two three four five six seven eight")];
        let h = heard(&[("nine", 1.0), ("ten", 1.5)]);
        assert!(align(&lines, &h).is_none());
    }

    #[test]
    fn a_line_never_moves_far() {
        let lines = vec![line(30_000, "Lanterns out across the water")];
        // Heard 3.4 s early: the move is held to the most a line may move.
        let h = heard(&[("lanterns", 26.6), ("out", 27.0), ("across", 27.2), ("the", 27.5), ("water", 27.7)]);
        let a = align(&lines, &h).unwrap();
        assert_eq!(a.lines[0].start_ms, 27_000);
        // Heard 5 s early: that was another place, and the line stays.
        let h = heard(&[("lanterns", 25.0), ("out", 25.4), ("across", 25.6), ("the", 25.9), ("water", 26.1)]);
        let a = align(&lines, &h).unwrap();
        assert_eq!(a.lines[0].start_ms, 30_000);
        assert!(a.lines[0].words.is_empty());
    }

    #[test]
    fn a_line_not_heard_moves_with_its_neighbours() {
        let lines = vec![
            line(10_000, "Paper boats along the gutter"),
            line(14_000, "mmm mmm mmm"),
            line(18_000, "Carry every name we ever had"),
        ];
        // The lyrics run 0.8 s early here; the hummed line was not made out.
        let h = heard(&[
            ("paper", 10.8),
            ("boats", 11.1),
            ("along", 11.5),
            ("the", 11.8),
            ("gutter", 12.0),
            ("carry", 18.8),
            ("every", 19.1),
            ("name", 19.5),
            ("we", 19.8),
            ("ever", 20.0),
            ("had", 20.3),
        ]);
        let a = align(&lines, &h).unwrap();
        assert_eq!(a.lines[1].start_ms, 14_800);
        assert!(a.lines[1].words.is_empty());
    }

    #[test]
    fn a_song_heard_in_part_is_timed_where_it_was_heard() {
        let lines: Vec<LyricLine> = (0..8)
            .map(|k| line(10_000 + k * 5_000, "Paper boats along the river"))
            .collect();
        // Only 20 to 32 s was listened to, and the words there were sung 0.5 s late; a word
        // heard outside it, from some other noise, is not to be matched.
        let mut h = Vec::new();
        for k in 2..5u64 {
            let at = 10.5 + k as f32 * 5.0;
            for (i, word) in ["paper", "boats", "along", "the", "river"].iter().enumerate() {
                h.push((*word, at + i as f32 * 0.35));
            }
        }
        h.push(("paper", 45.2));
        let a = align_within(&lines, &heard(&h), &[(18.0, 32.0)]).expect("aligned");
        assert_eq!(a.total, 15, "only the words of lines in the stretch heard count");
        assert_eq!(a.matched, 15);
        assert_eq!(a.lines[2].start_ms, 20_500);
        assert_eq!(a.lines[4].start_ms, 30_500);
        // Lines outside it keep their timing: one side alone doesn't move them.
        assert_eq!(a.lines[1].start_ms, 15_000);
        assert_eq!(a.lines[7].start_ms, 45_000);
        assert!(a.lines[7].words.is_empty());
        // With nothing heard in the stretch listened to, there is nothing to trust.
        assert!(align_within(&lines, &heard(&h), &[(50.0, 60.0)]).is_none());
    }

    #[test]
    fn a_lone_word_far_into_a_line_does_not_move_it() {
        let lines = vec![
            line(10_000, "Paper boats along the river"),
            line(16_000, "Every lantern burning out tonight"),
            line(22_000, "Paper boats along the river"),
        ];
        // The middle line's fifth word turns up 2.5 s early (sung by someone else, or the
        // same word elsewhere); nothing else of it was heard.
        let mut h = heard(&[("paper", 10.2), ("boats", 10.5), ("along", 10.9), ("the", 11.2), ("river", 11.4)]);
        h.push(HeardWord { text: "tonight".into(), start: 15.1, end: 15.4 });
        h.extend(heard(&[("paper", 22.9), ("boats", 23.2), ("along", 23.6), ("the", 23.9), ("river", 24.1)]));
        let a = align(&lines, &h).unwrap();
        assert_eq!(a.lines[0].start_ms, 10_200);
        assert_eq!(a.lines[2].start_ms, 22_900);
        // Its neighbours disagree, so it stays where the lyrics put it.
        assert_eq!(a.lines[1].start_ms, 16_000);
    }

    #[test]
    fn misheard_words_still_match() {
        assert!(similarity("nothing", "nothin") > 0.0);
        assert!(similarity("running", "runnin") > 0.0);
        assert_eq!(similarity("love", "dove"), 0.8);
        assert_eq!(similarity("a", "i"), 0.0);
        assert_eq!(normalize("Don't,"), "dont");
    }
}
