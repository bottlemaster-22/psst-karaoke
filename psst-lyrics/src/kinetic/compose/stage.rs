//! Pages as lyric videos set them: a flat stage, big type that builds as it is sung, a hard
//! cut to the next line, and a camera that breathes and kicks on the beat.
//!
//! A page is laid out once for a screen size: every word gets the place, size and colour it
//! lands on. A frame then only works out what has come on and how far it has moved, so a frame
//! costs the CPU little, and the GPU draws flat colour and letters: no full-screen patterns,
//! nothing shaded twice that need not be.

use super::*;
use crate::kinetic::art::{inks, Inks};
use crate::kinetic::lexicon::{self, Life};

/// What a word or label is coloured with, worked out against the page's stage each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tint {
    Ink,
    Pop,
    Pop2,
    Ground,
    /// For copies and shapes: stands out from the stage, need not be read.
    Deco,
    /// A colour of its own, sRGB: a colour a word names.
    Rgb([f32; 3]),
}

/// How a word comes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Entrance {
    /// Grows in with a little overshoot.
    Pop,
    /// Lands from much bigger, hard.
    Slam,
    /// Slides up into place.
    Rise,
    /// Streaks in from the side, blurred, and sharpens.
    Smear,
    /// Fades up.
    Fade,
    /// Just there.
    Snap,
    /// Pops on from nothing with a twist and an overshoot, like a sticker slapped down.
    Sticker,
    /// Lands like a blow: from bigger, fast, the page shaking with it.
    Impact,
    /// Falls into place from above and bounces once.
    Drop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Style {
    Plain,
    /// Copies stacked behind it, outlined, `step` pixels apart.
    Extrude { copies: u8, step: [f32; 2] },
    /// On a label of `Tint`, `pad` pixels round the letters.
    Chip(Tint, f32),
    /// In a message bubble of `Tint`.
    Bubble(Tint, f32),
    /// Torn into colour copies either side as it lands, which close in and throb on the beat.
    Split,
}

/// A word, or a piece of one, where it lands.
#[derive(Clone)]
pub(super) struct Item {
    shape: Arc<Shape>,
    /// The point of the shape put on `pos`, in its own units.
    anchor: [f32; 2],
    pos: [f32; 2],
    /// Pixels per unit of the shape.
    s: f32,
    rot: f32,
    tint: Tint,
    alpha: f32,
    from: f32,
    until: f32,
    enter: Entrance,
    /// The word of the shot it shows, for words held long and effects.
    word: Option<usize>,
    style: Style,
    face: Face,
    /// How far right a held word may grow, in pixels.
    room: f32,
    /// A copy of the box behind, for bubbles and labels that hold several words: x0, y0, x1, y1.
    plate: Option<[f32; 4]>,
}

/// What a page draws besides its words.
#[derive(Clone)]
pub(super) enum Deco {
    /// A word repeated in rows across the stage, each row sliding its own way.
    Wall {
        shape: Arc<Shape>,
        s: f32,
        pitch: f32,
        rows: Vec<(f32, f32, f32)>,
        tint: Tint,
        alpha: f32,
        outline: f32,
    },
    /// Text round a circle, turning.
    Ring {
        shape: Arc<Shape>,
        center: [f32; 2],
        radius: f32,
        s: f32,
        spin: f32,
        phase: f32,
        tint: Tint,
        alpha: f32,
    },
    /// The cover, framed.
    Photo {
        center: [f32; 2],
        side: f32,
        rot: f32,
        from: f32,
        mono: bool,
    },
    /// Empty tiles waiting for the letters of a word spelled out.
    Slots {
        boxes: Vec<[f32; 4]>,
        from: f32,
        until: f32,
    },
    /// A picture of the artist: a print sliding in beside the words, or the whole stage
    /// behind them, toned so the words read.
    Picture {
        layer: u8,
        aspect: f32,
        center: [f32; 2],
        size: [f32; 2],
        rot: f32,
        /// Which way it slides in from: -1 left, 1 right.
        slide: f32,
        /// The whole stage rather than a print.
        full: bool,
        /// In two tones rather than its own colours.
        duo: bool,
    },
}

/// A page laid out for a screen.
pub(super) struct Laid {
    key: (usize, u32, u32, u64),
    items: Vec<Item>,
    decos: Vec<Deco>,
}

/// How soon the picture next changes, for the frame pacing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// Song time until which things move fast: every frame counts.
    pub fast_until: f32,
    /// Song time when something next starts moving fast.
    pub next: f32,
    /// Frames a second that show what drifts slowly in between; none when nothing does.
    pub drift: f32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            fast_until: f32::MAX,
            next: 0.0,
            drift: 30.0,
        }
    }
}

/// How long a word takes to come on.
const ENTER: f32 = 0.2;
/// How long a sticker takes to land.
const STICK: f32 = 0.28;
/// How long a cut's flash lasts.
const FLASH: f32 = 0.16;
/// One more letter of a held note every this many seconds.
const STRETCH_STEP: f32 = 0.085;
const STRETCH_MAX: usize = 7;

fn film_key(film: &Film) -> u64 {
    let mut h = film.shots.len() as u64;
    h = h.wrapping_mul(31).wrapping_add(film.duration.to_bits() as u64);
    h = h.wrapping_mul(31).wrapping_add(crate::kinetic::director::hash(&film.track_id));
    h
}

/// The letters of `text` with its last vowel held `extra` more times: home → homeee.
fn stretched(text: &str, extra: usize) -> String {
    if extra == 0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let vowel = |c: char| "aeiouyAEIOUY".contains(c);
    let at = chars.iter().rposition(|&c| vowel(c)).or_else(|| {
        chars.iter().rposition(|c| c.is_alphabetic())
    });
    let Some(at) = at else {
        return text.to_string();
    };
    let mut out: String = chars[..=at].iter().collect();
    for _ in 0..extra {
        out.push(chars[at]);
    }
    out.extend(chars[at + 1..].iter());
    out
}

/// A word that belongs small beside the words that matter.
fn small_word(w: &Word) -> bool {
    !w.emphasis
        && w.spelled == 0
        && crate::kinetic::lexicon::is_stopword(&w.text)
        && w.text.chars().filter(|c| c.is_alphanumeric()).count() <= 5
}

/// A row of a poster: small words leading in, the big ones, small ones trailing.
#[derive(Clone, Debug, Default)]
struct Row {
    lead: Vec<usize>,
    big: Vec<usize>,
    tail: Vec<usize>,
}

/// Breaks the words of a line into poster rows, at most `max_rows`.
fn rows_for(words: &[Word], order: &[usize], max_rows: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    let mut k = 0;
    while k < order.len() {
        let i = order[k];
        let w = &words[i];
        // Letters of a word spelled out stand in one row.
        if w.spelled > 0 {
            let mut row = Row {
                lead: std::mem::take(&mut pending),
                ..Row::default()
            };
            while k < order.len() && words[order[k]].spelled == w.spelled {
                row.big.push(order[k]);
                k += 1;
            }
            rows.push(row);
            continue;
        }
        if small_word(w) && pending.len() < 3 {
            pending.push(i);
        } else {
            rows.push(Row {
                lead: std::mem::take(&mut pending),
                big: vec![i],
                tail: Vec::new(),
            });
        }
        k += 1;
    }
    if !pending.is_empty() {
        match rows.last_mut() {
            Some(last) if pending.len() <= 2 => last.tail = pending,
            _ => rows.push(Row {
                big: pending,
                ..Row::default()
            }),
        }
    }
    // Too many rows: run the shortest neighbours together.
    let weight = |r: &Row| -> usize {
        r.lead
            .iter()
            .chain(&r.big)
            .chain(&r.tail)
            .map(|&i| words[i].text.chars().count() + 1)
            .sum()
    };
    while rows.len() > max_rows.max(1) {
        let mut best = 0;
        let mut best_w = usize::MAX;
        for j in 0..rows.len() - 1 {
            let w = weight(&rows[j]) + weight(&rows[j + 1]);
            if w < best_w {
                best_w = w;
                best = j;
            }
        }
        let b = rows.remove(best + 1);
        let a = &mut rows[best];
        let mut big = std::mem::take(&mut a.big);
        big.append(&mut a.tail);
        big.extend(b.lead);
        big.extend(b.big);
        a.big = big;
        a.tail = b.tail;
    }
    rows
}

impl Composer {
    /// Builds the frame at song time `t`: the v7 pages.
    pub(super) fn compose_v7(
        &mut self,
        film: &Film,
        text: &mut TextEngine,
        t: f32,
        size: [f32; 2],
        options: &Options,
    ) -> [f32; 3] {
        let (w, h) = (size[0].max(1.0), size[1].max(1.0));
        if film.shots.is_empty() {
            self.pace = Pace {
                fast_until: 0.0,
                next: f32::MAX,
                drift: 0.0,
            };
            return film.scheme.bg;
        }
        let index = current_shot(&film.shots, t);
        let live = self.live.clone().filter(|_| film.music.source != Source::Audio);
        let music: &Music = live.as_deref().unwrap_or(&film.music);
        let heard = music.source == Source::Audio;
        let retimed = match &live {
            Some(live) if heard => Some(self.retime(film, index, live)),
            _ => None,
        };
        let shot = retimed.as_ref().map_or(&film.shots[index], |(_, s)| s).clone();
        self.retimed = retimed;
        let plan = shot.page;
        let key = (index, w as u32, h as u32, film_key(film) ^ shot.start.to_bits() as u64);
        if self.laid.as_ref().is_none_or(|l| l.key != key) {
            if let Some(laid) = self.lay_out(film, &shot, text, w, h) {
                self.laid = Some(Laid { key, ..laid });
            } else {
                self.laid = None;
            }
        }
        let mt = if heard { t + self.music_shift } else { t };
        let local = (t - shot.start).max(0.0);
        let len = (shot.end - shot.start).max(0.1);
        let motion = if options.reduce_motion {
            0.0
        } else {
            options.intensity.clamp(0.25, 1.5)
        };

        // The stage: the page's own colour, or the strobe's for the word being sung, from the
        // scheme of the part of the song it is in.
        let scheme = film.scheme_at(shot.start + 0.01);
        let mut ground = plan.ground;
        if plan.strobe {
            let sung = shot.words.iter().filter(|w| w.at <= t).count();
            let cycle: Vec<Swatch> = std::iter::once(plan.ground)
                .chain(
                    Swatch::ALL
                        .iter()
                        .copied()
                        .filter(|&s| s != plan.ground && readable_ground(scheme, s)),
                )
                .collect();
            ground = cycle[sung.saturating_sub(1) % cycle.len()];
        }
        let mut inks = inks(scheme, ground);
        let heavy = plan.page == Page::Heavy;
        if heavy {
            inks = heavy_inks(scheme, &inks);
        }
        // When the heavy word of a heavy line lands.
        let impact = if heavy {
            self.laid
                .as_ref()
                .and_then(|l| l.items.iter().find(|i| i.enter == Entrance::Impact))
                .map(|i| i.from)
        } else {
            None
        };

        // The light: a haze of the accent behind the words where the camera looks, swelling a
        // little on each bar's first beat. It hides the flatness of a plain stage. A dark song
        // gets a cold, dim light rather than a glow of its accent.
        let dark = luma(inks.ground) < 0.4;
        {
            let big = w.max(h);
            let seed = (shot.seed % 1000) as f32;
            let drift = if motion > 0.0 {
                [(t * 0.11 + seed).sin() * w * 0.07, (t * 0.083 + seed * 0.7).cos() * h * 0.06]
            } else {
                [0.0, 0.0]
            };
            let swell = if heard { music.bar_pulse(mt) * 0.35 * motion } else { 0.0 };
            let (tint, a) = if heavy {
                // Barely lit until the heavy word lands, then a pool of its colour.
                let lit = impact.map_or(0.0, |at| clamp01((t - at) / 0.5));
                (mix(inks.ground, inks.pop, 0.22), 0.25 + 0.35 * lit)
            } else if dark && film.mood.dark() {
                (mix(inks.ground, inks.ink, 0.1), 0.4)
            } else if dark {
                (mix(inks.ground, inks.pop, 0.35), 0.45)
            } else {
                (mix(inks.ground, [1.0; 3], 0.75), 0.55)
            };
            // Drawn with the ground itself, in one opaque quad over the whole stage.
            let mut q = Instance::new(Paint::Stage, [w * 0.5, h * 0.5], [w, h]);
            q.color = with_alpha(inks.ground, 1.0);
            q.color2 = with_alpha(tint, (a * (1.0 + swell)).min(1.0));
            q.fx = [w * 0.5 + drift[0], h * 0.47 + drift[1], big * 0.725, big * 0.525];
            q.params = [1.6, 0.0, 0.0, 0.0];
            self.blend(Blend::Opaque);
            self.instances.push(q);
            self.blend(Blend::Normal);
        }
        let content = self.instances.len();
        let mut pace = Pace {
            fast_until: 0.0,
            next: shot.end,
            // A slow push reads smooth at a few frames a second; words sliding across the
            // stage, turning rings and rays need more.
            drift: match (motion > 0.0, plan.page) {
                (false, _) => if options.grain { 12.0 } else { 0.0 },
                (_, Page::Wall | Page::Ring | Page::Break) => 30.0,
                _ if plan.cam == Cam::Reveal => 30.0,
                _ => 20.0,
            },
        };
        if plan.page == Page::Break {
            self.break_page(film, &shot, music, mt, t, local, text, w, h, &inks, motion, &mut pace);
        }
        if let Some(laid) = self.laid.take() {
            self.draw_decos(film, &laid.decos, t, local, &inks, motion);
            self.draw_items(film, &shot, &laid.items, text, t, music, mt, &inks, motion, &mut pace);
            self.laid = Some(laid);
        }

        // The camera: framed on what has been sung so far, with a slow push over the page, a
        // kick on the beat and a jolt on a hit.
        // Or the whole page held wide, in close on the first word pulling back as the page
        // fills, or a steady slide across it.
        let framed = match plan.cam {
            Cam::Follow => self.laid.as_ref().and_then(|l| follow(&l.items, &shot, t, w, h)),
            Cam::Reveal => self.laid.as_ref().and_then(|l| reveal(&l.items, &shot, t, w, h)),
            Cam::Wide | Cam::Drift => None,
        };
        let mut cam = STILL;
        if motion > 0.0 {
            let p = ease_in_out_sine(clamp01(local / len.max(0.5)));
            let side = if rand(shot.seed, 7) > 0.5 { 1.0 } else { -1.0 };
            let calm = match plan.page {
                Page::Quiet | Page::Bubbles | Page::Outro => 0.5,
                Page::Column => 0.7,
                Page::Heavy => 0.6,
                _ => 1.0,
            };
            let k = motion * calm;
            // A heavy line pushes in slowly and steadily the whole time it is up.
            let push = match plan.page {
                Page::Heavy => 0.09 * clamp01(local / len.max(0.5)) * motion,
                _ if plan.cam == Cam::Wide => 0.06 * p * k,
                _ => 0.04 * p * k,
            };
            cam.zoom = 1.0 + push;
            cam.rot = (p - 0.5) * 0.012 * side * k;
            if plan.cam == Cam::Drift {
                let along = clamp01(local / len.max(0.5)) - 0.5;
                let up = if rand(shot.seed, 8) > 0.5 { 1.0 } else { -1.0 };
                cam.zoom *= 1.12;
                cam.offset[0] -= along * w * 0.08 * side * motion;
                cam.offset[1] -= along * h * 0.035 * up * motion;
            }
            if let Some(at) = impact.filter(|&at| (0.0..0.45).contains(&(t - at))) {
                let a = w.min(h) * 0.014 * (1.0 - (t - at) / 0.45).powi(2) * motion;
                cam.offset[0] += (t * 91.0).sin() * a;
                cam.offset[1] += (t * 73.0).cos() * a;
                pace.fast_until = pace.fast_until.max(at + 0.45);
            }
            if heard {
                // Lyric videos hold still between cuts: the camera moves on the bar's first
                // beat and on the song's hits, not on every beat.
                let loud = 0.4 + music.energy_at(mt);
                let hit = music.hit(mt);
                let kick = music.bar_pulse(mt) * 0.028 + hit * 0.045;
                cam.zoom *= 1.0 + kick * k * loud;
                if hit > 0.4 {
                    let a = w.min(h) * 0.007 * hit * k;
                    cam.offset[0] += (t * 83.0).sin() * a;
                    cam.offset[1] += (t * 67.0).cos() * a;
                }
                // Each kick gets every frame while it moves, and none are spent in between.
                let shift = self.music_shift;
                if let Some((i, _)) = music.beat_at(mt) {
                    let d = music.downbeats.partition_point(|&d| d as usize <= i);
                    if let Some(&at) = d.checked_sub(1).and_then(|d| music.beats.get(music.downbeats[d] as usize)) {
                        if mt - at < 0.25 {
                            pace.fast_until = pace.fast_until.max(at + 0.25 - shift);
                        }
                    }
                    if let Some(&next) = music.downbeats.get(d).and_then(|&n| music.beats.get(n as usize)) {
                        pace.next = pace.next.min(next - shift);
                    }
                }
                let hi = music.hits.partition_point(|&x| x <= mt);
                if let Some(&at) = hi.checked_sub(1).and_then(|i| music.hits.get(i)) {
                    if mt - at < 0.45 {
                        pace.fast_until = pace.fast_until.max(at + 0.45 - shift);
                    }
                }
                if let Some(&next) = music.hits.get(hi) {
                    pace.next = pace.next.min(next - shift);
                }
            }
            // A cut lands with a punch in.
            if local < 0.3 && matches!(plan.page, Page::Stack | Page::Extrude | Page::Wall | Page::Chips) {
                cam.zoom *= 1.0 + 0.05 * (1.0 - ease_out_cubic(local / 0.3)) * k;
                pace.fast_until = pace.fast_until.max(shot.start + 0.3);
            }
        }
        if let Some((f, settle)) = framed {
            let push = cam.zoom;
            cam.zoom *= f.zoom;
            cam.offset[0] -= (f.focus[0] - w * 0.5) * f.zoom * push;
            cam.offset[1] -= (f.focus[1] - h * 0.5) * f.zoom * push;
            if settle > t {
                pace.fast_until = pace.fast_until.max(settle);
            }
        }
        // A transition: the last moments of a page leading into one that comes on with one, or
        // the first moments of that page.
        let next = film.shots.get(index + 1);
        let cover = if motion <= 0.0 {
            None
        } else if plan.trans != Trans::Cut && local < TRANS_IN {
            pace.fast_until = pace.fast_until.max(shot.start + TRANS_IN);
            Some((plan.trans, 0.5 + 0.5 * local / TRANS_IN, inks.pop, shot.seed))
        } else if let Some(n) = next.filter(|n| n.page.trans != Trans::Cut) {
            let left = n.start - t;
            pace.next = pace.next.min(n.start - TRANS_OUT);
            if (0.0..TRANS_OUT).contains(&left) {
                pace.fast_until = pace.fast_until.max(n.start);
                let theirs = inks_of(film, n);
                Some((n.page.trans, 0.5 - 0.5 * left / TRANS_OUT, theirs.pop, n.seed))
            } else {
                None
            }
        } else {
            None
        };
        if let Some((kind, q, _, seed)) = cover {
            let dir = if seed % 2 == 0 { 1.0 } else { -1.0 };
            match kind {
                Trans::Whip => {
                    let off = if q < 0.5 {
                        -(q * 2.0).powi(2)
                    } else {
                        1.0 - ease_out_expo((q - 0.5) * 2.0)
                    };
                    cam.offset[0] += off * w * 0.9 * dir;
                    cam.rot += off * 0.05 * dir;
                }
                Trans::Zoom => {
                    cam.zoom *= if q < 0.5 {
                        1.0 + 2.2 * (q * 2.0).powi(2)
                    } else {
                        0.5 + 0.5 * ease_out_cubic((q - 0.5) * 2.0)
                    };
                }
                _ => {}
            }
        }
        transform(&mut self.instances[content..], cam, [w * 0.5, h * 0.5]);
        if let Some((kind, q, color, seed)) = cover {
            self.cover(kind, q, color, seed, &inks, film, next, w, h);
        }
        // A heavy line is framed like a film: bars close in top and bottom.
        if heavy && motion > 0.0 {
            let e = ease_out_cubic(clamp01(local / 0.5));
            let bar = h * 0.1 * e;
            let black = with_alpha(mix(inks.ground, [0.0; 3], 0.75), 1.0);
            self.rect([0.0, 0.0, w, bar], black);
            self.rect([0.0, h - bar, w, bar], black);
            if e < 1.0 {
                pace.fast_until = pace.fast_until.max(shot.start + 0.5);
            }
        }
        // The heavy word hits with a flash of its colour.
        if let Some(at) = impact.filter(|&at| !options.no_flashes && (0.0..0.14).contains(&(t - at))) {
            let a = 0.32 * (1.0 - (t - at) / 0.14).powi(2);
            self.rect([0.0, 0.0, w, h], with_alpha(inks.pop, a));
            pace.fast_until = pace.fast_until.max(at + 0.14);
        }

        // A flash on the cut.
        if plan.flash && !options.no_flashes && local < FLASH {
            let a = 0.85 * (1.0 - local / FLASH).powi(2);
            self.rect([0.0, 0.0, w, h], with_alpha(inks.ink, a));
            pace.fast_until = pace.fast_until.max(shot.start + FLASH);
        }
        // Grain and a vignette over it all: the edges fall away into the stage's own dark.
        // Every quad takes them in as it is drawn, rather than a pass over the whole screen.
        self.grade = Grade {
            vignette: mix(inks.ground, [0.0; 3], if dark { 0.7 } else { 0.35 }),
            strength: if dark { 0.75 } else { 0.4 },
            start: 0.32,
            grain: if !options.grain {
                0.0
            } else if dark {
                0.085
            } else {
                0.06
            },
            cell: (w.min(h) / 540.0).max(1.0),
        };
        self.blend(Blend::Normal);
        if let Some(next) = film.shots.get(index + 1) {
            pace.next = pace.next.min(next.start);
        }
        self.pace = pace;
        inks.ground
    }

    /// Lays out `shot` for a `w` by `h` stage. `None` while its words can't be shaped yet.
    fn lay_out(&mut self, film: &Film, shot: &Shot, text: &mut TextEngine, w: f32, h: f32) -> Option<Laid> {
        let mut laid = Laid {
            key: (0, 0, 0, 0),
            items: Vec::new(),
            decos: Vec::new(),
        };
        let plan = shot.page;
        let typo = film.typo;
        let u = w.min(h);
        let portrait = h > w * 1.1;
        let sung: Vec<usize> = (0..shot.words.len()).filter(|&i| !shot.words[i].aside).collect();
        match plan.page {
            Page::Title | Page::Outro => {
                self.title_page(film, shot, text, w, h, &mut laid)?;
                return Some(laid);
            }
            Page::Break => return Some(laid),
            Page::Punch => self.punch(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Column => self.column(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Quiet => self.quiet(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Bubbles => self.messages(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Extrude => self.extrude(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Ring => {
                self.rings(film, shot, text, w, h, &mut laid)?;
                let key = (plan.key as usize).min(shot.words.len().saturating_sub(1));
                let shape = self.shape(text, typo.big, &shot.words.get(key)?.text)?;
                let m = self.metrics(text, typo.big);
                let s = (u * 0.34 / shape.width().max(1.0)).min(u * 0.13 / m.cap.max(1.0));
                laid.items.push(Item {
                    anchor: [shape.center()[0], shape.ink[3] - m.cap * 0.5],
                    pos: [w * 0.5, h * 0.5],
                    s,
                    rot: 0.0,
                    tint: Tint::Pop,
                    alpha: 1.0,
                    from: shot.words[key].at,
                    until: f32::MAX,
                    enter: Entrance::Slam,
                    word: Some(key),
                    style: Style::Plain,
                    face: typo.big,
                    room: 0.0,
                    plate: None,
                    shape,
                });
            }
            Page::Wall => {
                let key = (plan.key as usize).min(shot.words.len().saturating_sub(1));
                let shape = self.shape(text, typo.big, &shot.words.get(key)?.text)?;
                let m = self.metrics(text, typo.big);
                let rows = if portrait { 9 } else { 6 };
                let pitch = h / rows as f32;
                let s = pitch * 0.78 / m.cap.max(1.0);
                let speed = w * 0.035;
                let row_list = (0..=rows)
                    .map(|r| {
                        let y = (r as f32 + 0.5) * pitch;
                        let dir = if r % 2 == 0 { 1.0 } else { -1.0 };
                        (y, rand(shot.seed, 40 + r as u32) * shape.width() * s, dir * speed)
                    })
                    .collect();
                laid.decos.push(Deco::Wall {
                    shape,
                    s,
                    pitch,
                    rows: row_list,
                    tint: Tint::Deco,
                    alpha: 0.22,
                    outline: 0.0,
                });
                self.rows_plain(film, shot, &sung, text, w, h, 0.64, &mut laid)?;
            }
            Page::Chips => self.rows_page(film, shot, &sung, text, w, h, 0.8, true, &mut laid)?,
            Page::Stack => self.rows_plain(film, shot, &sung, text, w, h, 0.82, &mut laid)?,
            Page::Heavy => self.heavy(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Spell => self.spell_page(film, shot, &sung, text, w, h, &mut laid)?,
            Page::Portrait => self.portrait(film, shot, &sung, text, w, h, &mut laid)?,
        }
        // A heavy line stands alone: no voices behind it.
        if plan.page != Page::Heavy {
            self.asides(film, shot, text, w, h, &mut laid)?;
        }
        // A picture that could not be drawn because the atlas is being rebuilt is tried
        // again with the rest of the page next frame.
        if self.place_icon(shot, text, w, h, &mut laid).is_none() && self.locked {
            return None;
        }
        self.jersey(film, shot, text, w, h, &mut laid);
        // A page set at an angle turns as one about the middle of the stage.
        if plan.tilt != 0 {
            let a = plan.tilt as f32 * std::f32::consts::PI / 180.0;
            let c = [w * 0.5, h * 0.5];
            for item in &mut laid.items {
                item.pos = turn(item.pos, c, a);
                item.rot += a;
                if let Some(p) = item.plate {
                    let half = [(p[2] - p[0]) * 0.5, (p[3] - p[1]) * 0.5];
                    let m = turn([(p[0] + p[2]) * 0.5, (p[1] + p[3]) * 0.5], c, a);
                    item.plate = Some([m[0] - half[0], m[1] - half[1], m[0] + half[0], m[1] + half[1]]);
                }
            }
        }
        Some(laid)
    }

    /// The picture the line calls for, slapped on beside the word that calls for it where it
    /// covers nothing else on the page while the word shows; left out where there is no room.
    fn place_icon(&mut self, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) -> Option<()> {
        let icon = shot.icon?;
        let room = matches!(
            shot.page.page,
            Page::Stack
                | Page::Chips
                | Page::Column
                | Page::Punch
                | Page::Quiet
                | Page::Bubbles
                | Page::Extrude
                | Page::Wall
                | Page::Portrait
        );
        if !room {
            return Some(());
        }
        let k = shot.words.iter().position(|w| w.icon)?;
        let host = laid.items.iter().find(|i| i.word == Some(k))?.clone();
        let shape = self.icon(text, icon)?;
        let u = w.min(h);
        let b = landed_box(&host, shot);
        let (from, until) = (host.from + 0.04, host.until);
        let pad = u * 0.012;
        let showing: Vec<[f32; 4]> = laid
            .items
            .iter()
            .filter(|i| i.from < until && i.until > from && i.alpha > 0.0)
            .map(|i| {
                let mut o = landed_box(i, shot);
                // An extruded word's copies trail off behind it.
                if let Style::Extrude { copies, step } = i.style {
                    let run = [step[0] * copies as f32, step[1] * copies as f32];
                    o = [o[0] + run[0].min(0.0), o[1] + run[1].min(0.0), o[2] + run[0].max(0.0), o[3] + run[1].max(0.0)];
                }
                o
            })
            .collect();
        let mid = [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
        let big = ((b[3] - b[1]) * 0.95).clamp(u * 0.09, u * 0.24);
        // As big as the word where there is room for that, else smaller.
        let (at, s) = [big, big * 0.7].into_iter().find_map(|size| {
            let s = size / shape.width().max(shape.height()).max(1.0);
            let half = [shape.width() * s * 0.5, shape.height() * s * 0.5];
            let gap = size * 0.22;
            let free = |c: &[f32; 2]| {
                let r = [c[0] - half[0] - pad, c[1] - half[1] - pad, c[0] + half[0] + pad, c[1] + half[1] + pad];
                r[0] >= w * 0.03
                    && r[2] <= w * 0.97
                    && r[1] >= h * 0.04
                    && r[3] <= h * 0.96
                    && showing.iter().all(|o| r[2] <= o[0] || r[0] >= o[2] || r[3] <= o[1] || r[1] >= o[3])
            };
            // After the word first, as it reads; then before it, over its end, under it;
            // then further along its row.
            let right = b[2] + gap + half[0];
            let left = b[0] - gap - half[0];
            let mut spots = vec![
                [right, mid[1]],
                [left, mid[1]],
                [b[2] - half[0], b[1] - gap - half[1]],
                [b[2] - half[0], b[3] + gap + half[1]],
                [mid[0], b[1] - gap - half[1]],
                [mid[0], b[3] + gap + half[1]],
            ];
            for n in 1..4 {
                let along = n as f32 * size * 0.6;
                spots.push([right + along, mid[1]]);
                spots.push([left - along, mid[1]]);
            }
            spots.into_iter().find(free).map(|c| (c, s))
        })?;
        laid.items.push(Item {
            anchor: shape.center(),
            pos: at,
            s,
            rot: (rand(shot.seed, 77) - 0.5) * 0.24,
            tint: Tint::Pop,
            alpha: 1.0,
            from,
            until,
            enter: Entrance::Sticker,
            word: None,
            style: Style::Plain,
            face: Face::Emoji,
            room: 0.0,
            plate: None,
            shape,
        });
        Some(())
    }

    #[allow(clippy::too_many_arguments)]
    fn rows_plain(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        width: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        self.rows_page(film, shot, order, text, w, h, width, false, laid)
    }

    /// A poster: rows as wide as the block, small words tucked in beside the big ones, or on
    /// labels with `chips`.
    #[allow(clippy::too_many_arguments)]
    fn rows_page(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        width: f32,
        chips: bool,
        laid: &mut Laid,
    ) -> Option<()> {
        let typo = film.typo;
        let face = typo.big;
        let m = self.metrics(text, face);
        let u = w.min(h);
        let portrait = h > w * 1.1;
        let block_w = if portrait { w * 0.86 } else { (w * width).min(h * 1.5) };
        let max_cap = h * if portrait { 0.16 } else { 0.27 };
        let max_rows = if portrait { 6 } else { 4 };
        let rows = rows_for(&shot.words, order, max_rows);
        if rows.is_empty() {
            return Some(());
        }
        let words = &shot.words;
        // Small words beside a big one: this much of its height each, never so small they
        // read as specks.
        let small = 0.4;
        let min_small = u * 0.032;
        let calm = film.typo.glow || !face.caps();
        // Loud looks streak their words in; the rest rise into place.
        let energetic = matches!(film.look, Look::Street | Look::Poster | Look::Chrome) && shot.energy > 0.5;
        let face_of = |i: usize| -> Face {
            if words[i].emphasis && matches!(face, Face::DmSerif | Face::YoungSerif | Face::Playfair) {
                Face::DmSerifItalic
            } else {
                face
            }
        };
        let chip_face = typo.small;
        let chip_m = self.metrics(text, chip_face);
        let chip_cap = u * 0.026;
        struct Measured {
            lead: Vec<Arc<Shape>>,
            big: Vec<Arc<Shape>>,
            tail: Vec<Arc<Shape>>,
            lead_w: f32,
            tail_w: f32,
            big_w: f32,
            stacked: bool,
        }
        let mut measured = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut get = |ids: &[usize], f: Face| -> Option<Vec<Arc<Shape>>> {
                ids.iter().map(|&i| self.shape(text, f, &words[i].text)).collect()
            };
            let side_face = if chips { chip_face } else { face };
            let lead = get(&row.lead, side_face)?;
            let tail = get(&row.tail, side_face)?;
            let big: Vec<Arc<Shape>> = row.big.iter().map(|&i| self.shape(text, face_of(i), &words[i].text)).collect::<Option<_>>()?;
            let big_w = big.iter().map(|s| s.width()).sum::<f32>() + m.space * big.len().saturating_sub(1) as f32;
            // In the big word's own units.
            let (lead_w, tail_w, stacked) = if chips {
                (0.0, 0.0, false)
            } else {
                let stacked = lead.len() == 2 || (lead.len() == 1 && lead[0].width() < big_w * 0.25);
                let lw = if lead.is_empty() {
                    0.0
                } else if stacked {
                    lead.iter().map(|s| s.width()).fold(0.0, f32::max) * small + m.space * 0.6
                } else {
                    (lead.iter().map(|s| s.width()).sum::<f32>() + m.space * (lead.len() - 1) as f32) * small
                        + m.space * 0.6
                };
                let tw = if tail.is_empty() {
                    0.0
                } else {
                    (tail.iter().map(|s| s.width()).sum::<f32>() + m.space * (tail.len() - 1) as f32) * small
                        + m.space * 0.6
                };
                (lw, tw, stacked)
            };
            measured.push(Measured {
                lead,
                big,
                tail,
                lead_w,
                tail_w,
                big_w,
                stacked,
            });
        }
        // Each row as wide as the block, no taller than the cap allows.
        let mut scales: Vec<f32> = measured
            .iter()
            .map(|r| {
                let total = r.lead_w + r.big_w + r.tail_w;
                (block_w / total.max(1.0)).min(max_cap / m.cap.max(1.0))
            })
            .collect();
        let gap = |s: f32| m.cap * s * 0.16;
        let chip_room = if chips { chip_cap * 2.6 } else { 0.0 };
        let total_h = |scales: &[f32]| -> f32 {
            scales.iter().map(|&s| m.cap * s + gap(s)).sum::<f32>() - gap(*scales.last().unwrap_or(&0.0))
                + chip_room
        };
        let limit = h * if portrait { 0.72 } else { 0.8 };
        let height = total_h(&scales);
        if height > limit {
            let f = limit / height;
            for s in &mut scales {
                *s *= f;
            }
        }
        let height = total_h(&scales);
        let left = shot.page.left;
        let x_left = (w - block_w) * 0.5;
        let mut y = (h - height) * 0.5 + chip_room;
        let mut tints = [Tint::Ink, Tint::Pop, Tint::Ink, Tint::Pop2].iter().cycle();
        for (r, (row, mrow)) in rows.iter().zip(&measured).enumerate() {
            let s = scales[r];
            let cap = m.cap * s;
            let baseline = y + cap;
            let row_w = (mrow.lead_w + mrow.big_w + mrow.tail_w) * s;
            let mut x = if left { x_left } else { (w - row_w) * 0.5 };
            let row_tint = *tints.next().unwrap_or(&Tint::Ink);
            // Leading small words: stacked one over the other against the big word's top, or
            // in a line along its foot.
            if !chips && !row.lead.is_empty() {
                let ss = (s * small).max(min_small / m.cap.max(1.0)).min(s * 0.7);
                for (j, (&i, shape)) in row.lead.iter().zip(&mrow.lead).enumerate() {
                    let (px, py) = if mrow.stacked {
                        (x + (mrow.lead_w * s - m.space * 0.6 * s - shape.width() * ss), y + m.cap * ss * (j as f32 + 1.0) * 1.22)
                    } else {
                        let before: f32 = mrow.lead[..j].iter().map(|s| s.width() + m.space).sum();
                        (x + before * ss, y + m.cap * ss)
                    };
                    laid.items.push(self.item(shape.clone(), [shape.ink[0], m.baseline], [px, py], ss, Tint::Ink, &words[i], i, Entrance::Pop, face));
                }
                x += mrow.lead_w * s;
            }
            for (j, (&i, shape)) in row.big.iter().zip(&mrow.big).enumerate() {
                let word = &words[i];
                let tint = if word.emphasis { Tint::Pop } else { row_tint };
                let enter = if calm {
                    if word.emphasis { Entrance::Rise } else { Entrance::Fade }
                } else if (word.emphasis && shot.energy > 0.45) || word.spelled > 0 {
                    Entrance::Slam
                } else if energetic {
                    Entrance::Smear
                } else if (shot.seed >> 11).is_multiple_of(3) {
                    Entrance::Drop
                } else {
                    Entrance::Rise
                };
                let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, tint, word, i, enter, face_of(i));
                item.room = if left { x_left + block_w - x } else { w * 0.94 - x };
                if word.fx == Fx::Echo && j == 0 {
                    item.style = Style::Extrude {
                        copies: 3,
                        step: [cap * 0.05, cap * 0.05],
                    };
                }
                laid.items.push(item);
                x += (shape.width() + m.space) * s;
            }
            if !chips && !row.tail.is_empty() {
                let ss = (s * small).max(min_small / m.cap.max(1.0)).min(s * 0.7);
                x += m.space * 0.6 * s - m.space * s;
                for (&i, shape) in row.tail.iter().zip(&mrow.tail) {
                    laid.items.push(self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], ss, Tint::Ink, &words[i], i, Entrance::Pop, face));
                    x += (shape.width() + m.space) * ss;
                }
            }
            // Labels: the small words on a strip sitting on the row's top left corner, and
            // the trailing ones at its foot on the right.
            if chips {
                let cs = chip_cap / chip_m.cap.max(1.0);
                let pad = chip_cap * 0.55;
                let start = if left { x_left } else { (w - row_w) * 0.5 };
                if !mrow.lead.is_empty() {
                    let mut cx = start + pad;
                    let cy = y - pad * 1.2;
                    let first = row.lead[0];
                    let width: f32 = mrow.lead.iter().map(|s| (s.width() + chip_m.space) * cs).sum::<f32>() - chip_m.space * cs;
                    let plate = [start, cy - chip_cap - pad, start + width + pad * 2.0, cy + pad];
                    for (k, (&i, shape)) in row.lead.iter().zip(&mrow.lead).enumerate() {
                        let mut item = self.item(shape.clone(), [shape.ink[0], chip_m.baseline], [cx, cy], cs, Tint::Ground, &words[i], i, Entrance::Snap, chip_face);
                        if k == 0 {
                            item.plate = Some(plate);
                            item.style = Style::Chip(Tint::Ink, pad);
                            item.from = words[first].at;
                        }
                        laid.items.push(item);
                        cx += (shape.width() + chip_m.space) * cs;
                    }
                }
                if !mrow.tail.is_empty() {
                    let width: f32 = mrow.tail.iter().map(|s| (s.width() + chip_m.space) * cs).sum::<f32>() - chip_m.space * cs;
                    let end = start + row_w;
                    let mut cx = end - width - pad;
                    let cy = baseline + chip_cap + pad * 1.8;
                    let plate = [cx - pad, cy - chip_cap - pad, end, cy + pad];
                    for (k, (&i, shape)) in row.tail.iter().zip(&mrow.tail).enumerate() {
                        let mut item = self.item(shape.clone(), [shape.ink[0], chip_m.baseline], [cx, cy], cs, Tint::Ground, &words[i], i, Entrance::Snap, chip_face);
                        if k == 0 {
                            item.plate = Some(plate);
                            item.style = Style::Chip(Tint::Pop, pad);
                        }
                        laid.items.push(item);
                        cx += (shape.width() + chip_m.space) * cs;
                    }
                }
            }
            y += cap + gap(s);
        }
        Some(())
    }

    #[allow(clippy::too_many_arguments)]
    fn item(
        &self,
        shape: Arc<Shape>,
        anchor: [f32; 2],
        pos: [f32; 2],
        s: f32,
        tint: Tint,
        word: &Word,
        index: usize,
        enter: Entrance,
        face: Face,
    ) -> Item {
        Item {
            shape,
            anchor,
            pos,
            s,
            rot: 0.0,
            tint,
            alpha: 1.0,
            from: word.at,
            until: f32::MAX,
            enter,
            word: Some(index),
            style: Style::Plain,
            face,
            room: 0.0,
            plate: None,
        }
    }

    /// A word at a time, as big as the stage allows: each big word with the small words that
    /// lead into it set small above, and those trailing it below, until the next one lands.
    #[allow(clippy::too_many_arguments)]
    fn punch(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let words = &shot.words;
        let u = w.min(h);
        let rows = rows_for(words, order, usize::MAX);
        let starts: Vec<f32> = rows
            .iter()
            .map(|r| r.lead.iter().chain(&r.big).chain(&r.tail).map(|&i| words[i].at).fold(f32::MAX, f32::min))
            .collect();
        for (r, row) in rows.iter().enumerate() {
            let until = starts.get(r + 1).copied().unwrap_or(f32::MAX);
            let big: Vec<Arc<Shape>> = row.big.iter().map(|&i| self.shape(text, face, &words[i].text)).collect::<Option<_>>()?;
            let big_w = big.iter().map(|s| s.width()).sum::<f32>() + m.space * big.len().saturating_sub(1) as f32;
            let s = (w * 0.86 / big_w.max(1.0)).min(h * 0.4 / m.cap.max(1.0));
            let cap = m.cap * s;
            let baseline = h * 0.5 + cap * 0.5;
            let mut x = (w - big_w * s) * 0.5;
            for (&i, shape) in row.big.iter().zip(&big) {
                let word = &words[i];
                let enter = if word.emphasis || word.spelled > 0 {
                    Entrance::Slam
                } else if (shot.seed >> 13).is_multiple_of(2) {
                    Entrance::Drop
                } else {
                    Entrance::Snap
                };
                let tint = if word.emphasis { Tint::Pop } else { Tint::Ink };
                let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, tint, word, i, enter, face);
                item.until = until;
                item.room = w * 0.96 - x;
                laid.items.push(item);
                x += (shape.width() + m.space) * s;
            }
            let small_cap = (cap * 0.3).max(u * 0.06);
            let ss = small_cap / m.cap.max(1.0);
            for (ids, above) in [(&row.lead, true), (&row.tail, false)] {
                if ids.is_empty() {
                    continue;
                }
                let shapes: Vec<Arc<Shape>> = ids.iter().map(|&i| self.shape(text, face, &words[i].text)).collect::<Option<_>>()?;
                let total = shapes.iter().map(|sh| (sh.width() + m.space) * ss).sum::<f32>() - m.space * ss;
                let mut x = (w - total) * 0.5;
                let y = if above {
                    baseline - cap - small_cap * 0.7
                } else {
                    baseline + small_cap * 1.7
                };
                for (&i, sh) in ids.iter().zip(&shapes) {
                    let mut item = self.item(sh.clone(), [sh.ink[0], m.baseline], [x, y], ss, Tint::Ink, &words[i], i, Entrance::Pop, face);
                    item.until = until;
                    laid.items.push(item);
                    x += (sh.width() + m.space) * ss;
                }
            }
        }
        Some(())
    }

    /// A word under the other down the middle, small, each streaking in as it is sung.
    #[allow(clippy::too_many_arguments)]
    fn column(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let words = &shot.words;
        let u = w.min(h);
        // Two to a row when the line is long for the stage.
        let pairs = order.len() > if h > w * 1.1 { 9 } else { 5 };
        let groups: Vec<Vec<usize>> = if pairs {
            order.chunks(2).map(|c| c.to_vec()).collect()
        } else {
            order.iter().map(|&i| vec![i]).collect()
        };
        let wide = matches!(face, Face::Unbounded | Face::Syne | Face::RubikMono);
        let mut cap = u * if wide { 0.095 } else { 0.15 };
        let pitch_k = 1.42;
        let rows = groups.len() as f32;
        if rows * cap * pitch_k > h * 0.84 {
            cap = h * 0.84 / (rows * pitch_k);
        }
        let mut shapes = Vec::new();
        let mut widest: f32 = 1.0;
        for g in &groups {
            let row: Vec<Arc<Shape>> = g.iter().map(|&i| self.shape(text, face, &words[i].text)).collect::<Option<_>>()?;
            let width = row.iter().map(|s| s.width()).sum::<f32>() + m.space * (row.len() - 1) as f32;
            widest = widest.max(width);
            shapes.push((row, width));
        }
        let mut s = cap / m.cap.max(1.0);
        if widest * s > w * 0.9 {
            s = w * 0.9 / widest;
        }
        let cap = m.cap * s;
        let pitch = cap * pitch_k;
        let top = (h - pitch * (rows - 1.0) - cap) * 0.5;
        for (r, (g, (row, width))) in groups.iter().zip(&shapes).enumerate() {
            let mut x = (w - width * s) * 0.5;
            let baseline = top + r as f32 * pitch + cap;
            for (&i, shape) in g.iter().zip(row) {
                let word = &words[i];
                let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, if word.emphasis { Tint::Pop } else { Tint::Ink }, word, i, Entrance::Smear, face);
                item.room = w * 0.95 - x;
                laid.items.push(item);
                x += (shape.width() + m.space) * s;
            }
        }
        Some(())
    }

    /// A small line in the middle, its words fading up as they are sung.
    #[allow(clippy::too_many_arguments)]
    fn quiet(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let words = &shot.words;
        let u = w.min(h);
        // A word or two alone, a held note or a call, is set larger than a line.
        let short = if order.len() <= 2 { 1.6 } else { 1.0 };
        let cap = u * if face.caps() { 0.07 } else { 0.09 } * short;
        let s = cap / m.cap.max(1.0);
        // Short lines, so a long quiet line is a block the camera can come close to.
        let max_w = if h > w * 1.1 { w * 0.8 } else { w * 0.5 };
        let shapes: Vec<Arc<Shape>> = order.iter().map(|&i| self.shape(text, face, &words[i].text)).collect::<Option<_>>()?;
        // Greedy lines.
        let mut lines: Vec<(Vec<usize>, f32)> = Vec::new();
        let mut cur: Vec<usize> = Vec::new();
        let mut cur_w = 0.0f32;
        for (k, shape) in shapes.iter().enumerate() {
            let add = shape.width() * s + if cur.is_empty() { 0.0 } else { m.space * s };
            if !cur.is_empty() && cur_w + add > max_w {
                lines.push((std::mem::take(&mut cur), cur_w));
                cur_w = 0.0;
            }
            cur_w += shape.width() * s + if cur.is_empty() { 0.0 } else { m.space * s };
            cur.push(k);
        }
        if !cur.is_empty() {
            lines.push((cur, cur_w));
        }
        let pitch = cap * 1.75;
        let top = (h - pitch * (lines.len() as f32 - 1.0) - cap) * 0.5;
        for (l, (ks, lw)) in lines.iter().enumerate() {
            let mut x = (w - lw) * 0.5;
            let baseline = top + l as f32 * pitch + cap;
            for &k in ks {
                let i = order[k];
                let shape = &shapes[k];
                let word = &words[i];
                let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, if word.emphasis { Tint::Pop } else { Tint::Ink }, word, i, Entrance::Fade, face);
                item.room = w * 0.92 - x;
                laid.items.push(item);
                x += (shape.width() + m.space) * s;
            }
        }
        Some(())
    }

    /// The line's strongest word huge, outlined copies of it stacked behind, the rest small
    /// above and below.
    #[allow(clippy::too_many_arguments)]
    fn extrude(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let words = &shot.words;
        let key = (shot.page.key as usize).min(words.len().saturating_sub(1));
        let shape = self.shape(text, face, &words.get(key)?.text)?;
        let s = (w * 0.8 / shape.width().max(1.0)).min(h * 0.4 / m.cap.max(1.0));
        let cap = m.cap * s;
        let mut item = self.item(shape.clone(), [shape.center()[0], m.baseline - m.cap * 0.5], [w * 0.47, h * 0.5], s, Tint::Ink, &words[key], key, Entrance::Slam, face);
        item.style = Style::Extrude {
            copies: 5,
            step: [cap * 0.035, cap * 0.035],
        };
        item.room = w * 0.95;
        // The other words around it.
        let before: Vec<usize> = order.iter().copied().filter(|&i| i < key).collect();
        let after: Vec<usize> = order.iter().copied().filter(|&i| i > key).collect();
        let small_cap = (cap * 0.2).max(w.min(h) * 0.03);
        let ss = small_cap / m.cap.max(1.0);
        for (ids, above) in [(before, true), (after, false)] {
            if ids.is_empty() {
                continue;
            }
            let shapes: Vec<Arc<Shape>> = ids.iter().map(|&i| self.shape(text, face, &words[i].text)).collect::<Option<_>>()?;
            let total: f32 = shapes.iter().map(|s| (s.width() + m.space) * ss).sum::<f32>() - m.space * ss;
            let fit = if total > w * 0.8 { w * 0.8 / total } else { 1.0 };
            let mut x = (w - total * fit) * 0.5;
            let baseline = if above {
                h * 0.5 - cap * 0.5 - small_cap * 0.7
            } else {
                h * 0.5 + cap * 0.5 + small_cap * 1.7 + cap * 0.18
            };
            for (&i, sh) in ids.iter().zip(&shapes) {
                laid.items.push(self.item(sh.clone(), [sh.ink[0], m.baseline], [x, baseline], ss * fit, Tint::Pop2, &words[i], i, Entrance::Pop, face));
                x += (sh.width() + m.space) * ss * fit;
            }
        }
        laid.items.push(item);
        Some(())
    }

    /// Messages: each line of the shot in a bubble, left and right in turn.
    #[allow(clippy::too_many_arguments)]
    fn messages(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let face = film.typo.small;
        let m = self.metrics(text, face);
        let words = &shot.words;
        let u = w.min(h);
        let cap = u * 0.052;
        let s = cap / m.cap.max(1.0);
        let pad = cap * 0.9;
        let max_w = w * 0.5;
        // A bubble per line of the shot, split once more if a line runs long.
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for range in shot.lines() {
            let ids: Vec<usize> = order.iter().copied().filter(|i| range.contains(i)).collect();
            if ids.len() > 7 {
                let mid = ids.len() / 2;
                groups.push(ids[..mid].to_vec());
                groups.push(ids[mid..].to_vec());
            } else if !ids.is_empty() {
                groups.push(ids);
            }
        }
        /// A bubble's lines: each word's index and shape, and the line's width.
        type Lines = Vec<(Vec<(usize, Arc<Shape>)>, f32)>;
        struct Bubble {
            lines: Lines,
            width: f32,
        }
        let mut bubbles = Vec::new();
        for g in &groups {
            let mut lines: Lines = Vec::new();
            let mut cur: Vec<(usize, Arc<Shape>)> = Vec::new();
            let mut cur_w = 0.0f32;
            for &i in g {
                let shape = self.shape(text, face, &words[i].text)?;
                let add = shape.width() * s + if cur.is_empty() { 0.0 } else { m.space * s };
                if !cur.is_empty() && cur_w + add > max_w {
                    lines.push((std::mem::take(&mut cur), cur_w));
                    cur_w = 0.0;
                }
                cur_w += shape.width() * s + if cur.is_empty() { 0.0 } else { m.space * s };
                cur.push((i, shape));
            }
            if !cur.is_empty() {
                lines.push((cur, cur_w));
            }
            let width = lines.iter().map(|l| l.1).fold(0.0, f32::max);
            bubbles.push(Bubble { lines, width });
        }
        let line_h = cap * 1.9;
        let heights: Vec<f32> = bubbles
            .iter()
            .map(|b| line_h * (b.lines.len() as f32 - 1.0) + cap + pad * 2.0)
            .collect();
        let gap = cap * 1.1;
        let total: f32 = heights.iter().sum::<f32>() + gap * (bubbles.len().saturating_sub(1)) as f32;
        let mut y = (h - total) * 0.5;
        for (b, (bubble, bh)) in bubbles.iter().zip(&heights).enumerate() {
            let right = b % 2 == 1;
            let bw = bubble.width + pad * 2.0;
            let x0 = if right { w * 0.9 - bw } else { w * 0.1 };
            let plate = [x0, y, x0 + bw, y + bh];
            let tint_plate = if right { Tint::Pop } else { Tint::Ink };
            let tint_text = Tint::Ground;
            for (l, (line, _)) in bubble.lines.iter().enumerate() {
                let mut x = x0 + pad;
                let baseline = y + pad + cap + l as f32 * line_h;
                for (k, (i, shape)) in line.iter().enumerate() {
                    let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, tint_text, &words[*i], *i, Entrance::Fade, face);
                    if l == 0 && k == 0 {
                        item.plate = Some(plate);
                        item.style = Style::Bubble(tint_plate, cap * 0.9);
                        item.enter = Entrance::Pop;
                    }
                    laid.items.push(item);
                    x += (shape.width() + m.space) * s;
                }
            }
            y += bh + gap;
        }
        Some(())
    }

    /// The whole line round and round on two turning rings.
    fn rings(&mut self, film: &Film, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let u = w.min(h);
        let line: Vec<&str> = shot.words.iter().filter(|w| !w.aside).map(|w| w.text.as_str()).collect();
        let base = format!("{} \u{2022} ", line.join(" "));
        let unit = self.shape(text, face, &base)?;
        let unit_w = unit.width() + m.space;
        for (k, (radius, cap, tint)) in [(u * 0.42, u * 0.05, Tint::Ink), (u * 0.31, u * 0.04, Tint::Pop2)].into_iter().enumerate() {
            let s0 = cap / m.cap.max(1.0);
            let around = std::f32::consts::TAU * radius;
            let reps = (around / (unit_w * s0)).round().max(1.0) as usize;
            let s = around / (unit_w * reps as f32);
            let shape = self.shape(text, face, &base.repeat(reps))?;
            laid.decos.push(Deco::Ring {
                shape,
                center: [w * 0.5, h * 0.5],
                radius,
                s,
                spin: if k == 0 { 0.16 } else { -0.22 },
                phase: rand(shot.seed, 90 + k as u32) * TAU,
                tint,
                alpha: 1.0,
            });
        }
        Some(())
    }

    /// The song's name with the cover, before the first line and after the last.
    fn title_page(&mut self, film: &Film, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) -> Option<()> {
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let u = w.min(h);
        let portrait = h > w * 1.1;
        let outro = shot.page.page == Page::Outro;
        let side = u * if outro { 0.44 } else { 0.52 };
        let (photo_c, block) = if portrait {
            ([w * 0.5, h * 0.3], [w * 0.08, h * 0.56, w * 0.92, h * 0.88])
        } else {
            ([w * 0.27, h * 0.5], [w * 0.5, h * 0.16, w * 0.95, h * 0.8])
        };
        laid.decos.push(Deco::Photo {
            center: photo_c,
            side,
            rot: (rand(shot.seed, 3) - 0.5) * 0.08,
            from: shot.start,
            mono: false,
        });
        let title_words: Vec<String> = film.title.split_whitespace().map(str::to_string).collect();
        if title_words.is_empty() {
            return Some(());
        }
        let shapes: Vec<Arc<Shape>> = title_words.iter().map(|t| self.shape(text, face, t)).collect::<Option<_>>()?;
        // Rows of the title, each as wide as the block, as many as it takes.
        let bw = block[2] - block[0];
        let max_rows = 3;
        let per = title_words.len().div_ceil(max_rows).max(1);
        let rows: Vec<Vec<usize>> = (0..title_words.len()).collect::<Vec<_>>().chunks(per).map(|c| c.to_vec()).collect();
        let mut scales: Vec<f32> = rows
            .iter()
            .map(|r| {
                let width: f32 = r.iter().map(|&i| shapes[i].width()).sum::<f32>() + m.space * (r.len() - 1) as f32;
                (bw / width.max(1.0)).min(h * 0.26 / m.cap.max(1.0))
            })
            .collect();
        let bh = block[3] - block[1];
        let total: f32 = scales.iter().map(|s| m.cap * s * 1.18).sum();
        if total > bh {
            for s in &mut scales {
                *s *= bh / total;
            }
        }
        let total: f32 = scales.iter().map(|s| m.cap * s * 1.18).sum();
        let mut y = block[1] + (bh - total) * 0.5;
        let mut k = 0;
        for (r, row) in rows.iter().enumerate() {
            let s = scales[r];
            let cap = m.cap * s;
            let mut x = block[0];
            for &i in row {
                let shape = &shapes[i];
                let at = shot.start + if outro { 0.3 } else { 0.25 + k as f32 * 0.14 };
                laid.items.push(Item {
                    shape: shape.clone(),
                    anchor: [shape.ink[0], m.baseline],
                    pos: [x, y + cap],
                    s,
                    rot: 0.0,
                    tint: if r % 2 == 1 { Tint::Pop } else { Tint::Ink },
                    alpha: 1.0,
                    from: at,
                    until: f32::MAX,
                    enter: if outro { Entrance::Fade } else { Entrance::Slam },
                    word: None,
                    style: Style::Plain,
                    face,
                    room: 0.0,
                    plate: None,
                });
                x += (shape.width() + m.space) * s;
                k += 1;
            }
            y += cap * 1.18;
        }
        // The artist on a label under it.
        let small = film.typo.small;
        let sm = self.metrics(text, small);
        let cap = u * 0.042;
        let cs = cap / sm.cap.max(1.0);
        let pad = cap * 0.6;
        let artist = self.shape(text, small, &film.artist)?;
        let x = block[0] + pad;
        let base = y + cap + pad * 2.5;
        laid.items.push(Item {
            anchor: [artist.ink[0], sm.baseline],
            pos: [x, base],
            s: cs,
            rot: 0.0,
            tint: Tint::Ground,
            alpha: 1.0,
            from: shot.start + 0.25 + k as f32 * 0.14,
            until: f32::MAX,
            enter: Entrance::Pop,
            word: None,
            style: Style::Chip(Tint::Ink, pad),
            face: small,
            room: 0.0,
            plate: Some([block[0], base - cap - pad, x + artist.width() * cs + pad, base + pad]),
            shape: artist,
        });
        Some(())
    }

    /// Asides and ad-libs: small, tilted, in the flair face, stacked in a free corner.
    /// The line the song turns on. The stage goes dark and still; the words leading up to it
    /// come up small, one at a time; the heavy word lands huge, torn into its colours for a
    /// moment; what follows trails small beneath it.
    #[allow(clippy::too_many_arguments)]
    fn heavy(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let words = &shot.words;
        if order.is_empty() {
            return Some(());
        }
        let key = shot.page.key as usize;
        let key = if order.contains(&key) {
            key
        } else {
            *order.iter().max_by_key(|&&i| words[i].text.chars().count())?
        };
        let u = w.min(h);
        let portrait = h > w * 1.1;
        let face = film.typo.big;
        let m = self.metrics(text, face);
        let shape = self.shape(text, face, &words[key].text)?;
        let s = (w * 0.84 / shape.width().max(1.0)).min(h * if portrait { 0.2 } else { 0.3 } / m.cap.max(1.0));
        let cap = m.cap * s;
        let baseline = h * 0.56 + cap * 0.5;
        let x = (w - shape.width() * s) * 0.5;
        let mut item = self.item(shape.clone(), [shape.ink[0], m.baseline], [x, baseline], s, Tint::Pop, &words[key], key, Entrance::Impact, face);
        item.style = Style::Split;
        item.room = w * 0.96 - x;
        laid.items.push(item);
        // The words either side, small and spaced out, in the plain face.
        let small = film.typo.small;
        let sm = self.metrics(text, small);
        let small_cap = (u * 0.036).max(cap * 0.14);
        let ss = small_cap / sm.cap.max(1.0);
        let space = sm.space * 1.7;
        let lead: Vec<usize> = order.iter().copied().filter(|&i| i < key).collect();
        let tail: Vec<usize> = order.iter().copied().filter(|&i| i > key).collect();
        for (ids, above) in [(&lead, true), (&tail, false)] {
            if ids.is_empty() {
                continue;
            }
            let shapes: Vec<Arc<Shape>> = ids
                .iter()
                .map(|&i| self.shape(text, small, &words[i].text.to_uppercase()))
                .collect::<Option<_>>()?;
            // In lines no wider than most of the stage.
            let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
            let mut run = 0.0;
            for (j, sh) in shapes.iter().enumerate() {
                let width = (sh.width() + space) * ss;
                if run + width > w * 0.78 && lines.last().is_some_and(|l| !l.is_empty()) {
                    lines.push(Vec::new());
                    run = 0.0;
                }
                if let Some(line) = lines.last_mut() {
                    line.push(j);
                }
                run += width;
            }
            let n = lines.len() as f32;
            let pitch = small_cap * 1.9;
            for (r, line) in lines.iter().enumerate() {
                let total = line.iter().map(|&j| (shapes[j].width() + space) * ss).sum::<f32>() - space * ss;
                let y = if above {
                    baseline - cap - small_cap * 1.5 - (n - 1.0 - r as f32) * pitch
                } else {
                    baseline + small_cap * 2.7 + r as f32 * pitch
                };
                let mut x = (w - total) * 0.5;
                for &j in line {
                    let i = ids[j];
                    let sh = &shapes[j];
                    let tint = if above { Tint::Ink } else { Tint::Pop2 };
                    let mut it = self.item(sh.clone(), [sh.ink[0], sm.baseline], [x, y], ss, tint, &words[i], i, Entrance::Fade, small);
                    it.alpha = 0.92;
                    laid.items.push(it);
                    x += (sh.width() + space) * ss;
                }
            }
        }
        Some(())
    }

    /// A word spelled out: a tile for each letter, stamped down as it is sung, the rest of the
    /// line small above. A word that names a colour comes on tiles of that colour.
    #[allow(clippy::too_many_arguments)]
    fn spell_page(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let words = &shot.words;
        let mut groups: Vec<u8> = order.iter().map(|&i| words[i].spelled).filter(|&g| g > 0).collect();
        groups.dedup();
        if groups.is_empty() {
            return self.punch(film, shot, order, text, w, h, laid);
        }
        let u = w.min(h);
        let face = film.typo.big;
        let m = self.metrics(text, face);
        // Each spelled word in turn, held until the next one starts: a chant stamps it again.
        let starts: Vec<f32> = groups
            .iter()
            .map(|&g| {
                order
                    .iter()
                    .filter(|&&i| words[i].spelled == g)
                    .map(|&i| words[i].at)
                    .fold(f32::MAX, f32::min)
            })
            .collect();
        let y = h * 0.57;
        let mut top = y;
        for (k, &g) in groups.iter().enumerate() {
            let letters: Vec<usize> = order.iter().copied().filter(|&i| words[i].spelled == g).collect();
            let n = letters.len().max(1);
            let gap = u * 0.024;
            let cell = ((w * 0.84 - gap * (n - 1) as f32) / n as f32).min(h * 0.3);
            let total = cell * n as f32 + gap * (n - 1) as f32;
            top = top.min(y - cell * 0.5);
            let spelled: String = letters.iter().map(|&i| words[i].text.to_uppercase()).collect();
            let (tile, letter) = match crate::kinetic::lexicon::tint(&spelled) {
                Some(c) => (Tint::Rgb(c), Tint::Rgb(if luma(c) > 0.45 { [0.07; 3] } else { [0.97; 3] })),
                None => (Tint::Pop, Tint::Ground),
            };
            let from = if k == 0 { shot.start } else { starts[k] };
            let until = starts.get(k + 1).copied().unwrap_or(f32::MAX);
            let boxes: Vec<[f32; 4]> = (0..n)
                .map(|j| {
                    let cx = w * 0.5 - total * 0.5 + cell * 0.5 + (cell + gap) * j as f32;
                    [cx - cell * 0.5, y - cell * 0.5, cx + cell * 0.5, y + cell * 0.5]
                })
                .collect();
            laid.decos.push(Deco::Slots {
                boxes: boxes.clone(),
                from,
                until,
            });
            for (j, &i) in letters.iter().enumerate() {
                let word = &words[i];
                let shape = self.shape(text, face, &word.text.to_uppercase())?;
                let b = boxes[j];
                let c = [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
                let s = (cell * 0.58 / m.cap.max(1.0)).min(cell * 0.7 / shape.width().max(1.0));
                let mut it = self.item(shape.clone(), shape.center(), c, s, letter, word, i, Entrance::Slam, face);
                it.until = until;
                it.rot = (rand(shot.seed, 30 + j as u32) - 0.5) * 0.12;
                it.plate = Some(b);
                it.style = Style::Chip(tile, 0.0);
                laid.items.push(it);
            }
            // GREY carries a 59, like the number on a jersey.
            if matches!(spelled.as_str(), "GREY" | "GRAY") {
                if let Some(&last) = letters.last() {
                    let b = boxes[n - 1];
                    self.tag59(film, text, [b[2] - cell * 0.04, b[1] + cell * 0.04], cell * 0.26, words[last].at + 0.12, until, laid);
                }
            }
        }
        // The rest of the line, small, over the tiles.
        let caption: Vec<usize> = order.iter().copied().filter(|&i| words[i].spelled == 0).collect();
        if !caption.is_empty() {
            let small = film.typo.small;
            let sm = self.metrics(text, small);
            let shapes: Vec<Arc<Shape>> = caption
                .iter()
                .map(|&i| self.shape(text, small, &words[i].text.to_uppercase()))
                .collect::<Option<_>>()?;
            let mut ss = u * 0.042 / sm.cap.max(1.0);
            let total = shapes.iter().map(|sh| (sh.width() + sm.space) * ss).sum::<f32>() - sm.space * ss;
            if total > w * 0.88 {
                ss *= w * 0.88 / total;
            }
            let total = shapes.iter().map(|sh| (sh.width() + sm.space) * ss).sum::<f32>() - sm.space * ss;
            let mut x = (w - total) * 0.5;
            let baseline = top - u * 0.06;
            for (&i, sh) in caption.iter().zip(&shapes) {
                laid.items.push(self.item(sh.clone(), [sh.ink[0], sm.baseline], [x, baseline], ss, Tint::Ink, &words[i], i, Entrance::Pop, small));
                x += (sh.width() + sm.space) * ss;
            }
        }
        Some(())
    }

    /// A 59 on a label of the accent, stuck on at `at` a little turned, `size` high.
    #[allow(clippy::too_many_arguments)]
    fn tag59(&mut self, film: &Film, text: &mut TextEngine, at: [f32; 2], size: f32, from: f32, until: f32, laid: &mut Laid) {
        let label = film.typo.small;
        let lm = self.metrics(text, label);
        let Some(tag) = self.shape(text, label, "59") else { return };
        let ts = size / lm.cap.max(1.0);
        let pad = size * 0.32;
        let half = [tag.width() * ts * 0.5 + pad, lm.cap * ts * 0.5 + pad];
        laid.items.push(Item {
            anchor: tag.center(),
            pos: at,
            s: ts,
            rot: 0.12,
            tint: Tint::Ground,
            alpha: 1.0,
            from,
            until,
            enter: Entrance::Sticker,
            word: None,
            style: Style::Chip(Tint::Pop, pad),
            face: label,
            room: 0.0,
            plate: Some([at[0] - half[0], at[1] - half[1], at[0] + half[0], at[1] + half[1]]),
            shape: tag,
        });
    }

    /// A $uicideboy$ line that says grey gets its 59 too, stuck on the word's corner.
    fn jersey(&mut self, film: &Film, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) {
        if shot.page.page == Page::Spell || !film.artist.to_lowercase().contains("uicideboy") {
            return;
        }
        let grey = |t: &str| {
            let core: String = t.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
            core == "grey" || core == "gray"
        };
        let Some(host) = laid
            .items
            .iter()
            .find(|i| i.word.is_some_and(|k| shot.words.get(k).is_some_and(|w| grey(&w.text))))
            .cloned()
        else {
            return;
        };
        let b = landed_box(&host, shot);
        let size = ((b[3] - b[1]) * 0.28).clamp(w.min(h) * 0.022, w.min(h) * 0.06);
        let at = [(b[2] - size * 0.2).min(w * 0.95), (b[1] - size * 0.1).max(h * 0.05)];
        self.tag59(film, text, at, size, host.from + 0.15, host.until, laid);
    }

    /// A picture of the artist with the line: a print beside the words, or the whole stage
    /// behind them in the scheme's tones.
    #[allow(clippy::too_many_arguments)]
    fn portrait(
        &mut self,
        film: &Film,
        shot: &Shot,
        order: &[usize],
        text: &mut TextEngine,
        w: f32,
        h: f32,
        laid: &mut Laid,
    ) -> Option<()> {
        let layer = if (shot.page.picture as usize) <= film.pictures.len() { shot.page.picture } else { 0 };
        let aspect = match layer {
            0 => 1.0,
            k => film.pictures.get(k as usize - 1).map_or(1.0, |p| p.aspect.clamp(0.3, 3.0)),
        };
        let tall = h > w * 1.1;
        let full = rand(shot.seed, 91) < 0.35;
        let start = laid.items.len();
        if full {
            laid.decos.push(Deco::Picture {
                layer,
                aspect,
                center: [w * 0.5, h * 0.5],
                size: [w, h],
                rot: 0.0,
                slide: 0.0,
                full: true,
                duo: true,
            });
            return self.rows_page(film, shot, order, text, w, h, 0.8, false, laid);
        }
        let side = if rand(shot.seed, 92) < 0.5 { -1.0 } else { 1.0 };
        let duo = film.mood.dark() || rand(shot.seed, 93) < 0.3;
        let (center, size, words) = if tall {
            let ph = h * 0.4;
            let pw = (ph * aspect.clamp(0.75, 1.25)).min(w * 0.8);
            ([w * 0.5, h * 0.06 + ph * 0.5], [pw, ph], [w * 0.07, h * 0.53, w * 0.93, h * 0.93])
        } else {
            let ph = h * 0.7;
            let pw = (ph * aspect.clamp(0.68, 1.0)).min(w * 0.42);
            let cx = if side < 0.0 { w * 0.07 + pw * 0.5 } else { w * 0.93 - pw * 0.5 };
            let words = if side < 0.0 {
                [cx + pw * 0.5 + w * 0.05, h * 0.14, w * 0.95, h * 0.86]
            } else {
                [w * 0.05, h * 0.14, cx - pw * 0.5 - w * 0.05, h * 0.86]
            };
            ([cx, h * 0.5], [pw, ph], words)
        };
        laid.decos.push(Deco::Picture {
            layer,
            aspect,
            center,
            size,
            rot: side * -0.035,
            slide: side,
            full: false,
            duo,
        });
        self.rows_page(film, shot, order, text, w, h, 0.82, false, laid)?;
        fit(&mut laid.items[start..], shot, words);
        Some(())
    }

    fn asides(&mut self, film: &Film, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) -> Option<()> {
        let mut phrases: Vec<Vec<&Word>> = Vec::new();
        let asides = shot.words.iter().filter(|w| w.aside).chain(shot.adlibs.iter());
        let mut all: Vec<&Word> = asides.collect();
        all.sort_by(|a, b| a.at.total_cmp(&b.at));
        for word in all {
            match phrases.last_mut() {
                Some(p) if p.last().is_some_and(|l| word.at - l.at < 0.7) && p.len() < 4 => p.push(word),
                _ => phrases.push(vec![word]),
            }
        }
        if phrases.is_empty() {
            return Some(());
        }
        // Set small in the page's plain face, in its second colour, just under the block of
        // sung words (or over it when there is no room), so they read as the voices behind.
        let face = film.typo.small;
        let m = self.metrics(text, face);
        let u = w.min(h);
        let cap = u * 0.03;
        let s = cap / m.cap.max(1.0);
        let mut block = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for item in laid.items.iter().filter(|i| i.word.is_some()) {
            let b = landed_box(item, shot);
            block = [block[0].min(b[0]), block[1].min(b[1]), block[2].max(b[2]), block[3].max(b[3])];
        }
        if block[0] > block[2] {
            block = [w * 0.3, h * 0.4, w * 0.7, h * 0.6];
        }
        let lines = phrases.len().min(3) as f32;
        let below = block[3] + cap * 1.9 + lines * cap * 1.7 < h * 0.93;
        for (k, phrase) in phrases.iter().take(3).enumerate() {
            let shapes: Vec<Arc<Shape>> = phrase
                .iter()
                .map(|w| self.shape(text, face, &w.text.to_uppercase()))
                .collect::<Option<_>>()?;
            let total: f32 = shapes.iter().map(|sh| (sh.width() + m.space) * s).sum::<f32>() - m.space * s;
            let baseline = if below {
                block[3] + cap * 2.2 + k as f32 * cap * 1.7
            } else {
                block[1] - cap * 1.2 - (lines - 1.0 - k as f32) * cap * 1.7
            };
            let mut x = ((block[0] + block[2]) * 0.5 - total * 0.5).clamp(w * 0.04, (w * 0.96 - total).max(w * 0.04));
            for (word, shape) in phrase.iter().zip(&shapes) {
                laid.items.push(Item {
                    anchor: [shape.ink[0], m.baseline],
                    pos: [x, baseline],
                    s,
                    rot: 0.0,
                    tint: Tint::Pop2,
                    alpha: 0.9,
                    from: word.at,
                    until: f32::MAX,
                    enter: Entrance::Fade,
                    word: None,
                    style: Style::Plain,
                    face,
                    room: 0.0,
                    plate: None,
                    shape: shape.clone(),
                });
                x += (shape.width() + m.space) * s;
            }
        }
        Some(())
    }

    /// No words: the song's title set big in outline, one word of it lit up at a time on the
    /// beat, the whole held in a slow push.
    #[allow(clippy::too_many_arguments)]
    fn break_page(
        &mut self,
        film: &Film,
        shot: &Shot,
        music: &Music,
        mt: f32,
        t: f32,
        local: f32,
        text: &mut TextEngine,
        w: f32,
        h: f32,
        inks: &Inks,
        motion: f32,
        pace: &mut Pace,
    ) {
        let name = tunnel_words(&film.title);
        let face = film.typo.big;
        let words: Vec<&str> = name.split_whitespace().collect();
        let Some(shapes) = words.iter().map(|w| self.shape(text, face, w)).collect::<Option<Vec<_>>>() else {
            return;
        };
        if shapes.is_empty() {
            return;
        }
        let m = self.metrics(text, face);
        // Lines of about ten letters, balanced.
        let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
        let mut letters = 0;
        for (i, word) in words.iter().enumerate() {
            let n = word.chars().count();
            if !lines.last().is_some_and(|l| l.is_empty()) && letters + n > 10 && lines.len() < 3 {
                lines.push(Vec::new());
                letters = 0;
            }
            if let Some(l) = lines.last_mut() {
                l.push(i);
            }
            letters += n + 1;
        }
        let line_w = |l: &[usize]| -> f32 {
            l.iter().map(|&i| shapes[i].width()).sum::<f32>() + m.space * l.len().saturating_sub(1) as f32
        };
        let widest = lines.iter().map(|l| line_w(l)).fold(1.0, f32::max);
        let gap = m.cap * 0.18;
        let tall = lines.len() as f32 * (m.cap + gap) - gap;
        let s = (w * 0.72 / widest).min(h * 0.6 / tall.max(1.0));
        // The lit word: the beat's, or one every so often without a beat.
        let count = words.len();
        // A long break takes turns, two bars at a time: the stack, then the beat's word
        // alone across the screen.
        let long = shot.end - shot.start > 8.0 && motion > 0.0;
        let (lit, alone, since) = match music.beat_at(mt) {
            Some((i, ago)) if music.source == Source::Audio && motion > 0.0 => {
                if let Some(&next) = music.beats.get(i + 1) {
                    pace.next = pace.next.min(next - (mt - t));
                }
                let bar = music.downbeats.partition_point(|&d| d as usize <= i);
                (i % count, long && (bar / 2) % 2 == 1, ago)
            }
            _ => {
                let step = (local / 0.9).floor();
                pace.next = pace.next.min(shot.start + (step + 1.0) * 0.9);
                (step as usize % count, long && ((local / 3.6) as usize) % 2 == 1, local - step * 0.9)
            }
        };
        let fade = clamp01(local / 0.5);
        if alone {
            // Only words that carry the title go up that big.
            let strong: Vec<usize> = (0..count).filter(|&i| !crate::kinetic::lexicon::is_stopword(words[i])).collect();
            let pick = if strong.is_empty() { lit } else { strong[beat_count(music, mt, local) % strong.len()] };
            let shape = &shapes[pick];
            let big = (w * 0.86 / shape.width().max(1.0)).min(h * 0.46 / m.cap.max(1.0));
            // Each word lands with a little punch.
            let punch = 1.0 + 0.12 * (1.0 - ease_out_cubic(clamp01(since / 0.18)));
            if since < 0.18 {
                pace.fast_until = pace.fast_until.max(t + 0.18 - since);
            }
            let at = [w * 0.5, h * 0.5];
            let anchor = [shape.center()[0], shape.ink[3] - m.cap * 0.5];
            let ink = Ink::new(inks.pop, fade).glow(inks.pop, 0.55 * fade, 0.6);
            self.put(shape, anchor, &Xf::new(at, big * punch, 0.0, 0.0), ink);
            return;
        }
        let mut y = (h - tall * s) * 0.5;
        for line in &lines {
            let mut x = (w - line_w(line) * s) * 0.5;
            for &i in line {
                let shape = &shapes[i];
                let at = [x, y + m.cap * s];
                let ink = if i == lit {
                    Ink::new(inks.pop, fade).glow(inks.pop, 0.5 * fade, 0.6)
                } else {
                    Ink::new(inks.ink, 0.85 * fade).outline((m.cap * s * 0.025).clamp(1.5, 6.0))
                };
                self.put(shape, [shape.ink[0], m.baseline], &Xf::new(at, s, 0.0, 0.0), ink);
                x += (shape.width() + m.space) * s;
            }
            y += (m.cap + gap) * s;
        }
        // Who it is, small underneath.
        if let Some(by) = self.shape(text, film.typo.small, &film.artist.to_uppercase()) {
            let bs = (w.min(h) * 0.024) / by.height().max(1.0);
            let at = [w * 0.5, y + w.min(h) * 0.05];
            self.put(&by, by.center(), &Xf::new(at, bs, 0.0, 0.0), Ink::new(inks.ink, 0.7 * fade));
        }
    }

    /// Draws the decorations of a page.
    /// What lies over a transition at `q`: 0 as the old page starts to go, 0.5 at the cut, 1
    /// when the new page is clear. `color` is the new page's accent; the camera's part of it
    /// is made before.
    #[allow(clippy::too_many_arguments)]
    fn cover(
        &mut self,
        kind: Trans,
        q: f32,
        color: [f32; 3],
        seed: u32,
        inks: &Inks,
        film: &Film,
        next: Option<&Shot>,
        w: f32,
        h: f32,
    ) {
        // 0 at either end, 1 at the cut.
        let peak = 1.0 - (q - 0.5).abs() * 2.0;
        match kind {
            Trans::Cut => {}
            Trans::Whip => {
                // Streaks across, strongest at the cut.
                let a = peak.powf(0.7) * 0.4;
                let streak = mix(inks.ink, color, 0.5);
                for i in 0..9u32 {
                    let y = rand(seed, 200 + i) * h;
                    let thick = h * (0.004 + 0.018 * rand(seed, 210 + i));
                    let long = w * (0.3 + 0.8 * rand(seed, 220 + i));
                    self.box_at([rand(seed, 230 + i) * w, y], [long, thick], 0.0, with_alpha(streak, a), thick * 0.5);
                }
            }
            Trans::Zoom => {
                // The old page rushes away into the new page's stage, which the new page then
                // comes out of.
                let ground = if q < 0.5 {
                    next.map_or(inks.ground, |n| inks_of(film, n).ground)
                } else {
                    inks.ground
                };
                self.rect([0.0, 0.0, w, h], with_alpha(ground, peak.powi(2)));
            }
            Trans::Wipe => {
                let x = -w + ease_in_out_cubic(q) * 3.0 * w;
                let tilt = if seed.is_multiple_of(2) { 0.14 } else { -0.14 };
                self.box_at([x - w * 0.82, h * 0.5], [w * 0.22, h * 1.6], tilt, with_alpha(inks.pop2, 1.0), 0.0);
                self.box_at([x, h * 0.5], [w * 1.35, h * 1.6], tilt, with_alpha(color, 1.0), 0.0);
            }
            Trans::Iris => {
                let open = if q < 0.5 {
                    let x = 1.0 - q * 2.0;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    ease_out_cubic((q - 0.5) * 2.0)
                };
                let reach = (w * w + h * h).sqrt() * 0.55;
                let mut iris = Instance::new(Paint::Iris, [w * 0.5, h * 0.5], [w, h]);
                iris.color = with_alpha(color, 1.0);
                iris.params = [reach * open, 1.0, 0.0, 0.0];
                self.instances.push(iris);
            }
            Trans::Blinds => {
                let n = 8;
                let band = h / n as f32;
                let shade = mix(color, [0.0; 3], 0.3);
                for b in 0..n {
                    let lag = b as f32 / n as f32 * 0.3;
                    let f = clamp01(peak * 1.3 - lag);
                    let top = if q < 0.5 { band * b as f32 } else { band * (b as f32 + 1.0) - band * f };
                    self.rect([0.0, top, w, band * f + 1.0], with_alpha(if b % 2 == 0 { color } else { shade }, 1.0));
                }
            }
        }
    }

    fn draw_decos(&mut self, film: &Film, decos: &[Deco], t: f32, local: f32, inks: &Inks, motion: f32) {
        for deco in decos {
            match deco {
                Deco::Wall {
                    shape,
                    s,
                    pitch,
                    rows,
                    tint,
                    alpha,
                    outline,
                } => {
                    let color = tint_rgb(*tint, inks);
                    let span = (shape.width() + shape.height() * 0.35) * s;
                    let w = self.stage[0];
                    let fade = clamp01(local / 0.25);
                    for &(y, offset, speed) in rows {
                        let shift = (offset + speed * local * motion).rem_euclid(span);
                        let mut x = -span + shift;
                        while x < w + span {
                            let mut ink = Ink::new(color, alpha * fade);
                            if *outline > 0.0 {
                                ink = ink.outline(*outline);
                            }
                            let xf = Xf::new([x, y + pitch * 0.3], *s, 0.0, 0.0);
                            self.put(shape, [shape.ink[0], shape.ink[3]], &xf, ink);
                            x += span;
                        }
                    }
                }
                Deco::Ring {
                    shape,
                    center,
                    radius,
                    s,
                    spin,
                    phase,
                    tint,
                    alpha,
                } => {
                    let color = tint_rgb(*tint, inks);
                    let fade = clamp01(local / 0.3);
                    let turn = phase + spin * local * motion;
                    let mid = shape.center()[1];
                    let ink = Ink::new(color, alpha * fade);
                    for g in &shape.glyphs {
                        let along = (g.center[0] - shape.ink[0]) * s;
                        let a = turn + along / radius;
                        let r = radius - (g.center[1] - mid) * s;
                        let pos = [center[0] + r * a.cos(), center[1] + r * a.sin()];
                        self.put_glyph(g, pos, [*s, *s], a + std::f32::consts::FRAC_PI_2, 0.0, ink);
                    }
                }
                Deco::Photo {
                    center,
                    side,
                    rot,
                    from,
                    mono,
                } => {
                    let age = t - from;
                    if age < 0.0 {
                        continue;
                    }
                    let k = ease_out_back(age / 0.35);
                    let size = side * (0.85 + 0.15 * k);
                    let a = clamp01(age / 0.12);
                    let frame = size * 0.035;
                    self.box_at(*center, [size + frame * 2.0, size + frame * 2.0], *rot, with_alpha(inks.ink, a), 0.0);
                    let mut q = Instance::new(Paint::Image, *center, [size, size]);
                    q.xform[0] = *rot;
                    q.uv = [0.0, 0.0, 1.0, 1.0];
                    let lod = (crate::cover::PHOTO_SIDE as f32 / size.max(1.0)).log2().max(0.0);
                    q.color = with_alpha([0.0; 3], 1.0);
                    q.color2 = with_alpha([1.0; 3], a);
                    q.params = [if *mono { 1.0 } else { 0.0 }, 0.0, 0.0, lod];
                    q.fx = [0.0, 0.0, 0.0, 0.0];
                    self.instances.push(q);
                }
                Deco::Slots { boxes, from, until } => {
                    if t < *from || t >= *until {
                        continue;
                    }
                    let a = clamp01((t - from) / 0.2) * 0.2;
                    for b in boxes {
                        let size = [b[2] - b[0], b[3] - b[1]];
                        let edge = (size[0] * 0.02).max(1.5);
                        self.frame_at([(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5], size, 0.0, with_alpha(inks.ink, a), edge, 0.0);
                    }
                }
                Deco::Picture {
                    layer,
                    aspect,
                    center,
                    size,
                    rot,
                    slide,
                    full,
                    duo,
                } => {
                    let m = motion.min(1.0);
                    let e = ease_out_cubic(clamp01(local / 0.5));
                    let a = clamp01(local / 0.2);
                    let at = [center[0] + slide * (1.0 - e) * size[0] * 0.5 * m, center[1]];
                    let rot = rot * (1.0 + (1.0 - e) * 2.0 * m);
                    // A slow push on the face inside the frame.
                    let zoom = 1.0 + 0.1 * clamp01(local / 10.0) * m + if *full { 0.06 } else { 0.0 };
                    let uv = super::draw::cover_uv(*aspect, size[0] / size[1].max(1.0), zoom, [0.0, -0.35]);
                    let texels = (uv[2] - uv[0]) * crate::cover::PHOTO_SIDE as f32;
                    let lod = (texels / size[0].max(1.0)).log2().max(0.0);
                    if !*full {
                        let border = size[0].min(size[1]) * 0.03;
                        let outer = [size[0] + border * 2.0, size[1] + border * 2.0];
                        self.box_at([at[0] + border * 1.2, at[1] + border * 1.6], outer, rot, with_alpha([0.0; 3], 0.35 * a), 0.0);
                        self.box_at(at, outer, rot, with_alpha(inks.ink, a), 0.0);
                    }
                    let (lo, hi, amount) = if *full {
                        // Toned down so the words read over it.
                        if luma(inks.ground) < 0.4 {
                            (mix(inks.ground, [0.0; 3], 0.5), mix(inks.ground, inks.pop, 0.32), 1.0)
                        } else {
                            (mix(inks.ground, inks.ink, 0.3), inks.ground, 1.0)
                        }
                    } else if *duo {
                        (mix(inks.ground, [0.0; 3], 0.6), mix(inks.ink, inks.pop, 0.25), 1.0)
                    } else {
                        ([0.0; 3], [1.0; 3], 0.0)
                    };
                    let mut q = Instance::new(Paint::Image, at, *size);
                    q.xform[0] = rot;
                    q.uv = uv;
                    q.color = with_alpha(lo, 1.0);
                    q.color2 = with_alpha(hi, a);
                    q.params = [amount, 0.0, 0.0, lod];
                    q.fx = [*layer as f32, 0.0, 0.0, 0.0];
                    self.instances.push(q);
                }
            }
        }
        let _ = (film, t);
    }

    /// Draws the words of a page as far as they have come.
    #[allow(clippy::too_many_arguments)]
    fn draw_items(
        &mut self,
        film: &Film,
        shot: &Shot,
        items: &[Item],
        text: &mut TextEngine,
        t: f32,
        music: &Music,
        mt: f32,
        inks: &Inks,
        motion: f32,
        pace: &mut Pace,
    ) {
        let dark = luma(inks.ground) < 0.4;
        // Which way words streak in on this page, and whether they rise or drop into place.
        let streak = [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0], [0.0, 1.0]][(shot.seed >> 4) as usize % 5];
        let drop = (shot.seed >> 9).is_multiple_of(3);
        let glow = film.typo.glow || dark;
        // On a dark stage the words that matter light the air round them.
        if dark {
            for item in items.iter().filter(|i| i.tint == Tint::Pop && i.plate.is_none() && i.word.is_some()) {
                let age = t - item.from;
                if age < 0.0 || t >= item.until {
                    continue;
                }
                let b = [item.shape.width() * item.s, item.shape.height() * item.s];
                let mid = item.shape.center();
                let c = [
                    item.pos[0] + (mid[0] - item.anchor[0]) * item.s,
                    item.pos[1] + (mid[1] - item.anchor[1]) * item.s,
                ];
                let mut q = Instance::new(Paint::Blob, c, [b[0] * 1.9 + b[1], b[1] * 3.2]);
                q.color = with_alpha(inks.pop, 0.2 * clamp01(age / 0.25) * item.alpha);
                q.params = [1.4, 0.0, 0.0, 0.0];
                self.instances.push(q);
            }
        }
        for item in items {
            let age = t - item.from;
            if age < -0.001 || t >= item.until {
                if item.from > t {
                    pace.next = pace.next.min(item.from);
                }
                if t < item.until && item.until < f32::MAX {
                    pace.next = pace.next.min(item.until);
                }
                continue;
            }
            if item.until < f32::MAX && item.until > t {
                pace.next = pace.next.min(item.until);
            }
            // A word's first frame already shows it a little, so a cut never blinks to an
            // empty stage.
            let age = age.max(0.0) + 0.025;
            let enter = if motion <= 0.0 { Entrance::Fade } else { item.enter };
            let k = clamp01(age / ENTER);
            if k < 1.0 {
                pace.fast_until = pace.fast_until.max(item.from + ENTER);
            }
            let (alpha, scale, dx, dy, blur) = match enter {
                Entrance::Pop => (clamp01(age / 0.06), 0.8 + 0.2 * ease_out_back(age / 0.18), 0.0, 0.0, 0.0),
                Entrance::Slam => {
                    let e = ease_out_expo(age / 0.16);
                    (clamp01(age / 0.04), 1.0 + 0.7 * (1.0 - e), 0.0, 0.0, 0.0)
                }
                Entrance::Rise => {
                    let e = ease_out_cubic(age / 0.2);
                    let lift = item.shape.height() * item.s * if drop { -0.35 } else { 0.35 };
                    (clamp01(age / 0.08), 1.0, 0.0, lift * (1.0 - e), 0.0)
                }
                Entrance::Smear => {
                    let e = ease_out_expo(age / 0.24);
                    let run = [self.stage[0] * 0.08, self.stage[1] * 0.1];
                    (
                        clamp01(age / 0.05),
                        1.0,
                        run[0] * streak[0] * (1.0 - e),
                        run[1] * streak[1] * (1.0 - e),
                        14.0 * (1.0 - e),
                    )
                }
                Entrance::Impact => {
                    if age < 0.3 {
                        pace.fast_until = pace.fast_until.max(item.from + 0.3);
                    }
                    let e = ease_out_expo(age / 0.22);
                    (clamp01(age / 0.03), 1.0 + 0.45 * (1.0 - e), 0.0, 0.0, 6.0 * (1.0 - e))
                }
                Entrance::Drop => {
                    if age < 0.34 {
                        pace.fast_until = pace.fast_until.max(item.from + 0.34);
                    }
                    let fall = item.shape.height() * item.s * 0.45;
                    (clamp01(age / 0.1), 1.0, 0.0, -fall * (1.0 - ease_out_bounce(age / 0.34)), 0.0)
                }
                Entrance::Fade => {
                    let e = ease_out_cubic(age / 0.35);
                    if e < 1.0 {
                        pace.fast_until = pace.fast_until.max(item.from + 0.35);
                    }
                    (e, 1.0, 0.0, 6.0 * (1.0 - e), 0.0)
                }
                Entrance::Snap => (1.0, 1.0, 0.0, 0.0, 0.0),
                Entrance::Sticker => {
                    if age < STICK {
                        pace.fast_until = pace.fast_until.max(item.from + STICK);
                    }
                    (clamp01(age / 0.05), ease_out_back(age / STICK).max(0.0), 0.0, 0.0, 0.0)
                }
            };
            // A sticker twists flat as it lands.
            let twist = if enter == Entrance::Sticker { 0.45 * (1.0 - ease_out_cubic(age / STICK)) } else { 0.0 };
            let alpha = alpha * item.alpha;
            if alpha <= 0.0 {
                continue;
            }
            // The plate behind a label or bubble.
            if let (Some(p), Style::Chip(tint, _) | Style::Bubble(tint, _)) = (item.plate, item.style) {
                let radius = match item.style {
                    Style::Bubble(_, r) => r,
                    _ => 0.0,
                };
                let c = [(p[0] + p[2]) * 0.5, (p[1] + p[3]) * 0.5];
                let size = [(p[2] - p[0]) * scale, (p[3] - p[1]) * scale];
                self.box_at([c[0] + dx, c[1] + dy], size, item.rot, with_alpha(tint_rgb(tint, inks), alpha), radius);
            }
            // A held note grows a letter at a time.
            let word = item.word.and_then(|i| shot.words.get(i));
            let mut shape = item.shape.clone();
            let s = item.s * scale;
            if let Some(word) = word.filter(|w| w.fx == Fx::Stretch && item.room > 0.0) {
                let held = (age.min(word.hold) / STRETCH_STEP) as usize;
                // A held note grows a letter at a time while there is room for it at its own
                // size; it never shrinks to fit more in.
                let (_, per) = held_room(item, word);
                let fits = ((item.room - item.shape.width() * item.s) / per).max(0.0) as usize;
                let extra = held.min(STRETCH_MAX).min(fits);
                if extra > 0 {
                    if let Some(longer) = self.shape(text, item.face, &stretched(&word.text, extra)) {
                        shape = longer;
                    }
                    // The next letter is a change of its own: a frame then, none in between.
                    if age < word.hold && held < STRETCH_MAX {
                        pace.next = pace.next.min(item.from + (held + 1) as f32 * STRETCH_STEP);
                    }
                }
            }
            let color = tint_rgb(item.tint, inks);
            let mut ink = Ink::new(color, alpha);
            if blur > 0.0 {
                ink = ink.blur(blur);
            }
            if glow && dark && matches!(item.tint, Tint::Ink | Tint::Pop | Tint::Pop2) && item.plate.is_none() {
                let strength = if item.tint == Tint::Pop { 0.5 } else { 0.3 };
                ink = ink.glow(color, strength * alpha, 0.6);
            }
            let anchor = item.anchor;
            // Scaling from the word's middle keeps a slam centred on the word.
            let mid = shape.center();
            let pivot = [item.pos[0] + (mid[0] - anchor[0]) * item.s, item.pos[1] + (mid[1] - anchor[1]) * item.s];
            let origin = [
                pivot[0] + (item.pos[0] - pivot[0]) * scale + dx,
                pivot[1] + (item.pos[1] - pivot[1]) * scale + dy,
            ];
            if let Style::Extrude { copies, step } = item.style {
                let shown = clamp01(age / 0.25);
                let n = ((copies as f32) * shown).ceil() as u8;
                for c in (1..=n).rev() {
                    let off = [step[0] * c as f32, step[1] * c as f32];
                    let xf = Xf::new([origin[0] + off[0], origin[1] + off[1]], s, item.rot, 0.0);
                    let copy = Ink::new(tint_rgb(Tint::Deco, inks), alpha).outline((step[0].abs() * 0.45).max(1.5));
                    self.put(&shape, anchor, &xf, copy);
                }
            }
            let mut shake = [0.0, 0.0];
            if let Some(word) = word.filter(|w| w.fx == Fx::Shake) {
                if age < word.hold + 0.3 && motion > 0.0 {
                    let a = item.shape.height() * item.s * 0.02 * motion;
                    shake = [(t * 71.0).sin() * a, (t * 57.0).cos() * a];
                    pace.fast_until = pace.fast_until.max(t + 0.05);
                }
            }
            // A tile knocks a ring out round itself as it lands.
            if let (Some(p), Style::Chip(tint, _), Entrance::Slam) = (item.plate, item.style, enter) {
                if age < 0.3 {
                    let k = age / 0.3;
                    let side = (p[2] - p[0]).max(p[3] - p[1]);
                    let c = [(p[0] + p[2]) * 0.5, (p[1] + p[3]) * 0.5];
                    let stroke = (side * 0.03 * (1.0 - k)).max(1.0);
                    self.ring(c, side * (0.6 + 0.4 * k), stroke, with_alpha(tint_rgb(tint, inks), (1.0 - k) * 0.8 * alpha));
                    pace.fast_until = pace.fast_until.max(item.from + 0.3);
                }
            }
            let mut rot = item.rot + twist;
            let mut origin = [origin[0] + shake[0], origin[1] + shake[1]];
            let mut s = s;
            let mut alpha_k = 1.0;
            // A picture is alive once it has landed: it moves the way the thing it shows does.
            if item.face == Face::Emoji && motion > 0.0 && age > STICK * 0.7 {
                if let Some(icon) = shot.icon {
                    let since = age - STICK * 0.7;
                    let size = item.shape.height() * item.s;
                    let (d, r, k, a) = alive(lexicon::life(icon), since, size, music.pulse(mt), motion);
                    origin = [origin[0] + d[0], origin[1] + d[1]];
                    rot += r;
                    s *= k;
                    alpha_k = a;
                    let mid = [
                        origin[0] + (shape.center()[0] - anchor[0]) * s,
                        origin[1] + (shape.center()[1] - anchor[1]) * s,
                    ];
                    self.shed(text, icon, mid, size, since, shot.seed, alpha, inks);
                    pace.drift = pace.drift.max(30.0);
                }
            }
            // A heavy word lands torn into two colours either side, which close in on it and
            // then only part a little on the beat.
            if item.style == Style::Split && motion > 0.0 {
                let cap = item.shape.height() * item.s;
                let land = (1.0 - clamp01(age / 0.7)).powi(2);
                let beat = music.pulse(mt) * 0.35;
                let d = cap * (0.08 * land + 0.025 * beat) * motion;
                if land > 0.0 {
                    pace.fast_until = pace.fast_until.max(item.from + 0.7);
                }
                if d > 0.5 {
                    let warm = mix([1.0, 0.16, 0.24], inks.pop, 0.25);
                    let cold = mix([0.16, 0.86, 1.0], inks.pop, 0.25);
                    let a = alpha * (0.5 * land + 0.3 * beat).min(0.7);
                    for (dx, color) in [(-d, warm), (d, cold)] {
                        let xf = Xf::new([origin[0] + dx, origin[1] - dx * 0.25], s, rot, 0.0);
                        self.put(&shape, anchor, &xf, Ink::new(color, a));
                    }
                }
            }
            let ink = if alpha_k < 1.0 { Ink::new(color, alpha * alpha_k) } else { ink };
            let xf = Xf::new(origin, s, rot, 0.0);
            self.put(&shape, anchor, &xf, ink);
        }
    }

    /// What a living picture throws off for a moment after it lands: bills, drops, sparks,
    /// notes, petals or bubbles, a handful, then no more. Embers and smoke are soft lights.
    #[allow(clippy::too_many_arguments)]
    fn shed(&mut self, text: &mut TextEngine, icon: char, at: [f32; 2], size: f32, since: f32, seed: u32, alpha: f32, inks: &Inks) {
        const BURST: f32 = 2.4;
        if since > BURST + 1.2 {
            return;
        }
        let life = lexicon::life(icon);
        let piece = lexicon::shed(icon);
        let shape = piece.and_then(|p| self.icon(text, p));
        for i in 0..6u32 {
            let born = 0.08 + i as f32 * (BURST / 6.0) + rand(seed, 300 + i) * 0.2;
            let age = since - born;
            let span = 1.1;
            if !(0.0..span).contains(&age) {
                continue;
            }
            let k = age / span;
            let fade = alpha * (1.0 - k).min(k * 6.0).min(1.0);
            let side = if rand(seed, 310 + i) > 0.5 { 1.0 } else { -1.0 };
            let spread = rand(seed, 320 + i);
            match (life, &shape) {
                (Life::Flame, _) => {
                    // Embers rising and fading.
                    let p = [at[0] + side * spread * size * 0.4 + (age * 9.0 + i as f32).sin() * size * 0.06, at[1] - size * 0.3 - age * size * 1.3];
                    self.blob(p, size * 0.07 * (1.0 - k * 0.5), with_alpha(mix(inks.pop, [1.0, 0.75, 0.3], 0.6), fade), 1.6);
                }
                (Life::Puff, _) => {
                    // Smoke curling up and spreading.
                    let p = [at[0] + side * size * 0.2 + (age * 2.0).sin() * size * 0.15, at[1] - size * 0.4 - age * size * 0.7];
                    self.blob(p, size * (0.15 + 0.35 * k), with_alpha(mix(inks.ink, inks.ground, 0.4), fade * 0.35), 1.2);
                }
                (Life::Drive, _) => {
                    // Speed lines behind it.
                    let y = at[1] + (spread - 0.5) * size * 0.8;
                    let len = size * (0.6 + spread);
                    self.box_at([at[0] - size * 0.7 - age * size * 2.0, y], [len, (size * 0.03).max(1.5)], 0.0, with_alpha(inks.ink, fade * 0.6), 0.0);
                }
                (_, Some(sh)) => {
                    let p = piece.unwrap_or('✨');
                    let (pos, scale, turn) = match p {
                        // Bills flutter up and out, then fall, rocking.
                        '💸' => (
                            [at[0] + side * (0.3 + spread) * size * age * 1.2, at[1] - size * 1.5 * age + size * 1.8 * age * age],
                            0.42,
                            (age * 5.0 + i as f32).sin() * 0.5,
                        ),
                        // Drops run down from under it, faster and faster.
                        '💧' => ([at[0] + (spread - 0.5) * size * 0.5, at[1] + size * 0.45 + size * 2.4 * age * age], 0.3, 0.0),
                        // Sparks wink in and out about it.
                        '✨' => {
                            let a = rand(seed, 330 + i) * std::f32::consts::TAU;
                            let r = size * (0.55 + 0.3 * spread);
                            ([at[0] + a.cos() * r, at[1] + a.sin() * r], 0.35 * (k * std::f32::consts::PI).sin(), 0.0)
                        }
                        // Petals drift down, turning.
                        '🌸' => ([at[0] + side * spread * size * 0.8 + (age * 3.0).sin() * size * 0.15, at[1] + size * 0.3 + age * size * 0.8], 0.3, age * 2.0 * side),
                        // Hearts, notes and bubbles float up, swaying.
                        _ => ([at[0] + side * spread * size * 0.5 + (age * 4.0 + i as f32).sin() * size * 0.12, at[1] - size * 0.4 - age * size * 1.1], 0.32 + 0.1 * k, (age * 3.0).sin() * 0.2),
                    };
                    let s = size * scale / sh.width().max(sh.height()).max(1.0);
                    if s > 0.0 {
                        let xf = Xf::new(pos, s, turn, 0.0);
                        self.put(sh, sh.center(), &xf, Ink::new(inks.pop, fade));
                    }
                }
                _ => {}
            }
        }
    }
}

/// The words a break is set in: the title without its brackets, a few words at most.
/// Beats since the song began, or steps of 0.9 s into the page without a heard beat.
fn beat_count(music: &Music, mt: f32, local: f32) -> usize {
    match music.beat_at(mt) {
        Some((i, _)) if music.source == Source::Audio => i,
        _ => (local / 0.9) as usize,
    }
}

fn tunnel_words(title: &str) -> String {
    let bare: String = title.split(['(', '[', '-']).next().unwrap_or(title).trim().to_string();
    let bare = if bare.is_empty() { title.trim().to_string() } else { bare };
    let words: Vec<&str> = bare.split_whitespace().collect();
    // Up to three lines of about ten letters; a title cut short ends on a word that carries
    // it, not "of" or "a".
    let mut kept: Vec<&str> = Vec::new();
    let mut letters = 0;
    for word in &words {
        let n = word.chars().count();
        if !kept.is_empty() && letters + 1 + n > 32 {
            while kept.len() > 1 && kept.last().is_some_and(|w| crate::kinetic::lexicon::is_stopword(w)) {
                kept.pop();
            }
            break;
        }
        letters += n + usize::from(!kept.is_empty());
        kept.push(word);
    }
    kept.join(" ").to_uppercase()
}

/// How long a transition takes after the cut, and before it.
const TRANS_IN: f32 = 0.26;
const TRANS_OUT: f32 = 0.16;

/// How long the camera takes to settle on a new framing, in seconds.
const FRAME_EASE: f32 = 0.6;
/// How long before a word that needs more room lands the camera starts making it.
const FRAME_LEAD: f32 = 0.18;
/// How slow, in pixels a second, a camera move is before it can do without every frame.
const SETTLED: f32 = 24.0;

/// Where the camera looks and how close: the point put in the middle of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Framing {
    focus: [f32; 2],
    zoom: f32,
}

impl Framing {
    /// About how far the picture moves on screen from one framing to the other, in pixels:
    /// the focus shifts, and the edges move with the zoom.
    fn distance(self, to: Framing, w: f32, h: f32) -> f32 {
        let dx = to.focus[0] - self.focus[0];
        let dy = to.focus[1] - self.focus[1];
        let shift = (dx * dx + dy * dy).sqrt() * to.zoom.max(self.zoom);
        let scale = (to.zoom / self.zoom.max(1e-3) - 1.0).abs() * 0.5 * (w * w + h * h).sqrt();
        shift + scale
    }

    fn lerp(self, to: Framing, k: f32) -> Framing {
        Framing {
            focus: [
                self.focus[0] + (to.focus[0] - self.focus[0]) * k,
                self.focus[1] + (to.focus[1] - self.focus[1]) * k,
            ],
            zoom: self.zoom * (to.zoom / self.zoom).powf(k),
        }
    }
}

/// The box an item covers once it has landed, plate included and a held word at its
/// longest: x0, y0, x1, y1.
fn landed_box(item: &Item, shot: &Shot) -> [f32; 4] {
    let ink = item.shape.ink;
    let s = item.s;
    let mut b = [
        item.pos[0] + (ink[0] - item.anchor[0]) * s,
        item.pos[1] + (ink[1] - item.anchor[1]) * s,
        item.pos[0] + (ink[2] - item.anchor[0]) * s,
        item.pos[1] + (ink[3] - item.anchor[1]) * s,
    ];
    if let Some(p) = item.plate {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[2]), b[3].max(p[3])];
    }
    if let Some(word) = item.word.and_then(|i| shot.words.get(i)).filter(|w| w.fx == Fx::Stretch) {
        if item.room > 0.0 {
            b[2] = b[2].max(b[0] + held_room(item, word).0);
        }
    }
    b
}

/// How wide a held word grows at most, and how much each letter it grows by adds.
fn held_room(item: &Item, word: &Word) -> (f32, f32) {
    let width = item.shape.width() * item.s;
    let per = (width / word.text.chars().count().max(1) as f32).max(1.0);
    (item.room.min(width + per * STRETCH_MAX as f32), per)
}

/// How much closer than the laid-out page the camera may go, by page.
fn closest(page: Page) -> f32 {
    match page {
        Page::Stack | Page::Chips | Page::Extrude | Page::Column => 1.7,
        Page::Wall => 1.35,
        Page::Quiet | Page::Bubbles => 1.6,
        Page::Punch => 2.0,
        Page::Ring | Page::Title | Page::Outro | Page::Break | Page::Heavy | Page::Spell | Page::Portrait => 1.0,
    }
}

/// The framing of what is on the page at song time `at`: close enough that it fills the
/// middle of the screen, never further out than the page as laid out.
fn frame_at(items: &[Item], shot: &Shot, at: f32, w: f32, h: f32, most: f32) -> Option<Framing> {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut any = false;
    for item in items.iter().filter(|i| i.from <= at + 1e-3 && at < i.until && i.alpha > 0.0) {
        let r = landed_box(item, shot);
        b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
        any = true;
    }
    if !any {
        return None;
    }
    let (bw, bh) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
    // Pulled back when the page is too big for the screen, in close when it is small.
    let zoom = (w * 0.86 / bw).min(h * 0.7 / bh).clamp(0.75, most.max(1.0)).min((w * 0.8 / bw).min(h * 0.62 / bh).max(1.0));
    Some(Framing {
        focus: [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5],
        zoom,
    })
}

/// The camera on a page at song time `t`: it eases from one framing to the next each time a
/// word comes on or goes, worked out afresh from the page's start so any frame can be drawn
/// on its own. Also says until when it is still moving.
fn follow(items: &[Item], shot: &Shot, t: f32, w: f32, h: f32) -> Option<(Framing, f32)> {
    let page = shot.page.page;
    let most = closest(page);
    if most <= 1.0 || items.is_empty() {
        return None;
    }
    let mut events: Vec<f32> = items
        .iter()
        .flat_map(|i| [i.from, i.until])
        .filter(|e| e.is_finite() && *e < f32::MAX)
        .collect();
    events.sort_by(f32::total_cmp);
    events.dedup_by(|a, b| (*a - *b).abs() < 0.02);
    let first = events.iter().find_map(|&e| frame_at(items, shot, e, w, h, most))?;
    let (mut from, mut to, mut since, mut ease) = (first, first, f32::MIN, FRAME_EASE);
    // Pulling back for a word that would not fit is quick, and starts a moment before the
    // word lands, so it lands in a frame that holds it; coming in close is slow.
    let pulls_back = |from: Framing, to: Framing| to.zoom < from.zoom * 0.97;
    for &e in &events {
        let Some(next) = frame_at(items, shot, e, w, h, most) else { continue };
        if since == f32::MIN {
            if e > t {
                break;
            }
            from = next;
            to = next;
            since = e;
            continue;
        }
        let back = pulls_back(to, next);
        let start = if back { (e - FRAME_LEAD).max(since) } else { e };
        if start > t {
            break;
        }
        let k = ease_out_cubic(clamp01((start - since) / ease));
        from = from.lerp(to, k);
        to = next;
        ease = if back { FRAME_EASE * 0.45 } else { FRAME_EASE };
        since = start;
    }
    if since == f32::MIN {
        return Some((first, f32::MIN));
    }
    let k = ease_out_cubic(clamp01((t - since) / ease));
    // A move needs every frame only while it is quick: eased out, it is down to SETTLED
    // pixels a second this far through, and its slow end reads as smooth at the page's own
    // drift rate. A move of a few pixels needs no frames of its own at all.
    let distance = from.distance(to, w, h);
    let quick = if distance > 0.0 {
        (1.0 - (SETTLED * ease / (3.0 * distance)).sqrt()).max(0.0)
    } else {
        0.0
    };
    Some((from.lerp(to, k), since + ease * quick))
}

/// How a living picture moves `since` seconds after it landed: an offset, a turn, a scale and
/// how much of it shows. `size` is its height on screen; `beat` the beat's pulse.
fn alive(life: Life, since: f32, size: f32, beat: f32, motion: f32) -> ([f32; 2], f32, f32, f32) {
    let k = clamp01(since / 0.3) * motion.min(1.0);
    let a = since;
    let mut d = [0.0, 0.0];
    let mut r = 0.0;
    let mut s = 1.0;
    let mut show = 1.0;
    match life {
        Life::Bob => {
            d[1] = (a * 2.6).sin() * size * 0.05;
            r = (a * 1.9).sin() * 0.06;
        }
        Life::Beat => {
            // A heartbeat: two quick pulses, then a rest, and the song's beat on top.
            let p = a % 0.9;
            let thump = (-(p / 0.07)).exp() + 0.6 * (-((p - 0.2).max(0.0) / 0.07)).exp() * f32::from(p > 0.2);
            s = 1.0 + 0.1 * thump + 0.08 * beat;
        }
        Life::Flame => {
            s = 1.0 + 0.05 * (a * 17.0).sin() * (a * 5.3).sin();
            r = (a * 11.0).sin() * 0.05;
            d[1] = (a * 13.0).sin() * size * 0.01;
        }
        Life::Flutter => {
            r = (a * 3.4).sin() * 0.14;
            d[0] = (a * 1.7).sin() * size * 0.06;
            d[1] = (a * 3.4).cos().abs() * -size * 0.04;
        }
        Life::Buzz => {
            if a % 1.2 < 0.45 {
                d[0] = (a * 95.0).sin() * size * 0.03;
                r = (a * 70.0).sin() * 0.05;
            }
        }
        Life::Tick => {
            r = if (a as u32).is_multiple_of(2) { 0.09 } else { -0.09 };
        }
        Life::Glint => {
            s = 1.0 + 0.04 * (a * 3.0).sin();
            r = (a * 1.3).sin() * 0.04;
        }
        Life::Drip => {
            d[1] = (a * 2.0).sin() * size * 0.02;
        }
        Life::Puff => {
            d[1] = (a * 1.5).sin() * size * 0.03;
            r = (a * 1.1).sin() * 0.05;
        }
        Life::Haunt => {
            d = [(a * 1.1).sin() * size * 0.05, (a * 1.8).sin() * size * 0.08];
            show = 0.75 + 0.25 * (a * 2.5).sin().abs();
        }
        Life::Recoil => {
            d[0] = -beat * size * 0.12;
            r = -beat * 0.12;
        }
        Life::Drive => {
            d = [(a * 23.0).sin() * size * 0.012, (a * 31.0).sin() * size * 0.014];
        }
        Life::Turn => {
            r = a * 0.7;
        }
        Life::Swing => {
            r = (a * 2.4).sin() * 0.22;
            d[0] = (a * 2.4).sin() * size * 0.05;
        }
    }
    ([d[0] * k, d[1] * k], r * k, 1.0 + (s - 1.0) * k, 1.0 + (show - 1.0) * k)
}

/// The camera in close on the first words of a page, pulling back to take in the whole page
/// over the time its words take to come on.
fn reveal(items: &[Item], shot: &Shot, t: f32, w: f32, h: f32) -> Option<(Framing, f32)> {
    let sung = items.iter().filter(|i| i.word.is_some() && i.alpha > 0.0);
    let (first, last) = sung.fold((f32::MAX, f32::MIN), |(a, b), i| (a.min(i.from), b.max(i.from)));
    if first > last {
        return None;
    }
    let near = frame_at(items, shot, first, w, h, 1.9)?;
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for item in items.iter().filter(|i| i.alpha > 0.0 && i.until > last) {
        let r = landed_box(item, shot);
        b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
    }
    if b[0] > b[2] {
        return None;
    }
    let far = Framing {
        focus: [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5],
        zoom: (w * 0.88 / (b[2] - b[0]).max(1.0)).min(h * 0.74 / (b[3] - b[1]).max(1.0)).clamp(0.6, 1.0),
    };
    let k = ease_in_out_sine(clamp01((t - first) / (last - first + 0.6).max(1.2)));
    Some((near.lerp(far, k), f32::MIN))
}

/// The inks of a heavy line: the stage near black whatever the scheme, bone white words, and
/// the scheme's strongest colour lifted until it reads on the dark.
fn heavy_inks(scheme: &Scheme, inks: &Inks) -> Inks {
    let colours = Swatch::ALL.map(|s| scheme.get(s));
    let darkest = colours.iter().copied().min_by(|a, b| luma(*a).total_cmp(&luma(*b))).unwrap_or([0.0; 3]);
    let ground = mix(darkest, [0.0; 3], 0.65);
    let ink = [0.94, 0.92, 0.88];
    let colourful = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
    let mut pop = colours
        .iter()
        .copied()
        .max_by(|a, b| colourful(*a).total_cmp(&colourful(*b)))
        .unwrap_or(inks.pop);
    if colourful(pop) < 0.12 {
        pop = ink;
    }
    // The heavy word is huge: it reads at less contrast than small words need, and a red
    // lifted any further turns pink.
    for _ in 0..8 {
        if crate::kinetic::art::contrast(pop, ground) >= 3.0 {
            break;
        }
        pop = mix(pop, [1.0; 3], 0.15);
    }
    Inks {
        ground,
        ink,
        pop,
        pop2: mix(ink, ground, 0.38),
        deco: mix(pop, ground, 0.35),
    }
}

/// The inks a shot comes on with.
fn inks_of(film: &Film, shot: &Shot) -> Inks {
    let scheme = film.scheme_at(shot.start + 0.01);
    let i = inks(scheme, shot.page.ground);
    if shot.page.page == Page::Heavy {
        heavy_inks(scheme, &i)
    } else {
        i
    }
}

/// Whether `swatch` can be a stage: some other colour of the scheme reads on it.
fn readable_ground(scheme: &Scheme, swatch: Swatch) -> bool {
    let g = scheme.get(swatch);
    Swatch::ALL
        .iter()
        .any(|&o| o != swatch && crate::kinetic::art::contrast(scheme.get(o), g) >= 4.5)
}

fn tint_rgb(tint: Tint, inks: &Inks) -> [f32; 3] {
    match tint {
        Tint::Ink => inks.ink,
        Tint::Pop => inks.pop,
        Tint::Pop2 => inks.pop2,
        Tint::Ground => inks.ground,
        Tint::Deco => inks.deco,
        Tint::Rgb(c) => c,
    }
}

/// `p` turned by `a` radians about `c`.
fn turn(p: [f32; 2], c: [f32; 2], a: f32) -> [f32; 2] {
    let (sin, cos) = a.sin_cos();
    let d = [p[0] - c[0], p[1] - c[1]];
    [c[0] + d[0] * cos - d[1] * sin, c[1] + d[0] * sin + d[1] * cos]
}

/// Moves and scales `items` so that, as landed, they sit in the middle of `target`, never
/// bigger than they were laid out: x0, y0, x1, y1.
fn fit(items: &mut [Item], shot: &Shot, target: [f32; 4]) {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for item in items.iter() {
        let r = landed_box(item, shot);
        b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
    }
    if b[0] > b[2] {
        return;
    }
    let f = ((target[2] - target[0]) / (b[2] - b[0]).max(1.0))
        .min((target[3] - target[1]) / (b[3] - b[1]).max(1.0))
        .min(1.0);
    let from = [(b[0] + b[2]) * 0.5, (b[1] + b[3]) * 0.5];
    let to = [(target[0] + target[2]) * 0.5, (target[1] + target[3]) * 0.5];
    let map = |p: [f32; 2]| [to[0] + (p[0] - from[0]) * f, to[1] + (p[1] - from[1]) * f];
    for item in items {
        item.pos = map(item.pos);
        item.s *= f;
        item.room = (item.room * f).min((target[2] - item.pos[0]).max(0.0));
        if let Some(p) = item.plate {
            let a = map([p[0], p[1]]);
            let z = map([p[2], p[3]]);
            item.plate = Some([a[0], a[1], z[0], z[1]]);
        }
        match item.style {
            Style::Chip(t, pad) => item.style = Style::Chip(t, pad * f),
            Style::Extrude { copies, step } => {
                item.style = Style::Extrude {
                    copies,
                    step: [step[0] * f, step[1] * f],
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_comes_close_on_a_lone_word_and_pulls_back_for_a_wide_page() {
        let shape = Arc::new(Shape {
            glyphs: Vec::new(),
            ink: [0.0, -20.0, 80.0, 0.0],
        });
        let item = |x: f32, from: f32| Item {
            shape: shape.clone(),
            anchor: [0.0, 0.0],
            pos: [x, 300.0],
            s: 1.0,
            rot: 0.0,
            tint: Tint::Ink,
            alpha: 1.0,
            from,
            until: f32::MAX,
            enter: Entrance::Snap,
            word: None,
            style: Style::Plain,
            face: Face::Anton,
            room: 0.0,
            plate: None,
        };
        let shot = Shot {
            start: 0.0,
            end: 10.0,
            layout: Layout::Stack,
            words: Vec::new(),
            breaks: Vec::new(),
            seed: 1,
            energy: 0.5,
            chorus: false,
            repeat: 0,
            enter: Enter::Cut,
            face: Face::Anton,
            ink: Slot::Ink,
            accent: Slot::Hot,
            icon: None,
            back: None,
            picture: 0,
            adlibs: Vec::new(),
            page: PagePlan::default(),
            heavy: false,
        };
        let items = vec![item(100.0, 1.0), item(1180.0, 2.0)];
        // One small word: as close as a poster page goes, looking right at it.
        let (lone, _) = follow(&items, &shot, 1.5, 1280.0, 720.0).unwrap();
        assert!((lone.zoom - closest(Page::Stack)).abs() < 1e-3, "{lone:?}");
        assert!((lone.focus[0] - 140.0).abs() < 1.0 && (lone.focus[1] - 290.0).abs() < 1.0);
        // Before it is sung the camera already waits on it.
        let (early, _) = follow(&items, &shot, 0.2, 1280.0, 720.0).unwrap();
        assert_eq!(early, lone);
        // Words too far apart for the screen: the camera backs off, quickly, starting a
        // moment before the second word lands.
        let settles = 2.0 - FRAME_LEAD + FRAME_EASE * 0.45;
        let (wide, settle) = follow(&items, &shot, settles, 1280.0, 720.0).unwrap();
        assert!(wide.zoom < 1.0 && wide.zoom >= 0.75, "{wide:?}");
        // Every frame while it moves quickly, not through the slow end of the move.
        assert!(settle <= settles + 1e-4 && settle > 2.0 - FRAME_LEAD + 0.5 * FRAME_EASE * 0.45, "{settle}");
        // Halfway through the move it is between the two.
        let (mid, _) = follow(&items, &shot, 1.9, 1280.0, 720.0).unwrap();
        assert!(mid.zoom < lone.zoom && mid.zoom > wide.zoom);
        // As the word lands the camera has nearly made room for it.
        let (landing, _) = follow(&items, &shot, 2.0, 1280.0, 720.0).unwrap();
        assert!((lone.zoom - landing.zoom) / (lone.zoom - wide.zoom) > 0.9, "{landing:?}");
    }

    #[test]
    fn held_notes_repeat_their_last_vowel() {
        assert_eq!(stretched("home", 3), "homeeee");
        assert_eq!(stretched("go", 2), "gooo");
        assert_eq!(stretched("night", 2), "niiight");
        assert_eq!(stretched("rhythm", 1), "rhyythm");
        assert_eq!(stretched("x", 0), "x");
    }

    fn word(text: &str, emphasis: bool) -> Word {
        Word {
            text: text.into(),
            at: 0.0,
            hold: 0.3,
            emphasis,
            fx: Fx::None,
            tint: None,
            aside: false,
            rhyme: 0,
            icon: false,
            spelled: 0,
        }
    }

    #[test]
    fn small_words_lead_into_the_big_ones() {
        let words: Vec<Word> = ["I'm", "spinnin'", "in", "Paris"].iter().map(|w| word(w, false)).collect();
        let order: Vec<usize> = (0..words.len()).collect();
        let rows = rows_for(&words, &order, 4);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].lead, vec![2]);
        assert_eq!(rows[1].big, vec![3]);
        let many: Vec<Word> = "one two three four five six seven eight"
            .split(' ')
            .map(|w| word(w, false))
            .collect();
        let order: Vec<usize> = (0..many.len()).collect();
        assert!(rows_for(&many, &order, 4).len() <= 4);
    }
}
