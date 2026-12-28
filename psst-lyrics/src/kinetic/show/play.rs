//! Words in motion: how a piece arrives, what it does while it stands there, how it leaves,
//! and what flies off it. All of it follows from the song time alone, so a film can be
//! entered anywhere and always looks the same there.

use glam::{Mat4, Quat, Vec3};

use super::{
    kit::Kit,
    letters::{Letters, Make},
    motion::{bounce, either, into, lerp, out, out_fast, past, rand, sat, smooth, springy},
    station::{Come, Go, Knock, Piece, Prop},
    still,
    world::vivid,
};
use crate::{
    kinetic::{film::Fx, lexicon::Life},
    space::{Air, Body, Engine, How, List, Stuff},
};

/// The moment a frame shows.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub t: f32,
    /// The beat's kick and the bar's, 0..1, when a beat is heard.
    pub beat: f32,
    pub bar: f32,
    /// Which beat it is.
    pub count: u32,
    /// How much may move, 0 for a reader who wants it still.
    pub motion: f32,
    /// No flicker.
    pub steady: bool,
    pub eye: Vec3,
    /// What a line that is over sinks into, and how far it has.
    pub ground: [f32; 3],
    pub leave: f32,
}

/// How long a word slams for before it lands.
const SLAM: f32 = 0.13;
const FALL: f32 = -26.0;
/// How bright the air is behind a word that is lit along its sides.
const HALO: f32 = 0.24;
/// How long a die takes over a quarter turn, and a column to its next side.
const ROLL: f32 = 0.32;
const TURN: f32 = 0.46;
/// How long after its last sound a word is still being read.
const READ: f32 = 0.24;

/// How far a die of size `high` has rolled `a` after it began, 0..1, and how high that lifts it.
fn rolled(a: f32, high: f32) -> (f32, f32) {
    let k = past(a / ROLL);
    let angle = k * std::f32::consts::FRAC_PI_2;
    // On its edge half way over.
    (k, (angle.sin().abs() + angle.cos().abs() - 1.0).max(0.0) * high * 0.5 + (sat(a / ROLL) * std::f32::consts::PI).sin() * high * 0.12)
}

/// What a die knocked away from `middle`, and all that is on it, has moved by after `u`.
fn tumbled(seed: u32, turn: Quat, middle: Vec3, u: f32) -> Mat4 {
    let r = |k: u32| either(seed, 40 + k);
    // Out of the way of whoever looks at it, not into their face.
    let way = Vec3::new(r(1) * 7.0, 4.0 + 4.0 * r(2).abs(), -3.0 - 5.0 * r(3).abs());
    let spin = turn * Quat::from_rotation_x(-r(4).abs() * 7.0 * u) * Quat::from_rotation_z(r(5) * 5.0 * u) * turn.inverse();
    Mat4::from_translation(middle + turn * way * u + Vec3::Y * 0.5 * FALL * u * u) * Mat4::from_quat(spin) * Mat4::from_translation(-middle)
}

fn mix3(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| lerp(a[i], b[i], k))
}

/// How far round a word that spins has gone at `t`: it swings to the front as it is sung, stays
/// there for as long as it lasts, and only when it has been read goes round once, with its back
/// to the reader on the way.
fn spun(p: &Piece, t: f32) -> f32 {
    turned_about(t - p.on, t - p.sung - p.hold.clamp(0.2, 2.5) - READ)
}

/// The same `a` after it set off and `over` after it has been read.
fn turned_about(a: f32, over: f32) -> f32 {
    -0.6 * (1.0 - springy(a * 1.1)) + std::f32::consts::TAU * smooth(over / 0.8)
}

/// Strikes, stutters, and burns steady. Lit from the first frame, so the word is there the
/// moment it is sung.
fn sputter(a: f32, seed: u32) -> f32 {
    if a <= 0.0 {
        return 0.0;
    }
    if a < 0.07 {
        return 1.3;
    }
    if a >= 0.38 {
        return 1.0;
    }
    let step = (a / 0.045) as u32;
    let on = rand(seed, 300 + step) < 0.3 + a * 1.5;
    if on {
        0.85 + 0.35 * rand(seed, 340 + step)
    } else {
        0.45
    }
}

/// One letter, or a whole word, off its place.
#[derive(Clone, Copy)]
struct Off {
    shift: Vec3,
    turn: Quat,
    scale: Vec3,
    /// 0 there, 1 all gone.
    gone: f32,
}

const HOME: Off = Off {
    shift: Vec3::ZERO,
    turn: Quat::IDENTITY,
    scale: Vec3::ONE,
    gone: 0.0,
};

/// Adds a word's letters, and what flies off them, to `list`.
pub fn piece(p: &Piece, now: &Now, kit: &Kit, letters: &mut Letters, engine: &mut Engine, list: &mut List) {
    let a = now.t - p.on;
    if a < 0.0 {
        return;
    }
    let u = now.t - p.off;
    if u > 1.6 || (u > 0.0 && p.go == Go::Cut) || now.leave >= 1.0 {
        return;
    }
    if p.ghost > 0.0 {
        ghost(p, now, letters, engine, list);
        return;
    }
    let move_ = now.motion;
    let still = move_ <= 0.0;
    let n = p.word.letters.len().max(1);
    let few = (9.0 / n as f32).min(1.0);
    let (w, h) = (p.word.width() * p.size, p.word.height() * p.size);
    let mid = p.word.mid();
    // One that waits unlit is there already.
    let come = if still && p.come != Come::Light { Come::Fade } else { p.come };
    let slid = if still { Vec3::ZERO } else { p.drift * a };

    // The whole word first.
    let mut whole = Mat4::IDENTITY;
    let mut deep = p.deep.max(0.01);
    let mut light = 1.0;
    let mut gone = 0.0;
    match come {
        Come::Slam => {
            // From the lens onto its place, and it gives a little as it lands.
            let k = sat(a / SLAM);
            let toward = p.place.inverse().transform_point3(now.eye);
            let back = 1.0 - k * k;
            whole = Mat4::from_translation(toward * back * 0.72 + Vec3::Z * back * 0.4)
                * Mat4::from_rotation_z(back * either(p.seed, 1) * 0.35)
                * Mat4::from_rotation_x(back * 0.3);
            let b = (a - SLAM).max(0.0);
            let give = (-9.0 * b).exp() * (24.0 * b).cos() * if k >= 1.0 { 0.10 } else { 0.0 };
            whole *= Mat4::from_scale(Vec3::new(1.0 + give, 1.0 + give, 1.0 - give * 2.0));
        }
        Come::Swing => {
            let s = if p.seed & 1 == 0 { 1.0 } else { -1.0 };
            let angle = (1.0 - springy(a * 1.25)) * 1.75 * s;
            let hinge = Mat4::from_translation(Vec3::new(-w * 0.5 * s, 0.0, 0.0));
            whole = hinge * Mat4::from_rotation_y(angle) * hinge.inverse();
        }
        Come::Fly => {
            let k = out_fast(a / 0.5);
            let s = if p.seed & 2 == 0 { 1.0 } else { -1.0 };
            whole = Mat4::from_translation(Vec3::new(s * (1.0 - k) * 16.0, 0.0, (1.0 - k) * 3.0))
                * Mat4::from_rotation_y(s * (1.0 - k) * 1.3)
                * Mat4::from_rotation_z(s * (1.0 - k) * -0.3);
        }
        Come::Grow => {
            let k = past(a / 0.36);
            let own = deep;
            deep = (own * (0.04 + 0.96 * k)).max(0.01);
            // Its back stays where it is; the face comes out.
            whole = Mat4::from_translation(Vec3::Z * (deep - own));
            gone = 1.0 - sat(a / 0.12);
        }
        Come::Fade => {
            gone = 1.0 - smooth(a / if still { 0.25 } else { 0.6 });
            if !still {
                whole = Mat4::from_translation(Vec3::Z * (1.0 - out(a / 1.1)) * -0.9);
            }
        }
        Come::Flicker => light = if now.steady { smooth(a / 0.3) } else { sputter(a, p.seed) },
        Come::Hit => {
            let k = 1.0 - out_fast(a / 0.24);
            let give = (-11.0 * a).exp() * (26.0 * a).sin() * 0.05;
            whole = Mat4::from_translation(Vec3::Z * h * 0.5 * k)
                * Mat4::from_rotation_z(k * either(p.seed, 1) * 0.12)
                * Mat4::from_scale(Vec3::splat(1.0 + 0.55 * k - give));
        }
        Come::Roll => {
            let (k, lift) = rolled(a, p.away.z.abs() * 2.0);
            whole = Mat4::from_translation(p.away + Vec3::Y * lift) * Mat4::from_rotation_x((k - 1.0) * std::f32::consts::FRAC_PI_2) * Mat4::from_translation(-p.away);
        }
        _ => {}
    }
    // Off with what it is on.
    let mut thrown = Mat4::IDENTITY;
    if u > 0.0 && !still {
        match p.go {
            Go::Roll => {
                if u > ROLL * 1.1 {
                    return;
                }
                let (k, lift) = rolled(u, p.away.z.abs() * 2.0);
                whole = Mat4::from_translation(p.away + Vec3::Y * lift) * Mat4::from_rotation_x(k * std::f32::consts::FRAC_PI_2) * Mat4::from_translation(-p.away);
            }
            // A strip of card folds flat with all that is on it.
            Go::Fold if p.plate.is_some() => {
                let k = into(u / 0.2);
                if k >= 1.0 {
                    return;
                }
                let foot = Mat4::from_translation(Vec3::Y * p.plate.map_or(0.0, |p| p.low.y));
                whole = foot * Mat4::from_rotation_x(-1.6 * k) * foot.inverse() * whole;
            }
            Go::Tumble => {
                let turn = Quat::from_mat4(&p.place);
                thrown = tumbled(p.seed, turn, p.place.transform_point3(p.away), u);
                gone = f32::max(gone, sat((u - 0.5) / 0.4));
            }
            _ => {}
        }
    }
    let held = a - p.hold.min(2.5);
    let mut melt = 0.0;
    let mut heat = 0.0;
    let mut frost = 0.0;
    if !still {
        match p.fx {
            Fx::Spin => whole *= Mat4::from_rotation_y(spun(p, now.t)),
            Fx::Stretch => {
                // The held note pulls it wide and drives its body out of the page.
                let k = smooth(a / p.hold.clamp(0.4, 3.0));
                deep *= 1.0 + 2.2 * k;
                whole *= Mat4::from_translation(Vec3::Z * p.deep * 1.5 * k) * Mat4::from_scale(Vec3::new(1.0 + 0.16 * k, 1.0, 1.0));
            }
            Fx::Big => {
                let k = 1.0 + 0.22 * springy(a * 0.9).min(1.4);
                whole *= Mat4::from_scale(Vec3::splat(k));
            }
            Fx::Small => {
                let k = lerp(1.0, 0.72, out(a / 0.6));
                whole *= Mat4::from_translation(Vec3::Y * h * 0.5 * (k - 1.0)) * Mat4::from_scale(Vec3::splat(k));
            }
            Fx::Rise => {
                whole = Mat4::from_translation(Vec3::Y * (out(a / 3.0) * h * 0.28 + (now.t * 1.6).sin() * h * 0.03)) * whole;
            }
            Fx::Flicker if !now.steady => {
                // A tube with a bad contact: it dips while it is fresh, later now and then.
                let step = (now.t * 14.0).floor();
                if rand(p.seed ^ step as u32, 5) < if a < 0.8 { 0.3 } else { 0.03 } {
                    light *= 0.6;
                }
            }
            Fx::Melt if p.make() == Make::Soft => melt = smooth((held.max(a - 0.5)) / 2.6) * 0.9,
            Fx::Burn => heat = smooth(a / 0.5),
            Fx::Freeze => frost = smooth((a - 0.12) / 0.4),
            _ => {}
        }
        // The word the line is built on breathes with the beat, and steps out on the bar.
        if p.strong && frost == 0.0 && a > 0.2 {
            let bar = now.bar * move_.min(1.0);
            whole *= Mat4::from_translation(Vec3::Z * h * 0.16 * bar) * Mat4::from_scale(Vec3::splat(1.0 + 0.035 * now.beat * move_.min(1.0) + 0.03 * bar));
            // One lit along its sides keeps still, or its gaps close.
            light *= 1.0 + if p.finish.rimmed() { 0.08 } else { 0.08 + 0.42 * vivid(p.finish.face) } * bar;
        }
    }
    let mut act = Vec3::ZERO;
    if let (Some(life), false) = (p.life, still) {
        whole *= living(life, p, a, now, &mut act, &mut light);
    }
    if act.x > 0.0 {
        gone = 1.0 - (1.0 - gone) * (1.0 - act.x);
    }

    let mut finish = p.finish;
    if come == Come::Light {
        // As far off its ground as can just be read, until it is sung.
        let lit = lit(p, now.t);
        let off = if finish.stuff == Stuff::Glow { 0.3 } else { 0.2 };
        let of = |face: [f32; 3]| mix3(super::linear(mix3(super::encoded(now.ground), super::encoded(face), off)), face, lit);
        finish.face = of(finish.face);
        finish.side = of(finish.side);
        finish.glow *= lit;
        if finish.stuff == Stuff::Glow && lit < 0.3 {
            // A tube that is off is glass with the room's light on it.
            (finish.stuff, finish.gloss, finish.keep) = (Stuff::Gloss, 0.6, 0.3);
        }
    }
    if heat > 0.0 {
        finish.face = mix3(finish.face, [1.0, 0.36, 0.05], heat * 0.75);
        finish.side = mix3(finish.side, [0.7, 0.08, 0.01], heat * 0.8);
        finish.glow += heat * 0.5;
    }
    if frost > 0.0 {
        finish.face = mix3(finish.face, [0.72, 0.9, 1.0], frost * 0.75);
        finish.side = mix3(finish.side, [0.25, 0.5, 0.75], frost * 0.8);
        if finish.stuff == Stuff::Matte {
            finish.stuff = Stuff::Gloss;
        }
        finish.gloss = lerp(finish.gloss, 1.0, frost);
    }
    if now.leave > 0.0 {
        // Over: it goes back into the dark, or the wall.
        let k = smooth(now.leave * 1.4);
        finish.face = mix3(finish.face, now.ground, k * 0.9);
        finish.side = mix3(finish.side, now.ground, k * 0.75);
        finish.glow *= 1.0 - k;
        gone = f32::max(gone, smooth((now.leave - 0.35) / 0.65));
    }
    if gone >= 1.0 {
        return;
    }
    finish.glow *= light;
    // Between two sparks it can still be read.
    finish.face = finish.face.map(|c| c * light.max(0.6));
    finish.side = finish.side.map(|c| c * light.max(0.4));

    let blast = if p.fx == Fx::Explode && !still { a - p.hold.clamp(0.55, 1.6) } else { -1.0 };
    let how = How::SOLID;
    let trail = if still && come != Come::Light { 0 } else { p.trail.0 };
    let foot = -h * 0.5;
    if let Some(plate) = &p.plate {
        // It gives with the beat; the letters are printed on it.
        if !still {
            whole *= Mat4::from_scale(Vec3::splat(1.0 + 0.05 * now.beat * move_.min(1.0)));
        }
        let (size, mid) = (plate.high - plate.low, (plate.high + plate.low) * 0.5);
        let k = smooth(now.leave * 1.4);
        let color = mix3(plate.color, now.ground, k * 0.9);
        let mut body = Body::new(
            Mat4::from_translation(slid) * p.place * whole * Mat4::from_translation(mid.extend(-deep - plate.deep * 0.5)) * Mat4::from_scale(size.extend(plate.deep)),
        );
        body.color = [color[0], color[1], color[2], 1.0];
        body.side = [color[0] * 0.55, color[1] * 0.55, color[2] * 0.55, 0.0];
        body.mat = [Stuff::Matte as u32 as f32, 0.0, 0.97, 0.0];
        body.fx = [if u > 0.0 && still { f32::max(gone, sat(u / 0.25)) } else { gone }, 0.0, 0.0, rand(p.seed, 60) * 9.0];
        if body.fx[0] < 1.0 {
            list.push(kit.cube, how, body);
        }
    }
    if p.finish.rimmed() && u <= 0.0 && gone < 1.0 {
        // The light its sides throw on the air behind it.
        let size = Vec3::new(w + h * 1.6, h * 2.5, 1.0);
        let mut halo = Body::new(Mat4::from_translation(slid) * p.place * whole * Mat4::from_translation(Vec3::Z * (-deep - 0.1)) * Mat4::from_scale(size));
        halo.color = [p.finish.side[0].min(1.0), p.finish.side[1].min(1.0), p.finish.side[2].min(1.0), HALO * (finish.glow / p.finish.glow.max(0.01)).min(1.2) * (1.0 - gone)];
        halo.mat = [Air::Glow as u32 as f32, 1.0, 0.0, 0.0];
        list.push(kit.quad, How::CLEAR, halo);
    }
    for (j, l) in p.word.letters.iter().enumerate() {
        let Some(mesh) = letters.mesh(engine, l.glyph, p.make()) else { continue };
        let set = (l.mid - mid) * p.size;
        // Letters that hold on to each other move as one, about the middle of the word.
        let joined = p.word.joined;
        let (j, at) = match (joined, p.word.leftward) {
            (true, _) => (0, glam::Vec2::ZERO),
            (_, true) => (n - 1 - j, set),
            _ => (j, set),
        };
        let k = j as u32;
        let r = |i: u32| either(p.seed, k * 11 + i);
        let mut o = HOME;
        o.gone = gone;
        // How it turns: about its middle, or about its foot.
        let mut on_foot = false;
        let late = j as f32 * few;
        match come {
            Come::Drop => {
                let b = a - late * 0.022;
                if b < 0.0 {
                    continue;
                }
                let fall = bounce(b / 0.42);
                o.shift.y = (1.0 - fall) * (3.5 + 2.0 * rand(p.seed, k + 20)) * h.clamp(0.6, 2.0) * 0.6;
                o.turn = Quat::from_rotation_z((1.0 - sat(b / 0.3)) * r(1) * 0.7);
            }
            Come::Rise => {
                let b = a - late * 0.032;
                if b < 0.0 {
                    continue;
                }
                let k = past(b / 0.4);
                on_foot = true;
                o.scale = Vec3::new(1.0, k.max(0.02), 1.0);
                o.turn = Quat::from_rotation_x((1.0 - k) * -0.9);
            }
            Come::Flip => {
                let b = a - late * 0.03;
                if b < 0.0 {
                    continue;
                }
                on_foot = true;
                o.turn = Quat::from_rotation_x((1.0 - springy(b * 1.35)) * -1.55);
            }
            Come::Gather => {
                let b = a - rand(p.seed, k * 11 + 9) * 0.12;
                if b < 0.0 {
                    continue;
                }
                let k = out(b / 0.62);
                let from = Vec3::new(r(1) * 9.0, r(2) * 6.0 + 1.5, r(3) * 5.0 + 1.0);
                o.shift = from * (1.0 - k);
                o.turn = Quat::from_euler(glam::EulerRot::XYZ, r(4) * 3.0 * (1.0 - k), r(5) * 3.0 * (1.0 - k), r(6) * 2.0 * (1.0 - k));
                o.scale = Vec3::splat(0.3 + 0.7 * k);
            }
            Come::Type => {
                let step = (p.hold * 0.8 / n as f32).clamp(0.018, 0.07);
                let b = a - j as f32 * step;
                if b < 0.0 {
                    continue;
                }
                o.scale = Vec3::splat(1.0 + 0.3 * (1.0 - out(b / 0.12)));
            }
            Come::Turn => {
                let b = a - late * 0.045;
                if b < 0.0 {
                    continue;
                }
                o.turn = Quat::from_rotation_y((1.0 - past(b / 0.46)) * -1.7);
            }
            Come::Pop => {
                let b = a - late * 0.022;
                if b < 0.0 {
                    continue;
                }
                o.scale = Vec3::splat(past(b / 0.27).max(0.01));
                o.turn = Quat::from_rotation_z((1.0 - out(b / 0.3)) * r(1) * 0.5);
            }
            _ => {}
        }
        if !still {
            match p.fx {
                Fx::Fall => {
                    // Lands crooked, and topples once it has been sung.
                    let b = held.max(a - 1.0) - 0.05 * j as f32;
                    let k = bounce(b / 0.8);
                    if b > 0.0 {
                        on_foot = true;
                        // Not so far that it cannot be read any more.
                        o.turn *= Quat::from_rotation_z(k * (0.16 + 0.34 * rand(p.seed, j as u32 + 40)) * if r(2) > 0.0 { 1.0 } else { -1.0 });
                    } else {
                        o.turn *= Quat::from_rotation_z(r(3) * 0.09);
                    }
                }
                Fx::Shake if held < 0.7 => {
                    let tick = (now.t * 24.0) as u32;
                    let fade = 1.0 - sat(held / 0.7);
                    let much = 0.05 * h * fade * move_;
                    o.shift += Vec3::new(either(p.seed ^ tick, k * 2), either(p.seed ^ tick, k * 2 + 1), 0.0) * much;
                    o.turn *= Quat::from_rotation_z(either(p.seed ^ tick, k + 77) * 0.07 * fade);
                }
                Fx::Glitch => {
                    let tick = (now.t * 15.0) as u32;
                    if rand(p.seed ^ tick, 3) < if a < 0.5 { 0.75 } else { 0.16 } {
                        o.shift.x += either(p.seed ^ tick, k) * h * 0.28;
                        o.shift.z += rand(p.seed ^ tick, k + 50) * h * 0.4;
                    }
                }
                Fx::Wave => {
                    let phase = now.t * 4.2 - j as f32 * 0.75;
                    o.shift.y += phase.sin() * h * 0.09 * move_;
                    o.turn *= Quat::from_rotation_z(phase.cos() * 0.08);
                }
                Fx::Stretch => {
                    let k = smooth(a / p.hold.clamp(0.4, 3.0));
                    o.shift.x += at.x * 0.1 * k;
                }
                Fx::Burn => {
                    // It goes from the top down, once it has been sung.
                    let k = sat((held.max(a - 0.8)) / 2.8);
                    o.gone = f32::max(o.gone, k * 0.62);
                }
                _ => {}
            }
        }
        // On a beat that is heard its letters jump out of the line, some more than others.
        if !still && now.beat > 0.01 && a > 0.25 && p.life.is_none() && p.plate.is_none() && come != Come::Roll {
            let much = now.beat * move_ * (0.25 + 0.75 * rand(p.seed ^ now.count, k + 90));
            o.shift.z += h * 0.2 * much;
            o.shift.y += h * 0.05 * much;
        }
        if blast > 0.0 {
            blown(&mut o, blast, at, j, p.seed, 1.0);
        }
        if u > 0.0 && !still {
            match p.go {
                Go::Blast => blown(&mut o, u, at, j, p.seed ^ 77, 1.25),
                Go::Drop => {
                    let b = (u - rand(p.seed, k + 21) * 0.14).max(0.0);
                    o.shift.y += FALL * 0.5 * b * b;
                    o.turn *= Quat::from_rotation_z(r(7) * b * 2.4) * Quat::from_rotation_x(r(8) * b * 2.0);
                    o.gone = f32::max(o.gone, sat((b - 0.45) / 0.35));
                }
                Go::Dust => o.gone = f32::max(o.gone, smooth((u - rand(p.seed, k + 31) * 0.2) / 0.75)),
                Go::Fold if p.plate.is_none() => {
                    let b = u - late * 0.012;
                    on_foot = true;
                    o.turn *= Quat::from_rotation_x(-1.62 * into(b / 0.24));
                    if b > 0.24 {
                        continue;
                    }
                }
                Go::Part => {
                    let k = into(u / 0.4);
                    let from = p.away.truncate() + at;
                    let way = Vec3::new(from.x + r(9) * 0.6, from.y * 1.7 + r(10) * 0.4, 0.0).normalize_or(Vec3::X);
                    o.shift += Vec3::new(way.x * 10.0, way.y * 5.5, 1.5) * k;
                    o.turn *= Quat::from_rotation_y(way.x * k * 1.3) * Quat::from_rotation_z(r(11) * k * 0.7);
                    o.gone = f32::max(o.gone, sat((u - 0.32) / 0.25));
                }
                Go::Stay | Go::Cut | Go::Roll | Go::Turn | Go::Tumble | Go::Fold => {}
            }
        } else if u > 0.0 {
            o.gone = f32::max(o.gone, sat(u / 0.25));
        }
        if o.gone >= 1.0 {
            continue;
        }
        let (c, bent) = bent(p, set);
        let pivot = if on_foot { Vec3::new(0.0, foot - at.y, -deep * 0.5) } else { Vec3::new(0.0, 0.0, -deep * 0.5) };
        let origin = l.mid - l.at;
        let letter = Mat4::from_translation(Vec3::new(-origin.x * p.size, -origin.y * p.size, 0.0)) * Mat4::from_scale(Vec3::new(p.size, p.size, deep));
        let about = Mat4::from_translation(pivot) * Mat4::from_scale_rotation_translation(o.scale, o.turn, Vec3::ZERO) * Mat4::from_translation(-pivot);
        let moved = if joined {
            Mat4::from_translation(o.shift) * about * Mat4::from_rotation_translation(bent, c)
        } else {
            Mat4::from_rotation_translation(bent, c + o.shift) * about
        };
        let m = Mat4::from_translation(slid) * thrown * p.place * whole * moved * letter;
        let mut body = finish.body(m);
        body.fx = [o.gone, if finish.glow > 0.0 && p.strong && !p.finish.rimmed() { 0.35 * vivid(finish.face) } else { 0.0 }, 0.0, rand(p.seed, k + 60) * 9.0];
        if melt > 0.0 {
            body.fx[0] = 1.0 + melt;
        }
        if p.fx == Fx::Burn || p.go == Go::Dust && u > 0.0 {
            body.side[3] = 1.0;
        }
        list.push(mesh, how, body);
        // Copies of it going off behind, each a moment after the one in front.
        for c in 1..=trail {
            let b = a - SLAM * f32::from(p.come == Come::Slam) - 0.055 * c as f32;
            if b < 0.0 || o.gone > 0.0 {
                break;
            }
            let k = if still { 1.0 } else { out(b / 0.45) };
            let far = c as f32 / (trail as f32 + 1.0);
            let sway = Vec3::new((now.t * 0.9 + c as f32 * 0.35).sin() * 0.05, 0.0, 0.0) * c as f32 * move_;
            let step = p.trail.1 * c as f32 * k + sway;
            let mut copy = finish.body(p.place * Mat4::from_translation(step) * whole * moved * letter * Mat4::from_scale(Vec3::new(1.0, 1.0, 0.5)));
            // Every other one in the colour of the sides, all of them fading back.
            let own = if c % 2 == 0 || p.finish.rimmed() { finish.face } else { finish.side };
            let tone = mix3(own, now.ground, 0.18 + 0.7 * far);
            copy.color = [tone[0], tone[1], tone[2], 1.0];
            copy.side = [tone[0] * 0.6, tone[1] * 0.6, tone[2] * 0.6, 0.0];
            copy.mat = [Stuff::Matte as u32 as f32, 0.0, 0.9, finish.glow * 0.25 * (1.0 - far)];
            list.push(mesh, How { clear: false, casts: false, mirrored: true }, copy);
        }
    }
    if still || now.leave > 0.0 {
        return;
    }
    // What comes off it.
    if heat > 0.0 {
        embers(p, w, h, now, kit, list);
    }
    if come == Come::Slam && p.strong && u < 0.0 {
        shards(p, a - SLAM, w, h, kit, list);
    }
}

/// The place of a letter in its word, bent with it, and which way it faces there.
fn bent(p: &Piece, at: glam::Vec2) -> (Vec3, Quat) {
    if p.bend == 0.0 {
        return (Vec3::new(at.x, at.y, 0.0), Quat::IDENTITY);
    }
    let radius = 1.0 / p.bend;
    let angle = at.x / radius;
    (Vec3::new(radius * angle.sin(), at.y, radius * angle.cos() - radius), Quat::from_rotation_y(angle))
}

/// A word still to come: the glass it will stand in, until it does.
fn ghost(p: &Piece, now: &Now, letters: &mut Letters, engine: &mut Engine, list: &mut List) {
    let (a, u) = (now.t - p.on, now.t - p.off);
    let there = p.ghost * smooth(a / 0.14) * (1.0 - smooth(u / 0.12)) * (1.0 - smooth(now.leave * 1.6));
    if there < 0.004 {
        return;
    }
    let mid = p.word.mid();
    let mut body = Body::new(Mat4::IDENTITY);
    body.color = [p.finish.face[0], p.finish.face[1], p.finish.face[2], there];
    body.mat = [Air::Sheet as u32 as f32, 0.0, 0.0, 0.0];
    for l in &p.word.letters {
        let Some(mesh) = letters.mesh(engine, l.glyph, Make::Flat) else { continue };
        let (c, bent) = bent(p, (l.mid - mid) * p.size);
        let origin = l.mid - l.at;
        let m = p.place
            * Mat4::from_rotation_translation(bent, c)
            * Mat4::from_translation(Vec3::new(-origin.x * p.size, -origin.y * p.size, 0.0))
            * Mat4::from_scale(Vec3::new(p.size, p.size, 0.01));
        list.push(mesh, How::CLEAR, Body { rows: Body::new(m).rows, ..body });
    }
}

/// A letter blown away from the middle of its word.
fn blown(o: &mut Off, u: f32, at: glam::Vec2, j: usize, seed: u32, force: f32) {
    let k = j as u32 * 7;
    let r = |i: u32| either(seed, 400 + k + i);
    let way = Vec3::new(at.x * 1.6 + r(1) * 5.0, 4.5 + r(2) * 4.5 + at.y, 5.0 + r(3) * 6.0) * force;
    o.shift += way * u + Vec3::Y * 0.5 * FALL * u * u;
    let axis = Vec3::new(r(4), r(5), r(6) + 0.1).normalize_or(Vec3::X);
    o.turn = Quat::from_axis_angle(axis, u * (5.0 + 4.0 * r(7).abs())) * o.turn;
    o.gone = o.gone.max(sat((u - 0.6) / 0.6));
}

/// How a pictogram lives: its own small act, over and over.
fn living(life: Life, p: &Piece, a: f32, now: &Now, act: &mut Vec3, light: &mut f32) -> Mat4 {
    let t = now.t + rand(p.seed, 3) * 7.0;
    let h = p.word.height() * p.size;
    let hinge = |y: f32, turn: Mat4| Mat4::from_translation(Vec3::Y * y) * turn * Mat4::from_translation(Vec3::Y * -y);
    match life {
        Life::Bob => {
            Mat4::from_translation(Vec3::Y * (t * 2.1).sin() * h * 0.05)
                * Mat4::from_rotation_y((t * 1.1).sin() * 0.45)
                * Mat4::from_rotation_z((t * 1.7).sin() * 0.06 + now.beat * 0.05)
        }
        Life::Beat => {
            // Two knocks and a rest, on the beat when there is one.
            let f = (t * 1.15).fract();
            let own = (-(f * 14.0).powi(2)).exp() + 0.6 * (-((f - 0.22) * 14.0).powi(2)).exp();
            let k = now.beat.max(own * 0.8);
            Mat4::from_rotation_y((t * 0.9).sin() * 0.4) * Mat4::from_scale(Vec3::splat(1.0 + 0.17 * k))
        }
        Life::Flame => {
            let f = (t * 11.0).sin() * 0.5 + (t * 17.3).sin() * 0.3;
            *light *= 1.0 + 0.18 * f;
            hinge(
                -h * 0.5,
                Mat4::from_rotation_z((t * 5.0).sin() * 0.06) * Mat4::from_scale(Vec3::new(1.0 - 0.04 * f, 1.0 + 0.09 * f, 1.0)),
            )
        }
        Life::Flutter => Mat4::from_rotation_x((t * 3.1).sin() * 0.3) * Mat4::from_rotation_y((t * 1.9).sin() * 0.7),
        Life::Buzz => {
            let on = (t * 0.7).fract() < 0.45;
            Mat4::from_rotation_z(if on { (t * 58.0).sin() * 0.09 } else { 0.0 })
        }
        Life::Tick => {
            let step = (t * 2.0).floor() + past(sat((t * 2.0).fract() * 4.0));
            Mat4::from_rotation_z(-step * std::f32::consts::PI / 6.0)
        }
        Life::Glint => Mat4::from_rotation_y(t * 1.4),
        Life::Drip => Mat4::from_translation(Vec3::Y * (t * 1.3).sin() * h * 0.04) * Mat4::from_scale(Vec3::new(1.0 - 0.03 * (t * 2.6).sin(), 1.0 + 0.05 * (t * 2.6).sin(), 1.0)),
        Life::Puff => Mat4::from_translation(Vec3::new((t * 0.8).sin() * h * 0.06, (a * 0.12).min(0.5) * h, 0.0)) * Mat4::from_rotation_z((t * 0.9).sin() * 0.05),
        Life::Haunt => {
            act.x = 0.16 + 0.16 * (t * 1.5).sin();
            Mat4::from_translation(Vec3::new((t * 0.7).sin() * h * 0.12, (t * 1.2).sin() * h * 0.1, 0.0)) * Mat4::from_rotation_y((t * 0.8).sin() * 0.6)
        }
        Life::Recoil => {
            let k = now.beat.max((-(a - 0.1).max(0.0) * 9.0).exp());
            Mat4::from_translation(Vec3::new(-0.16 * h * k, 0.05 * h * k, 0.0)) * Mat4::from_rotation_z(0.28 * k)
        }
        Life::Drive => {
            let k = out(a / 0.7);
            Mat4::from_translation(Vec3::new((1.0 - k) * 9.0, (t * 19.0).sin() * h * 0.008, 0.0)) * Mat4::from_rotation_y((t * 0.8).sin() * 0.25)
        }
        Life::Turn => Mat4::from_rotation_y(t * 0.9) * Mat4::from_rotation_x(0.2),
        Life::Swing => hinge(h * 0.6, Mat4::from_rotation_z((t * 2.0).sin() * 0.28)),
    }
}

/// Sparks going up from a word that burns.
fn embers(p: &Piece, w: f32, h: f32, now: &Now, kit: &Kit, list: &mut List) {
    let n = 26u32;
    let since = now.t - p.on;
    for i in 0..n {
        let life = 0.9 + 0.8 * rand(p.seed, 700 + i);
        let first = rand(p.seed, 740 + i) * life;
        if since < first {
            continue;
        }
        let round = ((since - first) / life).floor();
        let u = (since - first) - round * life;
        let k = u / life;
        let s = p.seed ^ (round as u32).wrapping_mul(97);
        let x = either(s, 800 + i) * w * 0.5;
        let y = lerp(-0.3, 0.5, rand(s, 840 + i)) * h;
        let sway = (u * 5.0 + i as f32).sin() * 0.16;
        let at = p.place.transform_point3(Vec3::new(x + sway + either(s, 860 + i) * u * 0.6, y + u * (1.6 + rand(s, 880 + i) * 1.6), 0.25 + either(s, 890 + i) * 0.5));
        let size = (0.05 + 0.07 * rand(s, 900 + i)) * (1.0 - k);
        let mut body = Body::new(Mat4::from_translation(at) * Mat4::from_rotation_z(u * 6.0 + i as f32) * Mat4::from_scale(Vec3::new(size, size, size * 0.3)));
        body.color = [1.0, 0.42 + 0.3 * rand(s, 920 + i), 0.08, 1.0];
        body.side = [0.9, 0.2, 0.02, 0.0];
        body.mat = [Stuff::Glow as u32 as f32, 0.0, 0.0, 3.0 * (1.0 - k * k)];
        list.push(kit.cube, How { clear: false, casts: false, mirrored: true }, body);
    }
    // The light it throws on the air round it.
    let mut glow = Body::new(p.place * Mat4::from_translation(Vec3::Z * -0.6) * Mat4::from_scale(Vec3::new(w * 1.7, h * 2.6, 1.0)));
    glow.color = [1.0, 0.3, 0.05, 0.22 * smooth(since / 0.5)];
    glow.mat = [Air::Glow as u32 as f32, 1.0, 0.0, 0.0];
    list.push(kit.quad, How::CLEAR, glow);
}

/// Splinters thrown up where a heavy word comes down.
fn shards(p: &Piece, u: f32, w: f32, h: f32, kit: &Kit, list: &mut List) {
    if !(0.0..1.1).contains(&u) {
        return;
    }
    let n = (10.0 + h * 3.0).min(26.0) as u32;
    for i in 0..n {
        let r = |k: u32| either(p.seed, 500 + i * 9 + k);
        let from = Vec3::new(r(1) * w * 0.52, -h * 0.5, r(2) * 0.4);
        let way = Vec3::new(r(1) * 4.5 + r(3) * 2.5, 4.0 + 4.0 * r(4).abs(), 2.5 + r(5) * 4.0);
        let at = p.place.transform_point3(from + way * u + Vec3::Y * 0.5 * FALL * 0.7 * u * u);
        let size = (0.07 + 0.13 * r(6).abs()) * h.clamp(1.0, 3.0) * 0.5 * (1.0 - sat((u - 0.55) / 0.5));
        if size <= 0.004 {
            continue;
        }
        let axis = Vec3::new(r(7), r(8), 0.4).normalize_or(Vec3::X);
        let turn = Quat::from_axis_angle(axis, u * 11.0 + i as f32);
        let mut body = Body::new(Mat4::from_scale_rotation_translation(Vec3::new(size, size * 0.6, size * 0.35), turn, at));
        let c = if i % 3 == 0 { p.finish.side } else { p.finish.face };
        body.color = [c[0], c[1], c[2], 1.0];
        body.side = [c[0] * 0.6, c[1] * 0.6, c[2] * 0.6, 0.0];
        body.mat = [p.finish.stuff as u32 as f32, 0.2, 0.0, p.finish.glow];
        list.push(kit.cube, How::SOLID, body);
    }
}

/// Adds a prop, on its way in, standing or going.
pub fn prop(p: &Prop, now: &Now, list: &mut List) {
    let a = now.t - p.on;
    if a < 0.0 || now.leave >= 1.0 {
        return;
    }
    let u = now.t - p.off;
    let still = now.motion <= 0.0;
    let (size, turn, at) = p.place.to_scale_rotation_translation();
    let mut place = Mat4::from_rotation_translation(turn, at);
    let mut grow = 1.0;
    let mut gone = 0.0;
    let foot = |m: Mat4| Mat4::from_translation(Vec3::Y * -size.y * 0.5) * m * Mat4::from_translation(Vec3::Y * size.y * 0.5);
    if still {
        gone = 1.0 - sat(a / 0.3);
    } else {
        match p.come {
            // Up from as far down as it is told, and no farther than its place.
            Come::Rise if p.from.y < 0.0 => place = Mat4::from_translation(p.from * (1.0 - out(a / 0.36))) * place,
            Come::Rise | Come::Grow => {
                let k = past(a / 0.5);
                place = Mat4::from_translation(Vec3::Y * -(size.y + 0.6) * (1.0 - k)) * place;
            }
            Come::Drop => {
                let k = bounce(a / 0.5);
                place = Mat4::from_translation(Vec3::Y * 9.0 * (1.0 - k)) * place * Mat4::from_rotation_z((1.0 - k) * either(p.seed, 1) * 0.5);
            }
            Come::Slam => {
                let k = sat(a / SLAM);
                let back = 1.0 - k * k;
                let toward = now.eye - at;
                place = Mat4::from_translation(toward * back * 0.7) * place;
                let b = (a - SLAM).max(0.0);
                grow = 1.0 + (-9.0 * b).exp() * (24.0 * b).cos() * if k >= 1.0 { 0.12 } else { 0.0 };
            }
            Come::Flip => place *= foot(Mat4::from_rotation_x((1.0 - springy(a * 1.1)) * -1.5)),
            Come::Swing => place *= Mat4::from_rotation_y((1.0 - springy(a * 1.1)) * 1.6),
            Come::Fade => gone = 1.0 - smooth(a / 0.6),
            Come::Fly => place = Mat4::from_translation(p.from * (1.0 - out(sat(a / 0.7)))) * place,
            Come::Roll => {
                let (k, lift) = rolled(a, size.y);
                place *= Mat4::from_translation(Vec3::Y * lift) * Mat4::from_rotation_x((k - 1.0) * std::f32::consts::FRAC_PI_2);
            }
            // One side of a column, whose middle is at `from`.
            Come::Turn => place *= Mat4::from_translation(p.from) * Mat4::from_rotation_y((past(a / TURN) - 1.0) * std::f32::consts::FRAC_PI_2) * Mat4::from_translation(-p.from),
            // There on the cut.
            Come::Light => {}
            _ => grow = past(a / 0.34).max(0.01),
        }
    }
    if u > 0.0 {
        match p.go {
            Go::Cut => return,
            Go::Drop | Go::Part if !still => {
                place = Mat4::from_translation(Vec3::Y * (FALL * 0.5 * u * u)) * place * Mat4::from_rotation_z(either(p.seed, 2) * u);
                gone = f32::max(gone, sat((u - 0.5) / 0.4));
            }
            Go::Blast if !still => {
                let r = |k: u32| either(p.seed, 40 + k);
                let way = Vec3::new(r(1) * 8.0, 5.0 + 4.0 * r(2).abs(), 5.0 + 4.0 * r(3));
                place = Mat4::from_translation(turn * way * u + Vec3::Y * 0.5 * FALL * u * u) * place * Mat4::from_rotation_x(r(4) * 8.0 * u) * Mat4::from_rotation_z(r(5) * 6.0 * u);
                gone = f32::max(gone, sat((u - 0.55) / 0.45));
            }
            Go::Turn if !still => {
                if u > TURN {
                    return;
                }
                place *= Mat4::from_translation(p.from) * Mat4::from_rotation_y(past(u / TURN) * std::f32::consts::FRAC_PI_2) * Mat4::from_translation(-p.from);
            }
            Go::Tumble if !still => {
                place = tumbled(p.seed, turn, at, u) * place;
                gone = f32::max(gone, sat((u - 0.5) / 0.4));
            }
            Go::Fold if !still => {
                place *= foot(Mat4::from_rotation_x(-1.6 * into(u / 0.26)));
                gone = f32::max(gone, sat((u - 0.2) / 0.15));
            }
            _ => gone = f32::max(gone, sat(u / 0.6)),
        }
    }
    if now.leave > 0.0 {
        gone = f32::max(gone, smooth((now.leave - 0.3) / 0.7));
    }
    if gone >= 1.0 {
        return;
    }
    let mut body = Body {
        rows: Body::new(place * Mat4::from_scale(size * grow)).rows,
        ..p.body
    };
    if p.how.clear {
        body.color[3] *= 1.0 - gone;
    } else {
        body.fx[0] = gone;
    }
    list.push(p.mesh, p.how, body);
}

/// How hard the camera is knocked at `t` by what lands near it.
pub fn knocked(knocks: &[Knock], t: f32) -> f32 {
    knocks
        .iter()
        .filter(|k| t >= k.at && t < k.at + 0.7)
        .map(|k| k.force * (-(t - k.at) * 6.5).exp())
        .fold(0.0, f32::max)
}

/// How far a word that waited unlit has lit up at `t`, 0..1.
fn lit(p: &Piece, t: f32) -> f32 {
    smooth((t - p.sung + still::EARLY) / still::LIGHTS)
}

/// When a piece's own motion is over, for the frame pacing: from its start to here every
/// frame shows something new.
pub fn busy_until(p: &Piece) -> f32 {
    let come = match p.come {
        Come::Slam => 0.6,
        Come::Gather => 0.8,
        Come::Fade => 0.7,
        Come::Type => p.hold.min(1.0) + 0.2,
        Come::Hit => 0.45,
        Come::Light => p.sung - p.on + still::LIGHTS,
        Come::Drop | Come::Turn | Come::Rise | Come::Flip => 0.55 + p.word.letters.len().min(9) as f32 * 0.045,
        _ => 0.5,
    };
    let fx = match p.fx {
        Fx::None => 0.0,
        Fx::Explode => p.hold.clamp(0.55, 1.6) + 1.2,
        Fx::Stretch => p.hold.min(3.0),
        Fx::Spin => p.sung - p.on + p.hold.clamp(0.2, 2.5) + READ + 0.85,
        Fx::Melt | Fx::Burn | Fx::Wave => p.hold.min(2.5) + 2.0,
        _ => p.hold.min(2.0) + 0.8,
    };
    p.on + f32::max(come, fx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A word that spins faces the reader for as long as it is sung and read, and ends as it was.
    #[test]
    fn nothing_turns_its_back_while_it_is_sung() {
        for k in 0..100 {
            let a = k as f32 * 0.02;
            assert!(turned_about(a, a - 2.0).abs() < 0.62);
        }
        assert!(turned_about(2.4, 0.4) > 2.5);
        assert!((turned_about(3.0, 1.0) - std::f32::consts::TAU).abs() < 1e-3);
    }
}
