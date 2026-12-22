//! Text shaping (cosmic-text) and the glyph atlas. Glyphs are rasterized once per size into
//! distance-field tiles; after that, text costs the CPU nothing per frame.

use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, OnceLock},
};

use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Command, Family, FontSystem, Metrics, Shaping, SwashCache,
    SwashContent, Weight, Wrap,
};

use crate::{
    atlas::ShelfPacker,
    sdf,
    tongue::{self, Tongue},
};

/// The bundled family. Scripts it lacks are set in the system's fonts.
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
    /// It is read from the right, and starts there.
    pub leftward: bool,
}

/// What the bundled faces have no letters for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Script {
    Japanese,
    Chinese,
    Traditional,
    Korean,
    Arabic,
    Hebrew,
    Thai,
    Indic,
    Emoji,
    Signs,
    /// Any other. All the fonts there are get asked for it.
    Rare,
}

impl Script {
    /// Which `c` is of, or `None` for one the bundled faces have. Han characters are `han`: the
    /// Japanese, the Chinese and the Koreans draw some of them differently.
    fn of(c: char, han: Script) -> Option<Self> {
        Some(match c {
            // The pictograms are in private places.
            '\0'..='\u{24f}' | '\u{e000}'..='\u{f8ff}' => return None,
            '\u{0590}'..='\u{05ff}' | '\u{fb1d}'..='\u{fb4f}' => Self::Hebrew,
            '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' | '\u{08a0}'..='\u{08ff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}' => Self::Arabic,
            '\u{0900}'..='\u{0dff}' => Self::Indic,
            '\u{0e00}'..='\u{0e7f}' => Self::Thai,
            '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7ff}' => Self::Korean,
            _ if is_han(c) || matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3190}'..='\u{33ff}' | '\u{fe30}'..='\u{fe4f}' | '\u{ff00}'..='\u{ffef}') => han,
            _ if c.is_whitespace() || bundled(c) => return None,
            '\u{1f000}'..='\u{1faff}' => Self::Emoji,
            '\u{2000}'..='\u{2bff}' => Self::Signs,
            _ => Self::Rare,
        })
    }

    /// Where Windows keeps faces for it: file names in its folder of fonts.
    fn files(self) -> &'static [&'static str] {
        match self {
            Self::Japanese => &["YuGothB.ttc", "YuGothM.ttc", "YuGothR.ttc", "meiryob.ttc", "meiryo.ttc"],
            Self::Chinese => &["msyhbd.ttc", "msyh.ttc"],
            Self::Traditional => &["msjhbd.ttc", "msjh.ttc"],
            Self::Korean => &["malgunbd.ttf", "malgun.ttf"],
            Self::Arabic | Self::Hebrew => &["segoeuib.ttf", "seguisb.ttf", "segoeui.ttf"],
            Self::Thai => &["LeelaUIb.ttf", "LeelawUI.ttf"],
            Self::Indic => &["NirmalaB.ttf", "Nirmala.ttf", "Nirmala.ttc"],
            Self::Emoji => &["seguiemj.ttf"],
            Self::Signs => &["seguisym.ttf"],
            Self::Rare => &[],
        }
    }

    /// The names of faces for it on Windows, macOS and Linux, best first.
    fn faces(self) -> &'static [&'static str] {
        match self {
            Self::Japanese => &[
                "Yu Gothic UI",
                "Yu Gothic",
                "Meiryo UI",
                "Meiryo",
                "Hiragino Sans",
                "Hiragino Kaku Gothic ProN",
                "Noto Sans CJK JP",
                "Noto Sans JP",
                "Source Han Sans JP",
                "IPAPGothic",
                "IPAexGothic",
                "VL PGothic",
                "TakaoPGothic",
                "MS PGothic",
            ],
            Self::Chinese => &[
                "Microsoft YaHei UI",
                "Microsoft YaHei",
                "PingFang SC",
                "Hiragino Sans GB",
                "Noto Sans CJK SC",
                "Noto Sans SC",
                "Source Han Sans SC",
                "Source Han Sans CN",
                "WenQuanYi Micro Hei",
                "WenQuanYi Zen Hei",
                "SimHei",
            ],
            Self::Traditional => &[
                "Microsoft JhengHei UI",
                "Microsoft JhengHei",
                "PingFang TC",
                "Noto Sans CJK TC",
                "Noto Sans TC",
                "Source Han Sans TC",
                "Microsoft YaHei UI",
                "WenQuanYi Zen Hei",
            ],
            Self::Korean => &["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Noto Sans KR", "Source Han Sans KR", "NanumGothic", "UnDotum", "WenQuanYi Zen Hei"],
            Self::Arabic => &["Segoe UI", "Geeza Pro", "Noto Sans Arabic", "Noto Kufi Arabic", "DejaVu Sans"],
            Self::Hebrew => &["Segoe UI", "Arial Hebrew", "Noto Sans Hebrew", "DejaVu Sans"],
            Self::Thai => &["Leelawadee UI", "Thonburi", "Noto Sans Thai", "Loma", "Garuda", "FreeSans"],
            Self::Indic => &["Nirmala UI", "Kohinoor Devanagari", "Noto Sans Devanagari", "Lohit Devanagari", "FreeSans"],
            Self::Emoji => &["Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", "Twemoji Mozilla"],
            Self::Signs => &["Segoe UI Symbol", "Apple Symbols", "Noto Sans Symbols2", "Noto Sans Symbols", "DejaVu Sans", "Yu Gothic UI"],
            Self::Rare => &[],
        }
    }

    /// What `text` is written in, stretch by stretch: `None` where the bundled faces do.
    fn runs(text: &str, han: Script) -> Vec<(Range<usize>, Option<Self>)> {
        let mut runs: Vec<(Range<usize>, Option<Self>)> = Vec::new();
        for (at, c) in text.char_indices() {
            let end = at + c.len_utf8();
            // Accents, joiners and tones of skin go with what they are put on.
            let mark = matches!(c, '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' | '\u{20d0}'..='\u{20ff}' | '\u{3099}' | '\u{309a}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
            match runs.last_mut() {
                Some((range, _)) if mark => range.end = end,
                Some((range, script)) if *script == Self::of(c, han) => range.end = end,
                _ => runs.push((at..end, Self::of(c, han))),
            }
        }
        runs
    }
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{2fdf}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether the bundled family has a letter for `c`.
fn bundled(c: char) -> bool {
    static FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    FACE.get_or_init(|| ttf_parser::Face::parse(DISPLAY_FACE, 0).ok())
        .as_ref()
        .is_some_and(|f| f.glyph_index(c).is_some())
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
    /// The language of what is set.
    tongue: Tongue,
    /// The scripts whose faces have been fetched from the system, and the face each is set in at
    /// each weight.
    fetched: Vec<Script>,
    faces: HashMap<(Script, u16), Option<(&'static str, Weight)>>,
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

    /// The bundled family plus `extra` font files. The system's fonts come in when a text has
    /// letters these lack: every family that is asked for looks into the file of every face
    /// there is, and there are hundreds.
    pub fn with_fonts(extra: &[&'static [u8]]) -> Self {
        let mut db = fontdb::Database::new();
        for font in FONTS.iter().chain(extra) {
            db.load_font_source(fontdb::Source::Binary(Arc::new(*font)));
        }
        let locale = sys_locale_or_default();
        Self {
            fonts: FontSystem::new_with_locale_and_db(locale, db),
            swash: SwashCache::new(),
            atlas: Atlas::new(1024),
            tongue: Tongue::English,
            fetched: Vec::new(),
            faces: HashMap::new(),
        }
    }

    /// The language of what is set from here on: it tells whose Han characters are meant.
    pub fn speak(&mut self, tongue: Tongue) {
        self.tongue = tongue;
    }

    /// Whose Han characters `text` has.
    fn han(&self, text: &str) -> Script {
        let of = |tongue| match tongue {
            Tongue::Japanese => Some(Script::Japanese),
            Tongue::Korean => Some(Script::Korean),
            Tongue::Chinese => Some(Script::Chinese),
            Tongue::Traditional => Some(Script::Traditional),
            _ => None,
        };
        if text.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}')) || !text.chars().any(is_han) {
            return Script::Japanese;
        }
        of(self.tongue).unwrap_or(if tongue::simplified(text) { Script::Chinese } else { Script::Japanese })
    }

    /// Fetches the system's faces for `script`, once.
    fn fetch(&mut self, script: Script) {
        if self.fetched.contains(&script) {
            return;
        }
        self.fetched.push(script);
        self.faces.clear();
        let db = self.fonts.db_mut();
        if script == Script::Rare {
            for face in system_fonts().faces() {
                db.push_face_info(face.clone());
            }
            return;
        }
        if cfg!(windows) {
            let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
            let folder = std::path::Path::new(&windows).join("Fonts");
            let before = db.len();
            for file in script.files() {
                let _ = db.load_font_file(folder.join(file));
            }
            if db.len() > before {
                return;
            }
        }
        let named = |f: &fontdb::FaceInfo, name: &str| f.families.iter().any(|(n, _)| n == name);
        if let Some(name) = script.faces().iter().find(|name| system_fonts().faces().any(|f| named(f, name))) {
            for face in system_fonts().faces().filter(|f| named(f, name)) {
                db.push_face_info(face.clone());
            }
        }
    }

    /// The face `script` is set in where the bundled ones are `weight`: its name, and the weight
    /// of the cut that comes closest.
    fn face(&mut self, script: Script, weight: Weight) -> Option<(&'static str, Weight)> {
        self.fetch(script);
        // What one of these lacks another may have.
        if matches!(script, Script::Japanese | Script::Chinese | Script::Traditional) {
            for other in [Script::Japanese, Script::Chinese, Script::Traditional] {
                self.fetch(other);
            }
        }
        let db = self.fonts.db();
        *self.faces.entry((script, weight.0)).or_insert_with(|| {
            script.faces().iter().find_map(|&name| {
                db.faces()
                    .filter(|f| f.style == fontdb::Style::Normal && f.families.iter().any(|(n, _)| n == name))
                    .min_by_key(|f| (f.weight.0.abs_diff(weight.0), u16::MAX - f.weight.0))
                    .map(|f| (name, f.weight))
            })
        })
    }

    /// Puts `text` into `buffer`: in the face `attrs` names, and in the system's where that has no
    /// letters for it.
    fn set(&mut self, buffer: &mut Buffer, text: &str, attrs: &Attrs) {
        let runs = if text.is_ascii() { Vec::new() } else { Script::runs(text, self.han(text)) };
        if runs.iter().all(|(_, script)| script.is_none()) {
            buffer.set_text(text, attrs, Shaping::Advanced, None);
            return;
        }
        let spans: Vec<(&str, Attrs)> = runs
            .into_iter()
            .map(|(range, script)| {
                let own = attrs.clone();
                let face = script.and_then(|s| self.face(s, attrs.weight));
                (&text[range], face.map_or(own.clone(), |(name, weight)| own.family(Family::Name(name)).weight(weight)))
            })
            .collect();
        buffer.set_rich_text(spans, attrs, Shaping::Advanced, None);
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
        self.set(&mut buffer, text, &attrs);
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
        if let Some(block) = self.layout_phrases(text, style, &attrs, width, center) {
            return block;
        }
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(style.size, style.line_height));
        buffer.set_size(Some(width), None);
        buffer.set_wrap(Wrap::WordOrGlyph);
        self.set(&mut buffer, text, &attrs);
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
        if center || block.leftward {
            let dx = (width - narrow) * if center { 0.5 } else { 1.0 };
            for glyph in &mut block.glyphs {
                glyph.rect[0] += dx;
                glyph.advance = glyph.advance.map(|x| x + dx);
            }
        }
        block
    }

    /// A verse in a script that by rule may be cut after any character, in rows that end where a
    /// phrase does. `None` for other scripts, for one that needs one row only, and for one with a
    /// phrase too long for a row.
    fn layout_phrases(&mut self, text: &str, style: TextStyle, attrs: &Attrs, width: f32, center: bool) -> Option<TextBlock> {
        let starts = self.tongue.rows(text)?;
        let line = |engine: &mut Self, text: &str| {
            let mut buffer = Buffer::new(&mut engine.fonts, Metrics::new(style.size, style.line_height));
            buffer.set_size(None, None);
            buffer.set_wrap(Wrap::None);
            engine.set(&mut buffer, text, attrs);
            buffer.shape_until_scroll(&mut engine.fonts, false);
            buffer
        };
        // How far each phrase goes, without and with the space after it.
        let mut far = vec![[0.0f32; 2]; starts.len()];
        for run in line(self, text).layout_runs() {
            for glyph in run.glyphs {
                let phrase = &mut far[starts.partition_point(|&s| s <= glyph.start).saturating_sub(1)];
                phrase[1] += glyph.w;
                if !text.get(glyph.start..glyph.end).unwrap_or("").trim().is_empty() {
                    phrase[0] = phrase[1];
                }
            }
        }
        // As few rows as there can be.
        let (mut count, mut x) = (1, 0.0);
        for [ink, all] in &far {
            if *ink > width {
                return None;
            }
            if x > 0.0 && x + ink > width {
                count += 1;
                x = 0.0;
            }
            x += all;
        }
        if count < 2 {
            return None;
        }
        // Of all the ways to cut it into that many the one with the rows most alike, and cut at
        // spaces where it has some: the cost of each, and the phrase its last row starts with.
        let n = starts.len();
        let spaced: Vec<bool> = starts.iter().map(|&s| s > 0 && text[..s].ends_with(char::is_whitespace)).collect();
        let odd = if spaced.contains(&true) { 0.3 } else { 0.0 };
        let mut best = vec![vec![(f32::MAX, 0); n + 1]; count + 1];
        best[0][0].0 = 0.0;
        for row in 1..=count {
            for from in 0..n {
                let before = best[row - 1][from].0;
                if before == f32::MAX {
                    continue;
                }
                let cut = if from == 0 || spaced[from] { 0.0 } else { odd };
                let mut x = 0.0;
                for to in from..n {
                    let wide = x + far[to][0];
                    if wide > width {
                        break;
                    }
                    x += far[to][1];
                    let cost = before + cut + (1.0 - wide / width).powi(2);
                    if cost < best[row][to + 1].0 {
                        best[row][to + 1] = (cost, from);
                    }
                }
            }
        }
        let (mut rows, mut end) = (vec![text.len()], n);
        for row in (1..=count).rev() {
            end = best[row][end].1;
            rows.push(starts[end]);
        }
        rows.reverse();
        let mut whole = TextBlock::default();
        for (k, row) in rows.windows(2).enumerate() {
            let buffer = line(self, text[row[0]..row[1]].trim_end());
            let block = self.block(&buffer, style);
            let dx = if center { (width - block.width) * 0.5 } else { 0.0 };
            let top = k as f32 * style.line_height;
            whole.glyphs.extend(block.glyphs.into_iter().map(|g| Glyph {
                rect: [g.rect[0] + dx, g.rect[1] + top, g.rect[2], g.rect[3]],
                advance: g.advance.map(|x| x + dx),
                byte: g.byte + row[0],
                visual_line: k as u32,
                ..g
            }));
            whole.lines.push(VisualLine { top, height: style.line_height });
            whole.width = whole.width.max(block.width);
            whole.height = top + style.line_height;
        }
        Some(whole)
    }

    /// The glyphs of a shaped buffer.
    fn block(&mut self, buffer: &Buffer, style: TextStyle) -> TextBlock {
        let pad = tile_pad(style.size);
        let spread = pad as f32;
        let glow_sigma = style.size * 0.1;

        let size = self.atlas.size() as f32;
        let mut block = TextBlock::default();
        for (index, run) in buffer.layout_runs().enumerate() {
            block.leftward |= index == 0 && run.rtl;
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
        let own = matches!(family, FAMILY | POSTER);
        if own {
            self.set(&mut buffer, text, &attrs);
        } else {
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        if !own && buffer.layout_runs().any(|run| run.glyphs.iter().any(|g| g.glyph_id == 0)) {
            // It has letters none of the faces with us knows.
            return self.shape(text, FAMILY, italic, Weight::BOLD);
        }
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
    fn scripts_are_told_apart() {
        let of = |text| {
            let runs = Script::runs(text, Script::Japanese);
            runs.into_iter().map(|(range, script)| (&text[range], script)).collect::<Vec<_>>()
        };
        assert_eq!(of("Neon – ночь é"), [("Neon – ночь é", None)]);
        assert_eq!(of("夜の「Neon」!"), [("夜の「", Some(Script::Japanese)), ("Neon", None), ("」", Some(Script::Japanese)), ("!", None)]);
        assert_eq!(of("ليل 1"), [("ليل", Some(Script::Arabic)), (" 1", None)]);
        assert_eq!(of("네온"), [("네온", Some(Script::Korean))]);
        assert_eq!(of("👍🏽"), [("👍🏽", Some(Script::Emoji))]);
        let mut engine = TextEngine::new();
        assert_eq!(engine.han("夜"), Script::Japanese);
        assert_eq!(engine.han("这么近"), Script::Chinese);
        engine.speak(Tongue::Korean);
        assert_eq!(engine.han("夜"), Script::Korean);
        assert_eq!(engine.han("夜の"), Script::Japanese);
    }

    #[test]
    fn system_fonts_wait_until_they_are_needed() {
        let mut engine = TextEngine::new();
        let style = TextStyle {
            size: 32.0,
            line_height: 40.0,
            weight: Weight::BOLD,
        };
        let own = engine.fonts.db().len();
        engine.layout("Dancing – до утра, où ça", style, None);
        assert_eq!(engine.fonts.db().len(), own);
        assert!(engine.fetched.is_empty());
        engine.layout("夜", style, None);
        assert!(engine.fetched.contains(&Script::Japanese) && !engine.fetched.contains(&Script::Arabic));
    }

    #[test]
    fn rows_end_where_phrases_do() {
        let mut engine = TextEngine::new();
        engine.speak(Tongue::Japanese);
        let style = TextStyle {
            size: 40.0,
            line_height: 48.0,
            weight: Weight::BOLD,
        };
        let text = "夜の街でネオンがずっと揺れているのを見ていた";
        let starts = Tongue::Japanese.rows(text).unwrap();
        for width in [260.0, 340.0, 500.0] {
            let block = engine.layout_verse(text, style, width, false);
            assert!(block.lines.len() > 1 && block.width <= width + 1.0, "{} rows in {width}", block.lines.len());
            for k in 0..block.lines.len() as u32 {
                let first = block.glyphs.iter().filter(|g| g.visual_line == k).map(|g| g.byte).min().unwrap();
                assert!(starts.contains(&first), "a row starts inside a phrase: {}", &text[first..]);
            }
            assert!(block.glyphs.iter().map(|g| g.byte).eq(text.char_indices().map(|(i, _)| i)));
        }
        // Korean has spaces, and rows end at them.
        let text = "네온 불빛이 흔들리는 밤에 너와 나";
        let block = engine.layout_verse(text, style, 260.0, true);
        assert!(block.lines.len() > 1);
        for k in 1..block.lines.len() as u32 {
            let first = block.glyphs.iter().filter(|g| g.visual_line == k).map(|g| g.byte).min().unwrap();
            assert!(text[..first].ends_with(' '));
        }
    }

    #[test]
    fn leftward_verses_start_at_the_right() {
        let mut engine = TextEngine::new();
        let style = TextStyle {
            size: 40.0,
            line_height: 48.0,
            weight: Weight::BOLD,
        };
        for width in [300.0, 460.0, 900.0] {
            let block = engine.layout_verse("הלב שלי דופק חזק מדי", style, width, false);
            assert!(block.leftward);
            for k in 0..block.lines.len() as u32 {
                let right = block.glyphs.iter().filter(|g| g.visual_line == k).map(|g| g.advance[1]).fold(0.0, f32::max);
                assert!((right - width).abs() < 12.0, "row {k} ends at {right} of {width}");
            }
        }
        assert!(!engine.layout_verse("My heart is beating", style, 300.0, false).leftward);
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
