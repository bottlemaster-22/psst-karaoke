//! A small 3D engine for Dynamic Lyrics: letters with a body, sets built from a few solids,
//! one key light with shadows, a floor that mirrors, and a camera on film.

pub mod engine;
pub mod governor;
pub mod mesh;
mod pictures;

pub use engine::{Act, Air, Baked, Body, Camera, Engine, Frame, Globals, How, List, MeshId, Post, Stuff, Tally};
pub use governor::Governor;
