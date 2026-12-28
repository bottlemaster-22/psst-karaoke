//! What a mouth does with a word: its vowels one after the other for as long as it is held, in
//! whatever script it is written.

use super::{shape, Face};
use crate::kinetic::{film::Shot, show::motion::smooth};

/// The vowel of each letter of the Japanese syllabary from ぁ on; the one that only waits has none.
const KANA: &[u8] = b"aaiiuueeooaaiiuueeooaaiiuueeooaaii-uueeooaiueoaaaiiiuuueeeoooaiueoaauuooaiueoaaieonuae";
/// And of each vowel of the Korean one.
const HANGUL: &[u8] = b"aeaeoeoeoaeeouoeiuuii";

/// The vowels of a word in the order they are sung.
fn vowels(text: &str) -> Vec<u8> {
    let chars: Vec<char> = text.to_lowercase().chars().collect();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (c, next) = (chars[i], chars.get(i + 1).copied().unwrap_or(' '));
        i += 1;
        // Before another vowel these are no part of one.
        let glides = matches!(next, 'w' | 'y') && chars.get(i + 1).is_some_and(|c| "aeiou".contains(*c));
        let pair = match (c, next) {
            _ if glides => None,
            ('e', 'e' | 'a') | ('i', 'e') => Some(b'i'),
            ('o', 'o' | 'u') | ('e', 'w') | ('u', 'e' | 'i') => Some(b'u'),
            ('a', 'i' | 'y') | ('e', 'y' | 'i') => Some(b'e'),
            ('o', 'a' | 'w') | ('a', 'w' | 'u') => Some(b'o'),
            _ => None,
        };
        if let Some(v) = pair {
            out.push(v);
            i += 1;
            continue;
        }
        match c {
            'a' | 'á' | 'à' | 'â' | 'ã' | 'å' | 'ā' | 'а' | 'я' => out.push(b'a'),
            // Not heard at the end of a word that has another.
            'e' if !next.is_alphabetic() && !out.is_empty() && i >= 2 && !"aeiouy".contains(chars[i - 2]) => {}
            'e' | 'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ä' | 'æ' | 'е' | 'э' | 'є' => out.push(b'e'),
            'i' | 'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ı' | 'и' | 'й' | 'ы' | 'і' | 'ї' => out.push(b'i'),
            'y' if !next.is_alphabetic() || !"aeiou".contains(next) => out.push(b'i'),
            'o' | 'ó' | 'ò' | 'ô' | 'õ' | 'ō' | 'ø' | 'ö' | 'о' | 'ё' => out.push(b'o'),
            'u' | 'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'у' | 'ю' => out.push(b'u'),
            'ー' => {}
            '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30f6}' => {
                let k = (c as usize - 0x3041) % 0x60;
                let Some(&v) = KANA.get(k).filter(|v| **v != b'-' && **v != b'n') else { continue };
                // A small one takes the place of the vowel before it.
                if matches!(k, 0 | 2 | 4 | 6 | 8 | 66 | 68 | 70) && !out.is_empty() {
                    out.pop();
                }
                out.push(v);
            }
            '\u{ac00}'..='\u{d7a3}' => out.push(HANGUL[(c as usize - 0xac00) / 28 % 21]),
            // What is written without saying how it sounds has some vowel all the same.
            c if c.is_alphabetic()
                && !c.is_ascii()
                && !matches!(c, '\u{400}'..='\u{52f}' | '\u{c0}'..='\u{24f}')
                && (c as u32 >= 0x3400 || i % 2 == 1) =>
            {
                out.push(b"aiueoao"[c as usize % 7]);
            }
            _ => {}
        }
    }
    out
}

fn shape_of(vowel: u8) -> usize {
    match vowel {
        b'a' => shape::A,
        b'i' => shape::I,
        b'u' => shape::U,
        b'e' => shape::E,
        _ => shape::O,
    }
}

/// The mouth `since` a word was begun that is held for `hold`: how much of which shapes.
fn mouth(text: &str, since: f32, hold: f32) -> Option<[(usize, f32); 2]> {
    const OPENS: f32 = 0.055;
    const SHUTS: f32 = 0.1;
    if since < -OPENS || since > hold + SHUTS {
        return None;
    }
    let mut all = vowels(text);
    if all.is_empty() {
        all.push(b'a');
    }
    // The last one is held, the others only gone through.
    let n = all.len() as f32;
    let each = (hold / n).min(0.21);
    let k = ((since / each).max(0.0) as usize).min(all.len() - 1);
    let into = since - k as f32 * each;
    let last = k + 1 == all.len();
    let loud = if all[k] == b'i' || all[k] == b'u' { 0.9 } else { 0.85 };
    // Between two of them it is nearly shut.
    let mut open = smooth((into + OPENS) / (OPENS * 1.6));
    if !last {
        open *= 1.0 - 0.5 * smooth((into - each + 0.05) / 0.05);
    } else {
        open *= 1.0 - smooth((since - hold + 0.02) / SHUTS);
        // One that is held for long is never quite the same.
        open *= 1.0 - 0.12 * smooth((into - 0.4) / 0.3) * (0.5 + 0.5 * (since * 32.0).sin());
    }
    let before = if k > 0 { 0.4 * (1.0 - smooth((into + OPENS) / (OPENS * 1.6))) } else { 0.0 };
    Some([(shape_of(all[k]), open * loud), (shape_of(all[k.saturating_sub(1)]), before)])
}

/// Has `face` sing what of `shot` is sung at `t`: the line itself, or what is thrown in round it.
pub fn sing(face: &mut Face, shot: &Shot, t: f32, line: bool, aside: bool) {
    let own = shot.words.iter().filter(|w| if w.aside { aside } else { line });
    let round = shot.adlibs.iter().filter(|_| aside);
    let mut open = 0.0f32;
    // The one begun last tells.
    let now = own.chain(round).filter(|w| t > w.at - 0.06 && t < w.at + w.hold.max(0.08) + 0.1).max_by(|a, b| a.at.total_cmp(&b.at));
    if let Some(w) = now {
        // Held until the next one at the longest.
        if let Some(shapes) = mouth(&w.text, t - w.at, w.hold.clamp(0.1, 3.5)) {
            // What hits hard is shouted, as far as a mouth can with that vowel.
            let loud = if shot.heavy && !w.aside { 0.55 } else { 0.0 };
            for (shape, much) in shapes {
                let shout = if shape == shape::I || shape == shape::U { 0.0 } else { loud * much };
                face.shapes[shape] = face.shapes[shape].max(much - shout);
                face.shapes[shape::SHOUT] = face.shapes[shape::SHOUT].max(shout);
                open = open.max(much);
            }
            if w.hold > 0.7 {
                // Loud and long: the whole face with it.
                let k = smooth((t - w.at - 0.15) / 0.3) * smooth((w.at + w.hold - t) / 0.2);
                face.shapes[shape::BROWS_UP] = face.shapes[shape::BROWS_UP].max(0.5 * k);
            }
        }
    }
    face.shapes[shape::SMILE] *= 1.0 - 0.6 * open;
    // Nobody sings through a grin.
    face.shapes[shape::GRIN] *= 1.0 - open;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_the_vowels_of_a_word() {
        for (word, told) in [
            ("Love", "o"),
            ("machine", "ai"),
            ("dream", "i"),
            ("away", "ae"),
            ("you", "o"),
            ("ミク", "iu"),
            ("きゃ", "a"),
            ("テト", "eo"),
            ("ララー", "aa"),
            ("ん", ""),
            ("사랑", "aa"),
            ("любовь", "uo"),
            ("mmm", ""),
        ] {
            let heard = String::from_utf8(vowels(word)).unwrap();
            // Two letters for one sound may be told either way.
            let same = heard == told || word == "you" && heard == "u";
            assert!(same, "{word}: {heard}, not {told}");
        }
        assert_eq!(vowels("世界").len(), 2);
        // They are not all the same one.
        let some: std::collections::HashSet<u8> = vowels("夜空星光電車海風").into_iter().collect();
        assert!(some.len() > 2, "{some:?}");
    }

    #[test]
    fn a_mouth_opens_with_a_word_and_shuts_after_it() {
        let open = |t: f32, hold: f32| mouth("love", t, hold).map_or(0.0, |s| s.iter().map(|s| s.1).fold(0.0, f32::max));
        assert_eq!(open(-0.2, 0.4), 0.0);
        assert!(open(0.1, 0.4) > 0.6 && open(0.3, 0.4) > 0.6);
        assert!(open(2.0, 2.5) > 0.6, "held");
        assert_eq!(open(0.6, 0.4), 0.0);
        // Never from open to shut in one frame.
        let mut was = 0.0;
        for k in -10..80 {
            let now = open(k as f32 / 60.0, 0.8);
            assert!((now - was).abs() < 0.62, "{was} to {now} at {k}");
            was = now;
        }
    }
}
