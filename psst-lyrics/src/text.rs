//! Text shaping (cosmic-text) and the glyph atlas. Glyphs are rasterized once per size into
//! distance-field tiles; after that, text costs the CPU nothing per frame.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Command, Family, FontSystem, Metrics, Shaping, SwashCache,
    SwashContent, Weight, Wrap,
};

use crate::{atlas::ShelfPacker, sdf};

/// The bundled family. Scripts it lacks fall back to the system's fonts.
pub const FAMILY: &str = "Inter Display";
/// The big narrow face of titles, set in capitals.
pub const POSTER: &str = "Sofia Sans Extra Condensed";

/// The files of the two faces the app draws with as well.
pub static DISPLAY_FACE: &[u8] = include_bytes!("../assets/fonts/InterDisplay-Bold.ttf");
pub static POSTER_FACE: &[u8] = include_bytes!("../assets/fonts/SofiaSansExtraCondensed-Black.ttf");

static FONTS: [&[u8]; 4] = [
    DISPLAY_FACE,
    include_bytes!("../assets/fonts/InterDisplay-SemiBold.ttf"),
    include_bytes!("../assets/fonts/InterDisplay-Medium.ttf"),
    POSTER_FACE,
];

/// Margin around each glyph tile, in pixels, for text of `size`: room for the blur and the glow.
pub fn tile_pad(size: f32) -> u32 {
    ((size * 0.3).ceil() as u32).clamp(4, 32)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub weight: Weight,
}

/// One glyph quad, in the block's coordinates (top-left origin, physical pixels).
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    /// The padded tile: x, y, width, height.
    pub rect: [f32; 4],
    /// Atlas UVs: u0, v0, u1, v1.
    pub uv: [f32; 4],
    /// Byte offset of the glyph's cluster in the text.
    pub byte: usize,
    /// The glyph's advance box, for word extents.
    pub advance: [f32; 2],
    pub visual_line: u32,
    pub rtl: bool,
    pub color: bool,
    /// Distance-field reach in pixels.
    pub spread: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct VisualLine {
    pub top: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Default)]
pub struct TextBlock {
    pub glyphs: Vec<Glyph>,
    pub lines: Vec<VisualLine>,
    pub width: f32,
    pub height: f32,
}

/// How wide the widest part of a shaped text is that no row can end in: a word, or one character
/// where words are not set apart.
fn widest_word(text: &str, buffer: &Buffer) -> f32 {
    let mut most = 0.0f32;
    for run in buffer.layout_runs() {
        let mut word = 0.0;
        for glyph in run.glyphs {
            let part = text.get(glyph.start..glyph.end).unwrap_or("");
            word = match part.chars().next() {
                None | Some(' ' | '\u{3000}') => 0.0,
                // A row may end after any of these.
                Some('\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}') => glyph.w,
                _ => word + glyph.w,
            };
            most = most.max(word);
        }
    }
    most
}

/// The size outlines are cut at, in pixels to the em: large enough that hinting changes nothing.
pub const OUTLINE_SIZE: f32 = 1000.0;

/// One letter of a shaped word, measured in ems from the word's start on its baseline, y up.
#[derive(Debug, Clone, Copy)]
pub struct Letter {
    /// What to ask [`TextEngine::outline`] for.
    pub key: CacheKey,
    pub x: f32,
    pub y: f32,
}

pub struct Upload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Tile {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    pad: u32,
    color: bool,
}

pub struct Atlas {
    packer: ShelfPacker,
    tiles: HashMap<CacheKey, Option<Tile>>,
    /// Tiles waiting to be copied to the GPU texture.
    pub uploads: Vec<Upload>,
    /// Set when a glyph did not fit: grow the atlas and lay everything out again.
    pub overflowed: bool,
    /// Changes whenever the atlas is cleared, so the renderer knows to recreate its texture.
    pub generation: u32,
    /// The largest side the GPU allows (capped at 4096).
    pub max_size: u32,
}

impl Atlas {
    fn new(size: u32) -> Self {
        Self {
            packer: ShelfPacker::new(size, size),
            tiles: HashMap::new(),
            uploads: Vec::new(),
            overflowed: false,
            generation: 0,
            max_size: 4096,
        }
    }

    pub fn size(&self) -> u32 {
        self.packer.size().0
    }

    /// Starts over at `size` (at most `max_size`). Everything must be laid out again.
    pub fn reset(&mut self, size: u32) {
        let size = size.min(self.max_size);
        self.packer = ShelfPacker::new(size, size);
        self.tiles.clear();
        self.uploads.clear();
        self.overflowed = false;
        self.generation += 1;
    }
}

pub struct TextEngine {
    fonts: FontSystem,
    swash: SwashCache,
    pub atlas: Atlas,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        Self::with_fonts(&[])
    }

    /// The bundled family plus `extra` font files, and the system's fonts for other scripts.
    pub fn with_fonts(extra: &[&'static [u8]]) -> Self {
        let mut db = fontdb::Database::new();
        for font in FONTS.iter().chain(extra) {
            db.load_font_source(fontdb::Source::Binary(Arc::new(*font)));
        }
        // Other scripts (CJK, Arabic, emoji...) come from the system.
        for face in system_fonts().faces() {
            db.push_face_info(face.clone());
        }
        let locale = sys_locale_or_default();
        Self {
            fonts: FontSystem::new_with_locale_and_db(locale, db),
            swash: SwashCache::new(),
            atlas: Atlas::new(1024),
        }
    }

    /// Shapes and wraps `text` to `width`, rasterizing any glyphs the atlas lacks.
    pub fn layout(&mut self, text: &str, style: TextStyle, width: Option<f32>) -> TextBlock {
        self.layout_in(text, FAMILY, style, width)
    }

    /// Like [`layout`](Self::layout), in another loaded family.
    pub fn layout_in(&mut self, text: &str, family: &str, style: TextStyle, width: Option<f32>) -> TextBlock {
        let attrs = Attrs::new().family(Family::Name(family)).weight(style.weight);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(style.size, style.line_height));
        buffer.set_size(width, None);
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        self.block(&buffer, style)
    }

    /// Words to sing, set large: a little tighter, and in rows of about one length, so that no
    /// word is left alone on the last.
    pub fn layout_verse(&mut self, text: &str, style: TextStyle, width: f32, center: bool) -> TextBlock {
        let attrs = Attrs::new()
            .family(Family::Name(FAMILY))
            .weight(style.weight)
            .letter_spacing(-0.018);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(style.size, style.line_height));
        buffer.set_size(Some(width), None);
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        if center {
            for line in buffer.lines.iter_mut() {
                line.set_align(Some(cosmic_text::Align::Center));
            }
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        let rows = buffer.layout_runs().count();
        let mut narrow = width;
        if rows > 1 {
            // The narrowest that needs no more rows. A word is never broken for it.
            let mut low = widest_word(text, &buffer).max(width * 0.45);
            while narrow - low > width * 0.015 {
                let middle = (low + narrow) * 0.5;
                buffer.set_size(Some(middle), None);
                buffer.shape_until_scroll(&mut self.fonts, false);
                if buffer.layout_runs().count() <= rows {
                    narrow = middle;
                } else {
                    low = middle;
                }
            }
            buffer.set_size(Some(narrow), None);
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
        let mut block = self.block(&buffer, style);
        if center {
            let dx = (width - narrow) * 0.5;
            for glyph in &mut block.glyphs {
                glyph.rect[0] += dx;
                glyph.advance = glyph.advance.map(|x| x + dx);
            }
        }
        block
    }

    /// The glyphs of a shaped buffer.
    fn block(&mut self, buffer: &Buffer, style: TextStyle) -> TextBlock {
        let pad = tile_pad(style.size);
        let spread = pad as f32;
        let glow_sigma = style.size * 0.1;

        let size = self.atlas.size() as f32;
        let mut block = TextBlock::default();
        for (index, run) in buffer.layout_runs().enumerate() {
            block.lines.push(VisualLine {
                top: run.line_top,
                height: run.line_height,
            });
            block.width = block.width.max(run.line_w);
            block.height = block.height.max(run.line_top + run.line_height);
            for glyph in run.glyphs {
                let ox = glyph.x + glyph.font_size * glyph.x_offset;
                let oy = run.line_y + glyph.y - glyph.font_size * glyph.y_offset;
                let (key, _, _) = CacheKey::new(
                    glyph.font_id,
                    glyph.glyph_id,
                    glyph.font_size,
                    (0.0, 0.0),
                    glyph.font_weight,
                    glyph.cache_key_flags,
                );
                let Some(tile) = self.tile(key, pad, spread, glow_sigma) else {
                    continue;
                };
                let x = ox + tile.left as f32 - tile.pad as f32;
                let y = oy - tile.top as f32 - tile.pad as f32;
                block.glyphs.push(Glyph {
                    rect: [x, y, tile.width as f32, tile.height as f32],
                    uv: [
                        tile.x as f32 / size,
                        tile.y as f32 / size,
                        (tile.x + tile.width) as f32 / size,
                        (tile.y + tile.height) as f32 / size,
                    ],
                    byte: glyph.start,
                    advance: [glyph.x, glyph.x + glyph.w],
                    visual_line: index as u32,
                    rtl: glyph.level.is_rtl(),
                    color: tile.color,
                    spread: tile.pad as f32,
                });
            }
        }
        block
    }

    /// Shapes `text` as one line: its letters, and how far it advances, in ems.
    pub fn shape(&mut self, text: &str, family: &str, italic: bool, weight: Weight) -> (Vec<Letter>, f32) {
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(OUTLINE_SIZE, OUTLINE_SIZE));
        buffer.set_size(None, None);
        buffer.set_wrap(Wrap::None);
        let mut attrs = Attrs::new().family(Family::Name(family)).weight(weight);
        if italic {
            attrs = attrs.style(cosmic_text::Style::Italic);
        }
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let mut letters = Vec::with_capacity(text.len());
        let mut advance = 0.0f32;
        for run in buffer.layout_runs().take(1) {
            advance = run.line_w / OUTLINE_SIZE;
            for g in run.glyphs {
                let (key, _, _) = CacheKey::new(
                    g.font_id,
                    g.glyph_id,
                    g.font_size,
                    (0.0, 0.0),
                    g.font_weight,
                    g.cache_key_flags,
                );
                letters.push(Letter {
                    key,
                    x: (g.x + g.font_size * g.x_offset) / OUTLINE_SIZE,
                    y: (g.font_size * g.y_offset - g.y) / OUTLINE_SIZE,
                });
            }
        }
        (letters, advance)
    }

    /// The outline of a letter from [`Self::shape`], at [`OUTLINE_SIZE`], y up. `None` for
    /// spaces and for letters that only exist as pictures.
    pub fn outline(&mut self, key: CacheKey) -> Option<Box<[Command]>> {
        self.swash.get_outline_commands_uncached(&mut self.fonts, key)
    }

    fn tile(&mut self, key: CacheKey, pad: u32, spread: f32, glow_sigma: f32) -> Option<Tile> {
        if let Some(tile) = self.atlas.tiles.get(&key) {
            return *tile;
        }
        let tile = self.rasterize(key, pad, spread, glow_sigma);
        if self.atlas.overflowed {
            return None;
        }
        self.atlas.tiles.insert(key, tile);
        tile
    }

    fn rasterize(&mut self, key: CacheKey, pad: u32, spread: f32, glow_sigma: f32) -> Option<Tile> {
        let image = self.swash.get_image_uncached(&mut self.fonts, key)?;
        let (w, h) = (
            image.placement.width as usize,
            image.placement.height as usize,
        );
        if w == 0 || h == 0 {
            return None;
        }
        let (tw, th, rgba, color) = match image.content {
            SwashContent::Mask => {
                let (tw, th, rgba) =
                    sdf::glyph_tile(&image.data, w, h, pad as usize, spread, glow_sigma);
                (tw, th, rgba, false)
            }
            SwashContent::Color => {
                let p = pad as usize;
                let (tw, th) = (w + 2 * p, h + 2 * p);
                let mut rgba = vec![0u8; tw * th * 4];
                for y in 0..h {
                    for x in 0..w {
                        let s = (y * w + x) * 4;
                        let d = ((y + p) * tw + x + p) * 4;
                        let a = image.data[s + 3] as u32;
                        // Stored premultiplied.
                        for c in 0..3 {
                            rgba[d + c] = ((image.data[s + c] as u32 * a + 127) / 255) as u8;
                        }
                        rgba[d + 3] = a as u8;
                    }
                }
                (tw, th, rgba, true)
            }
            SwashContent::SubpixelMask => return None,
        };
        let Some((x, y)) = self.atlas.packer.alloc(tw as u32, th as u32) else {
            self.atlas.overflowed = true;
            return None;
        };
        self.atlas.uploads.push(Upload {
            x,
            y,
            width: tw as u32,
            height: th as u32,
            rgba,
        });
        Some(Tile {
            x,
            y,
            width: tw as u32,
            height: th as u32,
            left: image.placement.left,
            top: image.placement.top,
            pad,
            color,
        })
    }
}

/// The faces installed on this computer. Looking through their files takes a while, so it is
/// done once for all text engines.
fn system_fonts() -> &'static fontdb::Database {
    static FACES: OnceLock<fontdb::Database> = OnceLock::new();
    FACES.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

fn sys_locale_or_default() -> String {
    std::env::var("LANG")
        .ok()
        .and_then(|lang| lang.split('.').next().map(|s| s.replace('_', "-")))
        .filter(|lang| !lang.is_empty() && lang != "C" && lang != "POSIX")
        .unwrap_or_else(|| "en-US".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_wraps_and_fills_the_atlas() {
        let mut engine = TextEngine::new();
        let style = TextStyle {
            size: 48.0,
            line_height: 56.0,
            weight: Weight::BOLD,
        };
        let block = engine.layout("Hello wonderful world of lyrics", style, Some(400.0));
        assert!(block.lines.len() >= 2, "wraps: {:?}", block.lines);
        assert!(block.width <= 400.0 + 1.0);
        // 27 letters, all drawn, none of the spaces.
        assert_eq!(block.glyphs.len(), 27);
        assert!(!engine.atlas.uploads.is_empty());
        let uploads = engine.atlas.uploads.len();
        // The same text again rasterizes nothing new.
        engine.layout("Hello wonderful world of lyrics", style, Some(400.0));
        assert_eq!(engine.atlas.uploads.len(), uploads);
        for glyph in &block.glyphs {
            assert!(glyph.uv[2] > glyph.uv[0] && glyph.uv[3] > glyph.uv[1]);
            assert!(!glyph.color);
        }
        // Glyphs of the first visual line come before those of the second.
        let first_line_glyphs = block
            .glyphs
            .iter()
            .take_while(|g| g.visual_line == 0)
            .count();
        assert!(first_line_glyphs > 0 && first_line_glyphs < block.glyphs.len());
    }

    #[test]
    fn verses_leave_no_word_alone() {
        let mut engine = TextEngine::new();
        let style = TextStyle {
            size: 48.0,
            line_height: 56.0,
            weight: Weight::BOLD,
        };
        let text = "Waiting on a borrowed sun";
        let mut widest = |text: &str| engine.layout_verse(text, style, 10_000.0, false).width;
        // Just too narrow for all of it on one row.
        let width = widest(text) - 10.0;
        let whole = widest("borrowed");
        let block = engine.layout_verse(text, style, width, false);
        assert_eq!(block.lines.len(), 2);
        let row = |k: u32| {
            let of = block.glyphs.iter().filter(|g| g.visual_line == k);
            of.fold(0.0f32, |w, g| w.max(g.advance[1]))
        };
        assert!(row(1) > whole, "more than the last word is on the last row");
        // Centred, both rows are about the middle.
        let block = engine.layout_verse(text, style, width, true);
        for k in 0..2 {
            let of = block.glyphs.iter().filter(|g| g.visual_line == k);
            let (a, b) = of.fold((f32::MAX, 0.0f32), |(a, b), g| (a.min(g.advance[0]), b.max(g.advance[1])));
            assert!(((a + b) * 0.5 - width * 0.5).abs() < 8.0, "{a} {b} of {width}");
        }
    }
}
