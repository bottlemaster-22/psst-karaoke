//! What the singers do: steps of our own put together from poses that are reached on a beat,
//! and what a face does meanwhile. All of it is worked out from the beat alone, so a song can
//! be wound to anywhere.

use glam::{Quat, Vec3};

use super::{
    bones::{self, Posed, Skeleton, Stance, EASY, FIST, OPEN, POINT, VEE},
    loose::Whole,
    model::SHAPES,
    shape, Face,
};
use crate::kinetic::show::motion::{lerp, rand, sat, smooth, smoother};

/// Beats a dance goes on for.
pub const LONG: f32 = 8.0;

/// A pose reached on a beat, having set out `go` beats earlier.
#[derive(Clone, Copy, Debug)]
struct Key {
    at: f32,
    go: f32,
    stance: Stance,
    /// How glad it looks, 0..1, and which eye winks.
    joy: f32,
    wink: Option<usize>,
}

/// Eight beats of dancing.
#[derive(Clone, Debug)]
pub struct Dance {
    keys: Vec<Key>,
    /// Turns once about, from one beat to another: to the left above 0.
    spin: Option<[f32; 3]>,
    /// Off the floor from one beat to another, and how high.
    leaps: Vec<[f32; 3]>,
    /// How much it gives in the knees on each beat, in metres.
    bounce: f32,
}

/// Every dance, with how much it asks of whoever dances it, 0..1.
pub const DANCES: [(fn() -> Dance, f32); 11] = [
    (sway, 0.15),
    (step_clap, 0.5),
    (point_up, 0.75),
    (wave, 0.55),
    (machine, 0.7),
    (roll, 0.6),
    (spin, 0.7),
    (jump, 1.0),
    (heels, 0.8),
    (ring, 0.4),
    (call, 0.6),
];

const S: Stance = Stance::REST;
/// Elbows out to the side, as for hands on hips or by the head.
const WIDE: [f32; 3] = [1.0, -0.1, -0.35];
const LOW: [f32; 3] = [0.7, -0.8, -0.2];
const HIP: [f32; 3] = [0.185, -0.315, 0.035];
/// Fingers that lie on a hip.
const ON_HIP: ([f32; 3], [f32; 3]) = ([-0.35, -0.35, 0.85], [-0.9, 0.0, -0.4]);

fn key(at: f32, go: f32, stance: Stance) -> Key {
    Key { at, go, stance, joy: 0.35, wink: None }
}

impl Key {
    fn glad(self, joy: f32) -> Self {
        Self { joy, ..self }
    }

    fn winks(self, side: usize) -> Self {
        Self { wink: Some(side), joy: 0.7, ..self }
    }

    fn mirrored(&self, later: f32) -> Self {
        Self { at: self.at + later, stance: self.stance.mirrored(), wink: self.wink.map(|w| 1 - w), ..*self }
    }
}

/// Four beats, and the same again the other way about.
fn twice(keys: Vec<Key>) -> Vec<Key> {
    let again: Vec<Key> = keys.iter().map(|k| k.mirrored(4.0)).collect();
    keys.into_iter().chain(again).collect()
}

impl Dance {
    fn new(keys: Vec<Key>, bounce: f32) -> Self {
        Self { keys, spin: None, leaps: Vec::new(), bounce }
    }
}

/// From foot to foot, one hand telling the story.
fn sway() -> Dance {
    let left = Stance {
        hips: [0.055, -0.022, 0.0],
        turn: [9.0, 0.0, -6.0],
        waist: [-5.0, 0.0, 5.0],
        chest: [-7.0, -1.0, 3.0],
        head: [4.0, 1.0, 6.0],
        hands: [[0.24, -0.46, 0.05], [0.19, -0.44, 0.14]],
        feet: [[0.04, 0.0, 0.0, 12.0, 0.0], [0.07, 0.035, 0.0, 16.0, 16.0]],
        ..S
    };
    let tells = Stance { hands: [[0.24, -0.45, 0.04], [0.3, -0.12, 0.35]], elbows: [S.elbows[0], LOW], fingers: [[0.0; 3], [0.5, 0.35, 0.8]], palms: [[0.0; 3], [-0.2, 0.9, -0.2]], grips: [EASY, OPEN], ..left.mirrored() };
    let heart = Stance { hands: [[0.25, -0.45, 0.03], [0.03, -0.13, 0.17]], elbows: [S.elbows[0], [0.8, -0.7, 0.2]], fingers: [[0.0; 3], [-0.9, 0.35, 0.1]], palms: [[0.0; 3], [-0.1, 0.0, -1.0]], grips: [EASY, EASY], head: [-4.0, 5.0, -8.0], ..left.mirrored() };
    Dance::new(vec![key(0.0, 1.5, left), key(2.0, 1.4, left.mirrored()), key(4.0, 1.3, left), key(5.5, 1.1, heart).glad(0.5), key(7.0, 1.0, tells).glad(0.6)], 0.012)
}

/// To the side and back, a clap on the second beat of each.
fn step_clap() -> Dance {
    let out = Stance {
        hips: [0.085, -0.035, 0.0],
        turn: [10.0, 2.0, 5.0],
        chest: [-6.0, -3.0, 6.0],
        head: [6.0, -2.0, 5.0],
        hands: [[0.47, -0.05, 0.16], [0.46, -0.13, 0.2]],
        elbows: [LOW; 2],
        grips: [OPEN; 2],
        feet: [[0.17, 0.0, 0.0, 16.0, 0.0], [0.05, 0.0, 0.0, 10.0, 12.0]],
        ..S
    };
    let clap = Stance {
        hips: [0.12, -0.06, 0.01],
        turn: [-8.0, 5.0, -6.0],
        chest: [6.0, 6.0, 4.0],
        head: [2.0, 3.0, 9.0],
        hands: [[0.012, -0.04, 0.3], [0.012, -0.04, 0.3]],
        elbows: [[1.0, -0.5, 0.0]; 2],
        fingers: [[0.0, 0.85, 0.5]; 2],
        palms: [[-1.0, 0.0, 0.0]; 2],
        grips: [OPEN; 2],
        feet: [[0.17, 0.0, 0.0, 16.0, 0.0], [-0.12, 0.03, 0.0, 12.0, 30.0]],
        ..S
    };
    Dance::new(twice(vec![key(0.0, 0.6, out), key(1.0, 0.42, clap).glad(0.6), key(2.0, 0.6, out.mirrored()), key(3.0, 0.42, clap.mirrored()).glad(0.6)]), 0.026)
}

/// A finger to the roof, down across, and up again, a hip on every beat.
fn point_up() -> Dance {
    let (f, p) = ON_HIP;
    let up = Stance {
        hips: [-0.075, -0.045, 0.0],
        turn: [-12.0, 0.0, 9.0],
        waist: [4.0, 0.0, -5.0],
        chest: [-10.0, -6.0, -8.0],
        head: [-16.0, -9.0, -5.0],
        hands: [HIP, [0.3, 0.42, 0.1]],
        elbows: [WIDE, [1.0, -0.2, -0.2]],
        fingers: [f, [0.42, 0.9, 0.1]],
        palms: [p, [-0.2, 0.0, 1.0]],
        grips: [EASY, POINT],
        feet: [[0.1, 0.02, 0.0, 14.0, 20.0], [0.1, 0.0, 0.0, 16.0, 0.0]],
        shrug: [0.0, 0.2],
        ..S
    };
    let across = Stance {
        hips: [0.07, -0.07, 0.01],
        turn: [12.0, 3.0, -8.0],
        waist: [0.0, 2.0, 5.0],
        chest: [14.0, 9.0, 7.0],
        head: [8.0, 6.0, 7.0],
        hands: [HIP, [-0.13, -0.3, 0.3]],
        elbows: [WIDE, [0.8, -0.3, 0.3]],
        fingers: [f, [-0.6, -0.65, 0.4]],
        palms: [p, [-0.2, -0.3, -0.9]],
        feet: [[0.1, 0.02, 0.0, 14.0, 0.0], [0.1, 0.0, 0.0, 16.0, 22.0]],
        ..up
    };
    let front = Stance { hips: [-0.055, -0.05, 0.0], chest: [-14.0, 0.0, -5.0], head: [0.0, 0.0, -7.0], hands: [HIP, [0.16, 0.0, 0.47]], fingers: [f, [0.0, 0.05, 1.0]], palms: [p, [-0.3, -1.0, 0.0]], ..up };
    Dance::new(twice(vec![key(0.0, 0.66, up).glad(0.7), key(1.0, 0.64, across), key(2.0, 0.66, up).glad(0.7), key(3.0, 0.56, front).winks(1)]), 0.03)
}

/// Both arms over the head, from side to side, for everyone to do the same.
fn wave() -> Dance {
    let left = Stance {
        hips: [0.09, -0.04, 0.0],
        turn: [6.0, 0.0, -7.0],
        waist: [0.0, -2.0, 6.0],
        chest: [0.0, -5.0, 9.0],
        head: [5.0, -6.0, 7.0],
        hands: [[0.38, 0.37, 0.04], [0.03, 0.48, 0.0]],
        elbows: [[1.0, 0.0, -0.3]; 2],
        fingers: [[0.35, 0.9, 0.05], [-0.25, 0.95, 0.05]],
        palms: [[0.0, 0.0, 1.0]; 2],
        grips: [OPEN; 2],
        feet: [[0.1, 0.0, 0.0, 14.0, 0.0], [0.1, 0.0, 0.0, 14.0, 24.0]],
        shrug: [0.25; 2],
        ..S
    };
    Dance::new(vec![key(0.0, 1.1, left).glad(0.8), key(2.0, 1.2, left.mirrored()).glad(0.8), key(4.0, 1.2, left).glad(1.0), key(6.0, 1.2, left.mirrored()).glad(0.8)], 0.024)
}

/// Every joint by itself, and all of them dead on the beat.
fn machine() -> Dance {
    let angle = Stance {
        hips: [0.03, -0.045, 0.0],
        turn: [0.0, 0.0, 0.0],
        chest: [14.0, 0.0, 0.0],
        head: [-20.0, 0.0, 0.0],
        hands: [[0.41, 0.235, 0.06], [0.41, -0.235, 0.06]],
        elbows: [[1.0, -0.6, -0.1], [1.0, 0.6, -0.1]],
        fingers: [[0.0, 1.0, 0.05], [0.0, -1.0, 0.05]],
        palms: [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]],
        grips: [OPEN; 2],
        feet: [[0.09, 0.0, 0.0, 10.0, 0.0], [0.09, 0.0, 0.0, 10.0, 0.0]],
        ..S
    };
    let other = Stance { hips: [-0.03, -0.045, 0.0], ..angle.mirrored() };
    let square = Stance {
        hips: [0.0, -0.085, -0.01],
        chest: [0.0, 5.0, 0.0],
        head: [0.0, 10.0, 0.0],
        hands: [[0.18, -0.23, 0.28]; 2],
        elbows: [[0.2, -0.6, -1.0]; 2],
        fingers: [[0.0, 0.0, 1.0]; 2],
        palms: [[-1.0, 0.0, 0.0]; 2],
        ..angle
    };
    let tick = Stance { chest: [-16.0, 0.0, 0.0], head: [22.0, 0.0, 8.0], hands: [[0.18, -0.23, 0.28], [0.27, -0.08, 0.26]], fingers: [[0.0, 0.0, 1.0], [0.0, 1.0, 0.1]], palms: [[-1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]], ..square };
    Dance::new(
        vec![key(0.0, 0.42, angle), key(1.0, 0.42, other), key(2.0, 0.4, square), key(2.5, 0.34, tick), key(3.0, 0.36, tick.mirrored()), key(4.0, 0.42, other), key(5.0, 0.42, angle), key(5.5, 0.4, square), key(6.0, 0.36, tick.mirrored()), key(7.0, 0.36, tick).winks(0)],
        0.014,
    )
}

/// A wave from the head down to the knees, and up again.
fn roll() -> Dance {
    let tall = Stance {
        hips: [0.02, -0.02, -0.03],
        turn: [14.0, -4.0, 0.0],
        waist: [0.0, -7.0, 0.0],
        chest: [0.0, -12.0, 0.0],
        head: [8.0, -14.0, 0.0],
        hands: [[0.22, -0.25, 0.22], [0.22, -0.25, 0.22]],
        elbows: [[0.8, -0.5, -0.6]; 2],
        fingers: [[-0.2, 0.55, 0.7]; 2],
        palms: [[0.0, -0.6, 0.7]; 2],
        grips: [OPEN; 2],
        feet: [[0.09, 0.05, 0.0, 14.0, 0.0], [0.09, -0.03, 0.0, 14.0, 10.0]],
        ..S
    };
    let deep = Stance { hips: [0.0, -0.13, -0.07], turn: [14.0, 13.0, 0.0], waist: [0.0, 9.0, 0.0], chest: [0.0, 13.0, 0.0], head: [6.0, 4.0, 0.0], hands: [[0.24, -0.38, 0.17], [0.24, -0.38, 0.17]], ..tall };
    let through = Stance { hips: [0.0, -0.06, 0.05], turn: [14.0, -9.0, 0.0], waist: [0.0, -8.0, 0.0], chest: [0.0, 9.0, 0.0], head: [6.0, 8.0, 0.0], hands: [[0.27, -0.43, 0.05], [0.27, -0.43, 0.05]], ..tall };
    let flick = Stance { hips: [0.05, -0.03, 0.0], turn: [-16.0, 0.0, 7.0], chest: [-12.0, -6.0, 6.0], head: [-20.0, -5.0, 9.0], hands: [[0.2, -0.4, 0.1], [0.13, 0.2, 0.1]], elbows: [S.elbows[0], [1.0, 0.2, 0.1]], fingers: [[0.0; 3], [-0.6, 0.5, -0.5]], palms: [[0.0; 3], [-0.8, 0.0, 0.3]], feet: [[0.09, 0.05, 0.0, 14.0, 26.0], [0.09, -0.03, 0.0, 14.0, 0.0]], ..tall };
    Dance::new(twice(vec![key(0.0, 0.7, tall), key(1.0, 0.8, deep), key(2.0, 0.8, through), key(3.0, 0.6, flick).glad(0.6)]), 0.014)
}

/// Wound up, once about, and there she is.
fn spin() -> Dance {
    let wound = Stance {
        hips: [-0.03, -0.07, 0.0],
        turn: [-22.0, 4.0, 0.0],
        waist: [-8.0, 0.0, 0.0],
        chest: [-14.0, 4.0, 0.0],
        head: [0.0, 3.0, 0.0],
        hands: [[0.06, -0.12, 0.26], [0.42, -0.1, -0.12]],
        elbows: [[1.0, -0.2, 0.0], [0.6, -0.4, -0.8]],
        grips: [EASY, OPEN],
        feet: [[0.02, 0.05, 0.0, 6.0, 0.0], [0.06, -0.04, 0.0, 20.0, 18.0]],
        ..S
    };
    let tight = Stance {
        hips: [0.0, 0.012, 0.0],
        turn: [0.0; 3],
        chest: [0.0, -3.0, 0.0],
        head: [0.0, -3.0, 0.0],
        hands: [[0.03, -0.13, 0.22], [0.03, -0.07, 0.24]],
        elbows: [[1.0, -0.4, 0.0]; 2],
        fingers: [[-0.7, 0.6, 0.2]; 2],
        palms: [[-0.2, 0.0, -1.0]; 2],
        grips: [FIST; 2],
        feet: [[-0.055, 0.0, 0.0, 6.0, 34.0], [-0.045, 0.02, 0.0, 6.0, 40.0]],
        ..S
    };
    let there = Stance {
        hips: [0.08, -0.05, 0.0],
        turn: [12.0, 0.0, -9.0],
        waist: [0.0, 0.0, 6.0],
        chest: [-8.0, -8.0, 6.0],
        head: [-6.0, -6.0, 9.0],
        hands: [[0.5, 0.3, 0.14], [0.55, -0.2, 0.14]],
        elbows: [[0.6, -0.8, -0.2]; 2],
        fingers: [[0.7, 0.7, 0.2], [0.9, -0.2, 0.3]],
        palms: [[-0.3, 0.3, 0.9], [0.0, 0.0, 1.0]],
        grips: [OPEN; 2],
        feet: [[0.1, 0.0, 0.0, 16.0, 0.0], [0.17, 0.02, 0.0, 22.0, 14.0]],
        ..S
    };
    let (f, p) = ON_HIP;
    let rest = Stance { hips: [-0.075, -0.035, 0.0], turn: [-10.0, 0.0, 8.0], waist: [0.0, 0.0, -5.0], chest: [6.0, -3.0, -4.0], head: [4.0, 0.0, -8.0], hands: [HIP, [0.22, -0.46, 0.06]], elbows: [WIDE, S.elbows[1]], fingers: [f, [0.0; 3]], palms: [p, [0.0; 3]], grips: [EASY; 2], feet: [[0.14, 0.03, 0.0, 20.0, 18.0], [0.08, 0.0, 0.0, 12.0, 0.0]], ..S };
    Dance { spin: Some([1.0, 3.0, 1.0]), ..Dance::new(vec![key(0.0, 0.8, wound), key(1.6, 0.7, tight), key(3.0, 0.6, there).glad(1.0), key(5.0, 0.7, rest).winks(1), key(6.0, 0.7, rest.mirrored()), key(7.0, 0.7, rest)], 0.02) }
}

/// Off the floor on every beat, a fist in the air.
fn jump() -> Dance {
    let up = Stance {
        hips: [0.0, 0.0, 0.0],
        chest: [0.0, -6.0, 0.0],
        head: [0.0, -10.0, 4.0],
        hands: [[0.2, 0.43, 0.08], [0.26, -0.12, 0.25]],
        elbows: [[1.0, 0.0, 0.0], [0.7, -0.8, -0.2]],
        grips: [FIST; 2],
        feet: [[0.05, 0.0, 0.0, 10.0, 42.0], [0.05, 0.0, 0.0, 10.0, 42.0]],
        shrug: [0.4, 0.0],
        ..S
    };
    let down = Stance { hips: [0.0, -0.13, -0.03], turn: [0.0, 10.0, 0.0], chest: [0.0, 7.0, 0.0], head: [0.0, 2.0, 0.0], hands: [[0.24, 0.12, 0.2], [0.26, -0.3, 0.12]], feet: [[0.06, 0.0, 0.0, 12.0, 0.0], [0.06, 0.0, 0.0, 12.0, 0.0]], shrug: [0.0; 2], ..up };
    let mut keys = Vec::new();
    for i in 0..8 {
        let flip = i >= 4;
        let (a, b) = if flip { (down.mirrored(), up.mirrored()) } else { (down, up) };
        keys.push(key(i as f32, if i % 4 == 0 { 0.62 } else { 0.4 }, a).glad(0.9));
        keys.push(key(i as f32 + 0.45, 0.4, b).glad(1.0));
    }
    Dance { leaps: (0..8).map(|i| [i as f32 + 0.2, i as f32 + 0.86, 0.17]).collect(), ..Dance::new(keys, 0.0) }
}

/// A heel out in front and the other hand after it.
fn heels() -> Dance {
    let dig = Stance {
        hips: [-0.03, -0.075, -0.035],
        turn: [-14.0, 6.0, 0.0],
        chest: [22.0, 2.0, 0.0],
        head: [0.0, 0.0, 5.0],
        hands: [[0.25, -0.24, -0.06], [0.1, -0.02, 0.45]],
        elbows: [[0.5, -0.2, -1.0], [0.8, -0.6, 0.0]],
        fingers: [[0.0; 3], [0.0, 0.1, 1.0]],
        palms: [[0.0; 3], [-0.2, -1.0, 0.0]],
        grips: [FIST, FIST],
        feet: [[0.05, 0.2, 0.0, 14.0, -24.0], [0.05, -0.02, 0.0, 14.0, 0.0]],
        ..S
    };
    let back = Stance {
        hips: [0.0, -0.04, 0.0],
        turn: [0.0, 3.0, 0.0],
        chest: [0.0, 0.0, 0.0],
        hands: [[0.24, -0.22, 0.18]; 2],
        elbows: [[0.7, -0.3, -1.0]; 2],
        grips: [FIST; 2],
        feet: [[0.05, 0.0, 0.0, 12.0, 0.0]; 2],
        ..S
    };
    Dance::new(twice(vec![key(0.0, 0.42, dig).glad(0.6), key(1.0, 0.42, back), key(2.0, 0.42, dig.mirrored()).glad(0.6), key(3.0, 0.42, back)]), 0.03)
}

/// One hand goes round where the ring of light is.
fn ring() -> Dance {
    let at = |[x, y, z]: [f32; 3], fingers: [f32; 3], lean: f32, hip: f32| Stance {
        hips: [hip, -0.035, 0.0],
        turn: [hip * 130.0, 0.0, -hip * 90.0],
        waist: [0.0, 0.0, lean * 0.5],
        chest: [0.0, -5.0, lean],
        head: [-x * 50.0, -9.0, lean * 0.8],
        hands: [[0.27, -0.42, 0.06], [x, y, z]],
        elbows: [S.elbows[0], [1.0, -0.1, 0.1]],
        fingers: [[0.0; 3], fingers],
        palms: [[0.0; 3], [-0.7, 0.0, 0.6]],
        grips: [EASY, OPEN],
        feet: [[0.08, 0.0, 0.0, 14.0, if hip > 0.0 { 0.0 } else { 20.0 }], [0.08, 0.0, 0.0, 14.0, if hip > 0.0 { 20.0 } else { 0.0 }]],
        ..S
    };
    Dance::new(
        twice(vec![
            key(0.0, 0.9, at([0.0, -0.17, 0.34], [-0.85, 0.35, 0.4], 6.0, 0.06)),
            key(1.0, 0.95, at([0.46, -0.02, 0.2], [0.3, 0.75, 0.5], -3.0, 0.0)),
            key(2.0, 0.95, at([0.4, 0.3, 0.06], [0.1, 0.95, 0.1], -8.0, -0.05)).glad(0.6),
            key(3.0, 0.95, at([0.13, 0.49, 0.0], [-0.3, 0.9, 0.1], 5.0, -0.02)).glad(0.8),
        ]),
        0.018,
    )
}

/// A hand behind the ear, and one that asks for more.
fn call() -> Dance {
    let ear = Stance {
        hips: [0.09, -0.05, 0.02],
        turn: [16.0, 6.0, -8.0],
        waist: [0.0, 4.0, 7.0],
        chest: [6.0, 6.0, 10.0],
        head: [22.0, 0.0, 14.0],
        hands: [[0.275, 0.1, 0.07], [0.38, -0.2, 0.3]],
        elbows: [[1.0, 0.1, -0.1], LOW],
        fingers: [[-0.25, 0.95, 0.0], [0.3, 0.2, 0.9]],
        palms: [[0.0, 0.1, 1.0], [-0.1, 1.0, -0.1]],
        grips: [OPEN; 2],
        feet: [[0.12, 0.06, 0.0, 18.0, 0.0], [0.12, -0.04, 0.0, 14.0, 26.0]],
        ..S
    };
    let more = Stance { hands: [ear.hands[0], [0.37, -0.11, 0.27]], fingers: [ear.fingers[0], [0.2, 0.85, 0.3]], palms: [ear.palms[0], [-0.1, 0.4, -0.9]], hips: [0.07, -0.025, 0.0], chest: [4.0, -2.0, 8.0], ..ear };
    let fists = Stance { hips: [-0.06, -0.06, 0.0], turn: [-8.0, 0.0, 7.0], chest: [0.0, -5.0, -5.0], head: [0.0, -8.0, -6.0], hands: [[0.27, 0.36, 0.12], [0.2, -0.2, 0.24]], elbows: [[1.0, -0.2, 0.0], LOW], grips: [VEE, FIST], fingers: [[0.15, 0.95, 0.1], [0.0; 3]], palms: [[0.0, 0.0, 1.0], [0.0; 3]], feet: [[0.12, 0.0, 0.0, 14.0, 22.0], [0.1, 0.0, 0.0, 14.0, 0.0]], shrug: [0.2, 0.0], ..S };
    Dance::new(vec![key(0.0, 0.7, ear), key(1.0, 0.5, more), key(2.0, 0.5, ear), key(3.0, 0.5, more), key(4.0, 0.55, fists).winks(0), key(5.0, 0.5, fists.mirrored()).glad(0.9), key(6.0, 0.5, fists).glad(0.9), key(7.0, 0.5, fists.mirrored()).glad(0.9)], 0.026)
}


/// How far something is that set out for its place: slow to start, there at 1, a little past
/// it, and back.
fn reach(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let (a, b) = (3.05, 3.2);
    1.0 - (-a * x).exp() * ((b * x).cos() + a / b * (b * x).sin())
}

/// What is danced: for each eight beats, counted from the song's first, which dance it is and
/// whether it goes the other way about.
pub type Plan<'a> = &'a dyn Fn(i32) -> (usize, bool);

struct Moment {
    stance: Stance,
    joy: f32,
    wink: [f32; 2],
}

/// What the music does to a dance.
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    /// Beats counted.
    pub beat: f32,
    /// Beats a second.
    pub pace: f32,
    /// How far everything goes, about 1.
    pub much: f32,
    /// How hard the beat is heard.
    pub hard: f32,
    /// Where whoever watches is: to the figure's left and up from its eyes, in radians.
    pub watcher: [f32; 2],
}

/// How far each eye turns for a look all the way to one side, and up, in radians.
const EYES: [f32; 2] = [0.2, 0.13];

/// One who dances: what she stands on, and every dance as it is for her arms and legs.
#[derive(Clone, Debug)]
pub struct Dancer {
    pub bones: Skeleton,
    /// Which row of her faces each of [`SHAPES`] is.
    pub shapes: [Option<u8>; SHAPES.len()],
    all: Vec<Dance>,
    rest: Stance,
}

impl Dancer {
    pub fn new(bones: Skeleton, shapes: [Option<u8>; SHAPES.len()]) -> Self {
        let mut all: Vec<Dance> = DANCES.iter().map(|d| d.0()).collect();
        for key in all.iter_mut().flat_map(|d| &mut d.keys) {
            key.stance = key.stance.settled(&bones);
        }
        Self { rest: Stance::REST.settled(&bones), bones, shapes, all }
    }

    /// Where a dance has got to at `beat`. The feet go by themselves, or they would slide.
    fn moment(&self, plan: Plan, beat: f32) -> Moment {
        let all = &self.all;
        let block = (beat / LONG).floor() as i32;
        // The keys that still tell: those of these eight beats and the last ones before.
        let mut keys: Vec<Key> = Vec::with_capacity(32);
        for b in block - 1..=block + 1 {
            let (which, flip) = plan(b);
            let start = b as f32 * LONG;
            let dance = &all[which.min(all.len() - 1)];
            keys.extend(dance.keys.iter().enumerate().map(|(i, k)| {
                let k = if flip { k.mirrored(0.0) } else { *k };
                // From one dance to the next may be a long way.
                Key { at: k.at + start, go: if i == 0 { k.go.max(0.92) } else { k.go }, ..k }
            }));
        }
        // Nobody sets out for one pose long before the last one is reached.
        for i in 1..keys.len() {
            let free = keys[i - 1].at - 0.3;
            keys[i].go = keys[i].go.min(keys[i].at - free);
        }
        let last = keys.iter().rposition(|k| k.at - k.go <= beat).unwrap_or(0);
        let mut out = Moment { stance: keys[last].stance, joy: keys[last].joy, wink: [0.0; 2] };
        let mut numbers = *out.stance.numbers();
        for i in (last.saturating_sub(5).max(1)..=last).rev() {
            let (k, before) = (&keys[i], &keys[i - 1]);
            let left = reach((beat - (k.at - k.go)) / k.go) - 1.0;
            for ((n, to), from) in numbers.iter_mut().zip(k.stance.numbers()).zip(before.stance.numbers()) {
                *n += (to - from) * left;
            }
            out.joy += (k.joy - before.joy) * left;
        }
        out.stance = bytemuck::cast(numbers);
        if let Some(eye) = keys[last].wink {
            let since = beat - keys[last].at;
            out.wink[eye] = smooth((since + 0.25) / 0.2) * (1.0 - smooth((since - 0.7) / 0.2));
        }
        // Feet: from where they stood to where they go in one step, up and down again.
        for side in 0..2 {
            // One foot step is over before the next is begun.
            let go = |i: usize| if i == 0 { 0.5 } else { (keys[i].at - keys[i - 1].at).min(keys[i].go).min(0.55) };
            let last = (0..keys.len()).rposition(|i| keys[i].at - go(i) <= beat).unwrap_or(0);
            let mut foot = keys[last].stance.feet[side];
            let from = keys[last.saturating_sub(1)].stance.feet[side];
            let (at, go) = (keys[last].at, go(last));
            let x = sat((beat - (at - go)) / go);
            let p = smooth(x);
            let far = (foot[0] - from[0]).hypot(foot[1] - from[1]);
            for n in 0..5 {
                foot[n] = lerp(from[n], foot[n], p);
            }
            let up = (x * std::f32::consts::PI).sin().max(0.0);
            foot[2] += up * (far * 0.42).min(0.075);
            foot[4] += up * sat(far / 0.1) * 24.0;
            out.stance.feet[side] = foot;
        }
        out
    }

    /// The whole stance at a beat: each part of the body a little after the one that moves it.
    fn whole(&self, plan: Plan, d: &Drive) -> (Stance, f32, [f32; 2]) {
        let hips = self.moment(plan, d.beat);
        let arms = self.moment(plan, d.beat - 0.07);
        let ends = self.moment(plan, d.beat - 0.14);
        let mut s = hips.stance;
        s.chest = arms.stance.chest;
        s.hands = arms.stance.hands;
        s.elbows = arms.stance.elbows;
        s.shrug = arms.stance.shrug;
        s.head = arms.stance.head;
        s.fingers = ends.stance.fingers;
        s.palms = ends.stance.palms;
        s.grips = ends.stance.grips;
        // Everything smaller for a quiet song.
        let feet = s.feet;
        let mut out = self.rest.toward(&s, d.much);
        out.feet = feet;
        (out, hips.joy, hips.wink)
    }

    /// Where in its eight beats a dance spins or is in the air.
    fn thrown(&self, plan: Plan, beat: f32) -> (f32, f32) {
        let all = &self.all;
        let block = (beat / LONG).floor();
        let (which, flip) = plan(block as i32);
        let dance = &all[which.min(all.len() - 1)];
        let at = beat - block * LONG;
        let spin = dance.spin.map_or(0.0, |[from, to, turns]| turns * smoother((at - from) / (to - from)) * if flip { -1.0 } else { 1.0 });
        let leap = dance.leaps.iter().map(|[from, to, high]| {
            let x = sat((at - from) / (to - from));
            high * 4.0 * x * (1.0 - x)
        });
        (spin, leap.fold(0.0, f32::max))
    }

    fn stance(&self, plan: Plan, d: &Drive) -> (Stance, f32, [f32; 2]) {
        let (mut s, joy, wink) = self.whole(plan, d);
        let (turned, up) = self.thrown(plan, d.beat);
        let block = (d.beat / LONG).floor() as i32;
        let bounce = self.all[plan(block).0.min(self.all.len() - 1)].bounce;
        // Down on the beat and up between, the whole body with it.
        let f = d.beat.rem_euclid(1.0);
        let down = (0.5 + 0.5 * (f * std::f32::consts::TAU).cos()).powf(1.4);
        let give = bounce * d.much * (0.45 + 0.55 * d.hard);
        s.hips[1] -= give * down;
        s.waist[1] += give * 90.0 * down;
        s.chest[1] += give * 80.0 * (down - 0.4);
        s.head[1] += give * 150.0 * (down - 0.45);
        // Breath.
        let breath = (d.beat / d.pace.max(0.3) * 1.7).sin();
        s.chest[1] -= breath * 0.7;
        s.shrug[0] += breath * 0.03;
        s.shrug[1] += breath * 0.03;
        // It looks at whoever watches as far as the pose leaves it to.
        s.head[0] = lerp(s.head[0], d.watcher[0].to_degrees().clamp(-62.0, 62.0), 0.58);
        s.head[1] = lerp(s.head[1], (-d.watcher[1].to_degrees()).clamp(-26.0, 22.0), 0.42);
        s.spin = turned;
        s.leap = up * d.much.min(1.0);
        (s, joy, wink)
    }

    /// Everything of her at a moment, cloth and hair where they have got to.
    pub fn at(&self, plan: Plan, d: &Drive) -> (Whole, Face) {
        let bones = &self.bones;
        let (now, joy, wink) = self.stance(plan, d);
        let posed = Posed::of(bones, &now);
        let t = d.beat / d.pace.max(0.3);
        let was = |ago: f32| Posed::trunk(bones, &self.stance(plan, &Drive { beat: d.beat - ago * d.pace, ..*d }).0);
        let mut whole = Whole::of(bones, &posed, t, &was);
        // The eyes make up for what the head does not.
        let head = posed.turn[bones::HEAD as usize];
        let to = Quat::from_rotation_y(now.spin * std::f32::consts::TAU).inverse() * head * Vec3::Z;
        let (yaw, pitch) = (to.x.atan2(to.z), to.y.asin());
        let gaze = [((d.watcher[0] - yaw) * 2.6).clamp(-0.85, 0.85), ((d.watcher[1] - pitch) * 2.6).clamp(-0.7, 0.7)];
        for eye in [bones::EYE as usize, bones::EYE as usize + 1] {
            whole.turn[eye] = head * Quat::from_rotation_y(gaze[0] * EYES[0]) * Quat::from_rotation_x(-gaze[1] * EYES[1]);
        }
        let mut face = Face { gaze, ..Face::CALM };
        // Both eyes shut when she blinks, one when she winks, and a little smaller for a smile.
        let shut = blink(t, 7);
        face.shapes[shape::BLINK] = shut.max(0.1 * joy) * (1.0 - wink[0].max(wink[1]));
        for eye in 0..2 {
            face.shapes[shape::WINK + eye] = wink[eye];
        }
        face.shapes[shape::SMILE] = 0.35 + 0.5 * joy;
        face.shapes[shape::BROWS_GLAD] = 0.55 * joy;
        (whole, face)
    }

    /// Dance `number` over and over, for a look at it; past the last one, all of them in turn.
    pub fn show(&self, number: usize, beat: f32) -> (Whole, Face) {
        let n = self.all.len();
        let plan = move |b: i32| if number < n { (number, false) } else { ([1usize, 2, 6, 8, 4, 7, 3, 5, 9, 10, 0][b.rem_euclid(11) as usize], b.rem_euclid(2) == 1) };
        let drive = Drive { beat, pace: 2.1, much: 1.0, hard: 1.0, watcher: [0.0, 0.0] };
        let (whole, mut face) = self.at(&plan, &drive);
        // Some singing, to see the mouth.
        let step = (beat * 1.5).floor();
        let f = beat * 1.5 - step;
        let says = rand(5, step as u32) > 0.3;
        let open = if says { smooth(f / 0.2) * (1.0 - smooth((f - 0.55) / 0.4)) } else { 0.0 };
        let vowel = [shape::A, shape::A, shape::I, shape::U, shape::E, shape::O][(rand(9, step as u32) * 6.0) as usize % 6];
        face.shapes[vowel] = open * (0.6 + 0.4 * rand(11, step as u32));
        face.shapes[shape::SMILE] *= 1.0 - open * 0.6;
        (whole, face)
    }
}

/// How far shut the eyes are for a blink, `t` seconds in.
fn blink(t: f32, seed: u32) -> f32 {
    let every = 2.9;
    let slot = (t / every).floor();
    let from = slot * every + 0.3 + rand(seed, slot as i32 as u32) * 2.2;
    let one = |at: f32| smooth((t - at) / 0.055) * (1.0 - smooth((t - at - 0.075) / 0.1));
    let twice = rand(seed, slot as i32 as u32 ^ 0x5bd1) > 0.78;
    one(from).max(if twice { one(from + 0.27) } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinetic::show::singers::Who;

    /// Nobody moves like that: no joint gets anywhere faster than an arm can throw, and none is
    /// suddenly somewhere else, whichever dance comes after whichever.
    #[test]
    fn nobody_jumps_from_pose_to_pose() {
        let both = Who::ALL.map(|w| w.dancer().expect("a model"));
        let n = both[0].all.len();
        let pace = 2.1;
        // How fast, which bone, from which dance to which, when, and who.
        type Fast = (f32, u8, usize, usize, f32, usize);
        let mut worst: Vec<Fast> = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..2 * n)
                .map(|job| {
                    let (who, a) = (job / n, job % n);
                    let her = both[who];
                    scope.spawn(move || {
                        let mut all: Vec<Fast> = Vec::new();
                        for b in 0..n {
                            let plan = move |block: i32| (if block <= 0 { a } else { b }, (a + b + block as usize) % 2 == 1);
                            let step = 1.0 / 90.0;
                            let mut before: Option<Posed> = None;
                            let mut most = [(0.0f32, 0.0f32); 11];
                            let told = [bones::HIPS, bones::CHEST, bones::HEAD, bones::FORE, bones::FORE + 1, bones::HAND, bones::HAND + 1, bones::SHIN, bones::SHIN + 1, bones::FOOT, bones::FOOT + 1];
                            let mut beat = 4.0;
                            while beat < 12.0 {
                                let drive = Drive { beat, pace, much: 1.0, hard: 1.0, watcher: [0.0; 2] };
                                let posed = Posed::of(&her.bones, &her.stance(&plan, &drive).0);
                                if let Some(before) = &before {
                                    for (bone, most) in told.iter().zip(&mut most) {
                                        let i = *bone as usize;
                                        // A turn counts as what it does a hand's length away.
                                        let turned = posed.turn[i].angle_between(before.turn[i]) * 0.17;
                                        let fast = posed.at[i].distance(before.at[i]).max(turned) / (step / pace);
                                        if fast > most.0 {
                                            *most = (fast, beat);
                                        }
                                    }
                                }
                                before = Some(posed);
                                beat += step;
                            }
                            all.extend(told.iter().zip(most).map(|(bone, (fast, at))| (fast, *bone, a, b, at, who)));
                        }
                        all
                    })
                })
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
        });
        worst.sort_by(|x, y| y.0.total_cmp(&x.0));
        let mut told: Vec<(usize, usize, i32)> = Vec::new();
        for w in &worst {
            // Each move once.
            let (which, at) = if w.4 < 8.0 { (w.2, w.4) } else { (w.3, w.4 - 8.0) };
            let name = (w.5, which, (at * 2.0).round() as i32);
            if w.0 < 10.0 || told.contains(&name) {
                continue;
            }
            told.push(name);
            println!("{:.1} m/s: {:?}'s bone {} from dance {} to {} at {:.2}", w.0, Who::ALL[w.5], w.1, w.2, w.3, w.4);
        }
        assert!(worst[0].0 < 12.0, "{:?}", worst[0]);
    }
}
