//! The machine that plays the song, as large as a stage: they dance on its pads.

use super::world::{Builder, Rig};

pub fn pads(b: &mut Builder) -> Rig {
    let mut rig = Rig::new();
    rig.globals.ground_a = [b.tones.ground[0], b.tones.ground[1], b.tones.ground[2], 0.0];
    rig
}
