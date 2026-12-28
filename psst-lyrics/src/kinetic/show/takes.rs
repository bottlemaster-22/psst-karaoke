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

/// What the camera makes of somebody who dances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Take {
    /// All of them, from one side of the front to the other.
    Whole,
    /// All of them, from beside them round to the front.
    Round,
    /// The place with them in it, from among those who watch where somebody does.
    Wide,
    /// From all of them up to them, and back off from there.
    Into,
    Out,
    /// From the waist up.
    Waist,
    Face,
}

/// What is in such a picture, measured by whoever is in it, and how the camera looks at it.
#[derive(Clone, Copy)]
struct Framed {
    at: Vec3,
    half: Vec2,
    /// In degrees.
    turn: [f32; 2],
    roll: f32,
    lens: f32,
    /// How near they are for the camera to go along with them; below 0 it stays where it is.
    near: f32,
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
        World::OnAir => ways![
            ([0.0, 2.4, 0.0], 2.6, [-26.0, 4.0, -4.0], [18.0, 2.0, 3.0], [0.9, 0.9], [0.5, 0.0, -1.0]),
            ([0.0, 3.6, 0.0], 3.6, [16.0, -10.0, 4.0], [-10.0, -3.0, -3.0], [0.85, 0.85], [0.0, -0.4, -2.0]),
            ([0.0, 2.8, 0.0], 3.0, [0.0, 3.0, 0.0], [3.0, 6.0, 3.0], [0.4, 1.05], [0.0, 0.0, 0.0]),
        ],
        World::Pads => ways![
            ([0.0, 1.8, 0.0], 2.0, [-10.0, 2.0, -6.0], [9.0, 0.0, 6.0], [1.0, 1.0], [0.0, 0.0, -6.0]),
            ([0.0, 3.6, 0.0], 4.6, [24.0, -24.0, 6.0], [-10.0, -8.0, -3.0], [0.85, 0.85], [0.0, -0.8, -3.0]),
            ([0.0, 3.0, 0.0], 3.2, [44.0, 2.0, 3.0], [22.0, 3.0, -3.0], [0.9, 0.9], [0.0, 0.0, -4.0]),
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
        /// How far to either side of the middle two of them stand: far enough that nobody's hands
        /// or hair ever reach the other one, whatever they dance.
        const OFF: f32 = 0.78 * SIZE;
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
                stay: [st.start, st.end],
                floats,
                stays: false,
                mid: Vec3::ZERO,
                came: None,
                cut: false,
                home: false,
            })
            .collect();
        // In a wide picture they are not always in the middle of it.
        let room = ((self.aspect - 1.2) * 0.5).clamp(0.0, 0.4);
        let of = |k: usize| row[k % row.len()].1 / SIZE;
        let broad = 0.6 + if both { OFF / SIZE } else { 0.0 };
        let crowd = matches!(self.world, World::Arena | World::Stage);
        let film = |st: &mut Station, take: Take, k: usize| -> [Look; 2] {
            let way = either(self.seed, 750 + k as u32).signum();
            let much = rand(self.seed, 760 + k as u32);
            // All of them, with room for hands up in the air.
            let whole = |yaw: f32, lens: f32| Framed { at: Vec3::new(0.0, 0.92, 0.0), half: Vec2::new(broad, 0.97), turn: [yaw * way, 0.0], roll: 0.0, lens, near: 0.0 };
            let waist = |x: f32, yaw: f32| Framed { at: Vec3::new(of(k) + way * room * x, 1.24, 0.0), half: Vec2::new(0.42, 0.5), turn: [yaw * way, 1.0], roll: 0.0, lens: 0.85, near: 0.7 };
            let face = |x: f32, yaw: f32| Framed { at: Vec3::new(of(k) - way * room * x, 1.38, 0.0), half: Vec2::new(0.29, 0.31), turn: [yaw * way, 0.0], roll: way * -2.0, lens: 0.62, near: 1.0 };
            let [from, to] = match take {
                Take::Whole => [whole(lerp(15.0, 25.0, much), 1.0), whole(lerp(-4.0, -12.0, much), 0.95)],
                Take::Round => [whole(lerp(40.0, 52.0, much), 1.0), whole(lerp(6.0, 14.0, much), 0.9)],
                Take::Wide if !crowd => {
                    // From farther off, and towards them.
                    let far = Framed { at: Vec3::new(0.0, 1.02, 0.0), half: Vec2::new(broad + 0.2, 1.13), ..whole(lerp(-8.0, -20.0, much), 0.7) };
                    [far, whole(lerp(2.0, 9.0, much), 0.75)]
                }
                Take::Wide => {
                    // From far back among everybody, through a long lens.
                    let far = Framed { at: Vec3::new(0.0, 1.2, 0.0), half: Vec2::new(1.3, 1.36), turn: [lerp(3.0, 12.0, much) * way, 4.0], roll: 0.0, lens: 0.5, near: 0.0 };
                    [far, far]
                }
                Take::Into => [whole(lerp(8.0, 16.0, much), 0.95), waist(0.4, lerp(-4.0, -10.0, much))],
                Take::Out => [waist(0.3, lerp(-6.0, -14.0, much)), whole(lerp(8.0, 18.0, much), 1.0)],
                Take::Waist => [waist(0.9, lerp(16.0, 28.0, much)), waist(0.7, lerp(6.0, 14.0, much))],
                Take::Face => [face(0.5, lerp(12.0, 22.0, much)), face(0.45, lerp(5.0, 12.0, much))],
            };
            [from, to].map(|f| Self::framed(st, f, SIZE))
        };
        let plan = self.filmed();
        for (k, &(take, at)) in plan.iter().enumerate() {
            let until = plan.get(k + 1).map_or(st.end, |p| p.1);
            let [from, to] = film(&mut st, take, k);
            st.looks.push(Look { at, cut: k > 0, ..from });
            if !self.calm && !(crowd && take == Take::Wide) {
                // The camera is under way for as long as the take lasts.
                st.looks.push(Look { at, dur: until - at, ..to });
            }
        }
        st.angle = [angle(side * -4.0, 0.5, 0.0, 0.48), angle(side * 4.0, -1.0, 0.0, 0.48)];
        st.safe = [-0.92, -0.87, 0.92, 0.9];
        st.push = 0.08;
        if crowd {
            for (k, &(_, on)) in plan.iter().enumerate().filter(|p| p.1 .0 == Take::Wide) {
                self.among(&mut st, k as u32, on, plan.get(k + 1).map_or(self.shot.end, |p| p.1));
            }
        }
        st
    }

    /// What is in the picture as a look at it, for somebody `size` large.
    fn framed(st: &mut Station, f: Framed, size: f32) -> Look {
        let points = Self::at_box(st, f.at * size, f.half * size);
        Look { turn: f.turn.map(|a| a * DEG), roll: f.roll * DEG, lens: f.lens, tight: true, near: (f.near >= 0.0).then_some(f.near), ..Look::new(0.0, 0.0, points) }
    }

    /// The song's name as large as they are, and whoever sings dancing beside it, or below it
    /// where that is no room: how a song of theirs opens, where it catches its breath and how it
    /// ends. `by` is whether it says whose song it is. Nothing for a song of nobody's.
    pub(super) fn billed(&mut self, by: bool) -> Option<Station> {
        const SIZE: f32 = 2.2;
        /// How far behind them the name stands, and how much larger that has it be.
        const DEEP: f32 = 0.75;
        const MORE: f32 = 1.0 + DEEP / 4.3;
        let film = self.film;
        if film.voices.is_empty() || film.theme.is_some() {
            return None;
        }
        let name = title_words(&film.title);
        let words: Vec<&str> = name.split_whitespace().collect();
        if words.is_empty() {
            return Some(self.solo());
        }
        let mut st = self.blank();
        let (start, end) = (self.shot.start, self.shot.end);
        let side = self.side(741);
        let both = film.voices.len() > 1 && self.aspect > 1.35;
        let over = both || self.aspect < 1.3;
        // All measured by them: the middle and half of the picture's height, and half its width.
        let (mid, high) = if over { (1.13, 1.15) } else { (0.92, 0.97) };
        let broad = high / 0.885 * self.aspect;
        let at = if both { 0.9f32.min(broad - 0.62) } else if over { 0.0 } else { broad - 0.88 };
        let who = &film.voices;
        let row: Vec<(singers::Who, f32)> = if both { vec![(who[0], -side * at), (who[1], side * at)] } else { vec![(who[self.key % who.len()], side * at)] };
        let floats = matches!(self.world, World::Sky | World::Wall);
        st.places = row
            .iter()
            .map(|&(who, x)| Place {
                who,
                spot: singers::Spot { foot: Vec3::new(x * SIZE, 0.0, 0.0), yaw: -x / 4.3, size: SIZE },
                from: start,
                to: end,
                fade: [0.0; 2],
                stay: [start, end],
                floats,
                stays: true,
                mid: Vec3::ZERO,
                came: None,
                cut: false,
                home: false,
            })
            .collect();

        // The name: from the edge of the picture up to them, or over their heads.
        let (from, to) = if over { (-0.92 * broad, 0.92 * broad) } else { (-0.93 * broad, at - 0.32) };
        let most = if over { if by { 0.6 } else { 0.74 } } else if by { 1.25 } else { 1.45 };
        let wide = (to - from) * MORE * SIZE;
        let on = start + if by { 0.35 } else { 0.1 };
        let shape = (to - from) / most;
        let tall = {
            let mut draft = self.blank();
            self.plaque(&mut draft, &words, Mat4::IDENTITY, wide, shape, on, 0.12, true)
        };
        let fits = (most * MORE * SIZE / tall.max(0.01)).min(1.0);
        let x = side * (from + to) * 0.5 * MORE * SIZE;
        let z = -DEEP * SIZE;
        let (tall, wide) = (tall * fits, wide * fits);
        // Whose it is in one row, one name after another.
        let names = film.artist.split(", ").filter(|n| by && !n.trim().is_empty()).take(3).collect::<Vec<_>>().join(" & ");
        let artist: Vec<&str> = names.split_whitespace().collect();
        let broad_by = (0.92 * wide).min(0.105 * SIZE * MORE * names.chars().count() as f32);
        let small = if artist.is_empty() {
            0.0
        } else {
            let mut draft = self.blank();
            self.plaque(&mut draft, &artist, Mat4::IDENTITY, broad_by, 60.0, on, 0.08, false) + 0.09 * SIZE
        };
        let foot = if over { 1.6 * SIZE } else { (0.95 * SIZE - (tall + small) * 0.5).max(0.1) };
        if !artist.is_empty() {
            let y = if over { foot + tall + 0.09 * SIZE } else { foot };
            self.plaque(&mut st, &artist, Mat4::from_translation(Vec3::new(x, y, z)), broad_by, 60.0, on + 0.7, 0.08, false);
            for p in &mut st.pieces {
                p.finish = self.style.minor;
                p.come = Come::Fade;
            }
        }
        let y = if over { foot } else { foot + small };
        self.plaque(&mut st, &words, Mat4::from_translation(Vec3::new(x, y, z)), wide, shape, on, 0.12, true);

        // All of it for as long as it takes, and them from close by in between.
        let bill = |yaw: f32, lens: f32| Framed { at: Vec3::new(0.0, mid, 0.0), half: Vec2::new(0.4, high), turn: [yaw * side, 0.0], roll: 0.0, lens, near: -1.0 };
        let near = |k: usize, yaw: f32| Framed { at: Vec3::new(row[k % row.len()].1 - side * 0.2, 1.26, 0.0), half: Vec2::new(0.42, 0.48), turn: [yaw * side, 1.0], roll: 0.0, lens: 0.8, near: 0.7 };
        let mut at = start;
        for k in 0..8usize {
            let last = k + 1 == 8 || self.calm || end - at < 4.6;
            let close = k % 2 == 1;
            let until = if last && !close { end } else { self.next_beat(at + if close { 1.7 } else { 3.3 }, 0.7) };
            let until = if end - until < 1.1 { end } else { until };
            let [a, b] = match (close, k % 4) {
                (true, _) => [near(k / 2, 16.0), near(k / 2, 6.0)],
                (_, 0) => [bill(9.0, 1.0), bill(-5.0, 0.97)],
                _ => [bill(-9.0, 0.96), bill(4.0, 1.0)],
            };
            let [a, b] = if self.calm { [bill(2.0, 1.0); 2] } else { [a, b] };
            let (a, b) = (Self::framed(&mut st, a, SIZE), Self::framed(&mut st, b, SIZE));
            st.looks.push(Look { at, cut: k > 0, ..a });
            if !self.calm {
                st.looks.push(Look { at, dur: until - at, ..b });
            }
            at = until;
            if at >= end {
                break;
            }
        }
        st.angle = [angle(side * 2.0, 0.5, 0.0, 0.48), angle(side * -2.0, -1.0, 0.0, 0.48)];
        st.safe = [-0.92, -0.87, 0.92, 0.9];
        st.push = 0.04;
        Some(st)
    }

    /// How a dance is filmed and from when on each: all of whoever dances for as long as it
    /// takes to see it, and short looks at them from close by in between, cut on the beat.
    fn filmed(&self) -> Vec<(Take, f32)> {
        use Take::*;
        const PLANS: [[Take; 5]; 6] = [
            [Whole, Waist, Round, Face, Wide],
            [Face, Out, Wide, Waist, Whole],
            [Wide, Round, Face, Whole, Waist],
            [Into, Whole, Waist, Wide, Out],
            [Waist, Round, Wide, Face, Into],
            [Whole, Face, Wide, Waist, Round],
        ];
        let plan = &PLANS[self.key % PLANS.len()];
        let (start, end) = (self.shot.start, self.shot.end);
        let pace = lerp(1.15, 0.9, self.shot.energy);
        let own = |t: Take| pace * match t {
            Face => 1.3,
            Waist => 1.7,
            Out => 2.6,
            _ => 3.3,
        };
        // Too short for two, or somebody wants it calm: all of them.
        if self.calm || end - start < 2.8 {
            let only = if self.calm { Whole } else { *plan.iter().find(|t| !matches!(t, Face | Waist)).unwrap_or(&Whole) };
            return vec![(only, start)];
        }
        let mut out = vec![(plan[0], start)];
        while out.len() < 8 {
            let (take, from) = out[out.len() - 1];
            let at = self.next_beat(from + own(take) - 0.2, 0.7);
            if end - at < 1.1 {
                break;
            }
            out.push((plan[out.len() % plan.len()], at));
        }
        out
    }

    /// Those who stand before the stage, in take `k`, which is filmed from among them.
    fn among(&self, st: &mut Station, k: u32, on: f32, off: f32) {
        let own = st.places[0].who.colors()[0];
        let other = st.places.last().map_or(own, |p| p.who.colors()[0]);
        let light = |c: [f32; 3]| c.map(|v| v + (1.0 - v) * 0.3);
        let colors = if st.places.len() > 1 { [own, other] } else { [own, light(own)] };
        let camera = st.pose((on + off) * 0.5, self.aspect).camera();
        let feet: Vec<(f32, f32, f32)> = st.places.iter().map(|p| camera.project(p.spot.foot, self.aspect)).collect();
        let far = feet.iter().map(|p| p.2).fold(f32::MAX, f32::min);
        let keep: Vec<f32> = feet.iter().map(|p| p.0).collect();
        let beat = self.film.music.beat_len();
        st.props.extend(super::folk::before(self.kit, &camera, self.aspect, far, &keep, colors, beat, on, off, self.seed ^ k));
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
