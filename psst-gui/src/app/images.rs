//! Artwork as GPU textures: downloaded (or read from the disk cache), decoded and scaled to the
//! size it is shown at off the interface thread, and dropped when unused for a while.

use std::{collections::HashMap, sync::Arc};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};

use super::jobs::Jobs;
use crate::webapi::WebApi;

enum Slot {
    Loading,
    Ready { texture: TextureHandle, used: u64 },
    Failed,
}

pub struct Images {
    slots: HashMap<String, Slot>,
    /// A colour for each loaded picture, for washes and the accent.
    tints: HashMap<String, Color32>,
    frame: u64,
}

const KEEP: usize = 480;

impl Images {
    pub fn new() -> Self {
        Self {
            slots: HashMap::new(),
            tints: HashMap::new(),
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
            let tint = image.as_ref().and_then(tint_of);
            Box::new(move |app: &mut super::App| {
                if let Some(tint) = tint {
                    app.images.tints.insert(url.to_string(), tint);
                }
                let slot = match image {
                    Some(image) => Slot::Ready {
                        texture: app.ctx.load_texture(&key, image, TextureOptions::LINEAR),
                        used: app.images.frame,
                    },
                    None => Slot::Failed,
                };
                app.images.slots.insert(key, slot);
            })
        });
        None
    }

    /// The colour of the picture at `url`, once it has loaded at any size.
    pub fn tint(&self, url: &str) -> Option<Color32> {
        self.tints.get(url).copied()
    }

    /// Called once per interface frame: forgets the least recently used textures.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        if self.slots.len() <= KEEP {
            return;
        }
        let mut ready: Vec<(u64, String)> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready { used, .. } => Some((*used, key.clone())),
                _ => None,
            })
            .collect();
        ready.sort();
        let excess = self.slots.len() - KEEP;
        for (used, key) in ready.into_iter().take(excess) {
            // Never drop what was on screen a moment ago.
            if self.frame.saturating_sub(used) > 120 {
                self.slots.remove(&key);
            }
        }
    }
}

/// The picture's most telling colour: an average that leans toward its vivid parts.
fn tint_of(image: &ColorImage) -> Option<Color32> {
    let step = (image.pixels().len() / 1024).max(1);
    let mut sum = [0.0f32; 3];
    let mut weight = 0.0;
    for pixel in image.pixels().iter().step_by(step) {
        let [r, g, b, _] = pixel.to_array();
        let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = 0.05 + saturation * saturation * max;
        sum[0] += r * w;
        sum[1] += g * w;
        sum[2] += b * w;
        weight += w;
    }
    (weight > 0.0)
        .then(|| crate::theme::accent_from([sum[0] / weight, sum[1] / weight, sum[2] / weight]))
}

/// Decodes and scales to fill a `size`-pixel square's worth of detail.
pub fn decode(bytes: &[u8], size: u32) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let (w, h) = (image.width(), image.height());
    let image = if w > size || h > size {
        let scale = size as f32 / w.min(h) as f32;
        let (nw, nh) = (
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
        );
        image.resize_exact(nw, nh, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}
