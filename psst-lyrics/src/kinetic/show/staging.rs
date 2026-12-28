//! How a line is built: the words of a shot set as solid type in one of many ways, each with
//! camera work of its own. Everything is laid out in the line's own frame, standing on y = 0
//! and facing +z; the show then puts it where it belongs in the world.
//!
//! Lengths are in world units. A poster is about ten wide.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    apart::Paint,
    camera::Angle,
    cast::World,
    danced::Card,
    kit::Kit,
    letters::{Letters, Word as Cut},
    motion::{either, rand},
    sight::judge,
    singers::Share,
    station::{boxed, Carry, Come, Finish, Go, Knock, Look, Piece, Prop, Station, Travel},
    sung::Plan,
    watch,
    world::{luma, Tones},
};
use crate::{
    kinetic::{
        film::{Face, Film, Fx, Shot, Tie, Word},
        lexicon,
    },
    space::{Body, How, Stuff},
    text::TextEngine,
    tongue,
};

/// The ways a line can be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Staging {
    /// Rows of words, each as wide as the block.
    Poster,
    /// Scattered in depth; from the one right spot they line up into a poster.
    Align,
    /// Each phrase a step higher and farther back.
    Stairs,
    /// One phrase behind the other, the camera flying through them.
    Queue,
    /// Round a ring, the camera circling it.
    Ring,
    /// One long line along a wall, seen from the side, the camera running along it.
    Track,
    /// Lying on the ground, seen from above.
    Floor,
    /// Phrases stacked into a tower, each turned a little from the last.
    Tower,
    /// Phrases on the sides of a big block, the camera going round it.
    Cube,
    /// On the walls to both sides, the camera going down the middle.
    Corridor,
    /// The strongest word with copies of itself going off behind it.
    Echo,
    /// Small, in the middle, and still.
    Quiet,
    /// A line that hits hard: small words, then the one that carries it, huge.
    Heavy,
    /// Letters on blocks, for a word spelled out.
    Spell,
    /// With a photograph.
    Portrait,
    /// One word to a cut, as large as the picture.
    Burst,
    /// A wall of the line over and over, sliding.
    Tiles,
    /// Each phrase on a letter of the one before, the camera going in.
    Dive,
    /// The song's name.
    Title,
    /// The song's name once more, in the middle of it.
    Break,
    /// After the last line.
    Outro,
    /// Nobody sings: the place itself, and the camera on the move in it.
    Vista,
    /// The artist's photographs in dots, as large as the picture.
    Faces,
    /// The song's record, turning.
    Record,
    /// Plates with a hole through them, one behind the other, the camera flying in.
    Rings,
    /// The song's name in rows, sliding past each other.
    Banner,
    /// Nobody sings, and whoever does otherwise dances.
    Solo,
    /// Whoever sings, with the words round them.
    Sung,
}

impl Staging {
    pub const ALL: [Staging; 28] = [
        Staging::Poster,
        Staging::Align,
        Staging::Stairs,
        Staging::Queue,
        Staging::Ring,
        Staging::Track,
        Staging::Floor,
        Staging::Tower,
        Staging::Cube,
        Staging::Corridor,
        Staging::Echo,
        Staging::Quiet,
        Staging::Heavy,
        Staging::Spell,
        Staging::Portrait,
        Staging::Burst,
        Staging::Tiles,
        Staging::Dive,
        Staging::Title,
        Staging::Break,
        Staging::Outro,
        Staging::Vista,
        Staging::Faces,
        Staging::Record,
        Staging::Rings,
        Staging::Banner,
        Staging::Solo,
        Staging::Sung,
    ];

    /// Whether it follows from what the line is rather than from taste.
    pub fn fixed(self) -> bool {
        matches!(self, Staging::Spell | Staging::Sung) || self.wordless()
    }

    /// Whether nothing is sung in it.
    pub fn wordless(self) -> bool {
        use Staging::*;
        matches!(self, Title | Break | Outro | Vista | Faces | Record | Rings | Banner | Solo)
    }

    /// Whether it only works on a ground of its own.
    pub fn apart(self) -> bool {
        use Staging::*;
        matches!(self, Burst | Tiles | Dive | Faces | Record | Rings | Banner)
    }
}

/// The letters of a world: their faces and what they are made of.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub big: Face,
    /// The word a line is built on, now and then in a face of its own.
    pub key_face: Face,
    pub small: Face,
    /// Words, the words that matter, and small words.
    pub word: Finish,
    pub key: Finish,
    pub minor: Finish,
    /// Blocks and steps.
    pub block: Finish,
    /// What goes on blocks.
    pub on_block: Finish,
    /// Steps, and the light along their edge.
    pub step: Finish,
    pub edge: Finish,
    /// How deep letters are, in heights of a capital.
    pub deep: f32,
    /// How dark the air is made behind words, where what is behind them is busy.
    pub shade: f32,
    pub come: Come,
    pub key_come: Come,
}

/// A word's place on a flat block, from the middle of its foot.
#[derive(Clone, Debug)]
pub struct Spot {
    pub i: usize,
    pub word: Arc<Cut>,
    pub at: Vec2,
    pub size: f32,
    pub row: usize,
    pub small: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub spots: Vec<Spot>,
    pub w: f32,
    pub h: f32,
    pub rows: usize,
}

impl Block {
    /// Puts a word and its particles down with their foot at `at`, `high` times as large.
    fn set(&mut self, u: &Unit, at: Vec2, high: f32, row: usize) {
        for (k, (i, word, size, mid)) in u.parts.iter().enumerate() {
            self.spots.push(Spot {
                i: *i,
                word: word.clone(),
                at: at + *mid * high,
                size: size * high,
                row,
                small: u.small || k > 0,
            });
        }
    }
}

pub struct Stager<'a> {
    pub film: &'a Film,
    pub shot: &'a Shot,
    pub text: &'a mut TextEngine,
    pub letters: &'a mut Letters,
    pub kit: &'a Kit,
    pub style: Style,
    pub aspect: f32,
    pub seed: u32,
    /// The word the line is built on.
    pub key: usize,
    pub tones: Tones,
    /// The ground of its own a line stands on, and the one it plays against.
    pub apart: Option<(Paint, Paint)>,
    /// Whether several cameras cover it.
    pub covered: bool,
    /// Whether nothing may flash.
    pub steady: bool,
    /// Whether the camera is to keep still.
    pub calm: bool,
    pub world: World,
    /// How the line shares the picture with whoever sings it.
    pub share: Option<Share>,
    /// The pictures of a line they sing.
    pub plan: Option<Plan>,
}

/// A word with the particles that hang from it, as one thing to be set: which word each part
/// is, its letters, its size and where its middle goes, from the foot of the first on, with
/// capitals one high.
struct Unit {
    parts: Vec<(usize, Arc<Cut>, f32, Vec2)>,
    wide: f32,
    /// How far down and up its ink goes: tails under the line, marks over the capitals.
    ink: [f32; 2],
    face: Face,
    small: bool,
    /// Which sung line it belongs to, so rows break where the singer does.
    line: usize,
    /// Whether nothing stands between it and the one before.
    tied: bool,
    /// How much room it is worth.
    weight: f32,
}

/// The word a line is built on, on its own: how wide it is with its particles, how high, where
/// it ends on its line, and how high its capitals are.
struct Giant {
    piece: Piece,
    wide: f32,
    high: f32,
    end: Vec3,
    cap: f32,
}

/// Units in a row whose capitals are one high: where each begins and how large it is, how wide
/// they are together, and how far down and up their ink goes.
struct Row {
    at: Vec<(Vec2, f32)>,
    wide: f32,
    ink: [f32; 2],
}

/// How high a small word stands beside a large one, a particle beside the word it hangs from,
/// and a particle beside a word that is small itself.
const SMALL: f32 = 0.6;
const TAIL: f32 = 0.64;
const SMALL_TAIL: f32 = 0.8;
/// How near a particle stands to its word.
const TIGHT: f32 = 0.05;
/// What is left between two small words one over the other.
const LEAD: f32 = 0.09;

pub(super) const DEG: f32 = std::f32::consts::PI / 180.0;

/// An angle in degrees: turned left, tilted up, rolled, and how wide it sees.
pub(super) fn angle(yaw: f32, pitch: f32, roll: f32, spread: f32) -> Angle {
    Angle {
        yaw: yaw * DEG,
        pitch: pitch * DEG,
        roll: roll * DEG,
        spread,
    }
}

/// How wide a word gets while it is sung: what grows needs that room from the start.
pub(super) fn swells(fx: Fx) -> f32 {
    match fx {
        Fx::Big => 1.22,
        Fx::Stretch => 1.24,
        _ => 1.0,
    }
}

/// A word that goes small beside the words that matter.
pub(super) fn small_word(w: &Word) -> bool {
    !w.emphasis && w.spelled == 0 && w.small && w.text.chars().filter(|c| c.is_alphanumeric()).count() <= 5
}

/// A small word that leads up to the next: "the", but not a particle, which ends what it is in.
pub(super) fn leads(w: &Word) -> bool {
    small_word(w) && w.tie != Tie::Tail
}

impl Stager<'_> {
    /// A line keeps to two faces. Where the word it is built on has one of its own, a chorus, a
    /// hard line and the song's name are set in that and one other; every other line is set in
    /// the large face and the small one.
    fn two_faces(&mut self, staging: Staging) {
        let named = staging.wordless();
        let loud = self.shot.chorus || self.shot.heavy || named;
        let large = named || self.shot.lead().any(|(i, w)| i != self.key && !small_word(w));
        let s = &mut self.style;
        if s.key_face == s.big || s.small == s.big || s.small == s.key_face {
            return;
        }
        if !loud {
            s.key_face = s.big;
        } else if large {
            s.small = s.big;
        }
    }

    /// Whether the line runs from right to left: it is set as if it didn't, and turned round
    /// when it is done.
    pub(super) fn leftward(&self) -> bool {
        if self.shot.words.is_empty() {
            return tongue::leftward(&self.film.title);
        }
        tongue::leftward(&self.shot.words.iter().map(|w| w.text.as_str()).collect::<String>())
    }

    pub(super) fn r(&self, k: u32) -> f32 {
        rand(self.seed, k)
    }

    /// -1 or 1.
    pub(super) fn side(&self, k: u32) -> f32 {
        if self.r(k) < 0.5 {
            -1.0
        } else {
            1.0
        }
    }

    pub(super) fn tall(&self) -> bool {
        self.aspect < 0.9
    }

    /// The words sung by the lead, in order; ad-libs are set apart.
    fn order(&self) -> Vec<usize> {
        self.shot.lead().map(|w| w.0).collect()
    }

    pub(super) fn blank(&self) -> Station {
        // Lower down there are the heads of those before the stage.
        let mut safe: [f32; 4] = match self.world {
            World::Stage | World::Arena => [-0.84, -0.6, 0.84, 0.84],
            // Over them the band looks on.
            World::Showtime => [-0.84, -0.7, 0.84, 0.36],
            _ => [-0.84, -0.7, 0.84, 0.78],
        };
        if self.thrown_in() {
            // Room for a strip above and below.
            safe[1] = safe[1].max(-0.6);
            safe[3] = safe[3].min(0.68);
        }
        let safe = self.fit(safe);
        Station {
            shot: 0,
            staging: Staging::Poster,
            start: self.shot.start,
            end: self.shot.end,
            pieces: Vec::new(),
            props: Vec::new(),
            base: Vec3::ZERO,
            yaw: 0.0,
            points: Vec::new(),
            looks: Vec::new(),
            angle: [angle(-8.0, 0.0, 0.0, 0.45), angle(8.0, 0.0, 0.0, 0.45)],
            safe,
            travel: Travel::Cut,
            knocks: Vec::new(),
            soft: 0.0,
            push: 0.06,
            slide: Vec3::ZERO,
            table: false,
            levels: Vec::new(),
            apart: None,
            ground: 0.0,
            tones: Default::default(),
            dark: 0.0,
            pounce: None,
            share: self.share,
            places: Vec::new(),
            home: false,
            gloom: None,
            print: None,
            wall: None,
        }
    }

    /// Part of the picture, or where that goes in the part a singer leaves.
    pub(super) fn fit(&self, safe: [f32; 4]) -> [f32; 4] {
        self.share.map_or(safe, |s| s.fit(safe))
    }

    /// How many rows a line may have.
    fn most(&self) -> usize {
        if self.tall() {
            6
        } else if self.share.is_some() && self.shape() < 1.45 {
            5
        } else {
            4
        }
    }

    /// The piece for word `i`, its middle at `place`.
    pub(super) fn piece(&self, i: usize, word: Arc<Cut>, size: f32, place: Mat4, small: bool) -> Piece {
        let w = &self.shot.words[i];
        let strong = i == self.key && !small;
        let mut finish = if small {
            self.style.minor
        } else if strong || w.emphasis {
            self.style.key
        } else {
            self.style.word
        };
        if let Some(tint) = w.tint {
            finish.face = super::linear(tint);
        }
        let face = match i {
            _ if small => self.style.small,
            _ if i == self.key => self.style.key_face,
            _ => self.style.big,
        };
        if face.dense() {
            finish = finish.along_the_rim();
        }
        let cap = 0.72;
        Piece {
            word,
            of: i,
            place,
            size,
            deep: size * cap * self.style.deep * if small { 0.7 } else { 1.0 },
            finish,
            sung: w.at,
            on: w.at - 0.05,
            hold: w.hold,
            off: f32::MAX,
            come: if strong || w.emphasis { self.style.key_come } else { self.style.come },
            go: Go::Stay,
            fx: w.fx,
            life: None,
            strong,
            bend: 0.0,
            trail: (0, Vec3::ZERO),
            away: Vec3::ZERO,
            drift: Vec3::ZERO,
            level: 0,
            ghost: 0.0,
            plate: None,
            seed: self.seed ^ (i as u32).wrapping_mul(0x9E37_79B9),
        }
    }

    /// The words of `order` as things to be set, particles with the word before them: large ones
    /// and small ones, or all of them in `one` face.
    fn units(&mut self, order: &[usize], one: Option<Face>) -> Vec<Unit> {
        let shot = self.shot;
        let mut out: Vec<Unit> = Vec::with_capacity(order.len());
        // Of one or two words each matters.
        let lone = order.iter().filter(|&&i| shot.words[i].tie != Tie::Tail).count() <= 2;
        for &i in order {
            let w = &shot.words[i];
            if let Some(u) = out.last_mut().filter(|_| w.tie == Tie::Tail) {
                let Some(word) = self.letters.word(self.text, u.face, &w.text) else { continue };
                let size = if u.small { SMALL_TAIL } else { TAIL } / self.letters.sizes(self.text, u.face).cap;
                let wide = word.width() * size;
                let from = u.wide + TIGHT;
                u.parts.push((i, word.clone(), size, Vec2::new(from + wide * 0.5, word.mid().y * size)));
                u.wide = from + wide;
                u.ink = [u.ink[0].min(word.ink[1] * size), u.ink[1].max(word.ink[3] * size)];
                continue;
            }
            let small = one.is_none() && !lone && i != self.key && small_word(w);
            let face = one.unwrap_or(match i {
                _ if small => self.style.small,
                _ if i == self.key => self.style.key_face,
                _ => self.style.big,
            });
            let Some(word) = self.letters.word(self.text, face, &w.text) else { continue };
            let size = 1.0 / self.letters.sizes(self.text, face).cap;
            let wide = word.width() * size * swells(w.fx);
            out.push(Unit {
                parts: vec![(i, word.clone(), size, Vec2::new(wide * 0.5, word.mid().y * size))],
                wide,
                ink: [word.ink[1] * size, word.ink[3] * size],
                face,
                small,
                line: shot.breaks.iter().filter(|&&b| b as usize <= i).count(),
                tied: w.tie != Tie::Free,
                weight: match i {
                    _ if small => 0.8,
                    _ if i == self.key => 1.7,
                    _ if w.emphasis => 1.3,
                    _ => 1.0,
                },
            });
        }
        out
    }

    /// Units side by side, all on one foot. Two small words stand one over the other where a
    /// large one follows, as high as both: whoever comes to it late still reads them in order.
    /// `gap` is the space of the large face and that of the small one.
    fn row(units: &[Unit], gap: [f32; 2]) -> Row {
        let mut at = Vec::with_capacity(units.len());
        let plain = units.iter().all(|u| u.small);
        let high = |u: &Unit| if u.small && !plain { SMALL } else { 1.0 };
        let mut x = 0.0;
        let mut k = 0;
        while k < units.len() {
            let u = &units[k];
            if let Some(before) = k.checked_sub(1).map(|b| &units[b]) {
                // Next to nothing where the script has no spaces.
                let space = |u: &Unit| gap[usize::from(u.small)] * high(u) * 0.5;
                x += if u.tied { 0.08 * (high(u) + high(before)) } else { space(u) + space(before) };
            }
            let run = units[k..].iter().take_while(|u| u.small).count();
            let first = k == 0 || !units[k - 1].small;
            if let ([a, b, _, ..], 2, true) = (&units[k..], run, first) {
                let high = (1.0 - LEAD) * 0.5;
                let apart = LEAD + (a.ink[0] - b.ink[1] + 1.0) * high > 0.03;
                if a.line == b.line && apart && (a.wide / b.wide.max(0.01)).ln().abs() < 0.75 {
                    at.extend([(Vec2::new(x, 1.0 - high), high), (Vec2::new(x, 0.0), high)]);
                    x += a.wide.max(b.wide) * high;
                    k += 2;
                    continue;
                }
            }
            at.push((Vec2::new(x, 0.0), high(u)));
            x += u.wide * high(u);
            k += 1;
        }
        let ink = units.iter().zip(&at).fold([0.0f32, 0.0f32], |[low, top], (u, (at, k))| [low.min(at.y + u.ink[0] * k), top.max(at.y + u.ink[1] * k)]);
        Row { at, wide: x, ink }
    }

    /// Sets words in rows, each row as wide as the block: the words that matter big, small
    /// ones beside them. The block is `width` wide and as near `aspect` as it can be.
    pub fn block(&mut self, order: &[usize], width: f32, aspect: f32, max_rows: usize) -> Block {
        let units = self.units(order, None);
        let n = units.len();
        if n == 0 {
            return Block::default();
        }
        // Wide letters need more between words than narrow ones.
        let gap = [self.style.big, self.style.small].map(|face| {
            let sizes = self.letters.sizes(self.text, face);
            (sizes.space / sizes.cap).clamp(0.3, 0.55)
        });
        // Rows of about the same weight, breaking where sung lines do when it costs little.
        let weigh = |a: usize, b: usize| -> f32 {
            units[a..b].iter().map(|u| u.wide * if u.small { SMALL } else { 1.0 } * u.weight + if u.tied { 0.16 } else { gap[0] }).sum()
        };
        let plain = |a: usize, b: usize| units[a..b].iter().all(|u| u.small);
        let natural = |a: usize, b: usize| Self::row(&units[a..b], gap).wide;
        let high = |a: usize, b: usize| (width / natural(a, b).max(0.01)).min(width * if plain(a, b) { 0.16 } else { 0.46 });
        // Between rows, clear of what hangs from the one over it and of what sticks out of the
        // one under it.
        let under = |a: usize, b: usize| (0.06 - Self::row(&units[a..b], gap).ink[0]).max(0.2);
        let over = |a: usize, b: usize| (Self::row(&units[a..b], gap).ink[1] - 1.04).max(0.0);
        // Rows as high as they come out, small words never lost beside what is over and under them.
        let heights = |rows: &[(usize, usize)]| -> Vec<f32> {
            let own: Vec<f32> = rows.iter().map(|&(a, b)| high(a, b)).collect();
            (0..rows.len())
                .map(|r| {
                    let (a, b) = rows[r];
                    let near = own[r.saturating_sub(1)..(r + 2).min(rows.len())].iter().copied().fold(0.0, f32::max);
                    if plain(a, b) { own[r].max((near * 0.46).min(width / natural(a, b).max(0.01))) } else { own[r] }
                })
                .collect()
        };
        // Where each row stands, and how high all of them are.
        let stacked = |rows: &[(usize, usize)], heights: &[f32]| -> (Vec<f32>, f32) {
            let mut y = 0.0;
            let mut feet = vec![0.0; rows.len()];
            for r in (0..rows.len()).rev() {
                let (a, b) = rows[r];
                // The last one stands on the ground with what hangs from it.
                y += if r + 1 == rows.len() { (under(a, b) - 0.2).max(0.0) } else { under(a, b) } * heights[r];
                feet[r] = y;
                y += (1.0 + over(a, b)) * heights[r];
            }
            (feet, y)
        };
        let mut best: Option<(f32, Vec<(usize, usize)>)> = None;
        for k in 1..=max_rows.clamp(1, n) {
            let mean = weigh(0, n) / k as f32;
            // cost[j][i]: the first i units in j rows.
            let mut cost = vec![vec![f32::MAX; n + 1]; k + 1];
            let mut from = vec![vec![0usize; n + 1]; k + 1];
            cost[0][0] = 0.0;
            for j in 1..=k {
                for i in j..=n {
                    for a in j - 1..i {
                        if cost[j - 1][a] == f32::MAX {
                            continue;
                        }
                        let off = (weigh(a, i) - mean) / mean.max(0.1);
                        let split = if a > 0 && units[a].line != units[a - 1].line { -0.25 } else { 0.0 };
                        // Small words go with what they lead up to.
                        let left = if i < n && units[i - 1].small && units[i].line == units[i - 1].line { 0.14 } else { 0.0 };
                        let c = cost[j - 1][a] + off * off + split + left;
                        if c < cost[j][i] {
                            cost[j][i] = c;
                            from[j][i] = a;
                        }
                    }
                }
            }
            let mut rows = Vec::with_capacity(k);
            let mut i = n;
            for j in (1..=k).rev() {
                let a = from[j][i];
                rows.push((a, i));
                i = a;
            }
            rows.reverse();
            let heights = heights(&rows);
            let shape = (width / stacked(&rows, &heights).1.max(0.01) / aspect).ln().abs();
            let small = heights.iter().copied().fold(f32::MAX, f32::min);
            let score = shape + cost[k][n] / k as f32 * 0.35 + if small < width * 0.05 { 0.5 } else { 0.0 };
            if best.as_ref().is_none_or(|(s, _)| score < *s) {
                best = Some((score, rows));
            }
        }
        let rows = best.map(|(_, r)| r).unwrap_or_default();
        let heights = heights(&rows);
        let (feet, h) = stacked(&rows, &heights);
        let mut block = Block {
            rows: rows.len(),
            h,
            ..Block::default()
        };
        for (r, &(a, b)) in rows.iter().enumerate() {
            let h = heights[r];
            let row = Self::row(&units[a..b], gap);
            let wide = row.wide * h;
            block.w = block.w.max(wide);
            for (u, (at, k)) in units[a..b].iter().zip(row.at) {
                block.set(u, Vec2::new(at.x * h - wide * 0.5, feet[r] + at.y * h), k * h, r);
            }
        }
        block
    }

    /// Words at one size in the small face, in up to `most` rows of about the same length, no
    /// higher than `cap` and no wider than `width`: for what goes with a word that is huge,
    /// and for lines that are said quietly.
    pub fn plain(&mut self, order: &[usize], width: f32, most: usize, cap: f32) -> Block {
        let face = self.style.small;
        let units = self.units(order, Some(face));
        let n = units.len();
        if n == 0 {
            return Block::default();
        }
        let sizes = self.letters.sizes(self.text, face);
        let space = sizes.space.max(0.24) / sizes.cap;
        let before = |k: usize| if units[k].tied { 0.1 } else { space };
        let long = |a: usize, b: usize| units[a..b].iter().map(|u| u.wide).sum::<f32>() + (a + 1..b).map(before).sum::<f32>();
        // For so many rows, the breaks that make the longest one shortest.
        let mut best: Option<(f32, Vec<usize>)> = None;
        for rows in 1..=most.clamp(1, n) {
            let mut cost = vec![vec![f32::MAX; n + 1]; rows + 1];
            let mut from = vec![vec![0usize; n + 1]; rows + 1];
            cost[0][0] = 0.0;
            for r in 1..=rows {
                for i in r..=n {
                    for a in r - 1..i {
                        if cost[r - 1][a] == f32::MAX {
                            continue;
                        }
                        let c = cost[r - 1][a].max(long(a, i));
                        if c < cost[r][i] {
                            cost[r][i] = c;
                            from[r][i] = a;
                        }
                    }
                }
            }
            let high = (width / cost[rows][n].max(0.01)).min(cap);
            // Another row only when the words come out clearly larger for it.
            if best.as_ref().is_none_or(|(h, _)| high > h * 1.18) {
                let mut breaks = vec![n];
                let mut i = n;
                for r in (1..=rows).rev() {
                    i = from[r][i];
                    breaks.push(i);
                }
                breaks.reverse();
                best = Some((high, breaks));
            }
        }
        let (high, breaks) = best.unwrap_or((cap, vec![0, n]));
        let rows: Vec<&[Unit]> = breaks.windows(2).map(|b| &units[b[0]..b[1]]).collect();
        let hangs = |r: usize| rows[r].iter().map(|u| -u.ink[0]).fold(0.0, f32::max);
        let sticks = |r: usize| rows[r].iter().map(|u| u.ink[1]).fold(1.0, f32::max);
        let mut block = Block {
            rows: rows.len(),
            ..Block::default()
        };
        // From the last row up, clear of what hangs from the one over it.
        let mut foot = (hangs(rows.len() - 1) - 0.14).max(0.0) * high;
        for r in (0..rows.len()).rev() {
            let whole = long(breaks[r], breaks[r + 1]) * high;
            block.w = block.w.max(whole);
            let mut x = -whole * 0.5;
            for (k, u) in (breaks[r]..).zip(rows[r]) {
                if k > breaks[r] {
                    x += before(k) * high;
                }
                block.set(u, Vec2::new(x, foot), high, r);
                x += u.wide * high;
            }
            block.h = foot + sticks(r).min(1.3) * high;
            if r > 0 {
                foot += (hangs(r - 1) + sticks(r) + 0.2).max(1.55) * high;
            }
        }
        block.spots.sort_by_key(|s| s.row);
        for s in &mut block.spots {
            let w = &self.shot.words[s.i];
            s.small = w.tie == Tie::Tail || !w.emphasis && s.i != self.key;
        }
        block
    }

    /// Splits the words into at most `most` phrases of about the same length, small words
    /// going with what follows them.
    pub(super) fn phrases(&self, order: &[usize], most: usize) -> Vec<Vec<usize>> {
        let words = &self.shot.words;
        let mut out: Vec<Vec<usize>> = Vec::new();
        for &i in order {
            let new = match out.last() {
                None => true,
                Some(p) => {
                    words[i].tie != Tie::Tail && !leads(&words[p[p.len() - 1]]) || self.shot.breaks.iter().any(|&b| b as usize == i)
                }
            };
            if new {
                out.push(vec![i]);
            } else if let Some(p) = out.last_mut() {
                p.push(i);
            }
        }
        // A small word left at the end goes with the one before.
        if out.len() > 1 && out.last().is_some_and(|p| p.len() == 1 && small_word(&words[p[0]])) {
            let tail = out.pop().unwrap_or_default();
            if let Some(p) = out.last_mut() {
                p.extend(tail);
            }
        }
        let len = |p: &Vec<usize>| -> usize { p.iter().map(|&i| tongue::length(&words[i].text) + 1).sum() };
        while out.len() > most.max(1) {
            let j = (0..out.len() - 1).min_by_key(|&j| len(&out[j]) + len(&out[j + 1])).unwrap_or(0);
            let b = out.remove(j + 1);
            out[j].extend(b);
        }
        out
    }

    /// Phrases with at least `least` seconds from one to the next: what follows sooner goes
    /// with the one before, and the last has as long before the line ends.
    pub(super) fn spaced(&self, phrases: Vec<Vec<usize>>, least: f32) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = Vec::new();
        for p in phrases {
            match out.last_mut() {
                Some(l) if self.when(&p) - self.when(l) < least => l.extend(p),
                _ => out.push(p),
            }
        }
        while out.len() > 1 && self.shot.end - out.last().map_or(0.0, |p| self.when(p)) < least {
            let tail = out.pop().unwrap_or_default();
            if let Some(l) = out.last_mut() {
                l.extend(tail);
            }
        }
        out
    }

    /// The phrases a drum turns to: where the last word of one would be carried off before it
    /// has been read, both stand side by side as long as that is no crowd.
    fn on_the_drum(&self, order: &[usize]) -> Vec<Vec<usize>> {
        let phrases = self.phrases(order, 8);
        let mut out: Vec<Vec<usize>> = Vec::new();
        for p in self.spaced(phrases, 0.7) {
            match out.last_mut() {
                Some(l) if self.when(&p) - self.when(&l[l.len() - 1..]) < 0.36 && l.len() + p.len() <= 5 => l.extend(p),
                _ => out.push(p),
            }
        }
        out
    }

    /// When the first of `words` is sung.
    pub(super) fn when(&self, words: &[usize]) -> f32 {
        words.iter().map(|&i| self.shot.words[i].at).fold(f32::MAX, f32::min)
    }

    /// A look at `points` as the phrase that starts at `at` comes on.
    fn look(&self, st: &mut Station, at: f32, points: std::ops::Range<usize>, zoom: f32, turn: [f32; 2]) {
        // No sooner than the look before has had time to arrive.
        let quick = 0.42;
        st.looks.push(Look {
            zoom,
            turn,
            ..Look::new(at - 0.3, quick, points)
        });
    }

    /// Puts the words of a block on the plane through `m`, and returns their corners' range
    /// in the station's points, row by row.
    pub(super) fn lay(&mut self, st: &mut Station, block: &Block, m: Mat4, each: impl Fn(&Spot) -> Mat4) -> Vec<std::ops::Range<usize>> {
        let mut rows = vec![0..0; block.rows.max(1)];
        let k = m.x_axis.length();
        for spot in &block.spots {
            let at = m.transform_point3(Vec3::new(spot.at.x, spot.at.y, 0.0));
            let turn = Quat::from_mat4(&(m * Mat4::from_scale(Vec3::new(1.0 / k, 1.0 / k, 1.0))));
            let place = Mat4::from_rotation_translation(turn, at) * each(spot);
            let piece = self.piece(spot.i, spot.word.clone(), spot.size * k, place, spot.small);
            let a = st.points.len();
            st.points.extend(piece.reach());
            let r = &mut rows[spot.row];
            if r.start == r.end {
                r.start = a;
            }
            r.end = st.points.len();
            st.pieces.push(piece);
        }
        rows
    }

    /// Looks that take in each row as it is sung, on top of those before it.
    fn follow_rows(&self, st: &mut Station, block: &Block, rows: &[std::ops::Range<usize>], close: f32) {
        let mut last = f32::MIN;
        for (r, range) in rows.iter().enumerate() {
            let words: Vec<usize> = block.spots.iter().filter(|s| s.row == r).map(|s| s.i).collect();
            let at = self.when(&words);
            if r > 0 && at - last < 0.55 {
                // Too soon after the last move: that look takes this row in as well.
                if let Some(l) = st.looks.last_mut() {
                    l.points.end = l.points.end.max(range.end);
                }
                continue;
            }
            last = at;
            let from = if r >= 2 && close > 0.5 { rows[r - 1].start } else { rows[0].start };
            self.look(st, at, from..range.end, 1.0, [0.0; 2]);
        }
        // All of it, once the last row has begun, if some of it was left out.
        let all = 0..st.points.len();
        if st.looks.last().is_some_and(|l| l.points != all) {
            let at = (last + 0.75).min(st.end - 0.5).max(last + 0.4);
            self.look(st, at + 0.3, all, 1.0, [0.0; 2]);
        }
    }

    pub fn build(&mut self, staging: Staging) -> Station {
        let order = self.order();
        let mut st = match staging {
            Staging::Title => self.named(Card::Opens).unwrap_or_else(|| self.title()),
            Staging::Break => self.named(Card::Rests).unwrap_or_else(|| self.pause()),
            Staging::Outro => self.named(Card::Ends).unwrap_or_else(|| self.outro()),
            Staging::Vista => self.vista(),
            Staging::Faces => self.faces(),
            Staging::Record => self.record(),
            Staging::Rings => self.rings(),
            Staging::Banner => self.banner(),
            Staging::Solo if self.film.voices.is_empty() => self.vista(),
            Staging::Solo => self.danced(),
            _ if order.is_empty() => self.pause(),
            Staging::Poster => self.poster(&order),
            Staging::Align => self.align(&order),
            Staging::Stairs => self.stairs(&order),
            Staging::Queue => self.queue(&order),
            Staging::Ring => self.ring(&order),
            Staging::Track => self.track(&order),
            Staging::Floor => self.floor(&order),
            Staging::Tower => self.tower(&order),
            Staging::Cube => self.cube(&order),
            Staging::Corridor => self.corridor(&order),
            Staging::Echo => self.echo(&order),
            Staging::Quiet => self.quiet(&order),
            Staging::Heavy => self.heavy(&order),
            Staging::Spell => self.spell(&order),
            Staging::Portrait => self.portrait(&order),
            Staging::Burst => self.burst(&order),
            Staging::Tiles => self.tiles(&order),
            Staging::Dive => self.dive(&order),
            Staging::Sung => self.sung(&order),
        };
        if st.home {
            // All of it is made for one another already.
            if self.leftward() && !st.pieces.is_empty() {
                st.mirror();
            }
            return st;
        }
        if self.calm && staging.wordless() {
            self.hold(&mut st, staging);
        }
        if matches!(self.world, World::Stage | World::Arena) && self.apart.is_none() {
            use Staging::*;
            if matches!(staging, Poster | Echo | Align | Quiet | Heavy | Tower | Portrait) {
                // From among those before the stage, up at it.
                let top = st.points.iter().map(|p| p.y).fold(0.0, f32::max);
                let up = ((top - 1.5) * 2.6).clamp(3.0, 15.0) * DEG;
                for a in &mut st.angle {
                    a.pitch = a.pitch.abs() * 0.5 + up;
                }
            }
        }
        if !staging.wordless() {
            // What falls into its place does not fall through words that are there already.
            let above: Vec<(f32, Vec3)> = st.words().map(|p| (p.sung, p.middle())).collect();
            for p in st.pieces.iter_mut().filter(|p| p.come == Come::Drop) {
                let m = p.middle();
                if above.iter().any(|(sung, w)| *sung < p.sung && w.y > m.y + p.word.height() * p.size * 0.5) {
                    p.come = Come::Rise;
                }
            }
            // Every word sets off early enough to be there when it is sung.
            for p in &mut st.pieces {
                if let Some(w) = self.shot.words.get(p.of) {
                    // What a dive goes into is there before.
                    let early = if p.level > 0 { p.on } else { f32::MAX };
                    p.on = early.min(w.at - p.come.lead(p.word.letters.len()));
                    if p.off < f32::MAX {
                        p.off = p.off.max(p.on + 0.2);
                    }
                }
            }
            if self.calm {
                self.hold(&mut st, staging);
            } else if !matches!(staging, Staging::Dive | Staging::Tiles | Staging::Spell) {
                self.foresee(&mut st, &order);
            }
            self.icon(&mut st);
            self.number(&mut st);
            if self.covered && matches!(staging, Staging::Poster | Staging::Echo | Staging::Stairs | Staging::Tower | Staging::Heavy) {
                self.cover(&mut st);
            }
            use Staging::*;
            if matches!(staging, Poster | Echo | Align | Quiet | Heavy | Stairs | Tower | Queue | Corridor | Floor | Track) {
                self.follow(&mut st);
            }
            if self.apart.is_none() {
                self.hush(&mut st, staging);
            }
        }
        if st.points.is_empty() {
            st.points = vec![Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 3.0, 0.0)];
        }
        if self.leftward() {
            st.mirror();
        }
        if st.looks.is_empty() {
            let all = 0..st.points.len();
            self.look(&mut st, self.shot.start, all, 1.0, [0.0; 2]);
        }
        if let Some((paint, _)) = self.apart {
            self.set_apart(&mut st, staging, &paint);
        }
        if !staging.wordless() {
            let again = self.linger(&mut st, staging);
            self.tidy(&mut st, again);
        }
        if self.share.is_some() {
            // Whoever sings is not looked up at from the ground.
            const UP: f32 = 4.0 * DEG;
            for a in &mut st.angle {
                a.pitch = a.pitch.min(UP);
            }
            let up = st.angle[0].pitch.max(st.angle[1].pitch);
            for l in &mut st.looks {
                l.turn[1] = l.turn[1].min(UP - up);
            }
        }
        // Letters that stand are not looked down on, or their tops are all there is of them: from
        // above there are those that lie on the floor.
        if matches!(staging, Staging::Poster | Staging::Align | Staging::Echo | Staging::Heavy | Staging::Portrait | Staging::Tower | Staging::Stairs) {
            let hits = self.shot.heavy || staging == Staging::Heavy;
            face_on(&mut st, if hits { 29.0 } else { 44.0 }, if hits { [-13.0, 20.0] } else { [-21.0, 24.0] });
        }
        if self.crossed() {
            for p in &mut st.pieces {
                p.deep = p.deep.min(0.35);
            }
        }
        if !staging.wordless() {
            self.whole(&mut st, staging);
        }
        if self.calm {
            // Whatever has been added since is there from the start as well.
            for p in &mut st.props {
                if p.mesh == self.kit.quad {
                    p.on = p.on.min(st.start - 2.0);
                }
            }
        }
        st
    }

    /// Whether the line goes across before whoever sings it: then nothing of it reaches back.
    fn crossed(&self) -> bool {
        self.share.is_some_and(|s| s.behind)
    }

    /// No word is cut by the picture's edge while it is held, however large it grows: a look that
    /// shows most of it takes in all of it.
    fn whole(&self, st: &mut Station, staging: Staging) {
        use Staging::*;
        if !st.levels.is_empty() {
            return;
        }
        let flat = matches!(staging, Poster | Echo | Align | Heavy | Quiet | Portrait | Burst | Tower);
        for i in 0..st.looks.len() {
            // On the way there as well, for some are over before they have arrived.
            let there = st.looks[i].at + st.looks[i].dur * 0.5;
            let until = st.looks.get(i + 1).map_or(st.end, |l| l.at);
            for n in 0..6 {
                let mut more = Vec::new();
                for p in st.words() {
                    let held = if p.strong && flat { f32::MAX } else { p.sung + p.hold.clamp(0.4, 1.6) };
                    // A corner of a huge one is no picture either.
                    let least = if p.strong && staging == Heavy { 0.01 } else { 0.4 };
                    let (a, b) = (there.max(p.sung), until.min(held).min(p.off));
                    let cut = |t: f32| {
                        let m = match st.carry(t, self.aspect) {
                            Carry::Turned(m) => m,
                            _ => Mat4::IDENTITY,
                        };
                        let Some([l, b, r, t]) = boxed(p.reach().map(|c| m.transform_point3(c)), &st.pose(t, self.aspect).camera(), self.aspect) else { return false };
                        const EDGE: f32 = 0.965;
                        let inside = (r.min(EDGE) - l.max(-EDGE)).max(0.0) * (t.min(EDGE) - b.max(-EDGE)).max(0.0);
                        (least..0.99).contains(&(inside / ((r - l) * (t - b)).max(1e-6)))
                    };
                    if b - a > 0.02 && p.bend == 0.0 && (cut(a * 0.8 + b * 0.2) || cut(a * 0.2 + b * 0.8)) {
                        more.extend(p.reach());
                    }
                }
                if more.is_empty() {
                    break;
                }
                let a = st.points.len();
                st.points.extend_from_within(st.looks[i].points.clone());
                st.points.extend(more);
                let look = &mut st.looks[i];
                look.points = a..st.points.len();
                if n > 0 {
                    look.zoom *= 0.93;
                }
            }
        }
    }

    /// The particles that belong to the word that matters.
    pub(super) fn tails(&self) -> Vec<usize> {
        let words = &self.shot.words;
        (self.key + 1..words.len()).take_while(|&i| words[i].tie == Tie::Tail).collect()
    }

    /// Those in the face of their word, from `foot` on: where that ends on its line, with
    /// capitals `high` high.
    pub(super) fn lay_tails(&mut self, st: &mut Station, tails: &[usize], foot: Vec3, high: f32) {
        let face = self.style.key_face;
        let size = high * TAIL / self.letters.sizes(self.text, face).cap;
        let mut x = foot.x + high * TIGHT;
        for &i in tails {
            let Some(word) = self.letters.word(self.text, face, &self.shot.words[i].text) else { continue };
            let wide = word.width() * size;
            let at = Vec3::new(x + wide * 0.5, foot.y + word.mid().y * size, foot.z);
            let p = self.piece(i, word, size, Mat4::from_translation(at), true);
            st.points.extend(p.corners());
            st.pieces.push(p);
            x += wide + high * TIGHT;
        }
    }

    /// The word the line is built on, as large as it can be with its particles in `width` and
    /// no higher than `high`: it stands on y = 0, and all of it has its middle at x = 0.
    fn giant(&mut self, width: f32, high: f32) -> Option<Giant> {
        let mut order = vec![self.key];
        order.extend(self.tails());
        let unit = self.units(&order, None).into_iter().next()?;
        let (_, word, size, at) = &unit.parts[0];
        let own = word.height() * size;
        let cap = (width / unit.wide.max(0.01)).min(high / own.max(0.01));
        let left = unit.wide * 0.5;
        let foot = word.ink[1] * size;
        let place = Vec3::new(at.x - left, at.y - foot, 0.0) * cap;
        Some(Giant {
            piece: self.piece(self.key, word.clone(), size * cap, Mat4::from_translation(place), false),
            wide: unit.wide * cap,
            high: own * cap,
            end: Vec3::new(at.x * 2.0 - left, -foot, 0.0) * cap,
            cap,
        })
    }

    /// Where the word that matters of a phrase will stand, from when the small words before it
    /// are sung: nobody looks at "and the" alone in an empty picture.
    fn foresee(&self, st: &mut Station, order: &[usize]) {
        let mut more = Vec::new();
        for phrase in self.phrases(order, usize::MAX) {
            let from = self.when(&phrase);
            for p in st.words().filter(|p| phrase.contains(&p.of)) {
                let w = &self.shot.words[p.of];
                if small_word(w) || w.at - from < 0.16 {
                    continue;
                }
                let mut g = p.clone();
                g.of = usize::MAX;
                g.ghost = 0.2;
                g.on = from - 0.12;
                g.sung = g.on;
                g.off = w.at + 0.02;
                g.go = Go::Stay;
                g.trail = (0, Vec3::ZERO);
                g.fx = Fx::None;
                g.strong = false;
                more.push(g);
            }
        }
        st.pieces.extend(more);
    }

    /// How wide a block should be for its height, in this window.
    pub(super) fn shape(&self) -> f32 {
        if let Some(Share { words: [l, b, r, t], .. }) = self.share {
            return (self.aspect * 0.925 * (r - l) / (t - b)).clamp(0.62, 4.2);
        }
        (self.aspect * 1.05).clamp(0.62, 2.3)
    }

    pub(super) fn poster(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let shape = self.shape();
        let block = self.block(order, 10.0, shape, self.most());
        // How the rows stand to each other: flush, stepped back, or fanned.
        let kind = (self.r(1) * 4.0) as u32;
        let side = self.side(2);
        let lean = if self.r(3) < 0.3 { -10.0 * DEG } else { 0.0 };
        let n = block.rows.max(1) as f32;
        let rows = self.lay(&mut st, &block, Mat4::from_rotation_x(lean), |s| {
            let r = s.row as f32;
            match kind {
                1 => Mat4::from_translation(Vec3::new(0.0, 0.0, (n - 1.0 - r) * -0.7)),
                2 => Mat4::from_translation(Vec3::new(side * (r - n * 0.5) * 0.35, 0.0, r * 0.45)),
                _ => Mat4::IDENTITY,
            }
        });
        st.angle = match (self.r(4) * 5.0) as u32 {
            // Round it from one side toward the other.
            0 => [angle(side * -34.0, 4.0, 0.0, 0.42), angle(side * 6.0, 1.0, 0.0, 0.42)],
            // From low down, looking up at it.
            1 => [angle(side * -16.0, 20.0, side * 3.0, 0.62), angle(side * -2.0, 9.0, 0.0, 0.55)],
            // Down from above.
            2 => [angle(side * 12.0, -42.0, 0.0, 0.45), angle(side * -4.0, -5.0, 0.0, 0.45)],
            // Close under a wide lens, one side much nearer than the other.
            3 => [angle(side * 44.0, 2.0, side * -2.0, 0.6), angle(side * 26.0, 3.0, 0.0, 0.56)],
            // Straight on, turning slowly past.
            _ => [angle(side * -14.0, 6.0, side * 2.0, 0.4), angle(side * 14.0, 0.0, -side, 0.4)],
        };
        self.follow_rows(&mut st, &block, &rows, 0.0);
        st
    }

    fn align(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let shape = self.shape();
        let block = self.block(order, 10.0, shape, self.most());
        let side = self.side(2);
        let end = angle(0.0, 2.0, 0.0, 0.46);
        // The one spot everything lines up from.
        let corners: Vec<Vec3> = [[-0.5, 0.0], [0.5, 0.0], [0.5, 1.0], [-0.5, 1.0]]
            .iter()
            .map(|[x, y]| Vec3::new(x * block.w, y * block.h, 0.0))
            .collect();
        let pose = super::camera::frame(&corners, end, self.aspect, st.safe);
        let eye = pose.camera().eye;
        let mut corners_of = Vec::new();
        for (k, spot) in block.spots.iter().enumerate() {
            // The farther to the side the camera starts on, the farther back: from there the
            // row is drawn out instead of closing up.
            let z = -side * spot.at.x / (block.w * 0.5).max(0.1) * 2.2 + either(self.seed, 40 + k as u32) * 0.5;
            let s = (eye.z - z) / eye.z.max(0.1);
            let at = eye + (Vec3::new(spot.at.x, spot.at.y, 0.0) - eye) * s;
            let piece = self.piece(spot.i, spot.word.clone(), spot.size * s, Mat4::from_translation(at), spot.small);
            corners_of.push((piece.on, piece.corners()));
            st.pieces.push(piece);
        }
        corners_of.sort_by(|a, b| a.0.total_cmp(&b.0));
        st.points = corners;
        for (_, c) in &corners_of {
            st.points.extend(c);
        }
        st.angle = [end, end];
        // From the side at first, close on the words as they come; home by the last of them,
        // and there it stays lined up.
        let swing = 38.0;
        let first = corners_of.first().map_or(self.shot.start, |c| c.0);
        let home = corners_of.last().map_or(first, |c| c.0).max(first + 0.6);
        let n = corners_of.len();
        let steps = ((home - first) / 0.4).ceil().clamp(1.0, 7.0) as usize;
        let step = (home - first) / steps as f32;
        for k in 0..=steps {
            let p = k as f32 / steps as f32;
            let at = first + (home - first) * p;
            let left = 1.0 - super::motion::smooth(p);
            let shown = corners_of.iter().filter(|c| c.0 <= at + 0.4).count().clamp(1, n);
            st.looks.push(Look {
                turn: [left * swing * DEG * side, left * 10.0 * DEG],
                ..Look::new(at - 0.25, (step * 2.0).max(0.5), if k == steps { 0..4 } else { 4..4 + shown * 4 })
            });
        }
        st.push = 0.0;
        st
    }

    /// Steps down from the upper left to the lower right, a phrase on each: whatever is sung next
    /// comes up in front of the last and lower, so nothing ever covers what is there.
    fn stairs(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let side = self.side(2);
        let phrases = self.phrases(order, 6);
        let phrases = self.spaced(phrases, 0.5);
        let blocks: Vec<Block> = phrases.iter().map(|p| self.block(p, 5.0, 3.0, if p.len() > 4 { 2 } else { 1 })).collect();
        // The last one stands a step over the ground.
        let mut y = 0.45 + blocks[1..].iter().map(|b| b.h + 0.45).sum::<f32>();
        let (mut x, mut z) = (0.0f32, 0.0f32);
        for (k, (phrase, b)) in phrases.iter().zip(&blocks).enumerate() {
            if k > 0 {
                x += (blocks[k - 1].w + b.w) * 0.3;
                y -= b.h + 0.45;
                z += 1.5;
            }
            let m = Mat4::from_translation(Vec3::new(x, y, z));
            let a = st.points.len();
            self.lay(&mut st, b, m, |_| Mat4::IDENTITY);
            // The step it stands on, reaching down to the ground. It stands at the very edge of
            // it: seen from below, whatever is in front of its feet hides them.
            let step = 2.0;
            let edge = z + 0.1;
            let tall = y + 0.5;
            let mut body = self.style.step.body(Mat4::IDENTITY);
            body.fx[3] = k as f32;
            st.props.push(Prop {
                mesh: self.kit.cube,
                how: How::SOLID,
                body,
                place: Mat4::from_scale_rotation_translation(
                    Vec3::new(b.w + 0.9, tall, step),
                    Quat::IDENTITY,
                    Vec3::new(x, y - tall * 0.5, edge - step * 0.5),
                ),
                on: self.when(phrase) - 0.36,
                off: f32::MAX,
                come: Come::Rise,
                go: Go::Stay,
                from: Vec3::Y * -(tall + 0.2),
                seed: k as u32,
            });
            st.props.push(Prop {
                mesh: self.kit.cube,
                how: How::SET,
                body: self.style.edge.body(Mat4::IDENTITY),
                place: Mat4::from_translation(Vec3::new(x, y - 0.06, edge + 0.03)) * Mat4::from_scale(Vec3::new(b.w + 0.9, 0.07, 0.07)),
                on: self.when(phrase),
                off: f32::MAX,
                come: Come::Pop,
                go: Go::Stay,
                from: Vec3::ZERO,
                seed: k as u32,
            });
            let from = if k >= 2 { a.saturating_sub(4 * phrases[k - 1].len()) } else { 0 };
            let at = self.when(phrase);
            let all = st.points.len();
            self.look(&mut st, at, from..all, 1.0, [0.0; 2]);
        }
        let all = 0..st.points.len();
        if phrases.len() > 2 {
            self.look(&mut st, self.shot.end - 0.45, all, 1.0, [0.0; 2]);
        }
        // From a little over the steps, or whatever is on the lower ones stands before the rest.
        st.angle = [angle(side * 22.0, -7.0, side * 2.0, 0.52), angle(side * -8.0, -2.0, -side, 0.5)];
        st
    }

    fn queue(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 8);
        let phrases = self.spaced(phrases, 0.95);
        let gap = 9.0;
        for (k, phrase) in phrases.iter().enumerate() {
            let shape = self.shape() * 1.5;
            let b = self.block(phrase, 8.0, shape, if phrase.len() > 5 { 3 } else { 2 });
            let j = k as u32;
            let m = Mat4::from_translation(Vec3::new(
                either(self.seed, 60 + j) * 1.6,
                1.2 + either(self.seed, 70 + j) * 0.7,
                -gap * k as f32,
            )) * Mat4::from_rotation_z(either(self.seed, 80 + j) * 9.0 * DEG)
                * Mat4::from_rotation_y(either(self.seed, 90 + j) * 16.0 * DEG);
            let a = st.points.len();
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
            let at = self.when(phrase);
            let z = st.points.len();
            self.look(&mut st, at + 0.08, a..z, 1.05, [0.0; 2]);
        }
        for l in &mut st.looks {
            l.dur = 0.34;
        }
        // Each phrase opens for the camera on its way to the next.
        for (k, phrase) in phrases.iter().enumerate() {
            let Some(next) = phrases.get(k + 1) else { break };
            let off = self.when(next) - 0.36;
            let own: Vec<usize> = (0..st.pieces.len()).filter(|&j| phrase.contains(&st.pieces[j].of)).collect();
            let middle = own.iter().map(|&j| st.pieces[j].middle()).sum::<Vec3>() / own.len().max(1) as f32;
            for j in own {
                let p = &mut st.pieces[j];
                p.off = off.max(p.on + 0.3);
                p.go = Go::Part;
                p.away = p.middle() - middle;
            }
        }
        let side = self.side(2);
        st.angle = [angle(0.0, 2.0, side * -7.0, 0.62), angle(0.0, 2.0, side * 7.0, 0.62)];
        st.push = 0.1;
        st
    }

    /// Round a drum that turns: a phrase at a time stands in the middle of it, takes about half of
    /// what is seen, and is round the bend when the next one comes.
    fn ring(&mut self, order: &[usize]) -> Station {
        const RADIUS: f32 = 4.2;
        /// How far round one phrase goes, and how far it is to the next.
        const ARC: f32 = 1.05;
        const ON: f32 = std::f32::consts::TAU / 3.0;
        let mut st = self.blank();
        let phrases = self.on_the_drum(order);
        let blocks: Vec<Block> = phrases.iter().map(|p| self.block(p, RADIUS * ARC, 2.2, if p.len() > 2 { 2 } else { 1 })).collect();
        let (radius, ups) = (RADIUS, 1.0);
        let tall = blocks.iter().map(|b| b.h).fold(1.6, f32::max);
        for (k, (phrase, b)) in phrases.iter().zip(&blocks).enumerate() {
            let turn = k as f32 * ON;
            let up = ups + (tall - b.h) * 0.5;
            let a = st.points.len();
            for spot in &b.spots {
                let theta = turn + spot.at.x / radius;
                let m = Mat4::from_rotation_y(theta) * Mat4::from_translation(Vec3::new(0.0, up + spot.at.y, radius));
                let mut p = self.piece(spot.i, spot.word.clone(), spot.size, m, spot.small);
                p.finish = Finish {
                    face: if p.strong { self.style.on_block.side } else { self.style.on_block.face },
                    ..self.style.on_block
                };
                p.deep = p.deep.min(0.5);
                p.bend = 1.0 / radius;
                // Its place is needed again two phrases on, and it is out of sight by then.
                if let Some(next) = phrases.get(k + 1) {
                    p.off = self.when(next) + 0.15;
                    p.go = Go::Cut;
                }
                // Its corners, bent round with it.
                let half = Vec2::new(spot.word.width(), spot.word.height()) * spot.size * 0.5;
                for (x, y) in [(-half.x, -half.y), (half.x, -half.y), (half.x, half.y), (-half.x, half.y)] {
                    st.points.push(Mat4::from_rotation_y(theta + x / radius).transform_point3(Vec3::new(0.0, up + spot.at.y + y, radius)));
                }
                st.pieces.push(p);
            }
            let z = st.points.len();
            // Wide enough to see that it is a drum. It turns as the phrase begins and no sooner, for
            // the last sound of the one before is still being read.
            self.look(&mut st, self.when(phrase) + 0.15, a..z, 0.74, [turn, 0.0]);
        }
        for l in &mut st.looks {
            l.dur = 0.34;
        }
        // Two hoops of light, over and under the words.
        let mut light = self.style.key.body(Mat4::IDENTITY);
        light.mat = [Stuff::Glow as u32 as f32, 0.0, 0.25, 1.6];
        light.fx[1] = 0.5;
        for y in [ups - 0.42, ups + tall + 0.42] {
            st.props.push(Prop {
                mesh: self.kit.hoop,
                how: How::SET,
                body: light,
                place: Mat4::from_scale_rotation_translation(
                    Vec3::new(radius * 2.02, radius * 2.02, 5.0),
                    Quat::from_rotation_x(90.0 * DEG),
                    Vec3::new(0.0, y, 0.0),
                ),
                on: self.shot.start - 0.1,
                off: f32::MAX,
                come: Come::Pop,
                go: Go::Stay,
                from: Vec3::ZERO,
                seed: 7,
            });
        }
        // A drum behind the words, so the far side does not show through.
        st.props.push(Prop {
            mesh: self.kit.drum,
            how: How::SOLID,
            body: self.style.block.all_round(),
            place: Mat4::from_scale_rotation_translation(
                Vec3::new((radius - 0.35) * 2.0, tall + 1.5, (radius - 0.35) * 2.0),
                Quat::IDENTITY,
                Vec3::new(0.0, (tall + 1.5) * 0.5 + 0.25, 0.0),
            ),
            // The line before may still be read where it comes up.
            on: self.shot.start - 0.1,
            off: f32::MAX,
            come: Come::Rise,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
        let side = self.side(2);
        // Through a long lens: from close by the bend is all there is of it.
        st.angle = [angle(-9.0, side * 7.0 - 4.0, side * 5.0, 0.36), angle(9.0, side * -7.0 - 4.0, side * -5.0, 0.36)];
        st
    }

    fn track(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 12);
        // A narrow picture has farther to go from one to the next.
        let phrases = self.spaced(phrases, if self.tall() { 0.7 } else { 0.4 });
        let mut x = 0.0;
        let side = self.side(2);
        for phrase in &phrases {
            let b = self.block(phrase, 30.0, 30.0, 1);
            // All at one height, whatever the words' lengths.
            let k = 2.3 / b.h.max(0.1);
            let w = b.w * k;
            let m = Mat4::from_translation(Vec3::new(x + w * 0.5, 0.35, 0.0)) * Mat4::from_scale(Vec3::splat(k));
            let a = st.points.len();
            for spot in &b.spots {
                let at = m.transform_point3(Vec3::new(spot.at.x, spot.at.y, 0.0));
                let mut p = self.piece(spot.i, spot.word.clone(), spot.size * k, Mat4::from_translation(at), spot.small);
                p.finish = Finish {
                    face: if p.strong { self.style.on_block.side } else { self.style.on_block.face },
                    ..self.style.on_block
                };
                st.points.extend(p.corners());
                st.pieces.push(p);
            }
            let z = st.points.len();
            let at = self.when(phrase);
            if st.looks.last().is_none_or(|l| at - 0.3 - l.at > 0.35) {
                self.look(&mut st, at, a..z, 0.95, [0.0; 2]);
            } else if let Some(l) = st.looks.last_mut() {
                l.points.end = z;
            }
            x += w + 1.1;
        }
        for l in &mut st.looks {
            l.dur = 0.55;
        }
        // The wall it stands against.
        st.props.push(Prop {
            mesh: self.kit.cube,
            how: How::SOLID,
            body: self.style.block.body(Mat4::IDENTITY),
            place: Mat4::from_scale_rotation_translation(
                Vec3::new(x + 16.0, 3.3, 0.6),
                Quat::IDENTITY,
                Vec3::new(x * 0.5, 1.65, -1.05),
            ),
            on: self.shot.start - 0.5,
            off: f32::MAX,
            come: Come::Rise,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
        st.angle = [angle(side * 38.0, 4.0, side * -4.0, 0.58), angle(side * 24.0, 9.0, side * 3.0, 0.56)];
        st.safe = self.fit([-0.92, -0.62, 0.9, 0.66]);
        st
    }

    fn floor(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let shape = self.shape();
        let mut block = self.block(order, 10.0, shape, self.most());
        // Letters as high as these lie over the foot of the row behind them when they are seen
        // from low down, and rows close up.
        let (deep, more) = (0.5, 0.45);
        for s in &mut block.spots {
            s.at.y += more * (block.rows.max(1) - 1 - s.row) as f32;
        }
        block.h += more * (block.rows.max(1) - 1) as f32;
        // Flat on the ground, faces up, the first row farthest away.
        let m = Mat4::from_translation(Vec3::new(0.0, 0.0, block.h * 0.5)) * Mat4::from_rotation_x(-90.0 * DEG);
        let rows = self.lay(&mut st, &block, m, |_| Mat4::from_translation(Vec3::new(0.0, 0.0, deep)));
        for p in &mut st.pieces {
            // One that is held grows upward as it is.
            p.deep = if p.fx == Fx::Stretch { deep * 0.6 } else { deep };
            p.come = Come::Grow;
        }
        let side = self.side(2);
        st.angle = match (self.r(4) * 3.0) as u32 {
            0 => [angle(side * 34.0, -36.0, side * 4.0, 0.56), angle(side * 8.0, -50.0, 0.0, 0.5)],
            1 => [angle(side * -24.0, -58.0, side * -14.0, 0.5), angle(side * 10.0, -42.0, side * 3.0, 0.54)],
            _ => [angle(side * 14.0, -34.0, 0.0, 0.6), angle(side * -12.0, -46.0, 0.0, 0.54)],
        };
        self.follow_rows(&mut st, &block, &rows, 1.0);
        st
    }

    /// Slabs one under the other, each turned a little from the one over it, a phrase on each. The
    /// first goes to the top of a mast and the others ride up it after that, so what is sung
    /// first stands first and nothing ever comes down over what is being sung.
    fn tower(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 5);
        let phrases = self.spaced(phrases, 0.55);
        let n = phrases.len();
        let side = self.side(2);
        let twist = self.r(6) * 7.0 * DEG * side + 8.0 * DEG * side;
        let blocks: Vec<Block> = phrases.iter().map(|p| self.block(p, 6.4, 4.0, if p.len() > 4 { 2 } else { 1 })).collect();
        let (pad, gap) = (0.42, 0.07);
        let tall = |b: &Block| b.h + pad * 2.0;
        let total: f32 = blocks.iter().map(|b| tall(b) + gap).sum::<f32>() - gap;
        let deep = 2.6;
        let mut y = total;
        if n > 1 {
            let high = total - tall(&blocks[0]) * 0.5;
            st.props.push(Prop {
                mesh: self.kit.block,
                how: How::SOLID,
                body: self.style.step.all_round(),
                place: Mat4::from_scale_rotation_translation(Vec3::new(0.8, high, 0.8), Quat::IDENTITY, Vec3::Y * high * 0.5),
                on: self.shot.start - 0.5,
                off: f32::MAX,
                come: Come::Rise,
                go: Go::Stay,
                from: Vec3::ZERO,
                seed: 0,
            });
        }
        for (k, (phrase, b)) in phrases.iter().zip(&blocks).enumerate() {
            let high = tall(b);
            y -= high;
            let turn = twist * (k as f32 - (n - 1) as f32 * 0.5);
            let own = Mat4::from_rotation_y(turn);
            // Every other block in the dark or the light of the page.
            let (body, finish) = if k % 2 == 1 && n > 2 {
                let mut f = self.style.word;
                f.glow = 0.0;
                (Finish { gloss: 0.4, keep: self.style.block.keep, ..self.style.step }, f)
            } else {
                (self.style.block, self.style.on_block)
            };
            let wide = b.w.max(3.4) + pad * 2.6;
            st.props.push(Prop {
                mesh: self.kit.block,
                how: How::SOLID,
                body: body.all_round(),
                place: own * Mat4::from_scale_rotation_translation(Vec3::new(wide, high, deep), Quat::IDENTITY, Vec3::new(0.0, y + high * 0.5, 0.0)),
                on: self.when(phrase) - 0.38,
                off: f32::MAX,
                come: Come::Rise,
                go: Go::Stay,
                from: Vec3::Y * -(y + high + 0.2),
                seed: k as u32 * 3 + 1,
            });
            st.knocks.push(Knock {
                at: self.when(phrase) - 0.06,
                place: Vec3::ZERO,
                force: 0.22,
            });
            let a = st.points.len();
            let from = st.pieces.len();
            self.lay(&mut st, b, own * Mat4::from_translation(Vec3::new(0.0, y + pad, deep * 0.5 + 0.16)), |_| Mat4::IDENTITY);
            for p in &mut st.pieces[from..] {
                p.finish = Finish {
                    face: if p.strong { finish.side } else { finish.face },
                    ..finish
                };
                if k % 2 == 1 && n > 2 {
                    p.finish.face = if p.strong { self.style.key.face } else { self.style.word.face };
                }
                p.deep = 0.22;
                p.come = Come::Grow;
            }
            // Its own corners as well, so the block is never cut by the picture's edge.
            for x in [-0.5, 0.5] {
                for q in [0.0, 1.0] {
                    st.points.push(own.transform_point3(Vec3::new(x * wide, y + q * high, deep * 0.5)));
                }
            }
            y -= gap;
            let z = st.points.len();
            let at = self.when(phrase);
            let from = if k > 0 { a.saturating_sub((phrases[k - 1].len() + 1) * 4) } else { a };
            if st.looks.last().is_none_or(|l| at - 0.3 - l.at > 0.4) {
                self.look(&mut st, at, from..z, 0.98, [turn, 0.0]);
            } else if let Some(l) = st.looks.last_mut() {
                l.points.end = z;
            }
        }
        let all = 0..st.points.len();
        if n > 2 {
            self.look(&mut st, self.shot.end - 0.4, all, 1.0, [0.0; 2]);
        }
        let tilt = if self.r(5) < 0.5 { 11.0 } else { -9.0 };
        st.angle = [angle(side * -20.0, tilt, side * 4.0, 0.52), angle(side * 14.0, -tilt * 0.4, side * -3.0, 0.5)];
        st
    }

    fn cube(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 4);
        let phrases = self.spaced(phrases, 1.0);
        let (w, h) = if self.tall() { (5.2, 6.4) } else { (8.0, 4.6) };
        let side = self.side(2);
        // Now and then its sides carry the song's photographs, dark enough to read on.
        let photos = self.film.photos();
        let papered = photos > 0 && self.r(7) < 0.55;
        for (k, phrase) in phrases.iter().enumerate() {
            let b = self.block(phrase, w * 0.84, w / h * 1.05, 3);
            let k2 = ((h * 0.8) / b.h.max(0.1)).min(1.0);
            let turn = side * k as f32 * 90.0 * DEG;
            let m = Mat4::from_rotation_y(turn)
                * Mat4::from_translation(Vec3::new(0.0, 0.5 + (h - b.h * k2) * 0.5, w * 0.5 + 0.18))
                * Mat4::from_scale(Vec3::new(k2, k2, 1.0));
            let a = st.points.len();
            for spot in &b.spots {
                let at = m * Mat4::from_translation(Vec3::new(spot.at.x, spot.at.y, 0.0));
                let place = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), at.w_axis.truncate());
                let mut p = self.piece(spot.i, spot.word.clone(), spot.size * k2, place, false);
                p.finish = Finish {
                    face: if papered {
                        [0.96, 0.95, 0.92]
                    } else if p.strong {
                        self.style.on_block.side
                    } else {
                        self.style.on_block.face
                    },
                    ..self.style.on_block
                };
                p.deep = 0.22;
                p.come = Come::Grow;
                st.points.extend(p.corners());
                st.pieces.push(p);
            }
            let z = st.points.len();
            let at = self.when(phrase);
            self.look(&mut st, at + 0.05, a..z, 0.86, [turn, 0.0]);
        }
        for l in &mut st.looks {
            l.dur = 0.5;
        }
        if papered {
            let tone = self.style.key.face;
            for k in 0..phrases.len().max(2) {
                let layer = 1 + (k + (self.r(8) * photos as f32) as usize) % photos;
                let mut body = Body::new(Mat4::IDENTITY);
                body.color = [tone[0] * 0.34, tone[1] * 0.34, tone[2] * 0.34, 1.0];
                body.side = [tone[0] * 0.02, tone[1] * 0.02, tone[2] * 0.02, 0.0];
                body.mat = [Stuff::Print as u32 as f32, 0.3, 1.0, 0.25];
                body.fx = [0.0, 0.0, layer as f32, 0.0];
                body.act = crop(self.film, layer, w / h);
                st.props.push(Prop {
                    mesh: self.kit.quad,
                    how: How::SET,
                    body,
                    place: Mat4::from_rotation_y(side * k as f32 * 90.0 * DEG)
                        * Mat4::from_translation(Vec3::new(0.0, 0.5 + h * 0.5, w * 0.5 + 0.03))
                        * Mat4::from_scale(Vec3::new(w * 0.94, h * 0.9, 1.0)),
                    on: self.shot.start + 0.02,
                    off: f32::MAX,
                    come: Come::Fade,
                    go: Go::Stay,
                    from: Vec3::ZERO,
                    seed: k as u32,
                });
            }
        }
        let block = Prop {
            mesh: self.kit.block,
            how: How::SOLID,
            body: self.style.block.all_round(),
            place: Mat4::from_scale_rotation_translation(Vec3::new(w, h, w), Quat::IDENTITY, Vec3::new(0.0, 0.5 + h * 0.5, 0.0)),
            on: self.shot.start - 0.4,
            off: f32::MAX,
            come: Come::Drop,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 1,
        };
        if self.style.block.stuff == Stuff::Lamps {
            // A screen stands on something.
            let steel = Finish { face: [0.012; 3], side: [0.012; 3], gloss: 0.5, stuff: Stuff::Gloss, keep: 0.0, glow: 0.0, ..self.style.block };
            for x in [-0.34f32, 0.34] {
                let place = Mat4::from_scale_rotation_translation(Vec3::new(0.22, 0.6, w * 0.7), Quat::IDENTITY, Vec3::new(x * w, 0.3, 0.0));
                st.props.push(Prop { mesh: self.kit.cube, body: steel.body(Mat4::IDENTITY), place, ..block });
            }
        }
        st.props.push(block);
        st.angle = [angle(side * 16.0, 7.0, side * 3.0, 0.52), angle(side * -8.0, -5.0, side * -2.0, 0.5)];
        st
    }

    fn corridor(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let phrases = self.phrases(order, 7);
        let phrases = self.spaced(phrases, 0.95);
        let side = self.side(2);
        let step = 5.6;
        for (k, phrase) in phrases.iter().enumerate() {
            let b = self.block(phrase, 6.4, 2.4, 2);
            let s = if k % 2 == 0 { side } else { -side };
            // On the left wall it faces right, on the right wall left.
            let m = Mat4::from_translation(Vec3::new(s * 3.4, 0.3, -step * k as f32)) * Mat4::from_rotation_y(-s * 56.0 * DEG);
            let a = st.points.len();
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
            let z = st.points.len();
            let at = self.when(phrase);
            self.look(&mut st, at + 0.05, a..z, 0.9, [-s * 24.0 * DEG, 0.0]);
        }
        for l in &mut st.looks {
            l.dur = 0.5;
        }
        st.angle = [angle(0.0, 5.0, side * 4.0, 0.62), angle(0.0, 3.0, side * -4.0, 0.62)];
        st
    }

    /// What leads up to a line's big word, `long` seconds of it: plain rows when it is over
    /// soon, and a block to look at when it is not.
    fn led(&mut self, order: &[usize], width: f32, rows: usize, long: f32) -> Block {
        if order.len() >= 4 && long > 0.9 {
            self.block(order, width, self.shape() * 1.5, rows + 1)
        } else {
            self.plain(order, width, rows, 0.95)
        }
    }

    /// What the camera takes in once the big word has come at `hit`: that, what is still to be
    /// sung and what was sung a moment ago. The rest has been read.
    fn landed(&self, st: &mut Station, hit: f32) -> std::ops::Range<usize> {
        let a = st.points.len();
        let fresh: Vec<[Vec3; 4]> = st.words().filter(|p| p.sung > hit - 0.6).map(|p| p.corners()).collect();
        st.points.extend(fresh.into_iter().flatten());
        a..st.points.len()
    }

    fn echo(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let side = self.side(2);
        let width = if self.tall() { 7.0 } else { 9.0 };
        let Some(giant) = self.giant(width, 4.2) else { return self.poster(order) };
        let rest_up: Vec<usize> = order.iter().copied().filter(|&i| i < self.key).collect();
        let tails = self.tails();
        let rest_down: Vec<usize> = order.iter().copied().filter(|&i| i > self.key && !tails.contains(&i)).collect();
        let mut y = 0.2;
        if !rest_down.is_empty() {
            let b = self.plain(&rest_down, width * 0.92, if self.tall() { 3 } else { 2 }, 0.95);
            let m = Mat4::from_translation(Vec3::new(0.0, y, 0.6));
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
            y += b.h + 0.5;
        }
        // Close behind it where somebody stands there.
        let (copies, step) = if self.crossed() { (4, Vec3::new(side * 0.1, 0.24, -0.1)) } else { (7, Vec3::new(side * 0.12, 0.22, -0.85)) };
        let mut p = giant.piece;
        p.place = Mat4::from_translation(Vec3::Y * y) * p.place;
        p.trail = (copies, step);
        p.deep = p.deep.min(0.5);
        st.points.extend(p.reach());
        self.lay_tails(&mut st, &tails, giant.end + Vec3::new(0.0, y, p.deep * 0.2), giant.cap);
        st.pieces.push(p);
        y += giant.high + 0.4;
        let hit = self.shot.words[self.key].at;
        if !rest_up.is_empty() {
            let first = self.when(&rest_up);
            let b = self.led(&rest_up, width * 0.92, if self.tall() { 3 } else { 2 }, hit - first);
            let m = Mat4::from_translation(Vec3::new(0.0, y + 0.1, 0.6));
            let a = st.points.len();
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
            if hit - first > 0.3 {
                // On the small words until the big one comes.
                let z = st.points.len();
                self.look(&mut st, first, a..z, 0.88, [side * 10.0 * DEG, 5.0 * DEG]);
            }
        }
        let on = self.landed(&mut st, hit);
        self.look(&mut st, hit + 0.1, on, 1.0, [0.0; 2]);
        st.angle = [angle(side * -44.0, 8.0, 0.0, 0.46), angle(side * 20.0, 5.0, 0.0, 0.44)];
        st
    }

    fn quiet(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let block = self.plain(order, 10.0, if self.tall() { 4 } else { 3 }, 1.5);
        let lift = 1.4;
        self.lay(&mut st, &block, Mat4::from_translation(Vec3::new(0.0, lift, 0.0)), |s| {
            Mat4::from_translation(Vec3::new(0.0, 0.0, s.row as f32 * -0.4))
        });
        for p in &mut st.pieces {
            p.come = if self.shot.energy > 0.45 { Come::Rise } else { Come::Fade };
        }
        let all = 0..st.points.len();
        self.look(&mut st, self.shot.start, all, 1.0, [0.0; 2]);
        let side = self.side(2);
        st.safe = self.fit(if self.tall() { [-0.84, -0.5, 0.84, 0.5] } else if self.share.is_some() { [-0.8, -0.6, 0.8, 0.62] } else { [-0.68, -0.56, 0.68, 0.56] });
        st.angle = [angle(side * -13.0, 3.0, 0.0, 0.34), angle(side * 11.0, 0.0, 0.0, 0.34)];
        st.soft = 0.8;
        st.push = 0.12;
        st
    }

    fn heavy(&mut self, order: &[usize]) -> Station {
        let mut st = self.blank();
        let side = self.side(2);
        let Some(giant) = self.giant(if self.tall() { 8.0 } else { 13.0 }, 6.4) else { return self.poster(order) };
        let h = giant.high;
        let hit = self.shot.words[self.key].at;
        let tails = self.tails();
        let rest = |i: &usize| *i != self.key && !tails.contains(i);
        let before: Vec<usize> = order.iter().copied().filter(|i| rest(i) && self.shot.words[*i].at < hit).collect();
        let after: Vec<usize> = order.iter().copied().filter(|i| rest(i) && self.shot.words[*i].at >= hit).collect();
        let room = (giant.wide * 0.94).clamp(6.0, 13.0);
        let rows = if self.tall() { 3 } else { 2 };
        // What follows it stands at its foot.
        let mut foot = 0.0;
        if !after.is_empty() {
            let b = self.plain(&after, room, rows, 0.95);
            self.lay(&mut st, &b, Mat4::from_translation(Vec3::new(0.0, 0.1, 1.2)), |_| Mat4::IDENTITY);
            foot = b.h + 0.6;
        }
        let mut p = giant.piece;
        p.place = Mat4::from_translation(Vec3::Y * foot) * p.place;
        p.come = Come::Slam;
        p.deep = (h * 0.42).clamp(0.6, 2.2);
        let key_points = p.reach();
        st.pieces.push(p);
        self.lay_tails(&mut st, &tails, giant.end + Vec3::new(0.0, foot, 0.2), giant.cap);
        if !before.is_empty() {
            // Small, over where it will stand.
            let first = self.when(&before);
            let b = self.led(&before, room, rows, hit - first);
            let m = Mat4::from_translation(Vec3::new(0.0, foot + h + 0.6, 0.4));
            let a = st.points.len();
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
            let n = st.points.len();
            // Small words alone are no picture: then all of it shows from the start, with the
            // glass the word will come down into.
            if first < hit - 0.25 && !before.iter().all(|&i| small_word(&self.shot.words[i])) {
                self.look(&mut st, first, a..n, 0.84, [0.0, -6.0 * DEG]);
            }
        }
        st.points.extend(key_points);
        let all = 0..st.points.len();
        // Back in one jump as it lands.
        st.looks.push(Look::new(hit - 0.16, 0.2, all));
        st.knocks.push(Knock {
            at: hit + 0.06,
            place: Vec3::ZERO,
            force: 1.0,
        });
        st.angle = [angle(side * -26.0, 13.0, side * 2.0, 0.6), angle(side * -6.0, 10.0, side * -1.5, 0.56)];
        st.push = 0.14;
        st
    }

    fn spell(&mut self, order: &[usize]) -> Station {
        let words = &self.shot.words;
        let mut groups: Vec<u8> = order.iter().map(|&i| words[i].spelled).filter(|&g| g > 0).collect();
        groups.dedup();
        if groups.is_empty() {
            return self.poster(order);
        }
        let mut st = self.blank();
        let starts: Vec<f32> = groups
            .iter()
            .map(|&g| self.when(&order.iter().copied().filter(|&i| words[i].spelled == g).collect::<Vec<_>>()))
            .collect();
        let big = self.style.big;
        let cap = self.letters.sizes(self.text, big).cap;
        for (k, &g) in groups.iter().enumerate() {
            let set: Vec<usize> = order.iter().copied().filter(|&i| self.shot.words[i].spelled == g).collect();
            let n = set.len();
            let spelled: String = set.iter().map(|&i| self.shot.words[i].text.to_uppercase()).collect();
            let own = lexicon::tint(&spelled).map(super::linear);
            let cell = 2.1;
            let gap = 0.28;
            let total = (cell + gap) * n as f32 - gap;
            let until = starts.get(k + 1).copied().unwrap_or(f32::MAX);
            // Spelled again, or something else as long: the same dice roll on. Else they are
            // knocked away for the next ones.
            let same = |a: usize, b: usize| {
                let word = |g: u8| order.iter().copied().filter(|&i| self.shot.words[i].spelled == g).map(|i| self.shot.words[i].text.to_uppercase()).collect::<Vec<_>>();
                let (a, b) = (word(groups[a]), word(groups[b]));
                a.len() == b.len() && lexicon::tint(&a.concat()) == lexicon::tint(&b.concat())
            };
            let kept = k > 0 && same(k - 1, k);
            let goes_on = k + 1 < groups.len() && same(k, k + 1);
            let on_again: Vec<f32> = match groups.get(k + 1) {
                Some(&next) if goes_on => order.iter().copied().filter(|&i| words[i].spelled == next).map(|i| words[i].at - Come::Roll.lead(1)).collect(),
                _ => Vec::new(),
            };
            for (j, &i) in set.iter().enumerate() {
                let Some(word) = self.letters.word(self.text, big, &self.shot.words[i].text.to_uppercase()) else { continue };
                let x = -total * 0.5 + cell * 0.5 + (cell + gap) * j as f32;
                let seed = self.seed ^ (j as u32 * 31);
                let turn = Quat::from_rotation_y(either(seed, 1) * 13.0 * DEG) * Quat::from_rotation_z(either(seed, 2) * 5.0 * DEG);
                let base = Mat4::from_rotation_translation(turn, Vec3::new(x, cell * 0.5, either(seed, 3) * 0.35));
                let mut body = self.style.block.body(Mat4::IDENTITY);
                if let Some(c) = own {
                    body.color = [c[0], c[1], c[2], 1.0];
                    body.side = [c[0] * 0.55, c[1] * 0.55, c[2] * 0.55, 0.0];
                }
                let roll = self.shot.words[i].at - Come::Roll.lead(1);
                let (off, go) = match on_again.get(j) {
                    Some(&t) => (t.max(roll + 0.2), Go::Cut),
                    None => (until, Go::Tumble),
                };
                let die = Prop {
                    mesh: self.kit.block,
                    how: How::SOLID,
                    body,
                    place: base * Mat4::from_scale(Vec3::splat(cell)),
                    on: roll,
                    off,
                    come: Come::Roll,
                    go,
                    from: Vec3::ZERO,
                    seed,
                };
                if self.calm {
                    // One set of dice, on which the letters light up.
                    let mut end = k;
                    while end + 1 < groups.len() && same(end, end + 1) {
                        end += 1;
                    }
                    if !kept {
                        let gone = starts.get(end + 1).copied().unwrap_or(f32::MAX);
                        st.props.push(Prop { on: if k == 0 { self.shot.start } else { until_now(&starts, k) }, off: gone, go: Go::Cut, ..die });
                    }
                } else if !kept {
                    // All of them are there from the start, bare, and each rolls its letter up
                    // as that is sung.
                    let lands = (starts[k] - 0.42 + j as f32 * 0.045).min(roll - 0.1);
                    st.props.push(Prop { on: lands, off: roll, come: Come::Drop, go: Go::Cut, ..die });
                    st.knocks.push(Knock {
                        at: lands + 0.18,
                        place: Vec3::new(x, 0.0, 0.0),
                        force: 0.12,
                    });
                }
                if !self.calm {
                    st.props.push(die);
                }
                let size = (cell * 0.62 / cap).min(cell * 0.74 / word.width().max(0.1));
                let out = cell * 0.5 + 0.1;
                let mut p = self.piece(i, word, size, base * Mat4::from_translation(Vec3::Z * out), false);
                p.finish = self.style.on_block;
                if own.is_some_and(|c| c[0] * 0.21 + c[1] * 0.72 + c[2] * 0.07 < 0.4) {
                    p.finish.face = [0.95; 3];
                } else if own.is_some() && self.style.block.stuff != Stuff::Lamps {
                    p.finish.face = [0.012; 3];
                }
                p.deep = 0.16;
                p.come = Come::Roll;
                p.away = Vec3::Z * -out;
                (p.off, p.go) = (off, if go == Go::Cut { Go::Roll } else { go });
                if self.calm {
                    // Until the next letter on its die is due.
                    p.on = if k == 0 { self.shot.start - 2.0 } else { until_now(&starts, k) };
                    (p.off, p.go) = (starts.get(k + 1).copied().unwrap_or(f32::MAX), Go::Cut);
                }
                p.seed = seed;
                p.fx = Fx::None;
                st.pieces.push(p);
                st.knocks.push(Knock {
                    at: roll + 0.24,
                    place: Vec3::new(x, 0.0, 0.0),
                    force: 0.26,
                });
                if k == 0 {
                    let h = cell * 0.5;
                    st.points.extend([Vec3::new(x - h, 0.0, h), Vec3::new(x + h, cell, h)]);
                }
            }
            if matches!(spelled.as_str(), "GREY" | "GRAY") && !kept {
                if let Some(&last) = set.last() {
                    let at = Mat4::from_translation(Vec3::new(total * 0.5 - 0.1, cell + 0.35, cell * 0.55)) * Mat4::from_rotation_z(-9.0 * DEG);
                    // Until the dice it is stuck on go.
                    let mut end = k;
                    while end + 1 < groups.len() && same(end, end + 1) {
                        end += 1;
                    }
                    let off = starts.get(end + 1).copied().unwrap_or(f32::MAX);
                    self.tag(&mut st, "59", at, 1.0, self.shot.words[last].at + 0.14, off);
                }
            }
        }
        // The rest of the line stands over the blocks.
        let caption: Vec<usize> = order.iter().copied().filter(|&i| self.shot.words[i].spelled == 0).collect();
        if !caption.is_empty() {
            let b = self.plain(&caption, 9.0, 2, 0.9);
            let m = Mat4::from_translation(Vec3::new(0.0, 3.0, -0.4));
            self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
        }
        let side = self.side(2);
        st.angle = [angle(side * -30.0, 3.0, side * 2.0, 0.55), angle(side * 16.0, 1.0, side * -2.0, 0.5)];
        st
    }

    /// A number on a label, stuck on something.
    fn tag(&mut self, st: &mut Station, label: &str, at: Mat4, high: f32, on: f32, off: f32) {
        let face = self.style.small;
        let Some(word) = self.letters.word(self.text, face, label) else { return };
        let size = high * 0.62 / word.height().max(0.1);
        let wide = word.width() * size + high * 0.5;
        let key = self.style.key;
        let mut body = key.body(Mat4::IDENTITY);
        body.side = [key.face[0] * 0.5, key.face[1] * 0.5, key.face[2] * 0.5, 0.0];
        st.props.push(Prop {
            mesh: self.kit.block,
            how: How::SOLID,
            body,
            place: at * Mat4::from_scale(Vec3::new(wide, high, 0.16)),
            on,
            off,
            come: Come::Slam,
            go: Go::Blast,
            from: Vec3::ZERO,
            seed: 59,
        });
        let light = key.face[0] * 0.21 + key.face[1] * 0.72 + key.face[2] * 0.07 > 0.25;
        let mut finish = self.style.on_block;
        finish.face = if light { [0.012; 3] } else { [0.95; 3] };
        st.pieces.push(Piece {
            word,
            of: usize::MAX,
            place: at * Mat4::from_translation(Vec3::new(0.0, 0.0, 0.14)),
            size,
            deep: 0.06,
            finish,
            sung: on + 0.1,
            on: on + 0.02,
            hold: 1.0,
            off,
            come: Come::Slam,
            go: Go::Blast,
            fx: Fx::None,
            life: None,
            strong: false,
            bend: 0.0,
            trail: (0, Vec3::ZERO),
            away: Vec3::ZERO,
            drift: Vec3::ZERO,
            level: 0,
            ghost: 0.0,
            plate: None,
            seed: 59,
        });
    }

    /// The word of a $uicideboy$ line that says grey, for the 59 that belongs to it.
    pub(super) fn grey(&self) -> Option<usize> {
        if !self.film.artist.to_lowercase().contains("uicideboy") || self.shot.words.iter().any(|w| w.spelled > 0) {
            return None;
        }
        self.shot.words.iter().position(|w| {
            let core: String = w.text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            core == "grey" || core == "gray"
        })
    }

    /// It is stuck on the word's corner.
    fn number(&mut self, st: &mut Station) {
        let Some(i) = self.grey() else { return };
        let Some(host) = st.pieces.iter().find(|p| p.of == i).cloned() else { return };
        let (w, h) = (host.word.width() * host.size, host.word.height() * host.size);
        let high = (h * 0.42).clamp(0.5, 1.5);
        let at = host.place * Mat4::from_translation(Vec3::new(w * 0.5, h * 0.5 + high * 0.1, 0.25)) * Mat4::from_rotation_z(-8.0 * DEG);
        self.tag(st, "59", at, high, host.on + 0.18, host.off);
    }

    /// A photograph of whoever sings, with the line beside it or across it.
    fn portrait(&mut self, order: &[usize]) -> Station {
        #[derive(Clone, Copy, PartialEq)]
        enum Form {
            /// A print with a card in the loud colour behind it.
            Print,
            /// On columns, which turn from bare to the picture, and to another one.
            Columns,
            /// Cut in strips that do not quite meet.
            Strips,
            /// As large as the place, the line in front of it.
            Wall,
        }
        let tall = self.tall();
        let form = match self.r(7) {
            r if tall && r < 0.6 => Form::Print,
            _ if tall => Form::Wall,
            r if r < 0.28 => Form::Print,
            r if r < 0.58 => Form::Columns,
            r if r < 0.8 => Form::Strips,
            _ => Form::Wall,
        };
        let mut st = self.blank();
        let side = self.side(2);
        let photos = self.film.photos();
        let layer = if (self.shot.page.picture as usize) <= photos { self.shot.page.picture as usize } else { 0 };
        let own = |layer: usize| layer.checked_sub(1).and_then(|k| self.film.pictures.get(k)).map_or(1.0, |p| p.aspect.clamp(0.4, 2.4));
        let aspect = own(layer);
        let duo = if self.film.mood.dark() || self.r(6) < 0.35 { 0.85 } else { 0.0 };
        let (dark, light) = (self.style.block.side, self.style.word.face);
        // Dark words are lost on most photographs.
        let inked = luma(light) < 0.2;
        let (film, tone) = (self.film, if inked { self.style.key.face } else { light });
        let print = |layer: usize, frame: f32| {
            let mut body = Body::new(Mat4::IDENTITY);
            body.color = [tone[0], tone[1], tone[2], duo];
            body.side = [dark[0] * 0.5, dark[1] * 0.5, dark[2] * 0.5, 0.0];
            body.mat = [Stuff::Print as u32 as f32, 0.2, 1.0, 0.22];
            body.fx = [0.0, 0.0, layer as f32, 0.0];
            body.act = crop(film, layer, frame);
            body
        };
        let start = self.shot.start;
        let prop = |mesh, body, place, on, come, seed| Prop {
            mesh,
            how: How::SOLID,
            body,
            place,
            on,
            off: f32::MAX,
            come,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed,
        };
        if form == Form::Wall {
            // Set low, like the title on a film poster: who it is stands above the words.
            let shape = self.shape();
            let b = self.block(order, if tall { 8.0 } else { 10.4 }, shape * if tall { 2.4 } else { 1.95 }, if tall { 4 } else { 3 });
            let top = (b.w / shape * 0.96).max(b.h * 1.3);
            let frame = shape.max(0.62);
            let wide = (b.w * 1.9).max(top * 1.9 * frame);
            let mut body = print(layer, frame);
            // In two tones the words stand out from: deep ones, or for dark words the ground's.
            let (hi, lo) = if inked {
                (self.tones.ground, self.tones.ground.map(|v| v * 0.45))
            } else {
                let c = super::world::mix(self.tones.pop2, self.style.word.face, 0.12);
                let down = (0.27 / luma(c).max(0.05)).min(0.75);
                (c.map(|v| v * down), dark.map(|v| v * 0.12))
            };
            body.color = [hi[0], hi[1], hi[2], if inked || duo > 0.0 { 1.0 } else { 0.72 }];
            body.side = [lo[0], lo[1], lo[2], if inked { 0.0 } else { -0.72 }];
            body.mat[1] = 0.0;
            body.mat[3] = 0.0;
            let at = Vec3::new(-side * 0.6, top * 0.5 + 0.7, -4.2);
            st.props.push(Prop {
                how: How::SET,
                ..prop(self.kit.quad, body, Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(wide, wide / frame, 1.0)), start - 0.3, Come::Hit, 3)
            });
            self.lay(&mut st, &b, Mat4::from_translation(Vec3::new(0.0, 0.3, 0.0)), |_| Mat4::IDENTITY);
            st.points.extend([Vec3::new(-b.w * 0.5, top + 0.3, 0.0), Vec3::new(b.w * 0.5, top + 0.3, 0.0)]);
            let all = 0..st.points.len();
            self.look(&mut st, start, all, 0.94, [0.0; 2]);
            st.angle = [angle(side * 15.0, 3.0, side * -2.0, 0.52), angle(side * -11.0, 0.0, side * 1.5, 0.48)];
            return st;
        }
        let high = if tall { 7.4 } else { 7.0f32.min(9.4 / aspect) };
        let wide = high * aspect;
        // The words beside it, or under it in a narrow window, over its edge and never over
        // the face.
        let b = self.block(order, if tall { 7.8 } else { 7.6 }, if tall { 2.2 } else { 1.5 }, 4);
        let k = (high * 0.86 / b.h.max(0.1)).min(1.0);
        let (at, m) = if tall {
            (Vec3::new(0.0, high * 0.5 + b.h * 0.86, -1.2), Mat4::from_translation(Vec3::new(0.0, 0.15, 0.7)))
        } else {
            let across = b.w * k * 0.5 + if inked { 0.5 } else { -0.9 };
            (
                Vec3::new(side * wide * 0.5, high * 0.5 + 0.2, -1.2),
                Mat4::from_translation(Vec3::new(-side * across, 0.2 + (high - b.h * k) * 0.5, 0.5)) * Mat4::from_scale(Vec3::new(k, k, 1.0)),
            )
        };
        let mut back = self.style.key.body(Mat4::IDENTITY);
        back.mat = [0.0, 0.0, 1.0, 0.0];
        let straight = form == Form::Columns;
        let place = Mat4::from_translation(at) * Mat4::from_rotation_y(-side * 8.0 * DEG) * Mat4::from_rotation_z(if straight { 0.0 } else { side * 2.0 * DEG });
        match form {
            Form::Columns => {
                let n = ((wide / 0.95).round() as usize).clamp(4, 9);
                let w = wide / n as f32;
                // To another picture half way, on a beat and with a word.
                let other = (photos > 1 && layer > 0 && !self.calm).then(|| 1 + layer % photos).filter(|&o| (own(o) / aspect).ln().abs() < 0.5);
                let half = start + (self.shot.end - start) * 0.5;
                let turn = order
                    .iter()
                    .map(|&i| self.shot.words[i].at)
                    .filter(|t| *t > start + 1.3 && *t < self.shot.end - 0.9)
                    .min_by(|a, b| {
                        let far = |t: f32| (t - half).abs() - if self.on_beat(t, 0.08) { 0.6 } else { 0.0 };
                        far(*a).total_cmp(&far(*b))
                    });
                let next = other.zip(turn);
                for j in 0..n {
                    let slice = |layer: usize| {
                        let mut body = print(layer, aspect);
                        let whole = -body.act[0];
                        body.act[1] = 0.5 + ((j as f32 + 0.5) / n as f32 - 0.5) * whole;
                        body.act[0] = -whole / n as f32;
                        body
                    };
                    let order = if side > 0.0 { j } else { n - 1 - j } as f32;
                    let at = place * Mat4::from_translation(Vec3::new((j as f32 + 0.5) * w - wide * 0.5, 0.0, w * 0.5));
                    let place = at * Mat4::from_scale(Vec3::new(w * 0.985, high, 1.0));
                    let from = Vec3::Z * (-w * 0.5);
                    let shows = start + 0.12 + order * 0.055;
                    // Its bare side, the picture, and the next one.
                    if !self.calm {
                        st.props.push(Prop { off: shows, go: Go::Turn, from, ..prop(self.kit.quad, back, place, start - 0.1, Come::Hit, 10) });
                    }
                    let off = next.map_or(f32::MAX, |(_, t)| t - 0.1 + order * 0.05);
                    st.props.push(Prop { off, go: Go::Turn, from, ..prop(self.kit.quad, slice(layer), place, shows, Come::Turn, 11) });
                    if let Some((o, _)) = next {
                        st.props.push(Prop { from, ..prop(self.kit.quad, slice(o), place, off, Come::Turn, 12) });
                    }
                }
            }
            Form::Strips => {
                let n = 4;
                let w = wide * 1.12 / n as f32;
                for j in 0..n {
                    let r = |k: u32| either(self.seed, 640 + j as u32 * 7 + k);
                    // Each a little nearer or farther than the one beside it, up or down from it.
                    let up = if j % 2 == 0 { 1.0 } else { -1.0 };
                    let zoom = 1.0 + 0.16 * (r(1) + 1.0) * 0.5;
                    let mut body = print(layer, aspect);
                    let (whole, tall) = (-body.act[0], body.act[3]);
                    body.act[0] = -whole / n as f32 / zoom;
                    body.act[3] = tall / zoom;
                    body.act[1] = 0.5 + ((j as f32 + 0.5) / n as f32 - 0.5) * whole;
                    body.act[2] += (1.0 - 1.0 / zoom) * tall * -0.12;
                    let at = Vec3::new((j as f32 + 0.5) * w - wide * 0.56, up * (0.28 + 0.16 * r(2).abs()), 0.35 * r(3));
                    st.props.push(Prop {
                        from: Vec3::Y * up * 11.0,
                        ..prop(
                            self.kit.cube,
                            body,
                            place * Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(w * 0.93, high, 0.16)),
                            start - 0.12 + j as f32 * 0.07,
                            Come::Fly,
                            20 + j as u32,
                        )
                    });
                }
            }
            _ => {
                st.props.push(prop(self.kit.cube, print(layer, aspect), place * Mat4::from_scale(Vec3::new(wide, high, 0.18)), start - 0.1, Come::Flip, 3));
                // A bare print edge behind it, a little askew, in the loud colour.
                let askew = Mat4::from_translation(Vec3::new(side * 0.25, -0.2, -0.35)) * Mat4::from_rotation_z(-side * 5.0 * DEG);
                st.props.push(prop(self.kit.cube, back, place * askew * Mat4::from_scale(Vec3::new(wide, high, 0.12)), start + 0.05, Come::Flip, 4));
            }
        }
        self.lay(&mut st, &b, m, |_| Mat4::IDENTITY);
        for [x, y] in [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] {
            st.points.push(place.transform_point3(Vec3::new(x * wide, y * high, 0.0)));
        }
        let all = 0..st.points.len();
        self.look(&mut st, start, all, 1.04, [0.0; 2]);
        st.angle = [angle(side * 24.0, 5.0, 0.0, 0.46), angle(side * -10.0, 1.0, 0.0, 0.44)];
        st
    }

    /// A pictogram by the word that brings it, as an object of its own.
    fn icon(&mut self, st: &mut Station) {
        let Some(icon) = self.shot.icon else { return };
        let Some(i) = self.shot.words.iter().position(|w| w.icon) else { return };
        let Some(word) = self.letters.icon(self.text, icon) else { return };
        let Some(host) = st.pieces.iter().find(|p| p.of == i).cloned() else { return };
        let (w, h) = (host.word.width() * host.size, host.word.height() * host.size);
        let high = (h * 1.15).clamp(1.3, 3.0);
        let size = high / word.height().max(0.1);
        let wide = word.width() * size;
        // Off the end of its word that is nearer the edge of the page, in front of it.
        let local = |x: f32, y: f32, z: f32| host.place * Mat4::from_translation(Vec3::new(x, y, z));
        let middle = st.points.iter().copied().sum::<Vec3>() / st.points.len().max(1) as f32;
        let right = match self.share.map(|s| (s.behind, s.own)) {
            // Away from whoever sings it.
            Some((false, [Some((_, own)), None])) => own[0] + own[2] < 0.0,
            _ => local(w * 0.5, 0.0, 0.0).w_axis.truncate().distance(middle) >= local(-w * 0.5, 0.0, 0.0).w_axis.truncate().distance(middle),
        };
        let s = if right { 1.0 } else { -1.0 };
        let place = local(s * (w * 0.5 + wide * 0.32), h * 0.5 + high * 0.18, 0.55) * Mat4::from_rotation_z(-s * 8.0 * DEG);
        let mut finish = self.style.key;
        if let Some(c) = lexicon_colour(icon) {
            finish.face = super::linear(c);
            finish.side = finish.face.map(|v| v * 0.4);
        }
        let piece = Piece {
            word,
            of: usize::MAX,
            place,
            size,
            deep: high * 0.24,
            finish,
            sung: host.sung + 0.08,
            on: host.on + 0.08,
            hold: 1.0,
            off: host.off,
            come: Come::Pop,
            go: host.go,
            fx: Fx::None,
            life: Some(lexicon::life(icon)),
            strong: false,
            bend: 0.0,
            trail: (0, Vec3::ZERO),
            away: Vec3::ZERO,
            drift: Vec3::ZERO,
            level: host.level,
            ghost: 0.0,
            plate: None,
            seed: self.seed ^ 0x1C0,
        };
        st.pieces.push(piece);
    }

    /// Words that are not sung, such as the song's name: a block of them, on from `on`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn plaque(&mut self, st: &mut Station, words: &[&str], m: Mat4, width: f32, aspect: f32, on: f32, stagger: f32, key: bool) -> f32 {
        let tongue = self.film.tongue;
        let turned = self.leftward();
        let shot = Shot {
            words: words
                .iter()
                .flat_map(|w| tongue.split(w))
                .enumerate()
                .map(|(i, (w, tie))| Word::plain(w, tie, tongue.small(w), on + stagger * i as f32, 1.0))
                .collect(),
            breaks: Vec::new(),
            ..self.shot.clone()
        };
        let mut inner = Stager {
            film: self.film,
            shot: &shot,
            text: self.text,
            letters: self.letters,
            kit: self.kit,
            style: self.style,
            aspect: self.aspect,
            seed: self.seed,
            tones: self.tones,
            apart: None,
            covered: false,
            steady: self.steady,
            calm: self.calm,
            world: self.world,
            share: self.share,
            plan: None,
            key: if key { shot.words.iter().enumerate().max_by_key(|(_, w)| tongue::length(&w.text)).map_or(0, |(i, _)| i) } else { usize::MAX },
        };
        let order: Vec<usize> = (0..shot.words.len()).collect();
        let mut b = inner.block(&order, width, aspect, 4);
        // A name in Latin letters beside a title in Arabic ones.
        if inner.leftward() != turned {
            for s in &mut b.spots {
                s.at.x = -s.at.x;
            }
        }
        inner.lay(st, &b, m, |_| Mat4::IDENTITY);
        b.h
    }

    fn title(&mut self) -> Station {
        let mut st = self.blank();
        let name = title_words(&self.film.title);
        let words: Vec<&str> = name.split_whitespace().collect();
        let on = self.shot.start + 0.35;
        let film = self.film;
        // As many of the artists as a line holds, and at least the first.
        let mut artist: Vec<&str> = Vec::new();
        for name in film.artist.split_inclusive(", ") {
            if !artist.is_empty() && artist.len() + name.split_whitespace().count() > 7 {
                break;
            }
            artist.extend(name.split_whitespace());
        }
        if let Some(last) = artist.last_mut() {
            *last = last.trim_end_matches(',');
        }
        let by = self.plaque(&mut st, &artist, Mat4::from_translation(Vec3::new(0.0, 0.15, 1.1)), 5.0, 9.0, on + 0.7, 0.08, false);
        for p in &mut st.pieces {
            p.finish = self.style.minor;
            p.come = Come::Fade;
        }
        let shape = self.shape() * 1.15;
        let from = st.pieces.len();
        self.plaque(&mut st, &words, Mat4::from_translation(Vec3::new(0.0, by + 0.65, 0.0)), 10.0, shape, on, 0.16, true);
        let side = self.side(2);
        let all = 0..st.points.len();
        self.look(&mut st, self.shot.start, all, 1.0, [0.0; 2]);
        self.round_about(&mut st, from);
        st.angle = [angle(side * -30.0, 12.0, 0.0, 0.5), angle(side * 10.0, 4.0, 0.0, 0.46)];
        st.safe = self.fit([-0.7, -0.62, 0.7, 0.66]);
        st.push = 0.16;
        st
    }

    pub(super) fn pause(&mut self) -> Station {
        let mut st = self.blank();
        let name = title_words(&self.film.title);
        let words: Vec<&str> = name.split_whitespace().collect();
        let len = self.shot.end - self.shot.start;
        if len > 1.6 && !words.is_empty() {
            let shape = self.shape() * 1.2;
            self.plaque(&mut st, &words, Mat4::from_translation(Vec3::ZERO), 10.0, shape, self.shot.start + 0.1, 0.12, true);
        }
        if st.points.is_empty() {
            st.points = vec![Vec3::new(-5.0, 0.0, 0.0), Vec3::new(5.0, 3.6, 0.0)];
        }
        let side = self.side(2);
        let turn = (len * 14.0).clamp(24.0, 84.0);
        st.angle = [angle(side * -turn * 0.5, 14.0, side * 5.0, 0.62), angle(side * turn * 0.5, -8.0, side * -4.0, 0.5)];
        let all = 0..st.points.len();
        self.look(&mut st, self.shot.start, all, 0.72, [0.0; 2]);
        self.round_about(&mut st, 0);
        st
    }

    /// The shift is over: five turns to six, and under it is what was played.
    fn dawn(&mut self) -> Station {
        let mut st = self.blank();
        let name = title_words(&self.film.title);
        let words: Vec<&str> = name.split_whitespace().collect();
        let on = self.shot.start + 0.1;
        // With nothing that turns it is six from the start.
        let turns = if self.calm { on } else { self.shot.start + watch::LAST };
        let by = self.plaque(&mut st, &words, Mat4::from_translation(Vec3::new(0.0, 0.15, 1.1)), 6.5, 9.0, turns + 0.7, 0.08, false);
        for p in &mut st.pieces {
            p.finish = self.style.minor;
            p.come = Come::Fade;
        }
        let from = st.pieces.len();
        let m = Mat4::from_translation(Vec3::new(0.0, by + 0.65, 0.0));
        // Somebody who wants it still sees how it ends.
        if !self.calm {
            self.plaque(&mut st, &["5AM"], m, 8.0, 2.4, on, 0.0, true);
            for p in &mut st.pieces[from..] {
                p.come = Come::Flicker;
                p.off = turns;
                p.go = Go::Cut;
            }
        }
        let six = st.pieces.len();
        self.plaque(&mut st, &["6AM"], m, 8.0, 2.4, turns, 0.0, true);
        for p in &mut st.pieces[six..] {
            p.come = Come::Hit;
        }
        let all = 0..st.points.len();
        self.look(&mut st, self.shot.start, all, 1.0, [0.0; 2]);
        self.round_about(&mut st, from);
        st.safe = self.fit([-0.7, -0.62, 0.7, 0.66]);
        st
    }

    fn outro(&mut self) -> Station {
        let mut st = if self.film.theme.is_some() { self.dawn() } else { self.title() };
        for p in &mut st.pieces {
            p.on += if self.film.theme.is_some() { 0.0 } else { 0.2 };
        }
        let side = self.side(3);
        st.angle = [angle(side * 14.0, 4.0, 0.0, 0.46), angle(side * -16.0, -14.0, 0.0, 0.46)];
        st.push = -0.35;
        st
    }
}

/// When the dice of the word before `k` go, for the next ones to be there.
fn until_now(starts: &[f32], k: usize) -> f32 {
    starts.get(k).copied().unwrap_or_default()
}

/// Turns the looks at a line until its face is seen: from no farther to a side than `yaw` and
/// from no farther over or under it than `pitch`, in degrees.
fn face_on(st: &mut Station, yaw: f32, pitch: [f32; 2]) {
    let hold = |from: f32, to: f32, [low, high]: [f32; 2]| {
        let (a, b) = (from.min(to), from.max(to));
        if b - a > high - low { (low + high - a - b) * 0.5 } else { (low - a).max(0.0) - (b - high).max(0.0) }
    };
    let [from, to] = st.angle;
    for l in &mut st.looks {
        l.turn[0] += hold(from.yaw + l.turn[0], to.yaw + l.turn[0], [-yaw * DEG, yaw * DEG]);
        l.turn[1] += hold(from.pitch + l.turn[1], to.pitch + l.turn[1], pitch.map(|p| p * DEG));
    }
}

/// A line set its own way, or as near to it as can be read: a few tries at it, then other
/// ways this world has room for. Returns it with how it was set in the end.
pub fn audition(stager: &mut Stager, staging: Staging, world: World, until: f32) -> (Station, Staging) {
    use Staging::*;
    stager.two_faces(staging);
    let seed = stager.seed;
    let covered = stager.covered;
    let apart = stager.apart.is_some();
    let own = [staging; 6];
    let others: &[Staging] = if apart { &[Poster, Echo, Poster, Stairs, Poster] } else { &[Poster, Align, Tower, Poster, Echo, Align, Poster] };
    let mut best: Option<(f32, Station, Staging)> = None;
    let fixed = staging.fixed();
    for (k, s) in own.into_iter().chain(others.iter().copied()).enumerate() {
        let other = k >= own.len();
        // These are wanted for what is sung, so they are only given up when they come out badly.
        let wanted = matches!(staging, Heavy | Portrait | Quiet) && best.as_ref().is_some_and(|b| b.0 > 0.8);
        if other && (wanted || s == staging || !apart && super::cast::room(world, s) <= 0.0) {
            continue;
        }
        stager.seed = seed ^ (k as u32).wrapping_mul(0x9E37_79B1);
        // Several cameras while there is hope of it.
        stager.covered = covered && k < 4;
        let st = stager.build(s);
        if fixed {
            return (st, s);
        }
        // What it was meant to be is worth keeping when it is good enough.
        let score = judge(&st, stager.kit, stager.aspect, until) - if other { 0.06 } else { 0.0 };
        if best.as_ref().is_none_or(|b| score > b.0 + 0.01) {
            best = Some((score, st, s));
        }
        let enough = if k < 3 { 0.95 } else { 0.9 };
        if best.as_ref().is_some_and(|b| b.0 > enough) {
            break;
        }
    }
    stager.seed = seed;
    stager.covered = covered;
    let (_, st, s) = best.expect("at least one try");
    (st, s)
}

/// The part of picture `layer` that fills a frame of shape `frame` without being stretched,
/// as a body's `act`. What is cut off comes from the bottom rather than from a face.
pub fn crop(film: &Film, layer: usize, frame: f32) -> [f32; 4] {
    let own = layer.checked_sub(1).and_then(|k| film.pictures.get(k)).map_or(1.0, |p| p.aspect.clamp(0.4, 2.5));
    let (w, h) = if frame > own { (1.0, own / frame) } else { (frame / own, 1.0) };
    [-w, 0.5, (h * 0.5).max(0.4).min(1.0 - h * 0.5), h]
}

/// The song's name without what is in brackets, up to about thirty letters.
pub fn title_words(title: &str) -> String {
    let bare = title.split(['(', '[']).next().unwrap_or(title);
    let bare = bare.split(" - ").next().unwrap_or(bare).trim();
    let bare = if bare.is_empty() { title.trim() } else { bare };
    let mut kept: Vec<&str> = Vec::new();
    let mut letters = 0;
    for word in bare.split_whitespace() {
        let n = word.chars().count();
        if !kept.is_empty() && letters + 1 + n > 32 {
            while kept.len() > 1 && kept.last().is_some_and(|w| lexicon::is_stopword(w)) {
                kept.pop();
            }
            break;
        }
        letters += n + usize::from(!kept.is_empty());
        kept.push(word);
    }
    kept.join(" ")
}

/// Things that have a colour of their own.
fn lexicon_colour(icon: char) -> Option<[f32; 3]> {
    Some(match icon {
        '🔥' | '🌋' | '🧨' | '🕯' => [1.0, 0.42, 0.08],
        '♥' | '❤' | '💔' | '💘' | '💖' | '💗' | '💓' | '🫀' | '💋' | '🌹' | '🥀' | '🩸' => [0.86, 0.07, 0.13],
        '💰' | '👑' | '⭐' | '🌟' | '✨' | '🏆' | '🥇' | '💍' | '🪙' | '🔑' | '🗝' | '☀' => [1.0, 0.74, 0.16],
        '💵' | '💸' => [0.25, 0.62, 0.3],
        '💎' | '💧' | '🌊' | '🌧' | '☔' | '❄' | '🧊' => [0.36, 0.74, 1.0],
        '💀' | '☠' | '👻' | '🌙' | '🌕' | '☁' | '🕊' | '🦴' => [0.93, 0.91, 0.86],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::{
        show::{kit::tests::kit, letters::Letters, tests::film_of, tones, world},
        FONT_FILES,
    };

    /// Lines nobody sings: many small words and few, long words and short ones, and scripts that
    /// run the other way or have no spaces.
    const LINES: [&str; 28] = [
        "Tell me what the weather is",
        "Threw it from the window ledge",
        "Every light in here was waiting for tonight",
        "I was made of static you were made of sound",
        "And in the end it was you and me and the sea",
        "We lift it off the ground",
        "All of it",
        "Is it you or is it the radio on the shelf by the door",
        "Hands up hold the signal",
        "Extraordinary architecture of the ordinary",
        "Go",
        "On and on and on we go to the edge of it",
        "夜空のステージ独り占め",
        "画面の向こうで君が笑う",
        "3で飛び出して朝まで踊る",
        "誰も止められない 嘘も涙も全部",
        "この声だけがまだ君に届くまで",
        "LOVEの歌を街へ",
        "오늘 밤은 잠들지 않아 네온 불빛 아래",
        "그 빛이 나를 부르네",
        "我在霓虹灯下等你回来",
        "שלום לכל הלילות שבאו אחריך",
        "האור הזה לא נגמר עד הבוקר",
        "ليل النيون يضيء الطريق إلى البيت",
        "คืนนี้เราจะเต้นรำไปด้วยกัน",
        "नियॉन की रात में हम गाते हैं",
        "Ночь горит и не кончается над городом",
        "Corazón eléctrico en la noche de los dos",
    ];

    /// Every line of [`LINES`] with somebody to set it, in three families' type.
    fn each(mut with: impl FnMut(&mut Stager)) {
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        let kit = kit();
        for artist in ["Nobody Yet", "Hatsune Miku", "Chase & Status"] {
            // A song is in one language, and set in faces for it.
            for lines in [&LINES[..12], &LINES[12..18], &LINES[18..20], &LINES[20..21], &LINES[21..23], &LINES[23..24], &LINES[24..25], &LINES[25..26], &LINES[26..27], &LINES[27..]] {
                let film = film_of(lines, artist);
                for shot in film.shots.iter().filter(|s| s.lead().next().is_some()) {
                    let tones = tones(World::Studio, &film, shot, None);
                    with(&mut Stager {
                        film: &film,
                        shot,
                        text: &mut text,
                        letters: &mut letters,
                        kit: &kit,
                        style: world::style(World::Studio, &film, &tones, 7, 0.5),
                        aspect: 1.78,
                        seed: 7,
                        key: shot.page.key as usize,
                        tones,
                        apart: None,
                        covered: false,
                        steady: false,
                        calm: false,
                        world: World::Studio,
                        share: None,
                        plan: None,
                    });
                }
            }
        }
    }

    /// Words in the order somebody reads them who sees all of them at once: rows from top to
    /// bottom, in each from left to right, and what stands one over the other from above. Each
    /// is its number and its box: left, bottom, right, top.
    fn read(mut boxes: Vec<(usize, [f32; 4])>, leftward: bool) -> Vec<usize> {
        if leftward {
            for (_, b) in &mut boxes {
                (b[0], b[2]) = (-b[2], -b[0]);
            }
        }
        let mut rows: Vec<Vec<(usize, [f32; 4])>> = Vec::new();
        // The tallest first: the small ones beside them are in their rows.
        boxes.sort_by(|a, b| (b.1[3] - b.1[1]).total_cmp(&(a.1[3] - a.1[1])));
        for own in boxes {
            let (low, high) = (own.1[1], own.1[3]);
            let there = rows.iter_mut().find(|r| {
                let (l, h) = (r[0].1[1], r[0].1[3]);
                h.min(high) - l.max(low) > (high - low) * 0.5
            });
            match there {
                Some(row) => row.push(own),
                None => rows.push(vec![own]),
            }
        }
        rows.sort_by(|a, b| (b[0].1[1] + b[0].1[3]).total_cmp(&(a[0].1[1] + a[0].1[3])));
        let mut out = Vec::new();
        for mut row in rows {
            row.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
            // One over the other: the upper one first.
            for k in 1..row.len() {
                let (a, b) = (row[k - 1].1, row[k].1);
                if b[0] < a[2] - (a[2] - a[0]).min(b[2] - b[0]) * 0.5 && b[1] > a[1] {
                    row.swap(k - 1, k);
                }
            }
            out.extend(row.into_iter().map(|w| w.0));
        }
        out
    }

    fn boxed(s: &Spot) -> (usize, [f32; 4]) {
        let half = Vec2::new(s.word.width(), s.word.height()) * s.size * 0.5;
        (s.i, [s.at.x - half.x, s.at.y - half.y, s.at.x + half.x, s.at.y + half.y])
    }

    /// Whoever comes to a finished block late reads it in the order it is sung, whatever its
    /// shape; small words are never lost in it, and nothing gapes.
    #[test]
    fn blocks_are_read_as_they_are_sung() {
        let mut n = 0;
        let mut bad = Vec::new();
        each(|s| {
            let order: Vec<usize> = s.order();
            for (wide, shape, rows) in [(10.0, 0.62, 6), (10.0, 1.1, 4), (10.0, 1.87, 4), (10.0, 3.4, 3), (5.0, 3.0, 2), (30.0, 30.0, 1)] {
                let block = s.block(&order, wide, shape, rows);
                let said = |i: usize| s.shot.words[i].text.clone();
                let line = || order.iter().map(|&i| said(i)).collect::<Vec<_>>().join(" ");
                n += 1;
                let seen = read(block.spots.iter().map(boxed).collect(), false);
                if seen != order {
                    bad.push(format!("{shape}: {} for {}", seen.into_iter().map(said).collect::<Vec<_>>().join(" "), line()));
                }
                assert!(block.w <= wide * 1.001, "{} is {} wide", line(), block.w);
                for r in 0..block.rows {
                    let row: Vec<&Spot> = block.spots.iter().filter(|s| s.row == r).collect();
                    let cap = |q: &Spot, s: &mut Stager| {
                        let w = &s.shot.words[q.i];
                        let small = q.small && w.tie != Tie::Tail;
                        let face = if small { s.style.small } else if q.i == s.key { s.style.key_face } else { s.style.big };
                        q.size * s.letters.sizes(s.text, face).cap
                    };
                    let first = s.shot.words[row[0].i].tie;
                    assert!(first != Tie::Tail || row[0].i == order[0], "a row of {} begins with a particle", line());
                    for pair in row.windows(2) {
                        let (a, b) = (boxed(pair[0]).1, boxed(pair[1]).1);
                        if s.shot.words[pair[1].i].tie == Tie::Tail {
                            // On one line with its word, and close to it.
                            let k = pair[1].size / pair[0].size;
                            let own = s.shot.words[pair[0].i].tie == Tie::Tail;
                            assert!(own && k == 1.0 || (0.6..0.66).contains(&k) || pair[0].small && k <= 0.81, "{} beside {}: {k}", said(pair[1].i), said(pair[0].i));
                            assert!(b[0] > a[2] && b[0] - a[2] < 0.3 * (a[3] - a[1]), "{} stands apart from {}", said(pair[1].i), said(pair[0].i));
                            continue;
                        }
                        let (l, m) = (cap(pair[0], s), cap(pair[1], s));
                        let tail = s.shot.words[pair[0].i].tie == Tie::Tail;
                        assert!(tail || l.min(m) / l.max(m) > 0.45, "{} is lost beside {} in {}", said(pair[0].i), said(pair[1].i), line());
                        // What grows while it is sung has its room from the start.
                        let grown = |q: &Spot| q.word.width() * q.size * (swells(s.shot.words[q.i].fx) - 1.0) * 0.5;
                        let gap = b[0] - a[2] - grown(pair[0]) - grown(pair[1]);
                        assert!(gap < l.max(m) * 0.75, "a hole of {gap} before {} in {}", said(pair[1].i), line());
                    }
                }
            }
            for (rows, cap) in [(1, 0.95), (2, 0.95), (3, 1.5)] {
                let block = s.plain(&order, 9.0, rows, cap);
                let seen = read(block.spots.iter().map(boxed).collect(), false);
                assert_eq!(seen, order, "plain, {rows} rows");
                for r in 0..block.rows {
                    let first = block.spots.iter().find(|s| s.row == r).unwrap().i;
                    assert!(s.shot.words[first].tie != Tie::Tail || first == order[0]);
                }
            }
        });
        assert!(n > 300, "{n}");
        assert!(bad.is_empty(), "{} of {n} read wrong:\n{}", bad.len(), bad.join("\n"));
    }

    /// The same for whole lines as they stand in the world, turned round where the script is.
    #[test]
    fn flat_lines_are_read_as_they_are_sung() {
        let mut bad = Vec::new();
        each(|s| {
            let order = s.order();
            for staging in [Staging::Poster, Staging::Quiet, Staging::Echo, Staging::Heavy, Staging::Floor] {
                for aspect in [0.6, 1.78] {
                    s.aspect = aspect;
                    let st = s.build(staging);
                    let boxes = st
                        .words()
                        .map(|p| {
                            let half = Vec2::new(p.word.width(), p.word.height()) * p.size * 0.5;
                            let m = p.middle();
                            let up = if staging == Staging::Floor { -m.z } else { m.y };
                            (p.of, [m.x - half.x, up - half.y, m.x + half.x, up + half.y])
                        })
                        .collect();
                    let seen = read(boxes, s.leftward());
                    if seen != order {
                        let said = |order: &[usize]| order.iter().map(|&i| s.shot.words[i].text.clone()).collect::<Vec<_>>().join(" ");
                        bad.push(format!("{staging:?} {aspect}: {} for {}", said(&seen), said(&order)));
                    }
                }
            }
            for most in 1..8 {
                let phrases = s.phrases(&order, most);
                assert_eq!(phrases.concat(), order);
                assert!(phrases.iter().skip(1).all(|p| s.shot.words[p[0]].tie != Tie::Tail));
            }
        });
        assert!(bad.is_empty(), "{} read wrong:\n{}", bad.len(), bad.join("\n"));
    }
    /// What is sung first stands first: the next phrase is lower down, on stairs farther along as
    /// well, and it comes up from below, so that nothing ever lies over what is there.
    #[test]
    fn towers_and_stairs_begin_at_the_top() {
        let mut n = 0;
        each(|s| {
            let order = s.order();
            let way = if s.leftward() { -1.0 } else { 1.0 };
            for staging in [Staging::Tower, Staging::Stairs] {
                let st = s.build(staging);
                let at = |i: usize| st.words().find(|p| p.of == i).unwrap().middle();
                let phrases = s.phrases(&order, if staging == Staging::Tower { 5 } else { 6 });
                let phrases = s.spaced(phrases, if staging == Staging::Tower { 0.55 } else { 0.5 });
                for pair in phrases.windows(2) {
                    n += 1;
                    let lowest = pair[0].iter().map(|&i| at(i).y).fold(f32::MAX, f32::min);
                    let highest = pair[1].iter().map(|&i| at(i).y).fold(f32::MIN, f32::max);
                    assert!(highest < lowest, "{staging:?}: {highest} is over {lowest}");
                    if staging == Staging::Stairs {
                        let mean = |p: &[usize]| p.iter().map(|&i| at(i).x).sum::<f32>() / p.len() as f32;
                        assert!((mean(&pair[1]) - mean(&pair[0])) * way > 0.0);
                    }
                }
                let slabs: Vec<&Prop> = st.props.iter().filter(|p| p.come == Come::Rise && p.from.y < 0.0).collect();
                assert_eq!(slabs.len(), phrases.len());
                for slab in slabs {
                    let top = slab.middle().y + slab.place.y_axis.y * 0.5;
                    assert!(slab.from.x == 0.0 && st.words().all(|w| w.sung > slab.on + 0.3 || w.middle().y > top), "{staging:?} comes down over a word");
                }
            }
        });
        assert!(n > 100, "{n}");
    }

    /// On the drum the phrase that is sung is in the middle and all of it is seen, and the one
    /// before is round the bend by then.
    #[test]
    fn a_drum_shows_one_phrase_at_a_time() {
        each(|s| {
            let order = s.order();
            let st = s.build(Staging::Ring);
            let phrases = s.on_the_drum(&order);
            for (k, phrase) in phrases.iter().enumerate() {
                let t = s.when(phrase) + 0.36;
                let eye = st.pose(t, s.aspect).camera().eye;
                let ahead = Vec2::new(eye.x, eye.z);
                for p in st.words().filter(|p| t < p.off) {
                    let round = Vec2::new(p.middle().x, p.middle().z).angle_to(ahead).abs();
                    let half = p.word.width() * p.size * 0.5 * p.bend;
                    if phrase.contains(&p.of) {
                        assert!(round + half < 40.0 * DEG, "{} is {round} round", s.shot.words[p.of].text);
                    } else if k > 0 && phrases[k - 1].contains(&p.of) {
                        let seen = (1.0 / p.bend / ahead.length()).acos();
                        assert!(round - half > seen, "{} is still in sight", s.shot.words[p.of].text);
                    }
                }
            }
        });
    }

    /// The word a hard line turns on is seen from the front and whole, from whichever camera, and
    /// where somebody stands behind the line nothing of it reaches back to them.
    #[test]
    fn a_word_that_hits_is_seen_from_the_front() {
        let share = Share { words: [-0.86, -0.86, 0.86, -0.16], own: [None, None], behind: true };
        each(|s| {
            for (covered, share) in [(false, None), (true, None), (true, Some(share))] {
                (s.covered, s.share) = (covered, share);
                for staging in [Staging::Heavy, Staging::Echo] {
                    let st = s.build(staging);
                    let Some(p) = st.words().find(|p| p.strong) else { continue };
                    if share.is_some() {
                        assert!(st.words().all(|p| p.deep + p.trail.0 as f32 * -p.trail.1.z < 0.8));
                    }
                    if staging != Staging::Heavy {
                        continue;
                    }
                    for k in 0..8 {
                        let t = p.sung + 0.2 + (st.end - p.sung - 0.3).max(0.0) * k as f32 / 8.0;
                        let camera = st.pose(t, s.aspect).camera();
                        let off = p.place.transform_vector3(Vec3::Z).normalize().dot(-camera.axes()[2]).acos() / DEG;
                        assert!(off < 37.0, "{} from {off} degrees off", s.shot.words[p.of].text);
                        let [l, b, r, t] = p.seen(&camera, s.aspect).unwrap();
                        assert!(l > -1.02 && b > -1.02 && r < 1.02 && t < 1.02, "{} is cut: {l} {b} {r} {t}", s.shot.words[p.of].text);
                    }
                }
            }
            (s.covered, s.share) = (false, None);
        });
    }
}
