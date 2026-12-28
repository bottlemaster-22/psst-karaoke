//! What is thrown in round a line: ad-libs and backing vocals, each word on a strip of card of
//! its own, stuck where the picture has room for it while it is sung.

use std::sync::Arc;

use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

use super::{
    apart::{contrast, BLACK, BONE},
    letters::{Make, Word as Cut},
    motion::{either, rand},
    sight::{point, Solids},
    staging::{swells, Stager, DEG},
    station::{Carry, Come, Finish, Go, Piece, Plate, Station},
    world::luma,
};
use crate::{
    kinetic::film::{Fx, Look, Shot, Tie, Word},
    space::{Camera, Stuff},
    tongue,
};

/// The corners of something flat in the picture, in halves of its height from its middle.
type Quad = [Vec2; 4];

/// How far apart two of them are; below 0 they lie over each other.
fn gap(a: &Quad, b: &Quad) -> f32 {
    let bounds = |q: &Quad| q.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
    let ((a0, a1), (b0, b1)) = (bounds(a), bounds(b));
    let rough = (b0 - a1).max(a0 - b1).max_element();
    if rough > 0.0 {
        return rough;
    }
    let mut most = f32::MIN;
    for (p, q) in [(a, b), (b, a)] {
        for i in 0..4 {
            let side = p[(i + 1) % 4] - p[i];
            if side.length_squared() < 1e-9 {
                continue;
            }
            let n = side.perp().normalize();
            let along = |q: &Quad| q.iter().map(|c| c.dot(n)).fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)));
            let ((p0, p1), (q0, q1)) = (along(p), along(q));
            most = most.max((q0 - p1).max(p0 - q1));
        }
    }
    most
}

fn area(c: &[Vec2]) -> f32 {
    (0..c.len()).map(|i| c[i].perp_dot(c[(i + 1) % c.len()])).sum::<f32>().abs() * 0.5
}

/// How much of `b` lies under `a`.
fn covered(a: &Quad, b: &Quad) -> f32 {
    let around = a.iter().copied().sum::<Vec2>() * 0.25;
    let mut left = b.to_vec();
    for i in 0..4 {
        let (from, to) = (a[i], a[(i + 1) % 4]);
        let mut n = (to - from).perp();
        if n.dot(around - from) < 0.0 {
            n = -n;
        }
        let mut next = Vec::with_capacity(8);
        for k in 0..left.len() {
            let (p, q) = (left[k], left[(k + 1) % left.len()]);
            let (dp, dq) = ((p - from).dot(n), (q - from).dot(n));
            if dp >= 0.0 {
                next.push(p);
            }
            if (dp > 0.0) != (dq > 0.0) && (dp - dq).abs() > 1e-9 {
                next.push(p + (q - p) * (dp / (dp - dq)));
            }
        }
        left = next;
        if left.len() < 3 {
            return 0.0;
        }
    }
    area(&left)
}

fn flat(camera: &Camera, aspect: f32, corners: [Vec3; 4]) -> Option<Quad> {
    let mut q = [Vec2::ZERO; 4];
    for (to, c) in q.iter_mut().zip(corners) {
        let (x, y, z) = camera.project(c, aspect);
        if z <= 0.25 {
            return None;
        }
        *to = Vec2::new(x * aspect, y);
    }
    Some(q)
}

/// The front and the back of a word as they are seen, bit by bit when it is bent.
fn outline(p: &Piece, m: &Mat4, camera: &Camera, aspect: f32, out: &mut Vec<Quad>) {
    let n = if p.bend == 0.0 { 1 } else { 4 };
    let wide = swells(p.fx);
    for k in 0..n {
        let [a, b] = [k, k + 1].map(|k| (k as f32 / n as f32 * 2.0 - 1.0) * wide);
        for z in [0.0, -p.deep] {
            let corners = [[a, -1.0], [b, -1.0], [b, 1.0], [a, 1.0]].map(|[x, y]| m.transform_point3(point(p, x, y, z)));
            out.extend(flat(camera, aspect, corners));
        }
    }
}

/// What is in the picture at one moment while something thrown in is on.
struct Moment {
    t: f32,
    camera: Camera,
    carry: Carry,
    words: Vec<Quad>,
    /// Glass, and words painted on the ground.
    rest: Vec<Quad>,
}

/// Words thrown in that belong together, cut and measured in heights of a capital.
struct Phrase {
    words: Vec<(Word, Arc<Cut>)>,
    /// Row by row: which word, and where its strip begins and ends.
    rows: Vec<Vec<(usize, f32, f32)>>,
    wide: f32,
    high: f32,
    /// Units to the em, for capitals one unit high.
    em: f32,
}

/// A strip round its word, in heights of a capital.
const HIGH: f32 = 1.72;
const PAD: f32 = 0.42;
const BETWEEN: f32 = 0.14;

/// One that has been stuck on: its pieces, and when they came.
struct Stuck {
    pieces: std::ops::Range<usize>,
    on: f32,
}

impl Stager<'_> {
    /// Whether anything is thrown in round the line.
    pub(super) fn thrown_in(&self) -> bool {
        !self.shot.adlibs.is_empty() || !self.shot.answers() && self.shot.words.iter().any(|w| w.aside)
    }

    /// Sticks what is thrown in round a line that is set otherwise, `until` the next begins.
    pub fn throw_in(&mut self, st: &mut Station, until: f32) {
        if !self.thrown_in() || st.words().next().is_none() {
            return;
        }
        let phrases = phrases(self.shot, |a, b| st.cuts(a, b));
        let solids = Solids::of(st, self.kit);
        let mut stuck: Vec<Stuck> = Vec::new();
        let mut last: Option<Vec2> = None;
        // Where there is no room for a phrase there may be for the halves of it.
        let mut waiting: Vec<Vec<Word>> = phrases.into_iter().rev().collect();
        let mut k = 0;
        while let Some(mut words) = waiting.pop() {
            k += 1;
            let Some(phrase) = self.cut_out(words.clone()) else { continue };
            if !self.stick(st, &phrase, k, until, &solids, &mut stuck, &mut last) && words.len() > 1 {
                waiting.push(words.split_off(words.len() / 2));
                waiting.push(words);
            }
        }
    }

    /// Cuts the letters of a phrase and lays its strips in rows.
    fn cut_out(&mut self, words: Vec<Word>) -> Option<Phrase> {
        let face = self.style.small;
        let sizes = self.letters.sizes(self.text, face);
        let em = 1.0 / sizes.cap;
        let words: Vec<(Word, Arc<Cut>)> = words
            .into_iter()
            .filter_map(|w| {
                let cut = self.letters.word(self.text, face, &w.text.to_uppercase())?;
                Some((w, cut))
            })
            .collect();
        if words.is_empty() {
            return None;
        }
        // As wide as leaves room for the line itself.
        let most = if self.tall() { 9.0 } else { 17.0 };
        let mut rows: Vec<Vec<(usize, f32, f32)>> = vec![Vec::new()];
        let mut x = 0.0;
        for (i, (w, cut)) in words.iter().enumerate() {
            let wide = cut.width() * em + PAD * 2.0;
            let tied = w.tie != Tie::Free;
            if x > 0.0 && x + BETWEEN + wide > most {
                rows.push(Vec::new());
                x = 0.0;
            }
            if x > 0.0 && !tied {
                x += BETWEEN;
            }
            rows.last_mut()?.push((i, x, x + wide));
            x += wide;
        }
        let wide = rows.iter().filter_map(|r| r.last()).map(|r| r.2).fold(0.0, f32::max);
        if tongue::leftward(&words.iter().map(|w| w.0.text.as_str()).collect::<String>()) {
            for s in rows.iter_mut().flatten() {
                (s.1, s.2) = (wide - s.2, wide - s.1);
            }
        }
        let high = rows.len() as f32 * (HIGH + BETWEEN) - BETWEEN;
        Some(Phrase { words, rows, wide, high, em })
    }

    fn moment(&self, st: &Station, t: f32) -> Moment {
        let camera = st.pose(t, self.aspect).camera();
        let carry = st.carry(t, self.aspect);
        let (mut words, mut rest) = (Vec::new(), Vec::new());
        for p in &st.pieces {
            // A little ahead: what is about to land has its place as well.
            if p.plate.is_some() || t < p.on - 0.16 || t >= st.until(p) {
                continue;
            }
            let Some(m) = carry.of(p.level) else { continue };
            if p.of != usize::MAX || p.life.is_some() {
                outline(p, &m, &camera, self.aspect, &mut words);
            } else if rest.len() < 60 {
                outline(p, &m, &camera, self.aspect, &mut rest);
            }
        }
        // Whoever sings has her face and her arms free.
        for (_, own) in st.share.iter().flat_map(|s| s.own.iter().flatten()) {
            let (mid, half) = ((own[0] + own[2]) * 0.5, (own[2] - own[0]) * 0.3);
            let foot = if st.share.is_some_and(|s| s.behind) { 0.2 } else { own[1] };
            words.push([[-half, foot], [half, foot], [half, own[3]], [-half, own[3]]].map(|[x, y]| Vec2::new((mid + x) * self.aspect, y)));
        }
        for p in st.places.iter().filter(|p| st.home && t >= p.from && t < p.to) {
            if let Some([l, b, r, u]) = p.seen(&camera, self.aspect) {
                words.push([[l, b], [r, b], [r, u], [l, u]].map(|[x, y]| Vec2::new(x * self.aspect, y)));
            }
        }
        Moment { t, camera, carry, words, rest }
    }

    /// Finds a phrase its place and sticks it there. Returns false when there is none.
    #[allow(clippy::too_many_arguments)]
    fn stick(&mut self, st: &mut Station, phrase: &Phrase, k: u32, until: f32, solids: &Solids, stuck: &mut Vec<Stuck>, last: &mut Option<Vec2>) -> bool {
        let r = |i: u32| rand(self.seed ^ 0xA51D, k * 16 + i);
        let soft = matches!(self.film.look, Look::Dream | Look::Editorial | Look::Film);
        let come = if soft || self.calm { Come::Fade } else { [Come::Hit, Come::Hit, Come::Swing, Come::Slam][(r(0) * 4.0) as usize % 4] };
        let first = &phrase.words[0].0;
        let end = phrase.words[phrase.words.len() - 1].0.clone();
        // Right before the camera cuts away it comes with the new picture instead.
        let cut = st.looks.iter().skip(1).find(|l| l.cut && l.at > first.at - 0.05 && l.at < first.at + 0.3).map(|l| l.at + 0.01);
        let on = cut.unwrap_or(first.at - 0.05).max(self.shot.start);
        let sung = end.at.max(on);
        let gone = (sung + end.hold.clamp(0.2, 0.6) + 0.9).min(until - 0.02);
        if gone < on + 0.2 {
            return true;
        }
        let steps = (((gone - on - 0.04) / 0.18).ceil() as usize).clamp(1, 16);
        let moments: Vec<Moment> = (0..=steps).map(|i| self.moment(st, on + 0.04 + (gone - on - 0.04) * i as f32 / steps as f32)).collect();
        let now = &moments[0];
        let level = match now.carry {
            Carry::Dive { level, .. } => level as u8,
            _ => 0,
        };
        let Some(back) = now.carry.of(level).map(|m| m.inverse()) else { return true };
        // The word it comes after, and how large those there are.
        let there: Vec<&Piece> = st.words().filter(|p| p.level == level && p.on < on + 0.6 && st.until(p) > on + 0.1).collect();
        let Some(host) = there.iter().filter(|p| p.sung <= on + 0.1).max_by(|a, b| a.sung.total_cmp(&b.sung)).or(there.first()) else { return true };
        let eye = back.transform_point3(now.camera.eye);
        let ahead = back.transform_vector3(now.camera.axes()[2]).normalize_or(Vec3::NEG_Z);
        let away = |p: Vec3| (p - eye).dot(ahead);
        let far = away(host.middle()).max(1.6);
        let large = {
            let mut own: Vec<f32> = there.iter().map(|p| p.word.height() * p.size * p.place.y_axis.truncate().length() / away(p.middle()).max(1.0)).collect();
            own.sort_by(f32::total_cmp);
            own[own.len() / 2] / now.camera.spread
        };
        // Large enough for when the camera has backed off as well.
        let shrinks = moments
            .iter()
            .filter_map(|m| {
                let at = m.carry.of(level)?.transform_point3(host.middle());
                let away = (at - m.camera.eye).dot(m.camera.axes()[2]) * m.camera.spread;
                Some(away / (far * now.camera.spread))
            })
            .fold(1.0, f32::max);
        let cap = (large * 0.32).clamp(0.076, 0.112) * shrinks.min(1.6) * (self.aspect * 0.9).clamp(0.66, 1.0);
        let answers = first.at > host.sung;
        let want = host_quad(host, now, self.aspect).map(|q| q.iter().copied().sum::<Vec2>() * 0.25).unwrap_or_default();

        let mut best: Option<(f32, Mat4, f32, f32)> = None;
        // Room for it as it is; with what was stuck on before out of the way; smaller; over
        // the edge of something large.
        for (attempt, small, over) in [(0, 1.0, false), (1, 1.0, false), (2, 0.76, false), (3, 0.9, true)] {
            let others: Vec<Vec<Quad>> = moments
                .iter()
                .map(|m| {
                    let mut out = Vec::new();
                    for s in stuck.iter().filter(|s| attempt == 0 || s.on > on - 0.45) {
                        for p in st.pieces[s.pieces.clone()].iter().filter(|p| m.t >= p.on - 0.05 && m.t < p.off) {
                            if let Some(c) = m.carry.of(p.level) {
                                out.extend(flat(&m.camera, self.aspect, p.corners().map(|v| c.transform_point3(v))));
                            }
                        }
                    }
                    out
                })
                .collect();
            // How large a capital is in the line's own frame there.
            let unit = |at: Vec3| cap * small * now.camera.spread * away(at).max(1.0);
            let mut tries: Vec<(Mat4, f32, f32)> = Vec::new();
            // Flush with a word, on its plane.
            for p in &there {
                let to = (eye - p.middle()).normalize_or(Vec3::Z);
                let square = p.place.z_axis.truncate().normalize_or(Vec3::Z).dot(to);
                if p.bend != 0.0 || square < 0.5 {
                    continue;
                }
                let own = p.place.x_axis.truncate().length().max(1e-4);
                let u = unit(p.middle()) / own;
                let (w, h) = (p.word.width() * p.size * 0.5 * swells(p.fx), p.word.height() * p.size * 0.5);
                let (a, b, g) = (phrase.wide * 0.5 * u, phrase.high * 0.5 * u, 0.5 * u);
                let spots = [
                    (-w + a, h + b + g, false),
                    (w - a, h + b + g, false),
                    (-w + a, -h - b - g, true),
                    (w - a, -h - b - g, true),
                    (w + a + g, h - b, true),
                    (w + a + g, 0.0, true),
                    (w + a + g, -h + b, true),
                    (-w - a - g, h - b, false),
                    (-w - a - g, 0.0, false),
                    (-w - a - g, -h + b, false),
                ];
                for (x, y, after) in spots {
                    let m = p.place * Mat4::from_translation(Vec3::new(x, y, 0.3 * u)) * Mat4::from_scale(Vec3::splat(1.0 / own));
                    tries.push((m, u * own, if after == answers { 0.0 } else { 0.1 }));
                }
            }
            // Anywhere, square to the lens and nearer than the words.
            let near = there.iter().map(|p| away(p.middle())).fold(far, f32::min).max(2.4) * 0.9;
            let turn = {
                let [right, up, fwd] = now.camera.axes().map(|v| back.transform_vector3(v).normalize_or(Vec3::X));
                Mat4::from_mat3(Mat3::from_cols(right, up, -fwd))
            };
            for iy in 0..11 {
                for ix in 0..15 {
                    let at = Vec2::new((ix as f32 / 7.0 - 1.0) * self.aspect * 0.9, iy as f32 / 5.0 - 1.0) * Vec2::new(1.0, 0.86);
                    let [right, up] = [turn.x_axis, turn.y_axis].map(|v| v.truncate());
                    let place = eye + ahead * near + (right * at.x + up * at.y) * now.camera.spread * near;
                    tries.push((Mat4::from_translation(place) * turn, unit(place), 0.45));
                }
            }
            for (m, u, extra) in tries {
                let half = Vec2::new(phrase.wide, phrase.high) * 0.5 * u;
                let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]| m.transform_point3(Vec3::new(x * half.x, y * half.y, 0.0)));
                let mut lasts = 0;
                let mut under = 0.0f32;
                let mut middle = Vec2::ZERO;
                let mut cost = extra;
                for (i, moment) in moments.iter().enumerate() {
                    let Some(c) = moment.carry.of(level) else { break };
                    let Some(q) = flat(&moment.camera, self.aspect, corners.map(|v| c.transform_point3(v))) else { break };
                    if q.iter().any(|c| c.x.abs() > self.aspect * 0.955 || c.y < -0.9 || c.y > 0.93) || others[i].iter().any(|o| gap(&q, o) < 0.02) {
                        break;
                    }
                    if over {
                        let on: f32 = moment.words.iter().map(|w| covered(&q, w) / area(w).max(1e-4)).fold(0.0, f32::max);
                        if on > 0.17 {
                            break;
                        }
                        under = under.max(on);
                    } else if moment.words.iter().any(|w| gap(&q, w) < 0.014) {
                        break;
                    }
                    if i == 0 {
                        middle = q.iter().copied().sum::<Vec2>() * 0.25;
                        cost += 0.8 * moment.rest.iter().map(|w| covered(&q, w)).sum::<f32>() / area(&q).max(1e-4);
                    }
                    lasts = i + 1;
                }
                if lasts == 0 {
                    continue;
                }
                let stays = moments[lasts - 1].t;
                if stays < (sung + 0.24).min(gone - 0.02) {
                    continue;
                }
                cost += 1.2 * (gone - stays) / (gone - on).max(0.1) + 6.0 * under;
                cost += 0.32 * middle.distance(want) + if last.is_some_and(|l| l.distance(middle) < 0.3) { 0.22 } else { 0.0 };
                cost += 0.1 * rand(self.seed ^ 0x57, k * 512 + (middle.x * 9.0) as i32 as u32 * 31 + (middle.y * 9.0) as i32 as u32);
                if best.as_ref().is_some_and(|b| b.0 <= cost) {
                    continue;
                }
                // Not behind a step or a block, nor under the letters of another word.
                let points = corners.map(|c| c.lerp(m.w_axis.truncate(), 0.12)).into_iter().chain([m.w_axis.truncate()]);
                if points.into_iter().any(|p| [0, lasts - 1].into_iter().any(|i| {
                    let own = moments[i].carry.of(level).map(|c| c.inverse()).unwrap_or(Mat4::IDENTITY);
                    solids.between(moments[i].t, own.transform_point3(moments[i].camera.eye), p)
                })) {
                    continue;
                }
                best = Some((cost, m, u, if lasts == moments.len() { f32::MAX } else { stays }));
            }
            if best.is_some() {
                if attempt > 0 {
                    // Those in the way are done with.
                    for s in stuck.iter().filter(|s| s.on <= on - 0.45) {
                        for p in &mut st.pieces[s.pieces.clone()] {
                            p.off = p.off.min(on - 0.02);
                        }
                    }
                }
                break;
            }
        }
        let Some((_, m, u, stays)) = best else { return false };
        if let Some(q) = flat(&now.camera, self.aspect, [m.w_axis.truncate(); 4].map(|v| now.carry.of(level).unwrap_or(Mat4::IDENTITY).transform_point3(v))) {
            *last = Some(q[0]);
        }
        // Until the line is over, or before something else wants the place.
        let (off, go) = if stays < f32::MAX {
            match st.looks.iter().skip(1).find(|l| l.cut && l.at > stays && l.at <= stays + 0.4) {
                Some(l) => (l.at, Go::Cut),
                None => (stays, Go::Fold),
            }
        } else if gone >= until - 0.05 {
            (f32::MAX, Go::Stay)
        } else {
            (gone, Go::Fold)
        };
        let (card, print) = self.card(st, on);
        let from = st.pieces.len();
        let n = phrase.rows.len() as f32;
        for (row, strips) in phrase.rows.iter().enumerate() {
            let y = ((n - 1.0) * 0.5 - row as f32) * (HIGH + BETWEEN) * u;
            // Rows end where the phrase does when it stands to the left of its word.
            for &(i, a, b) in strips {
                let (w, cut) = &phrase.words[i];
                let x = ((a + b) * 0.5 - phrase.wide * 0.5) * u;
                let lean = if soft || self.calm { 0.0 } else { either(self.seed, k * 40 + i as u32) * 1.7 * DEG };
                // The word sits in its strip as its capitals do.
                let rise = (cut.mid().y * phrase.em - 0.5) * u;
                let half = Vec2::new((b - a) * 0.5 * u, HIGH * 0.5 * u);
                st.pieces.push(Piece {
                    word: cut.clone(),
                    of: usize::MAX,
                    place: m * Mat4::from_translation(Vec3::new(x, y, i as f32 * 0.012 * u)) * Mat4::from_quat(Quat::from_rotation_z(lean)) * Mat4::from_translation(Vec3::Y * rise),
                    size: phrase.em * u,
                    deep: 0.03 * u,
                    finish: print,
                    sung: w.at.max(on),
                    on: (w.at - 0.05).max(on),
                    hold: w.hold,
                    off,
                    come,
                    go,
                    fx: Fx::None,
                    life: None,
                    strong: false,
                    bend: 0.0,
                    trail: (0, Vec3::ZERO),
                    away: Vec3::ZERO,
                    drift: Vec3::ZERO,
                    level,
                    ghost: 0.0,
                    plate: Some(Plate {
                        low: Vec2::new(-half.x, -half.y - rise),
                        high: Vec2::new(half.x, half.y - rise),
                        deep: 0.12 * u,
                        color: card,
                    }),
                    seed: self.seed ^ (900 + k * 40 + i as u32),
                });
            }
        }
        stuck.push(Stuck { pieces: from..st.pieces.len(), on });
        true
    }

    /// The card things thrown in are printed on, and the print: loud against the ground, and
    /// not in the colour of the words.
    fn card(&self, st: &Station, t: f32) -> ([f32; 3], Finish) {
        let own = &self.tones;
        let word = self.style.word.face;
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.06);
        // The ground, the one it plays against, and the blocks the words are on.
        let mut grounds = vec![own.ground];
        grounds.extend(self.apart.map(|a| a.1.ground));
        for p in st.props.iter().filter(|p| !p.how.clear && p.on <= t && p.off > t && p.body.mat[0] == Stuff::Matte as u32 as f32) {
            let c = [p.body.color[0], p.body.color[1], p.body.color[2]];
            if grounds.len() < 8 && !grounds.iter().any(|g| near(*g, c)) {
                grounds.push(c);
            }
        }
        let stands = |c: [f32; 3]| grounds.iter().map(|g| contrast(c, *g)).fold(f32::MAX, f32::min);
        let options = [own.pop, own.pop2, own.deco, BONE, BLACK];
        let color = options
            .into_iter()
            .find(|c| stands(*c) >= 1.9 && !near(*c, word))
            .or_else(|| options.into_iter().filter(|c| !near(*c, word)).max_by(|a, b| stands(*a).total_cmp(&stands(*b))))
            .unwrap_or(BLACK);
        // Black on what is light, and on black the song's own colour.
        let face = if contrast(BLACK, color) >= 5.0 {
            BLACK
        } else if luma(color) < 0.03 {
            [own.pop, own.deco, own.pop2].into_iter().find(|c| contrast(*c, color) >= 4.5).unwrap_or(BONE)
        } else {
            BONE
        };
        let print = Finish {
            face,
            side: face,
            stuff: Stuff::Matte,
            gloss: 0.0,
            keep: 0.97,
            glow: 0.0,
            make: Make::Flat,
        };
        (color, print)
    }
}

fn host_quad(host: &Piece, now: &Moment, aspect: f32) -> Option<Quad> {
    let m = now.carry.of(host.level)?;
    flat(&now.camera, aspect, host.corners().map(|c| m.transform_point3(c)))
}

/// Everything thrown into a line, by what belongs together: cut where a bracket closes, where
/// there is a rest, and where the camera `cuts` away between two moments.
fn phrases(shot: &Shot, cuts: impl Fn(f32, f32) -> bool) -> Vec<Vec<Word>> {
    /// The most words in one place.
    const MOST: usize = 5;
    let mut out: Vec<Vec<Word>> = Vec::new();
    let own: Vec<&Word> = shot.words.iter().filter(|w| w.aside && !shot.answers()).collect();
    for list in [own, shot.adlibs.iter().collect()] {
        let mut on = false;
        for word in list {
            let goes_on = on
                && out.last().is_some_and(|p| {
                    let last = &p[p.len() - 1];
                    let rest = word.at - last.at;
                    (0.0..0.7 + last.hold.min(0.6)).contains(&rest) && p.len() < MOST && !word.text.starts_with(['(', '（']) && !last.text.ends_with([')', '）']) && !cuts(last.at, word.at)
                });
            match out.last_mut() {
                Some(p) if goes_on => p.push(word.clone()),
                _ => out.push(vec![word.clone()]),
            }
            on = true;
        }
    }
    out.sort_by(|a, b| a[0].at.total_cmp(&b[0].at));
    // Short ones right after each other, "hey" and "hey", are one.
    let mut joined: Vec<Vec<Word>> = Vec::new();
    for p in out {
        let on = joined.last().is_some_and(|q| {
            let last = &q[q.len() - 1];
            (0.0..0.8).contains(&(p[0].at - last.at)) && q.len() + p.len() <= 4 && !cuts(last.at, p[0].at)
        });
        match joined.last_mut() {
            Some(q) if on => q.extend(p),
            _ => joined.push(p),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        kinetic::{
            show::{apart, cast::cast, ground, kit, letters::Letters, staging::audition, tests::film_of, tones, world, Staging, World},
            FONT_FILES,
        },
        text::TextEngine,
    };

    /// Whatever is thrown in, in any world and staging and window: in the picture, clear of the
    /// words and of what else was thrown in, for as long as it is on.
    #[test]
    fn what_is_thrown_in_has_a_place_of_its_own() {
        let film = film_of(
            &[
                "Paper lanterns (lanterns) over the canal tonight (tonight, tonight)",
                "(Hey, hey) I kept your number in a coat (in a coat) I never wear",
                "Seven seconds (seven) till the light (till the light, yeah)",
                "(Okay, okay)",
                "Every window burning (burning) like a flare (like a flare)",
                "Hey (hey) hey (hey) hey (hey) hey (hey) louder (louder)",
                "Silver engines humming in the dark (dark, dark, dark)",
                "You said the river (oh) always finds the park (I know, I know)",
                "Hold me",
            ],
            "Nobody Yet",
        );
        let mut text = TextEngine::with_fonts(&FONT_FILES);
        let mut letters = Letters::default();
        let kit = kit::tests::kit();
        let cast = cast(&film);
        let (mut bad, mut all, mut on) = (Vec::new(), 0, 0);
        for aspect in [0.6, 1.33, 1.78] {
            for (world, staging) in Staging::ALL.into_iter().filter(|s| !s.fixed()).flat_map(|s| [(World::Studio, s), (World::City, s)]) {
                let tones = tones(world, &film, &film.shots[1], None);
                for (i, shot) in film.shots.iter().enumerate().filter(|(i, _)| !cast.parts[*i].staging.fixed()) {
                    let part = &cast.parts[i];
                    let until = film.shots.get(i + 1).map_or(film.duration, |s| s.start);
                    let apart = (staging.apart() || i % 3 == 0).then(|| ground(&film, world, shot, tones, i as u8, 7));
                    let (tones, style) = match &apart {
                        Some((paint, other)) => {
                            let own = apart::tones(paint, other);
                            (own, apart::style(world::style(World::Studio, &film, &own, part.seed, 0.5), paint, other, i % 2 == 0, part.seed))
                        }
                        None => (tones, world::style(world, &film, &tones, part.seed, 0.5)),
                    };
                    let mut stager = Stager {
                        film: &film,
                        shot,
                        text: &mut text,
                        letters: &mut letters,
                        kit: &kit,
                        style,
                        aspect,
                        seed: part.seed,
                        key: part.key,
                        tones,
                        apart,
                        covered: i % 2 == 0,
                        steady: false,
                        calm: false,
                        world,
                        share: None,
                        plan: None,
                    };
                    let (mut st, set) = audition(&mut stager, staging, world, until);
                    stager.throw_in(&mut st, until);
                    let strips: Vec<&Piece> = st.pieces.iter().filter(|p| p.plate.is_some()).collect();
                    all += shot.adlibs.len() + if shot.answers() { 0 } else { shot.words.iter().filter(|w| w.aside).count() };
                    on += strips.len();
                    let mut t = shot.start;
                    while t < until - 0.03 {
                        let now = stager.moment(&st, t);
                        let there: Vec<Quad> = strips
                            .iter()
                            .filter(|p| t >= p.on && t < p.off)
                            .filter_map(|p| {
                                let m = now.carry.of(p.level)?;
                                flat(&now.camera, aspect, p.corners().map(|c| m.transform_point3(c)))
                            })
                            .collect();
                        for (k, q) in there.iter().enumerate() {
                            let out = q.iter().any(|c| c.x.abs() > aspect || c.y.abs() > 1.0);
                            let over = now.words.iter().map(|w| covered(q, w) / area(w).max(1e-4)).fold(0.0, f32::max);
                            // Strips of one phrase stand side by side, a little askew.
                            let double = there[k + 1..].iter().any(|o| covered(q, o) > 0.12 * area(o));
                            if out || over > 0.25 || double {
                                bad.push(format!("{world:?} {set:?} at {aspect}: line {i} at {:.2}: out {out}, over {over:.2}, double {double}", t - shot.start));
                            }
                        }
                        t += 0.1;
                    }
                }
            }
        }
        assert!(bad.len() < all / 100, "{} of {all}:\n{}", bad.len(), bad[..bad.len().min(40)].join("\n"));
        assert!(on * 100 >= all * 93, "{on} of {all} found a place");
    }

    #[test]
    fn what_belongs_together_stays_together() {
        let film = film_of(&["Bring the radio (radio, oh yeah) and the records", "(Okay, okay)", "Hey (hey) hey (hey) sing it (sing it)", "Hold me"], "Nobody Yet");
        let said = |i: usize| -> Vec<Vec<String>> {
            let shot = film.shots.iter().filter(|s| s.words.iter().any(|w| w.aside) || !s.adlibs.is_empty()).nth(i).expect("a line with something thrown in");
            phrases(shot, |_, _| false).into_iter().map(|p| p.into_iter().map(|w| w.text).collect()).collect()
        };
        assert_eq!(said(0), [vec!["(radio,", "oh", "yeah)"], vec!["(Okay,", "okay)"]]);
        assert_eq!(said(1).concat().len(), 4);
        // The camera cuts between any two of them.
        let shot = film.shots.iter().find(|s| s.words.iter().any(|w| w.aside)).unwrap();
        assert!(phrases(shot, |_, _| true).iter().all(|p| p.len() == 1));
    }

    fn quad(x: f32, y: f32, w: f32, h: f32, turn: f32) -> Quad {
        [[-w, -h], [w, -h], [w, h], [-w, h]].map(|[a, b]| Vec2::new(x, y) + Vec2::from_angle(turn).rotate(Vec2::new(a, b)))
    }

    #[test]
    fn things_beside_each_other_do_not_touch() {
        let a = quad(0.0, 0.0, 1.0, 0.2, 0.0);
        assert!((gap(&a, &quad(0.0, 0.5, 1.0, 0.2, 0.0)) - 0.1).abs() < 1e-4);
        assert!(gap(&a, &quad(0.5, 0.3, 1.0, 0.2, 0.0)) < 0.0);
        // Two long words side by side on a slant: their boxes meet, they do not.
        let (b, c) = (quad(0.0, 0.0, 1.0, 0.1, 0.5), quad(-0.15, 0.27, 1.0, 0.1, 0.5));
        assert!(gap(&b, &c) > 0.05, "{}", gap(&b, &c));
        assert!((covered(&a, &quad(0.0, 0.0, 0.5, 0.1, 0.0)) - 0.2).abs() < 1e-4);
        assert!((covered(&a, &quad(1.0, 0.0, 0.5, 0.1, 0.0)) - 0.1).abs() < 1e-4);
        assert_eq!(covered(&a, &quad(3.0, 0.0, 0.5, 0.1, 0.0)), 0.0);
        assert!((area(&quad(0.3, 0.2, 0.5, 0.1, 0.7)) - 0.2).abs() < 1e-4);
    }
}
