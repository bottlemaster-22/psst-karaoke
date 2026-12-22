//! Where the camera stands: framing things exactly, whatever the angle and the shape of the
//! window, and moving from one framing to the next.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use super::motion::lerp;
use crate::space::Camera;

/// The way the camera looks, in radians, and how wide it sees (half the picture's height at
/// distance 1: 0.3 is a long lens, 0.7 a wide one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angle {
    /// Turned left; positive looks from the right.
    pub yaw: f32,
    /// Tilted up; negative looks down from above.
    pub pitch: f32,
    /// Rolled anticlockwise.
    pub roll: f32,
    pub spread: f32,
}

impl Angle {
    pub fn mix(self, to: Angle, k: f32) -> Angle {
        Angle {
            yaw: lerp(self.yaw, to.yaw, k),
            pitch: lerp(self.pitch, to.pitch, k),
            roll: lerp(self.roll, to.roll, k),
            spread: lerp(self.spread, to.spread, k),
        }
    }
}

/// A camera looking at a point from some way off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub focus: Vec3,
    pub dist: f32,
    pub angle: Angle,
}

impl Pose {
    pub fn camera(&self) -> Camera {
        let a = self.angle;
        let cam = Camera {
            eye: self.focus,
            yaw: a.yaw,
            pitch: a.pitch,
            roll: a.roll,
            spread: a.spread,
        };
        Camera {
            eye: self.focus - cam.axes()[2] * self.dist,
            ..cam
        }
    }

    /// Between two poses, turning the short way round.
    pub fn mix(&self, to: &Pose, k: f32) -> Pose {
        let turn = |a: f32, b: f32| a + ((b - a + PI).rem_euclid(TAU) - PI) * k;
        Pose {
            focus: self.focus.lerp(to.focus, k),
            dist: (self.dist.max(0.01).ln() * (1.0 - k) + to.dist.max(0.01).ln() * k).exp(),
            angle: Angle {
                yaw: turn(self.angle.yaw, to.angle.yaw),
                pitch: lerp(self.angle.pitch, to.angle.pitch, k),
                roll: turn(self.angle.roll, to.angle.roll),
                spread: lerp(self.angle.spread, to.angle.spread, k),
            },
        }
    }
}

/// The pose that looks along `angle` with every point of `points` inside `safe` (left,
/// bottom, right, top of the picture, each -1..1), as close as that allows.
pub fn frame(points: &[Vec3], angle: Angle, aspect: f32, safe: [f32; 4]) -> Pose {
    let look = Camera {
        eye: Vec3::ZERO,
        yaw: angle.yaw,
        pitch: angle.pitch,
        roll: angle.roll,
        spread: angle.spread,
    };
    let [right, up, fwd] = look.axes();
    let mid = points.iter().copied().sum::<Vec3>() / points.len().max(1) as f32;
    // How far each side of the picture has to reach at the plane through the middle; what is
    // nearer than that plane needs more, what is farther less.
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let (tx, ty) = (angle.spread * aspect.max(0.05), angle.spread);
    let mut near = 0.0f32;
    for p in points {
        let d = *p - mid;
        let (x, y, z) = (d.dot(right), d.dot(up), d.dot(fwd));
        out[0] = out[0].min(x - safe[0] * tx * z);
        out[1] = out[1].min(y - safe[1] * ty * z);
        out[2] = out[2].max(x - safe[2] * tx * z);
        out[3] = out[3].max(y - safe[3] * ty * z);
        near = near.min(z);
    }
    if points.is_empty() {
        out = [0.0; 4];
    }
    let dx = (out[2] - out[0]) / ((safe[2] - safe[0]) * tx).max(1e-3);
    let dy = (out[3] - out[1]) / ((safe[3] - safe[1]) * ty).max(1e-3);
    let dist = dx.max(dy).max(1.2 - near);
    let cx = ((out[2] - safe[2] * tx * dist) + (out[0] - safe[0] * tx * dist)) * 0.5;
    let cy = ((out[3] - safe[3] * ty * dist) + (out[1] - safe[1] * ty * dist)) * 0.5;
    Pose {
        focus: mid + right * cx + up * cy,
        dist,
        angle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAFE: [f32; 4] = [-0.8, -0.6, 0.8, 0.7];

    /// From any angle and in any window, everything asked for is in the safe part of the
    /// picture and touches its edge somewhere.
    #[test]
    fn frames_hold_what_they_are_given_exactly() {
        let points: Vec<Vec3> = (0..8)
            .map(|i| {
                Vec3::new(
                    if i & 1 == 0 { -5.0 } else { 6.0 },
                    if i & 2 == 0 { 0.0 } else { 3.0 },
                    if i & 4 == 0 { -1.0 } else { 0.5 },
                )
            })
            .collect();
        for aspect in [0.5, 1.0, 1.78, 3.2] {
            for (yaw, pitch, roll) in [(0.0, 0.0, 0.0), (0.7, -0.4, 0.2), (-1.1, 0.3, -0.1), (2.9, 0.1, 0.0)] {
                let angle = Angle { yaw, pitch, roll, spread: 0.45 };
                let cam = frame(&points, angle, aspect, SAFE).camera();
                let mut edge = f32::MAX;
                for p in &points {
                    let (x, y, z) = cam.project(*p, aspect);
                    assert!(z > 0.0);
                    let inside = (x - SAFE[0]).min(SAFE[2] - x).min(y - SAFE[1]).min(SAFE[3] - y);
                    assert!(inside > -1e-3, "aspect {aspect} yaw {yaw}: {x} {y}");
                    edge = edge.min(inside);
                }
                assert!(edge < 1e-3, "aspect {aspect} yaw {yaw}: {edge} of slack");
            }
        }
    }

    #[test]
    fn poses_turn_the_short_way_round() {
        let angle = Angle { yaw: 3.0, pitch: 0.0, roll: 0.0, spread: 0.4 };
        let a = Pose { focus: Vec3::ZERO, dist: 4.0, angle };
        let b = Pose { focus: Vec3::X, dist: 9.0, angle: Angle { yaw: -3.0, ..angle } };
        let m = a.mix(&b, 0.5);
        assert!((m.angle.yaw - PI).abs() < 0.01, "{}", m.angle.yaw);
        assert!((m.dist - 6.0).abs() < 1e-3);
    }
}
