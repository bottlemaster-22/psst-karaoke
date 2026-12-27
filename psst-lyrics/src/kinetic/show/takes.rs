//! What plays while nobody sings: the place itself with the camera on the move in it, the
//! artist's photographs, the record turning, plates to fly through on the beat, the song's
//! name in rows. The director cuts from one to the next on the bars.

use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    apart::{contrast, cut, paints, Paint, BONE},
    cast::World,
    kit::HOLE,
    letters::Make,
    motion::{either, lerp, rand},
    singers::{self, Place},
    staging::{angle, crop, title_words, Stager, DEG},
    station::{Come, Go, Look, Piece, Prop, Station},
    world::{luma, mix, mul},
};
use crate::{
    kinetic::film::{Fx, Look as Style, Mood},
    space::{Act, Body, How, MeshId, Stuff},
};

/// One way through a place, in its own frame.
struct Way {
    /// The middle of what is looked at first, and half its height.
    at: [f32; 3],
    high: f32,
    /// How the camera is turned as it starts and as it ends: left, up, rolled, in degrees.
    from: [f32; 3],
    to: [f32; 3],
    /// Its lens at both ends.
    lens: [f32; 2],
    /// How far it goes in a second.
    go: [f32; 3],
}

macro_rules! ways {
    ($(($at:expr, $high:expr, $from:expr, $to:expr, $lens:expr, $go:expr)),+ $(,)?) => {
        &[$(Way { at: $at, high: $high, from: $from, to: $to, lens: $lens, go: $go }),+]
    };
}

/// The ways through each place: low and fast along it, down from above, round what is there,
/// looking up; and with a lens that opens while the camera backs off.
fn ways(world: World) -> &'static [Way] {
    match world {
        World::Studio => ways![
            ([0.0, 2.0, 0.0], 2.6, [-46.0, 8.0, -4.0], [30.0, 2.0, 3.0], [0.85, 0.85], [0.0, 0.0, -1.0]),
            ([0.0, 1.2, 0.0], 1.3, [-10.0, 8.0, -5.0], [12.0, 10.0, 5.0], [1.0, 1.0], [0.0, 0.0, -5.0]),
            ([0.0, 1.0, 0.0], 5.0, [30.0, -48.0, 12.0], [-20.0, -34.0, -8.0], [0.6, 0.6], [0.0, 0.0, -1.0]),
        ],
        World::City => ways![
            ([0.0, 1.5, 0.0], 1.7, [-14.0, 7.0, -5.0], [10.0, 10.0, 4.0], [1.0, 1.0], [0.0, 0.0, -6.5]),
            ([0.0, 5.5, 0.0], 3.6, [16.0, -26.0, 4.0], [-6.0, 2.0, -2.0], [0.85, 0.85], [0.0, -1.4, -3.0]),
            ([0.0, 7.0, 0.0], 3.0, [-30.0, 44.0, -16.0], [24.0, 38.0, 14.0], [1.0, 1.0], [0.0, 0.0, -2.5]),
            ([0.0, 4.0, 0.0], 3.6, [0.0, 4.0, 0.0], [4.0, 8.0, 3.0], [0.34, 1.1], [0.0, 0.0, 0.0]),
        ],
        World::Tunnel => ways![
            ([0.0, 1.6, 0.0], 1.6, [-8.0, 3.0, -26.0], [8.0, -2.0, 22.0], [1.0, 1.1], [0.0, 0.0, -9.0]),
            ([0.0, 1.9, 0.0], 1.9, [18.0, 9.0, 30.0], [-12.0, -4.0, -16.0], [0.9, 0.9], [0.0, 0.0, -7.0]),
            ([0.0, 1.8, 0.0], 2.4, [0.0, 0.0, 12.0], [0.0, 0.0, -14.0], [0.32, 1.15], [0.0, 0.0, -2.0]),
        ],
        World::Room => ways![
            ([0.0, 2.0, 0.0], 2.4, [-28.0, 4.0, -3.0], [22.0, 8.0, 3.0], [0.8, 0.8], [0.8, 0.0, 0.0]),
            ([0.0, 0.9, 0.0], 1.2, [30.0, 10.0, 6.0], [-12.0, 3.0, -2.0], [0.9, 0.9], [0.0, 0.0, -0.8]),
        ],
        World::Water => ways![
            ([0.0, 1.1, 0.0], 1.1, [-7.0, 2.0, -3.0], [6.0, 5.0, 3.0], [0.95, 0.95], [0.0, 0.0, -6.5]),
            ([0.0, 2.8, 0.0], 3.0, [-10.0, 2.0, 0.0], [5.0, 2.0, 0.0], [0.36, 0.36], [1.5, 0.0, 0.0]),
            ([0.0, 4.5, 0.0], 3.6, [14.0, -22.0, -5.0], [-6.0, 1.0, 2.0], [0.8, 0.8], [0.0, -1.2, -2.0]),
        ],
        World::Stage => ways![
            ([0.0, 2.8, 0.0], 3.0, [-34.0, 14.0, -9.0], [14.0, 6.0, 4.0], [0.95, 0.95], [1.0, 0.0, -1.0]),
            ([0.0, 5.0, 0.0], 3.5, [22.0, 34.0, 12.0], [-22.0, 22.0, -8.0], [0.9, 0.9], [0.0, 0.0, -0.6]),
            ([0.0, 2.4, 0.0], 4.0, [6.0, 3.0, 0.0], [-4.0, 6.0, 2.0], [0.4, 0.95], [0.0, 0.0, 0.0]),
            ([0.0, 4.6, 0.0], 5.0, [38.0, -20.0, 7.0], [4.0, -6.0, -3.0], [0.8, 0.8], [-1.0, -0.6, 0.0]),
        ],
        World::Wall => ways![
            ([0.0, 0.0, 0.0], 2.4, [44.0, 4.0, -6.0], [30.0, -3.0, 5.0], [0.72, 0.72], [-4.5, 0.0, 0.0]),
            ([0.0, 0.0, 0.0], 5.0, [-20.0, -6.0, 9.0], [14.0, 6.0, -6.0], [0.6, 0.6], [2.5, 0.8, 0.0]),
            ([0.0, 0.0, 0.0], 3.2, [-12.0, 34.0, -14.0], [10.0, 18.0, 6.0], [0.8, 0.8], [0.0, 3.0, 0.0]),
        ],
        World::Blocks => ways![
            ([0.0, 3.0, 0.0], 2.0, [-12.0, -12.0, -8.0], [14.0, -3.0, 7.0], [1.0, 1.0], [0.0, 0.0, -6.5]),
            ([0.0, 0.5, 0.0], 6.5, [-40.0, -54.0, -16.0], [20.0, -40.0, 10.0], [0.6, 0.6], [0.0, 0.0, 0.0]),
            ([0.0, 1.6, 0.0], 1.5, [18.0, 12.0, 6.0], [-10.0, 16.0, -5.0], [1.0, 1.0], [0.0, 0.0, -3.5]),
        ],
        World::Nave => ways![
            ([0.0, 1.6, 0.0], 1.7, [-9.0, 8.0, -5.0], [8.0, 12.0, 5.0], [1.0, 1.0], [0.0, 0.0, -6.0]),
            ([0.0, 6.0, 0.0], 3.0, [-14.0, 52.0, -24.0], [14.0, 44.0, 20.0], [1.0, 1.0], [0.0, 0.0, -2.5]),
            ([0.0, 3.6, 0.0], 3.6, [0.0, 5.0, 0.0], [3.0, 9.0, -3.0], [0.34, 1.1], [0.0, 0.0, 0.0]),
        ],
        World::Sky => ways![
            ([0.0, 0.0, 0.0], 2.0, [-16.0, 6.0, -14.0], [14.0, 12.0, 14.0], [1.0, 1.0], [0.0, 0.0, -8.0]),
            ([0.0, 0.0, 0.0], 4.0, [22.0, 30.0, 0.0], [-20.0, 14.0, 6.0], [0.75, 0.75], [0.0, 1.2, -2.0]),
        ],
        World::Rave => ways![
            ([0.0, 1.7, 0.0], 1.8, [-24.0, 6.0, -9.0], [18.0, 3.0, 8.0], [1.0, 1.0], [0.0, 0.0, -7.5]),
            ([0.0, 4.6, 0.0], 3.4, [12.0, 26.0, 14.0], [-14.0, 12.0, -10.0], [0.95, 0.95], [0.0, 0.0, -4.0]),
            ([0.0, 2.0, 0.0], 2.6, [0.0, 2.0, 10.0], [0.0, 6.0, -12.0], [0.34, 1.12], [0.0, 0.0, -1.5]),
            ([0.0, 2.2, 0.0], 2.6, [64.0, 4.0, 5.0], [44.0, 8.0, -4.0], [0.8, 0.8], [0.0, 0.0, -3.0]),
        ],
        World::Den => ways![
            ([0.0, 1.8, 0.0], 2.4, [-30.0, 4.0, -3.0], [24.0, 8.0, 3.0], [0.8, 0.8], [0.7, 0.0, 0.0]),
            ([0.0, 1.1, 0.0], 1.4, [26.0, 8.0, 5.0], [-14.0, 4.0, -3.0], [0.9, 0.9], [0.0, 0.0, -0.8]),
            ([0.0, 2.4, 0.0], 3.0, [96.0, 6.0, 0.0], [70.0, 10.0, 4.0], [0.75, 0.75], [0.0, 0.0, 0.6]),
        ],
        World::Road => ways![
            ([0.0, 1.2, 0.0], 1.6, [-5.0, 3.0, -4.0], [4.0, 5.0, 3.0], [1.0, 1.0], [0.0, 0.0, -11.0]),
            ([0.0, 3.2, 0.0], 3.2, [-26.0, 6.0, 0.0], [-12.0, 4.0, 0.0], [0.85, 0.85], [0.0, 0.0, -8.0]),
            ([0.0, 9.0, 0.0], 6.0, [16.0, -24.0, 6.0], [-4.0, -8.0, -2.0], [0.8, 0.8], [0.0, -1.6, -6.0]),
            ([0.0, 2.4, 0.0], 2.6, [-3.0, 2.0, 0.0], [3.0, 2.0, 0.0], [0.4, 0.4], [0.0, 0.0, -5.0]),
        ],
        World::Parlour => ways![
            ([0.0, 1.9, 0.0], 2.4, [-32.0, 4.0, -3.0], [26.0, 8.0, 3.0], [0.85, 0.85], [0.8, 0.0, 0.0]),
            ([0.0, 1.3, 0.0], 1.5, [24.0, 9.0, 6.0], [-14.0, 4.0, -4.0], [0.95, 0.95], [0.0, 0.0, -1.0]),
            ([0.0, 2.4, 0.0], 2.6, [4.0, 3.0, 5.0], [-4.0, 7.0, -5.0], [0.36, 1.0], [0.0, 0.0, 0.0]),
            ([0.0, 2.8, 0.0], 3.2, [100.0, 2.0, 0.0], [72.0, 8.0, 4.0], [0.8, 0.8], [0.0, 0.0, 0.6]),
        ],
        // Along the band, up at one of them, into the eyes of another.
        World::Showtime => ways![
            ([-1.85, 3.9, -3.6], 1.5, [-24.0, 9.0, -6.0], [10.0, 4.0, 3.0], [0.62, 0.62], [0.6, 0.0, 0.4]),
            ([0.0, 2.9, -3.0], 3.0, [32.0, 12.0, 6.0], [-22.0, 6.0, -4.0], [0.9, 0.9], [0.0, 0.0, 0.0]),
            ([1.85, 4.0, -3.6], 1.0, [6.0, 2.0, 4.0], [-5.0, 5.0, -4.0], [0.4, 0.85], [0.0, 0.0, 0.0]),
            ([0.0, 4.6, -2.0], 4.2, [-30.0, 26.0, -8.0], [16.0, 14.0, 5.0], [0.9, 0.9], [0.0, -0.4, -0.5]),
        ],
        World::Passage => ways![
            ([0.0, 1.7, 0.0], 1.7, [-12.0, 3.0, -9.0], [9.0, 5.0, 7.0], [1.0, 1.0], [0.0, 0.0, -4.6]),
            ([0.0, 2.2, 0.0], 2.0, [58.0, 3.0, 3.0], [40.0, 5.0, -3.0], [0.8, 0.8], [0.0, 0.0, -2.0]),
            ([0.0, 2.2, 0.0], 2.4, [0.0, 2.0, 8.0], [0.0, 4.0, -8.0], [0.34, 1.1], [0.0, 0.0, -1.2]),
            ([0.0, 0.9, 0.0], 1.2, [-6.0, 9.0, 4.0], [6.0, 12.0, -4.0], [1.0, 1.0], [0.0, 0.0, -3.4]),
        ],
        World::Office => ways![
            ([0.0, 2.6, 0.0], 2.0, [40.0, 2.0, 0.0], [24.0, 5.0, 3.0], [0.85, 0.85], [-1.6, 0.0, 0.0]),
            ([0.0, 3.0, 0.0], 3.6, [-14.0, 6.0, -5.0], [10.0, 2.0, 4.0], [0.75, 0.75], [0.0, 0.0, -1.0]),
            ([0.0, 2.4, 0.0], 2.6, [-4.0, 4.0, 5.0], [4.0, 9.0, -4.0], [0.4, 1.0], [0.0, 0.0, 0.0]),
            ([0.0, 2.4, 0.0], 2.8, [88.0, 2.0, 0.0], [62.0, 6.0, -4.0], [0.8, 0.8], [0.0, 0.0, 0.0]),
        ],
        World::Arena => ways![
            ([0.0, 3.4, 0.0], 3.4, [-24.0, 4.0, -5.0], [14.0, 2.0, 3.0], [0.95, 0.95], [0.8, 0.0, -0.8]),
            ([0.0, 5.4, 0.0], 5.4, [18.0, -10.0, 4.0], [-12.0, -3.0, -3.0], [0.9, 0.9], [0.0, -0.5, -1.2]),
            ([0.0, 6.0, 0.0], 5.0, [-10.0, 14.0, -8.0], [12.0, 10.0, 6.0], [0.95, 0.95], [0.0, 0.0, -0.6]),
        ],
        World::Roll => ways![
            ([0.0, 1.9, 0.0], 1.9, [-9.0, 2.0, -7.0], [8.0, 0.0, 6.0], [1.0, 1.0], [0.0, 0.0, -7.0]),
            ([0.0, 4.6, 0.0], 4.4, [20.0, -20.0, 5.0], [-8.0, -5.0, -3.0], [0.85, 0.85], [0.0, -0.8, -4.0]),
            ([0.0, 3.4, 0.0], 3.2, [48.0, 2.0, 3.0], [26.0, 3.0, -3.0], [0.9, 0.9], [0.0, 0.0, -5.0]),
        ],
        World::Screens => ways![
            ([0.0, 2.2, 0.0], 1.8, [52.0, 2.0, 0.0], [38.0, 4.0, 3.0], [0.85, 0.85], [-4.0, 0.0, 0.0]),
            ([0.0, 3.0, 0.0], 4.4, [-14.0, 8.0, -5.0], [10.0, 2.0, 4.0], [0.75, 0.75], [0.0, 0.0, -1.2]),
            ([0.0, 2.4, 0.0], 3.2, [-4.0, 4.0, 5.0], [4.0, 10.0, -4.0], [0.4, 1.0], [0.0, 0.0, 0.0]),
        ],
    }
}

impl Stager<'_> {
    /// The ground of its own this stands on, and the one it plays against.
    fn grounds(&self) -> (Paint, Paint) {
        self.apart.unwrap_or_else(|| {
            let all = paints(self.film, self.shot.start, self.seed);
            (all[0], all[1 % all.len()])
        })
    }

    /// A look at a box about `at`, half as large as `half`.
    fn at_box(st: &mut Station, at: Vec3, half: Vec2) -> std::ops::Range<usize> {
        let a = st.points.len();
        st.points.extend([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[x, y]: [f32; 2]| at + Vec3::new(x * half.x, y * half.y, 0.0)));
        a..st.points.len()
    }

    /// The moments a take is cut within itself: on beats, `gap` apart at least, and none for
    /// somebody who wants it calm.
    fn inner_cuts(&self, gap: f32) -> Vec<f32> {
        let mut out = Vec::new();
        if self.calm {
            return out;
        }
        let mut t = self.shot.start + gap;
        while self.shot.end - t > gap * 0.8 && out.len() < 4 {
            let at = self.next_beat(t - 0.12, 0.6);
            if self.shot.end - at < gap * 0.7 {
                break;
            }
            out.push(at);
            t = at + gap;
        }
        out
    }

    /// Closer on the loudest word of a name that is up for a while and back off it, on beats.
    pub(super) fn round_about(&self, st: &mut Station, from: usize) {
        let film = self.film;
        if matches!(film.look, Style::Dream | Style::Editorial | Style::Film) || film.mood == Mood::Bleak {
            return;
        }
        let of = |p: &Piece| p.word.width() * p.size;
        let Some(loud) = st.pieces[from..].iter().max_by(|a, b| (a.size, of(a)).partial_cmp(&(b.size, of(b))).unwrap_or(std::cmp::Ordering::Equal)) else { return };
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for c in loud.corners() {
            lo = lo.min(c);
            hi = hi.max(c);
        }
        let whole = st.looks.first().map_or(0..st.points.len(), |l| l.points.clone());
        let near = Self::at_box(st, (lo + hi) * 0.5, (hi - lo).truncate() * 0.5);
        let side = self.side(2);
        for (k, at) in self.inner_cuts(1.9).into_iter().enumerate() {
            let look = if k % 2 == 0 {
                Look { zoom: 1.08, turn: [side * 34.0 * DEG, 11.0 * DEG], roll: side * 8.0 * DEG, lens: 1.5, ..Look::new(at, 0.0, near.clone()) }
            } else {
                Look { zoom: 0.94, turn: [side * -22.0 * DEG, -9.0 * DEG], roll: side * -5.0 * DEG, ..Look::new(at, 0.0, whole.clone()) }
            };
            st.looks.push(Look { cut: true, tight: true, ..look });
        }
    }

    /// The place itself, with nothing in the way.
    pub fn vista(&mut self) -> Station {
        let mut st = self.blank();
        let all = ways(self.world);
        let w = &all[self.key % all.len()];
        let side = self.side(701);
        let (len, loud) = (st.end - st.start, self.shot.energy);
        let half = Vec2::new(w.high * 1.15, w.high);
        let at = Vec3::new(w.at[0] * side, w.at[1], w.at[2]);
        let points = Self::at_box(&mut st, at, half);
        let turned = |a: [f32; 3], lens: f32| angle(a[0] * side, a[1], a[2] * side, lens);
        st.angle = [turned(w.from, w.lens[0]), turned(w.to, w.lens[1])];
        st.safe = [-0.9, -0.9, 0.9, 0.9];
        st.push = 0.05;
        // As fast as the music, and never farther than there is something to see.
        let pace = lerp(0.42, 1.0, loud) * len.min(5.0);
        st.slide = Vec3::new(w.go[0] * side, w.go[1], w.go[2]) * pace;
        if self.calm {
            st.angle[0] = st.angle[0].mix(st.angle[1], 0.5);
            st.angle[1] = st.angle[0];
            st.slide = Vec3::ZERO;
            st.push = 0.0;
        }
        st.looks.push(Look::new(st.start, 0.0, points));
        st
    }

    /// Whoever sings, dancing while nobody does: all of them, closer, their face, and the place
    /// with them in it, cut from one to the next on the beat.
    pub fn solo(&mut self) -> Station {
        const SIZE: f32 = 2.2;
        /// How far to either side of the middle two of them stand.
        const OFF: f32 = 0.62 * SIZE;
        let mut st = self.blank();
        let who = &self.film.voices;
        if who.is_empty() {
            return self.vista();
        }
        let side = self.side(741);
        let both = who.len() > 1 && self.aspect > 1.05;
        let row: Vec<(singers::Who, f32)> = if both { vec![(who[0], -side * OFF), (who[1], side * OFF)] } else { vec![(who[self.key % who.len()], 0.0)] };
        let floats = matches!(self.world, World::Sky | World::Wall);
        st.places = row
            .iter()
            .map(|&(who, x)| Place {
                who,
                spot: singers::Spot { foot: Vec3::new(x, 0.0, 0.0), yaw: -0.12 * x.signum() * f32::from(u8::from(both)), size: SIZE },
                from: st.start,
                to: st.end,
                fade: [0.0; 2],
                floats,
            })
            .collect();
        // In a wide picture she is not always in the middle of it.
        let room = ((self.aspect - 1.2) * 0.5).clamp(0.0, 0.4);
        let of = |k: usize| row[k % row.len()].1;
        let take = |st: &mut Station, kind: usize, k: usize| -> Look {
            let way = either(self.seed, 750 + k as u32).signum();
            let much = rand(self.seed, 760 + k as u32);
            let (at, half, turn, roll, lens) = match kind {
                // All of them.
                0 => (Vec3::new(0.0, 0.86, 0.0), Vec2::new(0.55 + st.places.len() as f32 * 0.2 - 0.2, 0.92), [lerp(6.0, 20.0, much) * way, 1.0], 0.0, 0.95),
                // From the waist up.
                1 => (Vec3::new(of(k) / SIZE + way * room * 0.9, 1.26, 0.0), Vec2::new(0.4, 0.45), [lerp(8.0, 26.0, much) * way, 1.0], way * 2.0, 0.8),
                // The face.
                2 => (Vec3::new(of(k) / SIZE - way * room * 0.5, 1.4, 0.0), Vec2::new(0.27, 0.29), [lerp(5.0, 20.0, much) * way, 0.0], way * -3.0, 0.62),
                // The place with them in it, over everybody's heads.
                3 => (Vec3::new(0.0, 1.62, 0.0), Vec2::new(1.5, 1.72), [lerp(10.0, 26.0, much) * way, -7.0], 0.0, 1.0),
                // From the side.
                _ => (Vec3::new(of(k) / SIZE + way * room * 0.7, 1.1, 0.0), Vec2::new(0.45, 0.62), [lerp(40.0, 56.0, much) * way, 0.0], way * 3.0, 0.85),
            };
            let points = Self::at_box(st, at * SIZE, half * SIZE);
            Look { turn: turn.map(|a| a * DEG), roll: roll * DEG, lens, tight: true, ..Look::new(0.0, 0.0, points) }
        };
        // Which follows which: never two alike running, one take or the next.
        const ORDERS: [[usize; 5]; 4] = [[3, 1, 0, 2, 4], [0, 2, 3, 1, 0], [1, 0, 4, 2, 3], [0, 4, 2, 0, 1]];
        let order = ORDERS[self.key % ORDERS.len()];
        let gap = lerp(2.5, 1.5, self.shot.energy);
        let cuts = self.inner_cuts(gap);
        for (k, at) in [st.start].into_iter().chain(cuts).enumerate() {
            let look = take(&mut st, order[k % order.len()], k);
            st.looks.push(Look { at, cut: k > 0, ..look });
        }
        st.angle = [angle(side * -5.0, 0.5, 0.0, 0.48), angle(side * 6.0, -1.5, 0.0, 0.48)];
        st.safe = [-0.92, -0.85, 0.92, 0.86];
        st.push = 0.14;
        st
    }

    #[allow(clippy::too_many_arguments)]
    fn body(&self, st: &mut Station, mesh: MeshId, place: Mat4, color: [f32; 3], side: [f32; 3], stuff: Stuff, act: [f32; 4]) {
        let mut body = Body::new(Mat4::IDENTITY);
        body.color = [color[0], color[1], color[2], 1.0];
        body.side = [side[0], side[1], side[2], 0.0];
        body.mat = [stuff as u32 as f32, 0.0, 0.0, 0.0];
        body.act = act;
        st.props.push(Prop {
            mesh,
            how: How::SOLID,
            body,
            place,
            on: self.shot.start - 2.0,
            off: f32::MAX,
            come: Come::Hit,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
    }

    /// The artist's photographs, or the cover, in dots: one as large as the picture with the
    /// name across it, or a wall of them that changes its colours on the beat.
    pub fn faces(&mut self) -> Station {
        let photos = self.film.photos();
        if self.r(710) < if photos > 1 { 0.45 } else { 0.3 } {
            return self.sheet();
        }
        let mut st = self.blank();
        let (p, _) = self.grounds();
        let layer = if photos > 0 { 1 + (self.r(711) * photos as f32) as usize % photos } else { 0 };
        let tall = self.tall();
        let wide = if tall { 8.6 } else { 16.0 };
        let frame = if tall { 0.62 } else { self.aspect.clamp(1.2, 2.1) };
        let high = wide / frame;
        // A good deal larger than what is looked at, so that no angle shows its edge.
        let grow = 1.34;
        st.props.push(Prop {
            mesh: self.kit.quad,
            how: How::SET,
            body: self.dots(layer, frame, &p, 58.0),
            place: Mat4::from_scale(Vec3::new(wide * grow, high * grow, 1.0)),
            on: self.shot.start - 2.0,
            off: f32::MAX,
            come: Come::Hit,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
        let words: Vec<&str> = self.film.player().split_whitespace().take(7).collect();
        let side = self.side(2);
        let from = st.pieces.len();
        let own = st.points.len();
        let start = self.shot.start;
        let block = if tall { 7.4 } else { 12.5 };
        self.plaque(&mut st, &words, Mat4::IDENTITY, block, if tall { 1.4 } else { 4.0 }, start + 0.06, 0.07, true);
        st.points.truncate(own);
        // Along its foot, clear of the edge of every look at the whole of it.
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for c in st.pieces[from..].iter().flat_map(|q| q.corners()) {
            lo = lo.min(c);
            hi = hi.max(c);
        }
        if lo.x > hi.x {
            (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
        }
        let to = Vec3::new(side * wide * 0.02 - (lo.x + hi.x) * 0.5, -high * 0.41 - lo.y, 1.1);
        for q in &mut st.pieces[from..] {
            q.place = Mat4::from_translation(to) * q.place;
            q.come = Come::Hit;
        }
        let name = ((lo + hi) * 0.5 + to, (hi - lo).truncate() * 0.5);
        let whole = Self::at_box(&mut st, Vec3::ZERO, Vec2::new(wide, high) * 0.5);
        // The face is in the upper half of it.
        let near = Self::at_box(&mut st, Vec3::new(either(self.seed, 712) * wide * 0.05, high * 0.21, 0.0), Vec2::new(wide, high) * 0.24);
        let foot = Self::at_box(&mut st, name.0, name.1 * 1.06);
        st.safe = [-0.98, -0.98, 0.98, 0.98];
        st.angle = [angle(side * -11.0, 3.0, side * -3.0, 0.5), angle(side * 9.0, -2.0, side * 2.0, 0.5)];
        st.push = 0.16;
        st.looks.push(Look { tight: true, ..Look::new(start, 0.0, whole.clone()) });
        for (k, at) in self.inner_cuts(0.85).into_iter().enumerate() {
            let points = [&near, &foot, &whole][if words.is_empty() { k % 2 * 2 } else { k % 3 }].clone();
            st.looks.push(Look {
                zoom: if points == near { 1.0 } else { 0.95 },
                roll: either(self.seed, 720 + k as u32) * if points == near { 7.0 } else { 5.0 } * DEG,
                turn: [either(self.seed, 730 + k as u32) * 12.0 * DEG, 0.0],
                cut: true,
                tight: true,
                ..Look::new(at, 0.0, points)
            });
        }
        st
    }

    /// A wall of prints, each in two of the song's colours, some of them changing on each beat.
    fn sheet(&mut self) -> Station {
        let mut st = self.blank();
        let (p, _) = self.grounds();
        let all = paints(self.film, self.shot.start, self.seed);
        let layers = self.film.photos();
        let of = |k: usize| if layers == 0 { 0 } else { k % (layers + 1) };
        let (cols, rows) = if self.tall() { (5, 6) } else { (9, 4) };
        let (w, h) = (4.4, 4.4);
        let gap = 0.42;
        let side = self.side(2);
        let len = st.end - st.start;
        let beats: Vec<f32> = {
            let own = &self.film.music.beats;
            let a = own.partition_point(|b| *b < self.shot.start + 0.12);
            let b = own.partition_point(|b| *b < self.shot.end - 0.1);
            own[a..b.max(a)].iter().copied().take(12).collect()
        };
        let still = self.calm || self.steady;
        self.wall(&mut st, Vec3::new(0.0, 0.0, -0.5), 0.0, Vec2::new(160.0, 90.0), Stuff::Matte, p.ground, p.ground);
        for r in 0..rows {
            for c in 0..cols {
                let k = r * cols + c;
                let at = Vec3::new((c as f32 - (cols - 1) as f32 * 0.5) * (w + gap) + if r % 2 == 0 { 0.0 } else { side * w * 0.5 }, (r as f32 - (rows - 1) as f32 * 0.5) * (h + gap), 0.0);
                let layer = of((rand(self.seed, 740 + k as u32) * 97.0) as usize);
                let first = (c + r * 2 + (self.r(741) * 3.0) as usize) % all.len();
                // When it changes, and to what.
                let turns: Vec<f32> = if still { Vec::new() } else { beats.iter().enumerate().filter(|(i, _)| rand(self.seed, 760 + (k * 13 + i) as u32) < 0.3).map(|(_, b)| *b).collect() };
                let mut on = self.shot.start - 2.0;
                for i in 0..=turns.len() {
                    let paint = all[(first + i) % all.len()];
                    // One that is the ground's own colour stands out by its ink.
                    let off = turns.get(i).copied().unwrap_or(f32::MAX);
                    let mut body = self.dots(layer, w / h, &paint, 17.0);
                    if contrast(paint.ground, p.ground) < 1.12 {
                        (body.color, body.side) = (body.side, body.color);
                        body.color[3] = 1.0;
                    }
                    st.props.push(Prop {
                        mesh: self.kit.quad,
                        how: How::SOLID,
                        body,
                        place: Mat4::from_translation(at + Vec3::Z * 0.02 * i as f32) * Mat4::from_scale(Vec3::new(w, h, 1.0)),
                        on,
                        off: off + 0.07,
                        // The board turns over to the next.
                        come: Come::Swing,
                        go: Go::Cut,
                        from: Vec3::ZERO,
                        seed: k as u32,
                    });
                    on = off;
                }
            }
        }
        let half = if self.tall() { Vec2::new(4.2, 7.0) } else { Vec2::new(8.8, 5.0) };
        let whole = Self::at_box(&mut st, Vec3::ZERO, half);
        st.safe = [-0.98, -0.98, 0.98, 0.98];
        st.angle = [angle(side * 34.0, 6.0, side * -10.0, 0.62), angle(side * 14.0, -5.0, side * -4.0, 0.56)];
        st.slide = Vec3::X * side * -2.0 * len.min(4.0) * lerp(0.4, 1.0, self.shot.energy);
        if self.calm {
            st.slide = Vec3::ZERO;
        }
        st.looks.push(Look { tight: true, ..Look::new(st.start, 0.0, whole) });
        st
    }

    /// The record: its sleeve, and the disc coming out of it, turning. Then close over the
    /// grooves, and on the label.
    pub fn record(&mut self) -> Station {
        let mut st = self.blank();
        let (p, other) = self.grounds();
        let side = self.side(2);
        let start = self.shot.start;
        let size = 7.4;
        self.wall(&mut st, Vec3::new(0.0, 0.0, -0.9), 0.0, Vec2::new(120.0, 70.0), Stuff::Matte, p.ground, p.ground);
        // The disc: black, or the song's colour where the ground is black.
        let dark = luma(p.ground) < 0.03;
        let vinyl = if dark { mul(other.ground, 0.8) } else { [0.007, 0.007, 0.008] };
        let label = if contrast(other.ground, vinyl) > 2.0 { other.ground } else { BONE };
        let across = size * 0.96;
        let out = Vec3::new(side * size * 0.52, 0.0, 0.0);
        let mut spin = [Act::Roll as u32 as f32, 0.0, 0.0, -3.49];
        if self.calm {
            spin[3] = 0.0;
        }
        let from = st.props.len();
        let at = |z: f32, d: f32, deep: f32| Mat4::from_translation(out + Vec3::Z * z) * Mat4::from_scale(Vec3::new(d, d, deep));
        self.body(&mut st, self.kit.plate, at(0.0, across, 0.09), vinyl, mix(label, [1.0; 3], 0.3), Stuff::Vinyl, spin);
        // The label: what is on the cover, round, under a ring of its colour.
        self.body(&mut st, self.kit.plate, at(0.02, across * 0.4, 0.05), label, label, Stuff::Matte, [0.0; 4]);
        self.body(&mut st, self.kit.plate, at(0.035, across * 0.35, 0.05), [1.0; 3], label, Stuff::Print, spin);
        if let Some(q) = st.props.last_mut() {
            q.body.color[3] = 0.0;
            q.body.mat[2] = 0.85;
        }
        self.body(&mut st, self.kit.plate, at(0.05, across * 0.024, 0.05), p.ground, p.ground, Stuff::Matte, [0.0; 4]);
        for q in &mut st.props[from..] {
            // Out of its sleeve as it comes on.
            q.come = Come::Fly;
            q.from = Vec3::new(-side * size * 0.5, 0.0, 0.0);
            q.on = start - 0.1;
        }
        // The sleeve over it.
        let lean = either(self.seed, 751) * 3.0 * DEG;
        let sleeve = Mat4::from_rotation_translation(Quat::from_rotation_z(lean), Vec3::new(-side * size * 0.32, 0.0, 0.3)) * Mat4::from_scale(Vec3::new(size, size, 0.14));
        self.body(&mut st, self.kit.cube, sleeve, [1.0; 3], mix(p.ground, BONE, 0.6), Stuff::Print, crop(self.film, 0, 1.0));
        if let Some(q) = st.props.last_mut() {
            q.body.color[3] = 0.0;
            q.body.mat[2] = 0.85;
        }
        let whole = Self::at_box(&mut st, Vec3::new(side * size * 0.1, 0.0, 0.0), Vec2::new(size * 0.93, size * 0.56));
        let heart = Self::at_box(&mut st, out, Vec2::splat(size * 0.17));
        let grooves = Self::at_box(&mut st, out + Vec3::new(side * size * 0.24, size * 0.1, 0.0), Vec2::splat(size * 0.2));
        st.safe = [-0.9, -0.88, 0.9, 0.88];
        st.angle = [angle(side * 30.0, 14.0, side * 9.0, 0.5), angle(side * 6.0, -6.0, side * -4.0, 0.46)];
        st.push = 0.14;
        st.looks.push(Look { tight: true, ..Look::new(start, 0.0, whole.clone()) });
        for (k, at) in self.inner_cuts(1.0).into_iter().enumerate() {
            let (points, turn, roll) = match (k + (self.r(752) * 2.0) as usize) % 3 {
                0 => (grooves.clone(), [side * 15.0, 26.0], -22.0),
                1 => (heart.clone(), [side * -16.0, -10.0], 8.0),
                _ => (whole.clone(), [side * -26.0, -14.0], -7.0),
            };
            st.looks.push(Look {
                turn: turn.map(|a| a * DEG),
                roll: side * roll * DEG,
                cut: true,
                tight: true,
                ..Look::new(at, 0.0, points)
            });
        }
        st
    }

    /// Plates with a hole through them, one behind the other in the song's colours, one passed
    /// with every beat; at the end of them the cover, or a photograph.
    pub fn rings(&mut self) -> Station {
        let mut st = self.blank();
        let (p, other) = self.grounds();
        let side = self.side(2);
        let len = st.end - st.start;
        let beat = if self.film.music.beats.is_empty() { 0.55 } else { self.film.music.beat_len() };
        // From one to the next in a beat, or in two where they come too fast to be seen.
        let every = if beat < 0.36 { beat * 2.0 } else { beat };
        let gap = 3.3;
        let go = if self.calm { 0.0 } else { len / every * gap };
        let n = ((go / gap).ceil() as usize + 9).min(26);
        let kind = [0usize, 0, 1, 2][(self.r(760) * 4.0) as usize % 4];
        let size = if self.tall() { 17.0 } else { 26.0 };
        let mut colours = vec![p.ground, p.key, other.ground, p.ink];
        colours.dedup_by(|a, b| contrast(*a, *b) < 1.12);
        // The camera goes by the middle of each, and none of them is quite in line.
        let off = |i: f32| Vec2::from_angle(side * i * 0.62 + self.r(761) * 6.0) * size * HOLE * 0.2;
        for i in 0..n {
            let c = colours[i % colours.len()];
            // The nearest is behind the lens already.
            let z = gap * (1.6 - i as f32);
            let at = off(i as f32).extend(z);
            let turn = side * i as f32 * [0.0, 9.0, 7.0][kind] * DEG;
            let place = Mat4::from_rotation_translation(Quat::from_rotation_z(turn), at) * Mat4::from_scale(Vec3::new(size, size, 0.5));
            let act = if self.calm { [0.0; 4] } else { [Act::Wave as u32 as f32, i as f32 * 0.25, 1.1, 0.0] };
            self.body(&mut st, self.kit.rings[kind], place, c, mul(c, 0.55), Stuff::Matte, act);
        }
        // What is at the end.
        let end = gap * (1.6 - n as f32);
        self.wall(&mut st, Vec3::new(0.0, 0.0, end - 1.0), 0.0, Vec2::new(120.0, 120.0), Stuff::Matte, p.ground, p.ground);
        let photos = self.film.photos();
        let layer = if photos > 0 { 1 + (self.r(762) * photos as f32) as usize % photos } else { 0 };
        st.props.push(Prop {
            mesh: self.kit.quad,
            how: How::SET,
            body: self.dots(layer, 1.0, &other, 40.0),
            place: Mat4::from_translation(Vec3::new(0.0, 0.0, end)) * Mat4::from_scale(Vec3::new(size * 0.8, size * 0.8, 1.0)),
            on: self.shot.start - 2.0,
            off: f32::MAX,
            come: Come::Hit,
            go: Go::Stay,
            from: Vec3::ZERO,
            seed: 0,
        });
        let view = Self::at_box(&mut st, Vec3::ZERO, Vec2::splat(3.2));
        st.safe = [-0.98, -0.98, 0.98, 0.98];
        st.angle = [angle(side * 9.0, -5.0, side * -20.0, 0.82), angle(side * -8.0, 5.0, side * 24.0, 0.82)];
        st.push = 0.0;
        // It goes from the first of them on.
        st.slide = Vec3::Z * -go;
        for q in &mut st.points {
            q.z -= go * 0.5;
        }
        st.looks.push(Look { tight: true, ..Look::new(st.start, 0.0, view) });
        st
    }

    /// The song's name over and over, row on row, one going left and the next right.
    pub fn banner(&mut self) -> Station {
        let mut st = self.blank();
        let (p, other) = self.grounds();
        let name = title_words(&self.film.title);
        let words: Vec<&str> = name.split_whitespace().collect();
        // One long row of it.
        let mut row = self.blank();
        self.plaque(&mut row, &words, Mat4::IDENTITY, 40.0, 40.0, self.shot.start, 0.0, true);
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for c in row.pieces.iter().flat_map(|q| q.corners()) {
            lo = lo.min(c);
            hi = hi.max(c);
        }
        if lo.x > hi.x {
            return self.pause();
        }
        let high = if self.tall() { 1.7 } else { [2.0, 2.5, 3.0][(self.r(770) * 3.0) as usize % 3] };
        let k = high / (hi.y - lo.y).max(0.1);
        let w = (hi.x - lo.x) * k + high * 0.42;
        let step = high * 1.2;
        let rows = ((7.0 / step).ceil() as i32).clamp(2, 5);
        let cols = ((14.0 / w).ceil() as i32 + 1).clamp(1, 7);
        let (side, start) = (self.side(2), self.shot.start);
        let len = (self.shot.end - start).max(0.3);
        self.wall(&mut st, Vec3::new(0.0, 0.0, -1.5), 0.0, Vec2::new(160.0, 90.0), Stuff::Matte, p.ground, p.ground);
        // Loud rows in the colour that reads best on it, quiet ones a shade off the ground.
        let loud = [p.key, p.ink];
        let quiet = if luma(p.ground) < 0.03 { mix(p.ground, p.key, 0.2) } else { mul(p.ground, 0.72) };
        for r in -rows..=rows {
            let way = if r.rem_euclid(2) == 0 { side } else { -side };
            let speed = if self.calm { 0.0 } else { way * lerp(1.0, 2.8, self.shot.energy) * (0.75 + 0.5 * rand(self.seed, (780 + r) as u32)) };
            let off = either(self.seed, (790 + r) as u32) * w * 0.5 - speed * len * 0.5;
            let solid = r.rem_euclid(2) == 0;
            let face = if solid { loud[(r.rem_euclid(4) / 2) as usize] } else { quiet };
            for c in -cols..=cols {
                for q in &row.pieces {
                    let mid = q.middle();
                    let at = Vec3::new(c as f32 * w + off + (mid.x - (lo.x + hi.x) * 0.5) * k, r as f32 * step + (mid.y - (lo.y + hi.y) * 0.5) * k, if solid { 0.0 } else { -1.2 });
                    let mut finish = cut(face, p.ground);
                    if !solid {
                        finish.make = Make::Flat;
                        finish.side = face;
                    } else if luma(face) < 0.03 && contrast(other.ground, p.ground) > 1.4 {
                        finish.side = mul(other.ground, 0.8);
                    }
                    st.pieces.push(Piece {
                        of: usize::MAX,
                        place: Mat4::from_translation(at),
                        size: q.size * k,
                        deep: if solid { high * 0.42 } else { 0.01 },
                        finish,
                        on: start - 0.4,
                        sung: start - 0.4,
                        come: Come::Hit,
                        fx: Fx::None,
                        strong: false,
                        drift: Vec3::X * speed,
                        ..q.clone()
                    });
                }
            }
        }
        let whole = Self::at_box(&mut st, Vec3::ZERO, if self.tall() { Vec2::new(3.2, 5.4) } else { Vec2::new(8.0, 4.4) });
        st.safe = [-0.98, -0.98, 0.98, 0.98];
        st.angle = [angle(side * -30.0, 8.0, side * -15.0, 0.6), angle(side * 14.0, -4.0, side * -7.0, 0.54)];
        st.push = 0.14;
        st.looks.push(Look { tight: true, ..Look::new(start, 0.0, whole.clone()) });
        for (k, at) in self.inner_cuts(1.1).into_iter().enumerate() {
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            st.looks.push(Look {
                zoom: [1.7, 0.95][k % 2],
                turn: [s * side * -26.0 * DEG, s * 9.0 * DEG],
                roll: s * side * 21.0 * DEG,
                cut: true,
                tight: true,
                ..Look::new(at, 0.0, whole.clone())
            });
        }
        st
    }
}
