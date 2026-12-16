//! Shelf packing for the glyph atlas: glyphs of a line share heights, so shelves waste little.

#[derive(Debug, Clone)]
pub struct ShelfPacker {
    width: u32,
    height: u32,
    shelves: Vec<Shelf>,
    used_height: u32,
}

#[derive(Debug, Clone)]
struct Shelf {
    y: u32,
    height: u32,
    x: u32,
}

/// Space left between tiles so bilinear sampling never bleeds into a neighbour.
const GUTTER: u32 = 1;

impl ShelfPacker {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            shelves: Vec::new(),
            used_height: 0,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn alloc(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let w = width + GUTTER;
        let h = height + GUTTER;
        if w > self.width {
            return None;
        }
        let mut best: Option<usize> = None;
        for (index, shelf) in self.shelves.iter().enumerate() {
            let fits = shelf.height >= h && self.width - shelf.x >= w;
            // Do not put small glyphs on much taller shelves.
            let snug = shelf.height <= h + h / 3 + 2;
            if fits && snug && best.is_none_or(|b| self.shelves[b].height > shelf.height) {
                best = Some(index);
            }
        }
        if let Some(index) = best {
            let shelf = &mut self.shelves[index];
            let x = shelf.x;
            shelf.x += w;
            return Some((x, shelf.y));
        }
        if self.used_height + h > self.height {
            return None;
        }
        let y = self.used_height;
        self.shelves.push(Shelf { y, height: h, x: w });
        self.used_height += h;
        Some((0, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_without_overlap_and_reports_full() {
        let mut packer = ShelfPacker::new(64, 64);
        let mut placed: Vec<(u32, u32, u32, u32)> = Vec::new();
        let sizes = [(10, 12), (20, 12), (8, 30), (30, 10), (12, 12), (40, 12)];
        for &(w, h) in sizes.iter().cycle().take(40) {
            if let Some((x, y)) = packer.alloc(w, h) {
                assert!(x + w <= 64 && y + h <= 64);
                for &(px, py, pw, ph) in &placed {
                    let apart = x + w <= px || px + pw <= x || y + h <= py || py + ph <= y;
                    assert!(apart, "overlap at {x},{y}");
                }
                placed.push((x, y, w, h));
            }
        }
        assert!(placed.len() > 6);
        assert_eq!(packer.alloc(65, 1), None);
    }
}
