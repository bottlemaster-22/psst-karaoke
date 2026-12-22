//! Artwork as GPU textures: downloaded (or read from the disk cache), decoded and scaled to the
//! size it is shown at off the interface thread, and dropped when unused for a while.

use std::{collections::HashMap, sync::Arc};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use image::DynamicImage;

use super::jobs::Jobs;
use crate::{theme::Look, webapi::WebApi};

enum Slot {
    Loading,
    Ready { texture: TextureHandle, used: u64 },
    Failed,
}

/// What the interface takes from a picture besides the picture itself: its colours, and a tiny
/// copy that lights the room.
pub struct Impression {
    pub look: Look,
    /// [`THUMB`] pixels square, in rows.
    pub thumb: Vec<[u8; 3]>,
}

pub const THUMB: usize = 24;

pub struct Images {
    slots: HashMap<String, Slot>,
    impressions: HashMap<String, Arc<Impression>>,
    /// Bytes the pictures take up on the graphics card.
    held: usize,
    frame: u64,
}

/// Bytes of pictures kept on the graphics card. A game wants the rest of it.
const ROOM: usize = 96 << 20;
/// The most pixels a picture has either way.
pub const WIDEST: u32 = 2048;

impl Images {
    pub fn new() -> Self {
        Self {
            slots: HashMap::new(),
            impressions: HashMap::new(),
            held: 0,
            frame: 0,
        }
    }

    /// Bucketed so the same cover at nearby sizes shares one texture.
    fn bucket(px: f32) -> u32 {
        match px.ceil() as u32 {
            0..=72 => 64,
            73..=144 => 128,
            145..=300 => 256,
            301..=640 => 512,
            _ => 1024,
        }
    }

    /// The texture for `url` shown `px` physical pixels wide; starts loading it if needed.
    pub fn get(&mut self, jobs: &Jobs, url: &str, px: f32) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        let size = Self::bucket(px);
        let key = format!("{size}|{url}");
        match self.slots.get_mut(&key) {
            Some(Slot::Ready { texture, used }) => {
                *used = self.frame;
                return Some(texture.clone());
            }
            Some(Slot::Loading) | Some(Slot::Failed) => return None,
            None => {}
        }
        self.slots.insert(key.clone(), Slot::Loading);
        let url: Arc<str> = url.into();
        jobs.spawn_image(move || {
            let image = WebApi::global()
                .get_image_bytes(url.clone())
                .ok()
                .and_then(|bytes| decode(&bytes, size));
            let impression = image.as_ref().map(|image| Arc::new(impression_of(image)));
            Box::new(move |app: &mut super::App| {
                if let Some(impression) = impression {
                    app.images.impressions.insert(url.to_string(), impression);
                }
                let slot = match image {
                    Some(image) => {
                        let texture = app.ctx.load_texture(&key, image, TextureOptions::LINEAR);
                        app.images.held += texture.byte_size();
                        Slot::Ready {
                            texture,
                            used: app.images.frame,
                        }
                    }
                    None => Slot::Failed,
                };
                app.images.slots.insert(key, slot);
            })
        });
        None
    }

    /// The accent of the picture at `url`, once it has loaded at any size.
    pub fn tint(&self, url: &str) -> Option<Color32> {
        self.impressions.get(url).map(|i| i.look.accent)
    }

    /// The colours and light of the picture at `url`, once it has loaded at any size.
    pub fn impression(&self, url: &str) -> Option<Arc<Impression>> {
        self.impressions.get(url).cloned()
    }

    /// Called once per interface frame: forgets the pictures not shown for longest when they
    /// take up too much room.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        if self.held <= ROOM {
            return;
        }
        // Never one that was on screen a moment ago.
        let mut idle: Vec<(u64, usize, String)> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready { used, texture } if self.frame - used > 120 => {
                    Some((*used, texture.byte_size(), key.clone()))
                }
                _ => None,
            })
            .collect();
        idle.sort();
        for (_, bytes, key) in idle {
            if self.held <= ROOM {
                break;
            }
            self.slots.remove(&key);
            self.held -= bytes;
        }
    }
}

/// Takes the picture in: averaged down to [`THUMB`] pixels, and its colours read off that.
fn impression_of(image: &ColorImage) -> Impression {
    let [w, h] = image.resolution();
    let mut thumb = Vec::with_capacity(THUMB * THUMB);
    // The colours come from finer pieces than the light: an average mixes neighbours to mud.
    let mut samples = Vec::with_capacity(4 * THUMB * THUMB);
    for ty in 0..THUMB {
        for tx in 0..THUMB {
            let (x0, x1) = (tx * w / THUMB, ((tx + 1) * w / THUMB).max(tx * w / THUMB + 1).min(w));
            let (y0, y1) = (ty * h / THUMB, ((ty + 1) * h / THUMB).max(ty * h / THUMB + 1).min(h));
            let mut sum = [0u32; 3];
            let mut n = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let [r, g, b, _] = image.pixels()[y * w + x].to_array();
                    sum = [sum[0] + r as u32, sum[1] + g as u32, sum[2] + b as u32];
                    n += 1;
                }
            }
            let n = n.max(1);
            thumb.push(sum.map(|v| (v / n) as u8));
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                let x = (x0 + (x1 - x0) * fx / 4).min(w.saturating_sub(1));
                let y = (y0 + (y1 - y0) * fy / 4).min(h.saturating_sub(1));
                if let Some(p) = image.pixels().get(y * w + x) {
                    samples.push([p.r(), p.g(), p.b()]);
                }
            }
        }
    }
    Impression {
        look: Look::of(&samples),
        thumb,
    }
}

/// Decodes and scales to fill a `size`-pixel square's worth of detail.
pub fn decode(bytes: &[u8], size: u32) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let (w, h) = (image.width(), image.height());
    let scale = (size as f32 / w.min(h) as f32).min(WIDEST as f32 / w.max(h) as f32);
    let image = if scale < 1.0 {
        let (nw, nh) = (
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
        );
        image.resize_exact(nw, nh, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let resolution = [image.width() as usize, image.height() as usize];
    Some(match image {
        DynamicImage::ImageRgb8(rgb) => ColorImage::from_rgb(resolution, rgb.as_raw()),
        other => ColorImage::from_rgba_unmultiplied(resolution, other.to_rgba8().as_raw()),
    })
}
