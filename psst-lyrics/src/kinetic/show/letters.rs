//! Words as solid letters: shaped once, cut from their outlines once, drawn as often as
//! wanted. Everything here is measured in ems, from a word's start on its baseline, y up.

use std::{collections::HashMap, sync::Arc};

use cosmic_text::{CacheKey, Weight};
use glam::Vec2;

use crate::{
    kinetic::film::Face,
    tongue,
    space::{
        mesh::{self, Body},
        Engine, MeshId,
    },
    text::{TextEngine, OUTLINE_SIZE},
};

/// How a letter is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Make {
    /// A solid body with a rounded edge.
    #[default]
    Solid,
    /// A glass tube along its outline.
    Tube,
    /// Its face alone.
    Flat,
    /// A solid body with corners all along its edges, so that it can run.
    Soft,
}

struct Glyph {
    rings: Vec<Vec<Vec2>>,
    /// Its box: left, bottom, right, top.
    ink: [f32; 4],
    /// The middle of its thickest part and how far that reaches, once asked for.
    heart: Option<(Vec2, f32)>,
    delicate: bool,
    /// Its meshes, by [`Make`], once needed.
    meshes: [Option<Option<MeshId>>; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct Letter {
    pub glyph: u32,
    /// Where its origin goes.
    pub at: Vec2,
    /// The middle of its box.
    pub mid: Vec2,
    /// Half its box.
    pub half: Vec2,
}

/// A word ready to be placed.
#[derive(Clone, Debug, Default)]
pub struct Word {
    pub letters: Vec<Letter>,
    /// The box round all its letters: left, bottom, right, top.
    pub ink: [f32; 4],
    /// Its letters hold on to each other and move as one.
    pub joined: bool,
    /// Its last letter is the leftmost.
    pub leftward: bool,
}

impl Word {
    pub fn width(&self) -> f32 {
        self.ink[2] - self.ink[0]
    }

    pub fn height(&self) -> f32 {
        self.ink[3] - self.ink[1]
    }

    pub fn mid(&self) -> Vec2 {
        Vec2::new((self.ink[0] + self.ink[2]) * 0.5, (self.ink[1] + self.ink[3]) * 0.5)
    }

    fn shift(&mut self, x: f32) {
        for l in &mut self.letters {
            l.at.x += x;
            l.mid.x += x;
        }
        self.ink[0] += x;
        self.ink[2] += x;
    }

    /// Goes on with `other`.
    fn add(&mut self, other: Word) {
        let (a, b) = (self.ink, other.ink);
        self.ink = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
        self.letters.extend(other.letters);
    }
}

/// What a typeface measures.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    /// The height of its capitals, or of its small letters with their ascenders.
    pub cap: f32,
    pub space: f32,
}

#[derive(Default)]
pub struct Letters {
    glyphs: Vec<Glyph>,
    /// By letter, whether it is delicate, and how much larger than in its font, in thousandths.
    by_key: HashMap<(CacheKey, bool, u32), Option<u32>>,
    words: HashMap<(Face, String), Option<Arc<Word>>>,
    sizes: HashMap<Face, Sizes>,
}

impl Letters {
    /// `raw` as `face` shows it, or `None` when nothing of it can be drawn.
    pub fn word(&mut self, text: &mut TextEngine, face: Face, raw: &str) -> Option<Arc<Word>> {
        let shown = shown(face, raw);
        if shown.is_empty() {
            return None;
        }
        let key = (face, shown);
        if let Some(word) = self.words.get(&key) {
            return word.clone();
        }
        let word = self.cut(text, face, &key.1).map(Arc::new);
        self.words.insert(key, word.clone());
        word
    }

    /// A pictogram.
    pub fn icon(&mut self, text: &mut TextEngine, icon: char) -> Option<Arc<Word>> {
        let mut buf = [0u8; 4];
        self.word(text, Face::Emoji, icon.encode_utf8(&mut buf))
    }

    pub fn sizes(&mut self, text: &mut TextEngine, face: Face) -> Sizes {
        if let Some(s) = self.sizes.get(&face) {
            return *s;
        }
        let weight = Weight(face.weight());
        let mut width = |s: &str| text.shape(s, face.family(), face.italic(), weight).1;
        // Wide and slanted letters need more between words than their font gives them, more so
        // with their sides showing.
        let space = (width("H H") - width("HH")).max(0.48 * width("o")).clamp(0.2, 0.5);
        let cap = match self.square(text, face) {
            Some((_, high)) => high,
            None => self.latin(text, face),
        };
        let sizes = Sizes { cap, space };
        self.sizes.insert(face, sizes);
        sizes
    }

    /// How high the capitals of `face` stand.
    fn latin(&mut self, text: &mut TextEngine, face: Face) -> f32 {
        self.set(text, face, "H", 1.0, 0.0).map_or(0.7, |w| w.0.ink[3].max(0.2))
    }

    /// For a face whose letters fill squares, where those stand from the line and how high
    /// they are.
    fn square(&mut self, text: &mut TextEngine, face: Face) -> Option<(f32, f32)> {
        if !face.square() {
            return None;
        }
        let of = if matches!(face, Face::BlackHan | Face::SongMyung) { "한" } else { "国" };
        let ink = self.set(text, face, of, 1.0, 0.0)?.0.ink;
        Some((ink[1], (ink[3] - ink[1]).max(0.2)))
    }

    /// `shown` in `face`, or in one like it that has the letters, as large as `face` would
    /// have them.
    fn cut(&mut self, text: &mut TextEngine, face: Face, shown: &str) -> Option<Word> {
        if let Some(near) = near(face, shown) {
            return self.patched(text, face, near, shown);
        }
        let own = face.speaking(shown);
        let square = self.square(text, own).filter(|_| shown.chars().any(tongue::broad));
        let (foot, high) = square.unwrap_or_else(|| (0.0, self.latin(text, own)));
        let scale = if own == face && (square.is_some() || !own.square()) {
            1.0
        } else {
            // Capitals among characters are a little lower than those are.
            self.sizes(text, face).cap * if square.is_none() && face.square() { 0.9 } else { 1.0 } / high
        };
        self.set(text, own, shown, scale, -foot * scale).map(|w| w.0)
    }

    /// `shown` in `near`, as large as `face` would have it, where that lacks a character or two:
    /// one it has in another form is written that way, and only what is left then is borrowed.
    fn patched(&mut self, text: &mut TextEngine, face: Face, near: Face, shown: &str) -> Option<Word> {
        let high = self.sizes(text, face).cap;
        let mut runs: Vec<(Face, String)> = Vec::new();
        for c in shown.chars() {
            let (own, c) = match written(near, c) {
                Some(c) => (near, c),
                None => SQUARE.iter().find_map(|f| Some((*f, written(*f, c)?))).unwrap_or((Face::Han, c)),
            };
            match runs.last_mut().filter(|r| r.0 == own) {
                Some(run) => run.1.push(c),
                None => runs.push((own, c.to_string())),
            }
        }
        let mut word: Option<Word> = None;
        let mut x = 0.0;
        for (own, run) in runs {
            let (foot, tall) = self.square(text, own).unwrap_or((0.0, 0.8));
            let scale = high / tall;
            let Some((mut part, wide)) = self.set(text, own, &run, scale, -foot * scale) else { continue };
            part.shift(x);
            x += wide;
            match &mut word {
                Some(word) => word.add(part),
                None => word = Some(part),
            }
        }
        word
    }

    /// `shown` in `face`, `scale` times as large and `up` from the line, and where what follows
    /// it would begin.
    fn set(&mut self, text: &mut TextEngine, face: Face, shown: &str, scale: f32, up: f32) -> Option<(Word, f32)> {
        let (shaped, wide) = text.shape(shown, face.family(), face.italic(), Weight(face.weight()));
        let scale = (scale * 1000.0).round() / 1000.0;
        let mut word = Word {
            letters: Vec::with_capacity(shaped.len()),
            ink: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
            joined: tongue::joined(shown),
            leftward: tongue::leftward(shown),
        };
        for mut l in shaped {
            l.x *= scale;
            l.y = l.y * scale + up;
            let Some(glyph) = self.glyph(text, face, l.key, scale) else { continue };
            let ink = self.glyphs[glyph as usize].ink;
            let b = [ink[0] + l.x, ink[1] + l.y, ink[2] + l.x, ink[3] + l.y];
            word.ink = [
                word.ink[0].min(b[0]),
                word.ink[1].min(b[1]),
                word.ink[2].max(b[2]),
                word.ink[3].max(b[3]),
            ];
            word.letters.push(Letter {
                glyph,
                at: Vec2::new(l.x, l.y),
                mid: Vec2::new((b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5),
                half: Vec2::new((b[2] - b[0]) * 0.5, (b[3] - b[1]) * 0.5),
            });
        }
        (!word.letters.is_empty()).then_some((word, wide * scale))
    }

    fn glyph(&mut self, text: &mut TextEngine, face: Face, key: CacheKey, scale: f32) -> Option<u32> {
        let delicate = face.delicate();
        let own = (key, delicate, (scale * 1000.0).round() as u32);
        if let Some(found) = self.by_key.get(&own) {
            return *found;
        }
        let rings = text
            .outline(key)
            .map(|commands| mesh::flatten(&commands, scale / OUTLINE_SIZE, 0.0016))
            .filter(|r| !r.is_empty());
        let id = rings.map(|rings| {
            let mut ink = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in rings.iter().flatten() {
                ink = [ink[0].min(p.x), ink[1].min(p.y), ink[2].max(p.x), ink[3].max(p.y)];
            }
            self.glyphs.push(Glyph {
                rings,
                ink,
                heart: None,
                delicate,
                meshes: [None; 4],
            });
            self.glyphs.len() as u32 - 1
        });
        self.by_key.insert(own, id);
        id
    }

    /// The middle of the largest circle that fits inside a letter, from its origin, and the
    /// circle's radius.
    pub fn heart(&mut self, glyph: u32) -> (Vec2, f32) {
        let g = &mut self.glyphs[glyph as usize];
        if let Some(found) = g.heart {
            return found;
        }
        let edges: Vec<(Vec2, Vec2)> = g.rings.iter().flat_map(|r| (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]))).collect();
        // How deep inside a point is, or none for one outside.
        let depth = |p: Vec2| -> f32 {
            let mut winds = 0;
            let mut near = f32::MAX;
            for &(a, b) in &edges {
                if (a.y <= p.y) != (b.y <= p.y) {
                    let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                    if x > p.x {
                        winds += if b.y > a.y { 1 } else { -1 };
                    }
                }
                let d = b - a;
                let k = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                near = near.min((a + d * k).distance_squared(p));
            }
            if winds == 0 {
                0.0
            } else {
                near.sqrt()
            }
        };
        let (lo, hi) = (Vec2::new(g.ink[0], g.ink[1]), Vec2::new(g.ink[2], g.ink[3]));
        let n = 26;
        let mut best = ((lo + hi) * 0.5, 0.0);
        for i in 0..n * n {
            let at = lo + (hi - lo) * Vec2::new((i % n) as f32 + 0.5, (i / n) as f32 + 0.5) / n as f32;
            let d = depth(at);
            if d > best.1 {
                best = (at, d);
            }
        }
        // Closer in from there.
        let mut step = (hi - lo).max_element() / n as f32;
        for _ in 0..7 {
            let from = best.0;
            for way in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y, Vec2::ONE, -Vec2::ONE, Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0)] {
                let at = from + way * step;
                let d = depth(at);
                if d > best.1 {
                    best = (at, d);
                }
            }
            step *= 0.6;
        }
        g.heart = Some(best);
        best
    }

    /// The mesh of a letter, cut the first time it is needed.
    pub fn mesh(&mut self, engine: &mut Engine, glyph: u32, make: Make) -> Option<MeshId> {
        let g = &mut self.glyphs[glyph as usize];
        if let Some(found) = g.meshes[make as usize] {
            return found;
        }
        let made = match make {
            Make::Solid => mesh::extrude(
                g.rings.clone(),
                Body {
                    depth: 0.2,
                    bevel: if g.delicate { 0.004 } else { 0.013 },
                    tolerance: 0.002,
                },
            ),
            Make::Flat => mesh::extrude(
                g.rings.clone(),
                Body {
                    depth: 0.0,
                    bevel: 0.0,
                    tolerance: 0.004,
                },
            ),
            Make::Soft => mesh::extrude(
                g.rings.iter().map(|r| mesh::stepped(r, 0.035)).collect(),
                Body {
                    depth: 0.2,
                    bevel: if g.delicate { 0.004 } else { 0.013 },
                    tolerance: 0.002,
                },
            ),
            Make::Tube => mesh::piped(&g.rings, if g.delicate { 0.009 } else { 0.017 }, 6),
        };
        let id = made.map(|m| engine.add(&m));
        g.meshes[make as usize] = Some(id);
        id
    }

    /// Whether [`Self::mesh`] would have to cut the letter first.
    pub fn uncut(&self, glyph: u32, make: Make) -> bool {
        self.glyphs[glyph as usize].meshes[make as usize].is_none()
    }
}

/// The faces that have Chinese characters, the heavy ones first.
const SQUARE: [Face; 4] = [Face::Dela, Face::Reggae, Face::Kaisei, Face::DotGothic];

/// How `face` can write `c`: as it is, or in its older, newer or simplified form.
fn written(face: Face, c: char) -> Option<char> {
    let mut buf = [0u8; 4];
    let mut has = |c: char| !tongue::broad(c) || !c.is_alphanumeric() || face.covers(c.encode_utf8(&mut buf)) > 0.5;
    if has(c) {
        Some(c)
    } else {
        tongue::forms(c).find(|c| has(*c))
    }
}

/// For a word with characters `face` cannot write as they are, the face it is to be set in all
/// the same: itself, or the one most like it, as long as that has most of the word.
fn near(face: Face, shown: &str) -> Option<Face> {
    if matches!(face, Face::Han | Face::Emoji) || !shown.chars().any(tongue::broad) {
        return None;
    }
    let own = if face.square() { face } else { face.speaking(shown) };
    if own != Face::Han && own.covers(shown) == 1.0 {
        return None;
    }
    let near = if own == Face::Han { face.speaking("国") } else { own };
    let (all, has) = shown.chars().filter(|c| tongue::broad(*c)).fold((0, 0), |(all, has), c| (all + 1, has + usize::from(written(near, c).is_some())));
    (has * 2 >= all).then_some(near)
}

/// The word as shown: sentence punctuation trimmed from its ends, capitals for faces set in
/// capitals. Symbols that belong to the word stay: $uicideboy$, #1, 100%, A$AP.
pub fn shown(face: Face, raw: &str) -> String {
    let loose = |c: char| c.is_whitespace() || ",.;:\"“”„«»()[]{}…–—-_/\\¿¡‘、。，．：；・･「」『』（）【】〈〉《》〜～،؛।".contains(c);
    let trimmed = raw.trim_matches(loose).trim_start_matches(['!', '?', '！', '？']);
    let text = if trimmed.is_empty() { raw.trim() } else { trimmed };
    if face.caps() {
        text.to_uppercase()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::FONT_FILES;

    #[test]
    fn words_are_cut_from_every_face() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        for face in [Face::Anton, Face::Unbounded, Face::Pirata, Face::DmSerif, Face::Inter, Face::Sacramento] {
            let s = letters.sizes(&mut text, face);
            assert!((0.4..1.1).contains(&s.cap) && s.space > 0.1, "{face:?}: {s:?}");
            let w = letters.word(&mut text, face, "(Hello,").unwrap();
            assert_eq!(w.letters.len(), 5, "{face:?}");
            assert!(w.width() > 0.8 && w.height() > 0.4, "{face:?}: {:?}", w.ink);
            for l in &w.letters {
                let g = &letters.glyphs[l.glyph as usize];
                let body = Body { depth: 0.2, bevel: 0.01, tolerance: 0.002 };
                assert!(mesh::extrude(g.rings.clone(), body).is_some(), "{face:?}");
                assert!(mesh::piped(&g.rings, 0.015, 6).is_some(), "{face:?}");
            }
        }
        assert!(letters.icon(&mut text, '🔥').is_some());
        assert!(letters.word(&mut text, Face::Anton, "...").is_some_and(|w| !w.letters.is_empty()));
        assert!(letters.word(&mut text, Face::Anton, "  ").is_none());
    }

    /// The thickest part of a letter is inside it, and as thick as its strokes are.
    #[test]
    fn a_letters_heart_is_in_its_stroke() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        for (face, least) in [(Face::Anton, 0.08), (Face::ArchivoBlack, 0.08), (Face::DmSerif, 0.05)] {
            let w = letters.word(&mut text, face, "HOLE").unwrap();
            for l in &w.letters {
                let ink = letters.glyphs[l.glyph as usize].ink;
                let (at, r) = letters.heart(l.glyph);
                assert!(r > least && r < 0.3, "{face:?}: {r}");
                assert!(at.x - r >= ink[0] - 1e-3 && at.x + r <= ink[2] + 1e-3, "{face:?}: {at} {r} in {ink:?}");
                assert!(at.y - r >= ink[1] - 1e-3 && at.y + r <= ink[3] + 1e-3, "{face:?}: {at} {r} in {ink:?}");
            }
        }
    }

    /// A character a face lacks is written another way, or it alone is borrowed.
    #[test]
    fn one_character_missing_changes_no_other() {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        let mut of = |face, word: &str| letters.word(&mut text, face, word).unwrap().letters.iter().map(|l| l.glyph).collect::<Vec<_>>();
        for face in SQUARE {
            assert_eq!(of(face, "电波"), of(face, "電波"), "{face:?}");
            assert_eq!(of(Face::Anton, "电波"), of(Face::Anton, "電波"));
        }
        assert_eq!(of(Face::Kaisei, "淚"), of(Face::Kaisei, "涙"));
        // Only one of them has the last one here, whichever way it is written.
        let (whole, borrowed) = (of(Face::Kaisei, "夜空"), of(Face::Kaisei, "夜芮"));
        assert_eq!((whole[0], borrowed.len()), (borrowed[0], 2));
        assert_ne!(whole[1], borrowed[1]);
    }

    #[test]
    fn symbols_that_belong_to_a_word_stay() {
        assert_eq!(shown(Face::Anton, "(a$ap,"), "A$AP");
        assert_eq!(shown(Face::Inter, "\"100%\""), "100%");
        assert_eq!(shown(Face::Inter, "?!"), "?!");
    }
}
