//! The two models as they come from their files: `assets/singers/make.py` says how those came
//! about and `assets/singers/README.md` whose work they are.

use glam::Vec3;
use serde::Deserialize;

use super::bones::Skeleton;
use crate::space::{Cut, Model, BONES};

/// The shapes and joints of each, and its picture.
const FILES: [[&[u8]; 2]; 2] = [
    [include_bytes!("../../../../assets/singers/miku.bin"), include_bytes!("../../../../assets/singers/miku.webp")],
    [include_bytes!("../../../../assets/singers/teto.bin"), include_bytes!("../../../../assets/singers/teto.webp")],
];

/// What `make.py` calls the shapes of a face, in its order.
pub const SHAPES: [&str; 19] = [
    "a", "i", "u", "e", "o", "blink", "laugh", "wink_left", "wink_right", "grin", "smile", "brows_up", "brows_glad", "brows_sad", "brows_cross", "wide", "sparkle",
    "drowsy", "shout",
];

#[derive(Deserialize)]
struct Head {
    joints: Vec<[f32; 3]>,
    chains: Vec<Hangs>,
    girth: Vec<[f32; 4]>,
    thigh: [f32; 4],
    shapes: Vec<String>,
    corners: usize,
    movers: u32,
    cuts: Vec<Slice>,
}

/// Something that hangs: `count` joints from `first` on, and where the last one ends.
#[derive(Deserialize)]
pub struct Hangs {
    pub kind: String,
    pub parent: usize,
    pub first: usize,
    pub count: usize,
    pub tip: [f32; 3],
}

#[derive(Deserialize)]
struct Slice {
    count: u32,
    strays: f32,
}

/// The head of a file and what follows it.
fn read(who: usize) -> Option<(Head, &'static [u8])> {
    let bytes = FILES.get(who)?[0].strip_prefix(b"DOLL")?;
    let (size, rest) = bytes.split_first_chunk::<4>()?;
    let size = u32::from_le_bytes(*size) as usize;
    match serde_json::from_slice(rest.get(..size)?) {
        Ok(head) => Some((head, &rest[size..])),
        Err(err) => {
            log::warn!("Dynamic Lyrics: cannot read model {who}: {err}");
            None
        }
    }
}

/// What it stands on, and which row of its faces each of [`SHAPES`] is.
pub fn skeleton(who: usize) -> Option<(Skeleton, [Option<u8>; SHAPES.len()])> {
    let (head, _) = read(who)?;
    if head.joints.len() > BONES {
        return None;
    }
    let rows = SHAPES.map(|s| head.shapes.iter().position(|own| own == s).map(|at| at as u8));
    let joints: Vec<Vec3> = head.joints.iter().map(|&j| Vec3::from(j)).collect();
    Some((Skeleton::new(joints, &head.chains, head.girth, head.thigh), rows))
}

/// All of it, for the graphics card. Unpacking the picture takes a moment.
pub fn load(who: usize) -> Option<Model> {
    let (head, bytes) = read(who)?;
    let picture = match image::load_from_memory_with_format(FILES[who][1], image::ImageFormat::WebP) {
        Ok(picture) => picture.to_rgba8(),
        Err(err) => {
            log::warn!("Dynamic Lyrics: cannot read the picture of model {who}: {err}");
            return None;
        }
    };
    let corners = head.corners * crate::space::CORNER as usize;
    let moves = head.shapes.len() * head.movers as usize * 8;
    let (corners, rest) = bytes.split_at_checked(corners)?;
    let (moves, triangles) = rest.split_at_checked(moves)?;
    let mut first = 0;
    let cuts: Vec<Cut> = head
        .cuts
        .iter()
        .map(|c| {
            let cut = Cut { first, count: c.count, strays: c.strays };
            first += c.count;
            cut
        })
        .collect();
    (triangles.len() == first as usize * 2).then_some(Model { corners, triangles, cuts, moves, shapes: head.shapes.len() as u32, movers: head.movers, picture })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every corner hangs on bones there are, every triangle on corners there are, and every
    /// shape a singer's face takes is in the file.
    #[test]
    fn the_models_are_whole() {
        for who in 0..2 {
            let model = load(who).expect("a model");
            let (bones, rows) = skeleton(who).expect("its skeleton");
            let corners: Vec<&[u8]> = model.corners.chunks_exact(crate::space::CORNER as usize).collect();
            for c in &corners {
                assert!(c[20..24].iter().zip(&c[24..28]).all(|(b, w)| *w == 0 || (*b as usize) < bones.joint.len()));
                assert_eq!(c[24..28].iter().map(|w| *w as u32).sum::<u32>(), 255);
                assert!((u16::from_le_bytes([c[32], c[33]]) as u32) < model.movers);
            }
            assert!(model.triangles.chunks_exact(2).all(|t| (u16::from_le_bytes([t[0], t[1]]) as usize) < corners.len()));
            assert!(model.cuts.windows(2).all(|c| c[0].count > c[1].count && c[0].strays < c[1].strays), "{:?}", model.cuts);
            let missing: Vec<&str> = SHAPES.iter().zip(rows).filter(|(_, r)| r.is_none()).map(|(s, _)| *s).collect();
            assert!(missing.iter().all(|s| *s == "sparkle"), "{who} has no {missing:?}");
        }
    }
}
