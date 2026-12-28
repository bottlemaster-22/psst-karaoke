//! Who is shown how, in a song of somebody's who is on the stage: where they stand for a line,
//! into how many pictures it is cut and what each of them is, so that faces and whole figures
//! take turns, nothing comes twice running, and a line that returns looks as it did before.

use std::collections::HashMap;

use super::{
    cast::{Cast, World},
    singers::sung_by,
    staging::{leads, Staging},
    sung::{Crop, Kind, Plan, Take, Way},
};
use crate::{
    kinetic::{
        director::{hash, Rng},
        film::*,
        genre::Genre,
        lexicon,
    },
    tongue,
};

/// How long a word has to be there before it is cut away from.
const READ: f32 = 0.34;
/// The shortest a picture may be.
const SHORT: f32 = 0.85;
/// Without anything sung for so long, the words are let go of.
const REST: f32 = 2.2;

/// Whether a place is gone through rather than stood in.
fn travels(world: World) -> bool {
    use World::*;
    matches!(world, Roll | OnAir | Pads | City | Road | Tunnel | Rave | Nave | Sky | Water | Blocks | Wall)
}

/// Whether there is no ground to stand letters on.
fn groundless(world: World) -> bool {
    matches!(world, World::Sky | World::Wall)
}

/// What a picture is to the eye: the whole stage, a figure, or a face.
fn reach(kind: Kind, crop: Crop) -> u8 {
    match (kind, crop) {
        (Kind::Near | Kind::Mast, _) | (_, Crop::Waist | Crop::Face) => 0,
        (Kind::Side | Kind::Split | Kind::Between | Kind::Bare, _) => 1,
        _ => 2,
    }
}

/// The words of a line as they are cut up.
struct Line<'a> {
    words: Vec<&'a Word>,
    /// Whether a word begins a line of its own.
    breaks: Vec<bool>,
    start: f32,
    end: f32,
}

/// Everything there is to know when a picture is chosen.
struct Now {
    role: Role,
    page: Page,
    /// Whether two sing this line, and whether two are there at all.
    both: bool,
    pair: bool,
    flat: bool,
    /// The last time the chorus comes, and the first line of any.
    last: bool,
    opens: bool,
    soft: bool,
    energy: f32,
}

struct Directs {
    rng: Rng,
    /// The latest pictures, the last of them last.
    recent: Vec<(Kind, Crop, i8)>,
    /// And how the camera went round the latest dances.
    danced: Vec<(Way, Crop)>,
    /// When a face was last seen from close by, and whose turn it is.
    near: f32,
    turn: usize,
    kept: HashMap<String, Vec<(Plan, usize)>>,
}

/// Gives every sung line its pictures and its place.
pub fn direct(cast: &mut Cast, film: &Film) {
    let pair = film.voices.len() > 1;
    let mut d = Directs {
        rng: Rng::new(hash(&film.track_id) ^ hash(&film.title) ^ 0xD1),
        recent: Vec::new(),
        danced: Vec::new(),
        near: -4.0,
        turn: 0,
        kept: HashMap::new(),
    };
    let soft = matches!(film.look, Look::Dream | Look::Editorial | Look::Film) || film.mood == Mood::Bleak;
    let pace = film.genre.map_or(1.0, Genre::pace);
    let last = cast.acts.iter().rposition(|a| a.role == Role::Chorus);
    let mut home = 0u16;
    let mut lifted = false;
    // Lines since one had a page of its own.
    let mut since = 0;
    for (a, act) in cast.acts.iter().enumerate() {
        home += 1;
        let own = home;
        let mut swapped = d.rng.chance(0.5);
        // Lines since they came to where they are, and how many more it will be.
        let (mut here, mut stay) = (0, 2 + d.rng.below(3));
        for i in act.shots.clone() {
            let shot = &film.shots[i];
            let part = &mut cast.parts[i];
            let words = shot.lead().count();
            let first = i == act.shots.start;
            if words == 0 || part.staging.wordless() || part.staging == Staging::Spell {
                if part.apart.is_none() && matches!(part.staging, Staging::Solo | Staging::Title | Staging::Break | Staging::Outro) {
                    if first && travels(act.world) {
                        home += 1;
                    }
                    part.home = if travels(act.world) { home } else { own };
                    // Where nothing is sung they come on to a new spot with the next line.
                    here = here.max(stay);
                    let every = (1u8 << film.voices.len().min(2)) - 1;
                    part.plan = Some(Plan { swapped, ..if part.staging == Staging::Solo { d.dance(shot.end - shot.start, shot.energy * 0.6 + 0.4 * act.energy, every, act.world, part.seed) } else { Plan::empty(false) } });
                    part.cut = true;
                }
                lifted = false;
                continue;
            }
            let role = film.scenes.get(film.scene_at(shot.start + 0.01)).map_or(act.role, |s| s.role);
            // The stage is what there is to see: a page of its own is for one line now and then.
            since += 1;
            if part.apart.is_some() {
                if role == Role::Chorus && shot.page.page != Page::Heavy || since < 4 {
                    part.apart = None;
                } else {
                    since = 0;
                }
            }
            let singing = sung_by(film, i, act.role);
            let who = film.voices.iter().take(2).enumerate().filter(|(_, v)| singing.contains(v)).fold(0u8, |b, (k, _)| b | 1 << k).max(1);
            let now = Now {
                role: act.role,
                page: shot.page.page,
                both: who.count_ones() > 1,
                pair,
                flat: part.apart.is_some() || groundless(act.world),
                last: last == Some(a),
                opens: first,
                soft,
                energy: shot.energy,
            };
            // Where they stand: in one place for as long as an act stays put, else somewhere
            // new every few lines.
            let mut moved = first;
            if part.apart.is_some() {
                home += 1;
                part.home = home;
                moved = true;
            } else if !travels(act.world) {
                part.home = own;
            } else {
                if here >= stay && !first {
                    home += 1;
                    (here, stay) = (0, 2 + d.rng.below(3));
                    swapped = d.rng.chance(0.5);
                    moved = true;
                }
                if first {
                    home += 1;
                }
                here += 1;
                part.home = if part.apart.is_some() { part.home } else { home };
            }
            let mut plan = d.plan(film, i, who, &now, pace);
            plan.swapped = swapped;
            let before = i.checked_sub(1).map(|b| &film.shots[b]);
            let gap = before.map_or(0.0, |b| shot.start - b.words.iter().map(|w| w.at + w.hold.min(0.4)).fold(b.start, f32::max));
            let after_apart = i > 0 && i > act.shots.start && cast.parts[i - 1].apart.is_some();
            let wordless = before.is_some_and(|b| b.words.is_empty());
            let rises = plan.all[0].kind == Kind::Plinth;
            let cut = match role {
                Role::Chorus => 0.62,
                _ if soft => 0.18,
                _ => 0.38,
            } + 0.2 * (shot.energy - 0.5);
            let part = &mut cast.parts[i];
            // To somewhere else it is a cut, or there has to be time for the way.
            let away = moved && !first && (gap < 0.45 || d.rng.chance(0.65));
            part.cut = first || after_apart || part.apart.is_some() || wordless || lifted != rises || away || !moved && d.rng.chance(cut);
            lifted = plan.takes().last().is_some_and(|t| t.kind == Kind::Plinth);
            part.staging = Staging::Sung;
            part.covered = false;
            part.plan = Some(plan);
        }
    }
}

impl Directs {
    /// The pictures of line `i`.
    fn plan(&mut self, film: &Film, i: usize, who: u8, now: &Now, pace: f32) -> Plan {
        let shot = &film.shots[i];
        let lead: Vec<(usize, &Word)> = shot.lead().collect();
        let line = Line {
            breaks: lead.iter().map(|(k, _)| shot.breaks.iter().any(|&b| b as usize == *k)).collect(),
            words: lead.iter().map(|w| w.1).collect(),
            start: shot.start,
            end: shot.end,
        };
        let text = format!("{who} {} {}", now.flat, line.words.iter().map(|w| lexicon::bare(&w.text)).collect::<Vec<_>>().join(" "));
        // A line that comes back looks as it did, as long as it is sung as it was; one that is
        // sung over and over has a few looks to go round.
        if let Some(had) = self.kept.get_mut(&text) {
            let most = if had.len() < 2 { 1 } else { 3 };
            let near: Vec<(Kind, Crop)> = self.recent.iter().rev().take(2).map(|r| (r.0, r.1)).collect();
            let fits = |p: &Plan| p.takes().iter().enumerate().all(|(k, t)| {
                let from = t.first as usize;
                k == 0 && !near.contains(&(t.kind, t.crop)) || k > 0 && from < line.words.len() && self::parts(&line, from) && lasts(&line, p, k)
            });
            if let Some((plan, uses)) = had.iter_mut().filter(|(p, uses)| *uses < most && fits(p)).min_by_key(|(_, uses)| *uses) {
                *uses += 1;
                let mut plan = *plan;
                for t in &mut plan.all[..plan.n as usize] {
                    // The other way round, so that it is known again but not the same.
                    if *uses % 2 == 0 {
                        t.side = -t.side;
                    }
                }
                self.rest(&mut plan, &line, who, now);
                self.seen(&plan, &line);
                return plan;
            }
        }
        let mut plan = self.fresh(&line, who, now, pace, hash(&text) as u32 ^ hash(&film.track_id) as u32);
        let had = self.kept.entry(text).or_default();
        if had.len() < 3 {
            had.push((plan, 1));
        }
        self.rest(&mut plan, &line, who, now);
        self.seen(&plan, &line);
        plan
    }

    fn seen(&mut self, plan: &Plan, line: &Line) {
        for t in plan.takes() {
            self.recent.push((t.kind, t.crop, t.side));
            if t.kind == Kind::Near {
                self.near = line.words.get(t.first as usize).map_or(line.start, |w| w.at);
            }
        }
        let over = self.recent.len().saturating_sub(4);
        self.recent.drain(..over);
    }

    fn fresh(&mut self, line: &Line, who: u8, now: &Now, pace: f32, seed: u32) -> Plan {
        let n = line.words.len();
        let ends = line.words.last().map_or(line.end, |w| w.at + w.hold.clamp(0.6, 1.4));
        let bare = line.end - ends > REST;
        let until = if bare { ends } else { line.end };
        let long = until - line.words.first().map_or(line.start, |w| w.at);
        // How many pictures: more in a chorus, more in loud and fast music.
        let unit = match now.role {
            Role::Chorus => 1.75,
            Role::Verse | Role::Intro => 2.3,
            _ => 2.5,
        } * if now.soft { 1.5 } else { 1.0 }
            * (1.25 - 0.45 * now.energy)
            / pace.clamp(0.8, 1.25);
        let want = ((long / unit + 0.35) as usize).clamp(1, Plan::MOST - 1);
        let firsts = (1..=want.min(n)).rev().find_map(|k| cuts(line, k, until)).unwrap_or_else(|| vec![0]);
        let mut all = [Take { first: 0, again: false, kind: Kind::Side, crop: Crop::Whole, side: 1, who, seed, way: Way::Drift }; Plan::MOST];
        for (j, &a) in firsts.iter().enumerate() {
            let b = firsts.get(j + 1).copied().unwrap_or(n);
            let from = if j == 0 { line.start } else { line.words[a].at };
            let to = line.words.get(b).map_or(until, |w| w.at);
            // Whether it is one phrase, for what has only one row.
            let one = !line.breaks[(a + 1).min(b)..b].iter().any(|b| *b);
            all[j] = self.take(&line.words[a..b], from, to - from, who, now, [j == 0, one]);
            all[j].first = a as u8;
            all[j].seed = seed ^ (j as u32 + 1).wrapping_mul(0x9E37_79B9);
            self.recent.push((all[j].kind, all[j].crop, all[j].side));
            if all[j].kind == Kind::Near {
                self.near = from;
            }
        }
        // What was only tried is written down by whoever takes the plan.
        let keep = self.recent.len().saturating_sub(firsts.len());
        self.recent.truncate(keep);
        Plan { all, n: firsts.len() as u8, ..Plan::empty(false) }
    }

    /// The pictures of a dance with nothing to read in it.
    fn dance(&mut self, len: f32, energy: f32, who: u8, world: World, seed: u32) -> Plan {
        let pace = 1.2 - 0.4 * energy;
        let crowd = matches!(world, World::Arena | World::Stage);
        let both = who.count_ones() > 1;
        let mut plan = Plan::empty(false);
        let mut left = len;
        while (plan.n as usize) < Plan::MOST {
            let mut fit = vec![
                ((Way::Round, Crop::Whole), 1.2),
                ((Way::Round, Crop::Knees), if both { 0.0 } else { 0.7 }),
                ((Way::Crane, Crop::Whole), 0.8),
                ((Way::Into, Crop::Whole), 1.0),
                ((Way::Out, Crop::Whole), 0.9),
                ((Way::Track, Crop::Whole), if both { 0.0 } else { 0.7 }),
                ((Way::Far, Crop::Whole), if crowd { 1.1 } else { 0.0 }),
                ((Way::Whip, Crop::Whole), 0.7 * energy),
                ((Way::Drift, Crop::Waist), if both { 0.0 } else { 1.0 }),
                ((Way::Drift, Crop::Face), if both { 0.0 } else { 0.9 }),
                ((Way::Drift, Crop::Whole), 0.5),
            ];
            for ((way, crop), w) in &mut fit {
                for (back, r) in self.danced.iter().rev().take(5).enumerate() {
                    if (r.0, r.1) == (*way, *crop) {
                        *w *= [0.0, 0.1, 0.3, 0.5, 0.8][back];
                    } else if r.0 == *way && *way != Way::Drift {
                        *w *= [0.3, 0.6, 0.8, 1.0, 1.0][back];
                    }
                }
                // Whole figures and faces take turns.
                if self.recent.last().is_some_and(|r| (reach(r.0, r.1) == 0) == matches!(crop, Crop::Waist | Crop::Face)) {
                    *w *= 0.4;
                }
                // A long way needs its time.
                if left < way.lasts(*crop) * pace * 0.72 {
                    *w *= 0.15;
                }
            }
            let (way, crop) = self.rng.weighted(&fit);
            let own = way.lasts(crop) * pace;
            let side = -self.recent.last().map_or(1, |r| r.2);
            plan.all[plan.n as usize] = Take { first: 0, again: false, kind: Kind::Bare, crop, side: if side == 0 { 1 } else { side }, who, seed: seed ^ (plan.n as u32 + 1).wrapping_mul(0x9E37_79B9), way };
            plan.n += 1;
            self.danced.push((way, crop));
            self.recent.push((Kind::Bare, crop, side));
            left -= own;
            if left < 1.2 {
                break;
            }
        }
        let over = self.recent.len().saturating_sub(4);
        self.recent.drain(..over);
        plan
    }

    /// What comes after the last word of a line has begun: that word again while it is held, and
    /// nothing but whoever sings once it is not.
    fn rest(&mut self, plan: &mut Plan, line: &Line, who: u8, now: &Now) {
        let Some(last) = line.words.last() else { return };
        let n = line.words.len() as u8;
        let seed = plan.all[0].seed;
        let add = |plan: &mut Plan, take: Take| {
            if (plan.n as usize) < Plan::MOST {
                plan.all[plan.n as usize] = take;
                plan.n += 1;
            }
        };
        let ends = last.at + last.hold;
        let shown = last.at + (last.hold * 0.42).clamp(0.7, 1.6);
        let letters = tongue::length(&last.text);
        let held = last.hold > if now.role == Role::Chorus { 1.5 } else { 2.2 } && ends.min(line.end) - shown > 1.0;
        if held && last.tie != Tie::Tail && (2..=11).contains(&letters) {
            let was = plan.takes().last().map(|t| t.kind);
            let wide = (!now.pair || now.both) && !now.flat;
            let fit: Vec<(Kind, f32)> = [(Kind::Mast, 1.4), (Kind::Near, if now.both { 0.0 } else { 1.0 }), (Kind::Plinth, if wide && letters >= 3 { 0.8 } else { 0.0 }), (Kind::Above, if wide { 0.5 } else { 0.0 })]
                .into_iter()
                .filter(|(k, w)| *w > 0.0 && Some(*k) != was)
                .collect();
            let kind = self.rng.weighted(&fit);
            let crop = if matches!(kind, Kind::Mast | Kind::Near) { Crop::Waist } else { Crop::Whole };
            let side = -plan.takes().last().map_or(1, |t| t.side);
            add(plan, Take { first: n, again: true, kind, crop, side, who, seed: seed ^ 0xA6, way: Way::Drift });
        }
        if line.end - last.at - last.hold.clamp(0.6, 1.4) > REST && !(held && line.end - ends < REST) {
            let crop = if plan.takes().last().is_some_and(|t| reach(t.kind, t.crop) == 0) { Crop::Whole } else if self.rng.chance(0.5) { Crop::Waist } else { Crop::Knees };
            add(plan, Take { first: n, again: false, kind: Kind::Bare, crop, side: if self.rng.chance(0.5) { 1 } else { -1 }, who, seed: seed ^ 0xBA, way: Way::Drift });
        }
    }

    /// One picture for these words, from `from` for `len` seconds: whether it is the `first` of
    /// its line, and whether its words are `one` phrase.
    fn take(&mut self, words: &[&Word], from: f32, len: f32, who: u8, now: &Now, [first, one]: [bool; 2]) -> Take {
        use Kind::*;
        let letters: usize = words.iter().map(|w| tongue::length(&w.text)).sum();
        let longest = words.iter().map(|w| tongue::length(&w.text)).max().unwrap_or(0);
        let n = words.len();
        let chorus = now.role == Role::Chorus;
        let quiet = now.page == Page::Quiet;
        let heavy = now.page == Page::Heavy;
        let strong = words.iter().any(|w| w.emphasis);
        let held = words.iter().map(|w| w.hold).fold(0.0, f32::max) > 0.7;
        let alone = !now.both;
        let either = |c: f32, v: f32| if chorus { c } else { v };
        let mut fit: Vec<((Kind, Crop), f32)> = Vec::new();
        let mut add = |kind: Kind, crop: Crop, fits: bool, w: f32| {
            if fits && w > 0.0 {
                fit.push(((kind, crop), w));
            }
        };
        let stays = if len > 2.6 { 1.25 } else { 1.0 };
        add(Side, Crop::Whole, n <= 9 && letters <= 46 && alone, either(0.75, 0.6) * stays);
        add(Side, Crop::Knees, n <= 7 && letters <= 34 && (alone || len < 2.6), either(0.7, 1.0) * if alone { 1.0 } else { 0.5 });
        add(Side, Crop::Waist, n <= 5 && letters <= 24, either(0.7, 1.0) * if quiet { 1.6 } else { 1.0 });
        let overdue = ((from - self.near) / 8.0).clamp(0.25, 3.0);
        add(Near, Crop::Waist, n <= 3 && letters <= 16 && (0.7..=2.9).contains(&len), either(1.1, 0.95) * overdue * if held || strong || heavy { 1.5 } else { 1.0 } * if quiet { 1.6 } else { 1.0 });
        add(Split, Crop::Knees, (2..=8).contains(&n) && letters <= 40 && longest <= 11 && alone, either(0.7, 0.45) * if quiet { 0.4 } else { 1.0 });
        add(Split, Crop::Waist, (2..=6).contains(&n) && letters <= 28 && longest <= 9 && alone, either(0.6, 0.45));
        add(Mast, Crop::Waist, one && n <= 2 && (3..=11).contains(&letters) && len < 3.2, either(0.8, 0.45) * if strong || heavy { 1.6 } else { 0.8 } * if now.both { 0.7 } else { 1.0 });
        // The whole stage: only where nobody else would stand in it cut in half.
        let wide = !now.pair || now.both;
        let stands = !now.flat && wide;
        let calm = if now.soft { 0.6 } else { 1.0 };
        let grand = if now.last { 1.5 } else { 1.0 } * if quiet { 0.2 } else { 1.0 };
        add(Low, Crop::Whole, stands && one && n <= 3 && (2..=16).contains(&letters), either(0.85, 0.4) * calm * if quiet { 0.3 } else { 1.0 });
        add(Floor, Crop::Whole, stands && n <= 8 && letters <= 34, either(0.4, 0.35) * calm * if quiet { 0.5 } else { 1.0 });
        add(Plinth, Crop::Whole, stands && one && n <= 4 && (3..=18).contains(&letters), either(0.9, 0.12) * grand * calm * if heavy { 2.2 } else { 1.0 });
        add(Above, Crop::Whole, wide && n <= 6 && letters <= 26, either(0.7, 0.15) * grand * if now.opens && first { 1.8 } else { 1.0 });
        add(Between, Crop::Whole, now.both && n <= 8 && longest <= 10, 1.2);
        if fit.is_empty() {
            fit.push(((if now.both { Between } else { Side }, Crop::Whole), 1.0));
        }
        let before = self.recent.last().map(|r| reach(r.0, r.1));
        for ((kind, crop), w) in &mut fit {
            for (back, r) in self.recent.iter().rev().take(3).enumerate() {
                if (r.0, r.1) == (*kind, *crop) {
                    *w *= [0.0, 0.2, 0.4][back];
                } else if r.0 == *kind {
                    *w *= [0.5, 0.75, 0.9][back];
                }
            }
            if before == Some(reach(*kind, *crop)) {
                *w *= 0.4;
            }
        }
        if fit.iter().all(|f| f.1 <= 0.0) {
            // It was only just on, but there is nothing else for so many words.
            for f in &mut fit {
                f.1 = 1.0;
            }
        }
        let (kind, crop) = self.rng.weighted(&fit);
        let last = self.recent.last().map_or(0, |r| r.2);
        let side = if last == 0 { if self.rng.chance(0.5) { 1 } else { -1 } } else if self.rng.chance(0.75) { -last } else { last };
        let who = if now.both && matches!(kind, Side | Near) {
            // Either of them, in turn.
            self.turn += 1;
            1 << (self.turn % 2)
        } else {
            who
        };
        Take { first: 0, again: false, kind, crop, side, who, seed: 0, way: Way::Drift }
    }
}

/// Whether a picture may begin with word `k`.
fn parts(line: &Line, k: usize) -> bool {
    let (a, b) = (line.words[k - 1], line.words[k]);
    b.tie != Tie::Tail && !leads(a) && b.at - a.at >= READ
}

/// Whether picture `k` of a plan made for other times is long enough at these.
fn lasts(line: &Line, plan: &Plan, k: usize) -> bool {
    let at = |k: usize| plan.takes().get(k).and_then(|t| line.words.get(t.first as usize)).map_or(line.end, |w| w.at);
    let from = |k: usize| if k == 0 { line.start } else { at(k) };
    at(k + 1) - at(k) >= SHORT && at(k) - from(k - 1) >= SHORT
}

/// The words with which `n` pictures begin: where the singer takes a breath, in stretches of
/// about the same length.
fn cuts(line: &Line, n: usize, until: f32) -> Option<Vec<usize>> {
    let words = &line.words;
    if n <= 1 {
        return Some(vec![0]);
    }
    let whole = until - line.start;
    let mean = whole / n as f32;
    let cost = |firsts: &[usize]| -> Option<f32> {
        let mut c = 0.0;
        for (j, &a) in firsts.iter().enumerate() {
            let from = if j == 0 { line.start } else { words[a].at };
            let to = firsts.get(j + 1).map_or(until, |&b| words[b].at);
            if to - from < SHORT {
                return None;
            }
            c += ((to - from) / mean - 1.0).powi(2);
            if j > 0 {
                let before = words[a - 1];
                let pause = words[a].at - before.at - before.hold.min(0.5);
                c -= pause.clamp(0.0, 0.6) * 0.8 + if line.breaks[a] { 0.5 } else { 0.0 };
            }
        }
        Some(c)
    };
    let may: Vec<usize> = (1..words.len()).filter(|&k| parts(line, k)).collect();
    let mut best: Option<(f32, Vec<usize>)> = None;
    let mut pick = vec![0usize; n - 1];
    // Every way to choose them; a line has few words.
    fn go(may: &[usize], from: usize, at: usize, pick: &mut Vec<usize>, look: &mut dyn FnMut(&[usize])) {
        if at == pick.len() {
            look(pick);
            return;
        }
        for k in from..may.len() {
            pick[at] = may[k];
            go(may, k + 1, at + 1, pick, look);
        }
    }
    go(&may, 0, 0, &mut pick, &mut |p| {
        let firsts: Vec<usize> = std::iter::once(0).chain(p.iter().copied()).collect();
        if let Some(c) = cost(&firsts) {
            if best.as_ref().is_none_or(|(b, _)| c < *b) {
                best = Some((c, firsts));
            }
        }
    });
    best.map(|(_, f)| f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::show::{
        cast::cast,
        tests::{film_of, LINES},
    };

    /// No picture of a sung line is set up like the one before it, each is on for long enough to be
    /// taken in, and it never takes long until there is a face from close by again.
    #[test]
    fn pictures_change_and_faces_come_often() {
        let mut kinds: HashMap<(Kind, Crop), usize> = HashMap::new();
        for (artist, id) in ["Somebody, Hatsune Miku", "Kasane Teto", "Hatsune Miku, Kasane Teto"].into_iter().flat_map(|a| (0..12).map(move |i| (a, i))) {
            let mut film = film_of(&LINES, artist);
            film.track_id = format!("direct{id}");
            let cast = cast(&film);
            let mut last: Option<Take> = None;
            let (mut far, mut most, mut n) = (0.0f32, 0.0f32, 0);
            for (i, part) in cast.parts.iter().enumerate() {
                let shot = &film.shots[i];
                if part.staging != Staging::Sung {
                    // A dance has faces of its own.
                    far = shot.end;
                    continue;
                }
                let words: Vec<&Word> = shot.lead().map(|w| w.1).collect();
                for t in part.plan.expect("a sung line has its pictures").takes() {
                    assert!(t.first as usize <= words.len() && t.who != 0, "{artist} {id}: {t:?} of {} words", words.len());
                    if let Some(was) = last {
                        assert!((was.kind, was.crop, was.side) != (t.kind, t.crop, t.side) || was.again, "{artist} {id}: the same twice, {t:?}");
                    }
                    n += 1;
                    *kinds.entry((t.kind, t.crop)).or_default() += 1;
                    let at = words.get(t.first as usize).map_or(shot.start, |w| w.at);
                    if reach(t.kind, t.crop) == 0 {
                        far = at;
                    } else {
                        most = most.max(at - far);
                    }
                    last = Some(*t);
                }
            }
            assert!(n >= 12 && most < 12.5, "{artist} {id}: {n} pictures, no face for {most:.1} s");
        }
        // All of them are used, none for most of it.
        let all: usize = kinds.values().sum();
        assert!(kinds.len() >= 12 && kinds.values().all(|k| k * 100 < all * 24), "{kinds:?}");
    }
}
