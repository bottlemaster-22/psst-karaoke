//! A film for somebody who wants it to keep still. Every line is one picture, as bold as any
//! other and seen by a camera that never moves: what the line stands on is there from the
//! start, its words wait in their places unlit, and each lights up as it is sung. One picture
//! gives way to the next softly, and nothing flies, swings or shakes.

use glam::Vec3;

use super::{
    cast::{self, Cast, World},
    motion::rand,
    staging::{Stager, Staging},
    station::{Come, Go, Look, Station},
    Film, Fx, Trans,
};

/// How long one picture takes to give way to the next.
pub const OVER: f32 = 0.34;
/// How long before its word is sung a letter begins to light, and how long that takes.
pub const EARLY: f32 = 0.1;
pub const LIGHTS: f32 = 0.2;

/// Gives lines that live off a camera that moves a setting that does without one.
pub fn calmed(cast: &mut Cast, film: &Film) {
    use Staging::*;
    let mut before = None;
    for act in &mut cast.acts {
        act.enter = Trans::Cut;
        for i in act.shots.clone() {
            let p = &mut cast.parts[i];
            p.cut = true;
            p.covered = false;
            if matches!(p.staging, Queue | Ring | Track | Cube | Corridor | Dive | Burst) {
                let (n, strong) = film.shots[i].lead().fold((0, 0), |(n, s), (_, w)| (n + 1, s + usize::from(!w.small)));
                let fits = |s: Staging| {
                    let suits = match s {
                        Align => n >= 3,
                        Tower | Stairs => (3..=12).contains(&n),
                        Echo => (1..=3).contains(&strong) && n <= 9,
                        _ => true,
                    };
                    suits && Some(s) != before && (p.apart.is_some() || cast::room(act.world, s) > 0.0)
                };
                let all = [Poster, Echo, Tower, Align, Stairs, Poster];
                let from = (rand(p.seed, 95) * all.len() as f32) as usize;
                p.staging = (0..all.len()).map(|k| all[(from + k) % all.len()]).find(|s| fits(*s)).unwrap_or(Poster);
            }
            if p.staging == Vista && act.world == World::Wall {
                // Bricks are nothing to look at when nobody goes along them.
                p.staging = [Faces, Record, Banner][(rand(p.seed, 96) * 3.0) as usize % 3];
                p.apart = p.apart.or(Some((p.seed % 3) as u8));
            }
            before = Some(p.staging);
        }
    }
}

impl Stager<'_> {
    /// Holds a line still: the camera half way along the way it would have gone, all that the
    /// line stands on there from the start, and every word waiting in its place.
    pub fn hold(&self, st: &mut Station, staging: Staging) {
        let there = st.start - 2.0;
        st.angle = [st.angle[0].mix(st.angle[1], 0.5); 2];
        st.push = 0.0;
        st.slide = Vec3::ZERO;
        st.knocks.clear();
        for p in &mut st.props {
            // Dice for the next word come when that does.
            if staging != Staging::Spell || p.on <= st.start {
                p.on = p.on.min(there);
            }
        }
        if staging.fixed() && staging != Staging::Spell || staging.wordless() {
            // Nothing is sung: the first of the views it would have had.
            st.looks.truncate(1);
            if let Some(l) = st.looks.first_mut() {
                l.at = st.start;
            }
            return;
        }
        for p in &mut st.pieces {
            p.trail.0 = p.trail.0.min(7);
            p.drift = Vec3::ZERO;
            if p.of == usize::MAX || p.life.is_some() {
                continue;
            }
            p.come = Come::Light;
            if staging != Staging::Spell || p.on <= st.start {
                p.on = p.on.min(there);
            }
            p.fx = Fx::None;
            p.go = if p.go == Go::Cut { Go::Cut } else { Go::Stay };
        }
        st.looks = vec![Look::new(st.start, 0.0, 0..st.points.len())];
    }
}
