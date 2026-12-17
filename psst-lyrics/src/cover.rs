//! Cover art: a mip chain for the sharp cover, a small soft copy that the background shader
//! stirs into the moving backdrop, and colours picked from the art.

use image::{imageops, imageops::FilterType, Rgba, RgbaImage};

/// Side of the backdrop texture. The shader blurs it further by sampling it bilinearly.
pub const BACKDROP_SIZE: u32 = 64;
const MAX_SIZE: u32 = 640;

#[derive(Clone)]
pub struct Cover {
    /// The cover, largest first, each half the size of the one before.
    pub mips: Vec<RgbaImage>,
    pub backdrop: RgbaImage,
    /// A light colour from the art, for the glow on held notes.
    pub accent: [f32; 3],
    /// Average brightness, 0 to 1: bright art gets a darker backdrop so white text stays legible.
    pub luma: f32,
}

pub fn decode(bytes: &[u8]) -> Option<Cover> {
    match image::load_from_memory(bytes) {
        Ok(image) => Some(from_image(image.to_rgba8())),
        Err(err) => {
            log::warn!("lyrics window: cannot decode cover: {err}");
            None
        }
    }
}

pub fn from_image(image: RgbaImage) -> Cover {
    let (w, h) = image.dimensions();
    let side = w.min(h).max(1);
    let mut image = if w != h {
        imageops::crop_imm(&image, (w - side) / 2, (h - side) / 2, side, side).to_image()
    } else {
        image
    };
    if side > MAX_SIZE {
        image = imageops::resize(&image, MAX_SIZE, MAX_SIZE, FilterType::Triangle);
    }
    let small = imageops::resize(&image, BACKDROP_SIZE, BACKDROP_SIZE, FilterType::Triangle);
    let backdrop = box_blur(&small, 2, 2);
    let (accent, luma) = colors(&small);

    let mut mips = vec![image];
    while mips.last().is_some_and(|m| m.width() > 16) {
        let last = mips.last().unwrap();
        let (w, h) = ((last.width() / 2).max(1), (last.height() / 2).max(1));
        mips.push(imageops::resize(last, w, h, FilterType::Triangle));
    }
    Cover {
        mips,
        backdrop,
        accent,
        luma,
    }
}

/// Side of the square textures Dynamic Lyrics keeps its pictures in.
pub const PHOTO_SIDE: u32 = 512;

/// A picture for Dynamic Lyrics, squeezed into a square with every mip down to one pixel.
/// `aspect` (width over height) says how to unsqueeze it when drawn.
#[derive(Clone)]
pub struct Photo {
    pub mips: Vec<RgbaImage>,
    pub aspect: f32,
    pub luma: f32,
}

pub fn photo(image: &RgbaImage) -> Photo {
    let (w, h) = image.dimensions();
    let aspect = w.max(1) as f32 / h.max(1) as f32;
    let base = if (w, h) == (PHOTO_SIDE, PHOTO_SIDE) {
        image.clone()
    } else {
        imageops::resize(image, PHOTO_SIDE, PHOTO_SIDE, FilterType::Triangle)
    };
    let mut mips = vec![base];
    while mips.last().is_some_and(|m| m.width() > 1) {
        let last = mips.last().unwrap();
        let side = (last.width() / 2).max(1);
        mips.push(imageops::resize(last, side, side, FilterType::Triangle));
    }
    let small = mips.iter().find(|m| m.width() <= 32).unwrap_or(&mips[0]);
    let (_, luma) = colors(small);
    Photo { mips, aspect, luma }
}

impl Cover {
    pub fn photo(&self) -> Photo {
        photo(&self.mips[0])
    }
}

/// A picture for Dynamic Lyrics from an image file's bytes.
pub fn decode_photo(bytes: &[u8]) -> Option<Photo> {
    match image::load_from_memory(bytes) {
        Ok(image) => Some(photo(&image.to_rgba8())),
        Err(err) => {
            log::warn!("dynamic lyrics: cannot decode a picture: {err}");
            None
        }
    }
}

/// A picture made ready to keep for Dynamic Lyrics: as JPEG with no side longer than
/// [`PHOTO_SIDE`], and what the director needs to know of it.
pub struct KeptPhoto {
    pub jpeg: Vec<u8>,
    pub luma: f32,
    /// Width over height.
    pub aspect: f32,
}

/// Shrinks a downloaded picture for keeping. Pictures too small to fill a screen are refused.
pub fn keep_photo(bytes: &[u8]) -> Option<KeptPhoto> {
    let image = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (w, h) = image.dimensions();
    if w.min(h) < 160 {
        return None;
    }
    let long = w.max(h);
    let image = if long > PHOTO_SIDE {
        let f = PHOTO_SIDE as f32 / long as f32;
        let (nw, nh) = (((w as f32 * f).round() as u32).max(1), ((h as f32 * f).round() as u32).max(1));
        imageops::resize(&image, nw, nh, FilterType::Triangle)
    } else {
        image
    };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88)
        .encode_image(&image)
        .ok()?;
    let small = imageops::resize(&image, 32, 32, FilterType::Triangle);
    let rgba = RgbaImage::from_fn(32, 32, |x, y| {
        let p = small.get_pixel(x, y).0;
        Rgba([p[0], p[1], p[2], 255])
    });
    let (_, luma) = colors(&rgba);
    Some(KeptPhoto {
        jpeg,
        luma,
        aspect: w as f32 / h as f32,
    })
}

/// Shown while a track has no art: a deep, slowly shifting gradient.
pub fn placeholder() -> Cover {
    let size = 256;
    let image = RgbaImage::from_fn(size, size, |x, y| {
        let u = x as f32 / size as f32;
        let v = y as f32 / size as f32;
        let a = [0.10, 0.12, 0.28];
        let b = [0.34, 0.12, 0.40];
        let c = [0.06, 0.30, 0.36];
        let t = (u * 0.7 + v * 0.3).clamp(0.0, 1.0);
        let s = ((u - 0.7).powi(2) + (v - 0.8).powi(2)).sqrt();
        let mut rgb = [0.0; 3];
        for i in 0..3 {
            rgb[i] = a[i] + (b[i] - a[i]) * t;
            rgb[i] += (c[i] - rgb[i]) * (1.0 - (s * 2.2).min(1.0));
        }
        Rgba([
            (rgb[0] * 255.0) as u8,
            (rgb[1] * 255.0) as u8,
            (rgb[2] * 255.0) as u8,
            255,
        ])
    });
    from_image(image)
}

fn box_blur(image: &RgbaImage, radius: i32, passes: usize) -> RgbaImage {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let mut buf: Vec<[f32; 3]> = image
        .pixels()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let mut tmp = buf.clone();
    let count = (2 * radius + 1) as f32;
    for _ in 0..passes {
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0; 3];
                for dx in -radius..=radius {
                    let sx = (x + dx).clamp(0, w - 1);
                    let p = buf[(y * w + sx) as usize];
                    for c in 0..3 {
                        sum[c] += p[c];
                    }
                }
                tmp[(y * w + x) as usize] = [sum[0] / count, sum[1] / count, sum[2] / count];
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0.0; 3];
                for dy in -radius..=radius {
                    let sy = (y + dy).clamp(0, h - 1);
                    let p = tmp[(sy * w + x) as usize];
                    for c in 0..3 {
                        sum[c] += p[c];
                    }
                }
                buf[(y * w + x) as usize] = [sum[0] / count, sum[1] / count, sum[2] / count];
            }
        }
    }
    RgbaImage::from_fn(w as u32, h as u32, |x, y| {
        let p = buf[(y as i32 * w + x as i32) as usize];
        Rgba([p[0] as u8, p[1] as u8, p[2] as u8, 255])
    })
}

/// A light accent colour (the most vivid part of the art) and the average brightness.
fn colors(image: &RgbaImage) -> ([f32; 3], f32) {
    let mut scored: Vec<(f32, [f32; 3])> =
        Vec::with_capacity((image.width() * image.height()) as usize);
    let mut luma_sum = 0.0;
    for p in image.pixels() {
        let rgb = [
            p[0] as f32 / 255.0,
            p[1] as f32 / 255.0,
            p[2] as f32 / 255.0,
        ];
        luma_sum += 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
        let max = rgb[0].max(rgb[1]).max(rgb[2]);
        let min = rgb[0].min(rgb[1]).min(rgb[2]);
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        scored.push((saturation * (max + 0.15), rgb));
    }
    let luma = luma_sum / scored.len().max(1) as f32;
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let top = &scored[..(scored.len() / 5).max(1)];
    let mut rgb = [0.0f32; 3];
    for (_, c) in top {
        for i in 0..3 {
            rgb[i] += c[i];
        }
    }
    for value in &mut rgb {
        *value /= top.len() as f32;
    }
    // Brighten to a glow: keep the hue, cap the saturation.
    let max = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-3);
    let min = rgb[0].min(rgb[1]).min(rgb[2]);
    let saturation = ((max - min) / max).clamp(0.0, 0.6);
    let mut accent = [0.0; 3];
    for i in 0..3 {
        let hue = if max - min > 1e-3 {
            (rgb[i] - min) / (max - min)
        } else {
            1.0
        };
        accent[i] = 1.0 - saturation * (1.0 - hue);
    }
    (accent, luma)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_square_mip_chain_and_a_backdrop() {
        let image = RgbaImage::from_fn(900, 700, |x, _| Rgba([(x % 256) as u8, 40, 200, 255]));
        let cover = from_image(image);
        assert_eq!(cover.mips[0].dimensions(), (640, 640));
        for pair in cover.mips.windows(2) {
            assert_eq!(pair[1].width(), (pair[0].width() / 2).max(1));
        }
        assert!(cover.mips.last().unwrap().width() <= 16);
        assert_eq!(cover.backdrop.dimensions(), (BACKDROP_SIZE, BACKDROP_SIZE));
        // Blue art gives a bluish, light accent.
        assert!(cover.accent[2] >= cover.accent[1], "{:?}", cover.accent);
        assert!(
            cover.accent.iter().all(|c| *c > 0.35 && *c <= 1.0),
            "{:?}",
            cover.accent
        );
        assert!(cover.luma > 0.0 && cover.luma < 1.0);
    }

    #[test]
    fn gray_art_gives_a_white_accent() {
        let cover = from_image(RgbaImage::from_pixel(64, 64, Rgba([120, 120, 120, 255])));
        assert!(
            cover.accent.iter().all(|c| (*c - 1.0).abs() < 1e-3),
            "{:?}",
            cover.accent
        );
    }
}
