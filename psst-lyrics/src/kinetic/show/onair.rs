//! The set of a music show: arches one inside the other, their edges lit one after the other.

use super::world::{Builder, Rig};

pub fn onair(b: &mut Builder) -> Rig {
    Rig::flat(b.tones.ground, 0.5)
}
