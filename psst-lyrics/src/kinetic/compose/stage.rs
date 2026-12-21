//! Pages as lyric videos set them: a flat stage, big type that builds as it is sung, a hard
//! cut to the next line, and a camera that breathes and kicks on the beat.
//!
//! A page is laid out once for a screen size: every word gets the place, size and colour it
//! lands on. A frame then only works out what has come on and how far it has moved, so a frame
//! costs the CPU little, and the GPU draws flat colour and letters: no full-screen patterns,
//! nothing shaded twice that need not be.

use super::*;
use crate::kinetic::art::{inks, Inks};

/// What a word or label is coloured with, worked out against the page's stage each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tint {
    Ink,
    Pop,
    Pop2,
    Ground,
    /// For copies and shapes: stands out from the stage, need not be read.
    Deco,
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

        // The stage: the page's own colour, or the strobe's for the word being sung.
        let mut ground = plan.ground;
        if plan.strobe {
            let sung = shot.words.iter().filter(|w| w.at <= t).count();
            let cycle: Vec<Swatch> = std::iter::once(plan.ground)
                .chain(
                    Swatch::ALL
                        .iter()
                        .copied()
                        .filter(|&s| s != plan.ground && readable_ground(&film.scheme, s)),
                )
                .collect();
            ground = cycle[sung.saturating_sub(1) % cycle.len()];
        }
        let inks = inks(&film.scheme, ground);

        // The light: a haze of the accent behind the words where the camera looks, swelling a
        // little on each bar's first beat. It hides the flatness of a plain stage.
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
            let (tint, a) = if dark {
                (mix(inks.ground, inks.pop, 0.5), 0.5)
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
                _ => 20.0,
            },
        };
        if plan.page == Page::Break {
            self.break_page(film, &shot, music, mt, t, local, text, w, h, &inks, motion, &mut pace);
        }
        if let Some(laid) = self.laid.take() {
            self.draw_decos(film, &laid.decos, t, local, &inks, motion);
            self.draw_items(film, &shot, &laid.items, text, t, &inks, motion, &mut pace);
            self.laid = Some(laid);
        }

        // The camera: framed on what has been sung so far, with a slow push over the page, a
        // kick on the beat and a jolt on a hit.
        let framed = self.laid.as_ref().and_then(|l| follow(&l.items, &shot, t, w, h));
        let mut cam = STILL;
        if motion > 0.0 {
            let p = ease_in_out_sine(clamp01(local / len.max(0.5)));
            let side = if rand(shot.seed, 7) > 0.5 { 1.0 } else { -1.0 };
            let calm = match plan.page {
                Page::Quiet | Page::Bubbles | Page::Outro => 0.5,
                Page::Column => 0.7,
                _ => 1.0,
            };
            let k = motion * calm;
            cam.zoom = 1.0 + 0.04 * p * k;
            cam.rot = (p - 0.5) * 0.012 * side * k;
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
        transform(&mut self.instances[content..], cam, [w * 0.5, h * 0.5]);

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
        }
        self.asides(film, shot, text, w, h, &mut laid)?;
        // A picture that could not be drawn because the atlas is being rebuilt is tried
        // again with the rest of the page next frame.
        if self.place_icon(shot, text, w, h, &mut laid).is_none() && self.locked {
            return None;
        }
        Some(laid)
    }

    /// The picture the line calls for, slapped on beside the word that calls for it where it
    /// covers nothing else on the page while the word shows; left out where there is no room.
    fn place_icon(&mut self, shot: &Shot, text: &mut TextEngine, w: f32, h: f32, laid: &mut Laid) -> Option<()> {
        let icon = shot.icon?;
        let room = matches!(
            shot.page.page,
            Page::Stack | Page::Chips | Page::Column | Page::Punch | Page::Quiet | Page::Bubbles | Page::Extrude | Page::Wall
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
                let enter = if word.emphasis || word.spelled > 0 { Entrance::Slam } else { Entrance::Snap };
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
        inks: &Inks,
        motion: f32,
        pace: &mut Pace,
    ) {
        let dark = luma(inks.ground) < 0.4;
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
                    let lift = item.shape.height() * item.s * 0.35;
                    (clamp01(age / 0.08), 1.0, 0.0, lift * (1.0 - e), 0.0)
                }
                Entrance::Smear => {
                    let e = ease_out_expo(age / 0.24);
                    let run = self.stage[0] * 0.08;
                    (clamp01(age / 0.05), 1.0, -run * (1.0 - e), 0.0, 14.0 * (1.0 - e))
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
            let xf = Xf::new([origin[0] + shake[0], origin[1] + shake[1]], s, item.rot + twist, 0.0);
            self.put(&shape, anchor, &xf, ink);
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
        Page::Ring | Page::Title | Page::Outro | Page::Break => 1.0,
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
