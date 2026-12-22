//! Colour as the eye sees it, and the light a picture throws into a room. The app paints its
//! window with this light, and Simple lyrics keep the same light moving.

use std::array;

/// What a picture lights a room with. All sRGB, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// The picture's strongest colour, made to read on the dark.
    pub accent: [f32; 3],
    /// Another colour in it, or a neighbour of the first.
    pub second: [f32; 3],
    /// What the room falls off to.
    pub deep: [f32; 3],
}

impl Light {
    /// The light of a picture, given as sRGB pixels.
    pub fn of(pixels: &[[u8; 3]]) -> Self {
        match telling(pixels) {
            Some([accent, second]) => {
                let [_, c, h] = accent;
                Self {
                    accent: shown_lch(accent),
                    second: shown_lch(second),
                    deep: shown(0.15, (c * 0.26).min(0.04), dim_hue(h, 0.0)),
                }
            }
            // Black and white: bone and silver in a room with hardly any colour.
            None => Self {
                accent: [0.902, 0.867, 0.788],
                second: shown(0.76, 0.012, 250.0),
                deep: shown(0.145, 0.01, 275.0),
            },
        }
    }

    pub fn mix(&self, other: &Light, t: f32) -> Light {
        let mix = |a: [f32; 3], b: [f32; 3]| array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        Light {
            accent: mix(self.accent, other.accent),
            second: mix(self.second, other.second),
            deep: mix(self.deep, other.deep),
        }
    }

    /// The lamps outside the window: two hang above it and two are low, so that the foot of the
    /// room is not a hole.
    pub fn lamps(&self) -> [Lamp; 4] {
        // A grey picture gets a darker room with a paler light: grey at half light is only dull.
        let lamp = |color: [f32; 3], light: f32, at: [f32; 2], wide: [f32; 2], strength: f32| {
            let [_, c, h] = to_lch(color);
            let full = smooth(0.02, 0.1, c);
            Lamp {
                light: lerp(light * 0.72, light, full),
                chroma: c * lerp(0.25, 1.0, full),
                hue: h,
                at,
                wide,
                strength,
            }
        };
        [
            lamp(self.accent, 0.49, [0.08, -0.16], [0.60, 0.74], 1.0),
            lamp(self.second, 0.46, [1.02, -0.14], [0.44, 0.66], 0.95),
            lamp(self.second, 0.38, [1.06, 1.12], [0.50, 0.42], 0.80),
            lamp(self.accent, 0.33, [-0.06, 1.16], [0.36, 0.32], 0.70),
        ]
    }

    /// The night behind the lamps: its chroma and hue.
    pub fn night(&self) -> [f32; 2] {
        let [_, c, h] = to_lch(self.deep);
        [c, h]
    }
}

/// How light the night is at the top of the room and at its foot.
pub const NIGHT: [f32; 2] = [0.175, 0.125];

/// A lamp outside the window. Places and sizes are in windows, 0..1 across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// How light the room is right in front of it.
    pub light: f32,
    pub chroma: f32,
    pub hue: f32,
    pub at: [f32; 2],
    pub wide: [f32; 2],
    pub strength: f32,
}

impl Lamp {
    /// The colour of its light where `lit` of it is left, as chroma and hue: it falls off
    /// toward the night's.
    pub fn color(&self, lit: f32, night_chroma: f32) -> [f32; 2] {
        [
            lerp(night_chroma, self.chroma * 0.92, lit.powf(0.6)),
            dim_hue(self.hue, lit.powf(0.8)),
        ]
    }
}

/// The two telling colours of a picture as lightness, chroma and hue: the hue most of its vivid
/// parts share, and the next one that is really different. `None` for black and white.
pub fn telling(pixels: &[[u8; 3]]) -> Option<[[f32; 3]; 2]> {
    const BINS: usize = 36;
    let mut bins = [0.0f32; BINS];
    let points: Vec<[f32; 4]> = pixels
        .iter()
        .map(|p| {
            let [l, c, h] = to_lch(p.map(|v| v as f32 / 255.0));
            // A dark or a washed-out patch says little about the colour of the whole.
            let weight = (c - 0.016).max(0.0) * (l / 0.4).min(1.0);
            [l, c, h, weight]
        })
        .collect();
    for [_, _, h, w] in &points {
        bins[(h / 360.0 * BINS as f32) as usize % BINS] += w;
    }
    let around = |i: usize| -> f32 {
        [1.0, 2.0, 3.0, 2.0, 1.0]
            .iter()
            .enumerate()
            .map(|(k, w)| bins[(i + BINS + k - 2) % BINS] * w)
            .sum()
    };
    let total: f32 = points.iter().map(|p| p[3]).sum();
    if points.is_empty() || total / (points.len() as f32) < 0.0032 {
        return None;
    }
    let first = (0..BINS).max_by(|a, b| around(*a).total_cmp(&around(*b))).unwrap_or(0);
    let apart = |i: usize| {
        let d = (i as i32 - first as i32).unsigned_abs() as usize;
        d.min(BINS - d)
    };
    let second = (0..BINS)
        .filter(|&i| apart(i) >= 5)
        .max_by(|a, b| around(*a).total_cmp(&around(*b)))
        .filter(|&i| around(i) > around(first) * 0.14);
    // The mean of a hue's own pixels, vivid ones first, brought to a readable lightness.
    let pick = |bin: usize| {
        let middle = (bin as f32 + 0.5) / BINS as f32 * 360.0;
        let (mut l, mut c, mut dh, mut sum) = (0.0, 0.0, 0.0, 0.0);
        for [pl, pc, ph, w] in &points {
            let d = (ph - middle + 540.0).rem_euclid(360.0) - 180.0;
            if d.abs() <= 25.0 {
                let w = w * pc;
                l += pl * w;
                c += pc * w;
                dh += d * w;
                sum += w;
            }
        }
        let sum = sum.max(1e-6);
        (l / sum, c / sum, middle + dh / sum)
    };
    let vivid = |(l, c, h): (f32, f32, f32)| [l.clamp(0.7, 0.82), (c * 1.25).clamp(0.115, 0.205), h];
    let a = pick(first);
    let second = match second {
        Some(bin) => vivid(pick(bin)),
        None => [0.77, (a.1 * 0.9).clamp(0.07, 0.16), neighbour(a.2)],
    };
    Some([vivid(a), second])
}

/// The hue that keeps a hue on its own company: the next one round. Next to yellow that is a
/// green, which sours it; yellow gets the orange on its other side.
pub fn neighbour(h: f32) -> f32 {
    let h = h.rem_euclid(360.0);
    if (76.0..114.0).contains(&h) {
        h - 36.0
    } else {
        h + 34.0
    }
}

/// Lightness, chroma and hue in degrees: distances here are what the eye sees.
pub fn to_lch(rgb: [f32; 3]) -> [f32; 3] {
    let [l, a, b] = to_oklab(rgb);
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// The nearest sRGB colour a screen can show, 0..1, giving up chroma rather than hue or
/// lightness.
pub fn shown(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let at = |c: f32| from_oklab([l, c * cos, c * sin]);
    let fits = |rgb: [f32; 3]| rgb.iter().all(|v| (-0.002..=1.002).contains(v));
    let mut c = c;
    if !fits(at(c)) {
        // Closes in on the edge: whole steps down would show as rings in a slow slope.
        let mut low = 0.0;
        for _ in 0..12 {
            let middle = (low + c) * 0.5;
            if fits(at(middle)) {
                low = middle;
            } else {
                c = middle;
            }
        }
        c = low;
    }
    at(c).map(|v| v.clamp(0.0, 1.0))
}

fn shown_lch([l, c, h]: [f32; 3]) -> [f32; 3] {
    shown(l, c, h)
}

/// The hue a colour has when little light falls on it, `lit` 0..1. Dim orange is only brown and
/// dim lime only olive, so its light goes the way daylight does: yellows through amber and red
/// to plum, greens through sea to night, blues to violet.
pub fn dim_hue(h: f32, lit: f32) -> f32 {
    // A hue, what it is in good light, and what it is as the light goes.
    const WARM: [[f32; 3]; 8] = [
        [-70.0, -70.0, -78.0],
        [-40.0, -40.0, -74.0],
        [-10.0, -10.0, -62.0],
        [25.0, 25.0, -40.0],
        [50.0, 44.0, -32.0],
        [70.0, 52.0, -28.0],
        [92.0, 64.0, -24.0],
        [110.0, 74.0, -20.0],
    ];
    const COLD: [[f32; 3]; 7] = [
        [110.0, 134.0, 184.0],
        [130.0, 142.0, 200.0],
        [150.0, 154.0, 214.0],
        [190.0, 192.0, 246.0],
        [230.0, 232.0, 264.0],
        [262.0, 262.0, 283.0],
        [290.0, 290.0, 282.0],
    ];
    let h = (h + 70.0).rem_euclid(360.0) - 70.0;
    let table: &[[f32; 3]] = if h < 110.0 { &WARM } else { &COLD };
    let i = table.partition_point(|row| row[0] <= h).clamp(1, table.len() - 1);
    let (a, b) = (table[i - 1], table[i]);
    let t = ((h - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
    let at = |k: usize| a[k] + (b[k] - a[k]) * t;
    at(2) + (at(1) - at(2)) * lit.clamp(0.0, 1.0)
}

/// sRGB, 0..1, to OKLab.
pub fn to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab to sRGB, which may fall outside 0..1.
pub fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(|v| {
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    })
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gives_its_vivid_colours() {
        // Mostly black, a field of blue, a patch of orange.
        let mut pixels = vec![[8u8, 8, 10]; 400];
        pixels.extend(vec![[30u8, 60, 220]; 120]);
        pixels.extend(vec![[240u8, 130, 20]; 50]);
        let light = Light::of(&pixels);
        let [l, _, h] = to_lch(light.accent);
        assert!((240.0..290.0).contains(&h), "the blue leads: {h}");
        assert!(l >= 0.68, "and reads on the dark: {l}");
        let [_, _, h] = to_lch(light.second);
        assert!((40.0..80.0).contains(&h), "the orange follows: {h}");
    }

    #[test]
    fn a_yellow_picture_stays_warm() {
        let [first, second] = telling(&[[255, 222, 0]; 64]).unwrap();
        assert!((80.0..115.0).contains(&first[2]), "{first:?}");
        assert!((40.0..75.0).contains(&second[2]), "{second:?}");
        // Everything else goes round the same way.
        for h in [0.0, 30.0, 60.0, 130.0, 200.0, 264.0, 330.0] {
            assert_eq!(neighbour(h), h + 34.0);
        }
    }

    #[test]
    fn a_grey_picture_has_no_telling_colour() {
        let pixels: Vec<[u8; 3]> = (0..200).map(|i| [i as u8; 3]).collect();
        assert_eq!(telling(&pixels), None);
        let [_, c, _] = to_lch(Light::of(&pixels).accent);
        assert!(c < 0.06, "bone: {c}");
    }

    #[test]
    fn a_lamps_light_falls_off_to_the_night() {
        let light = Light::of(&[[250, 140, 30]; 64]);
        let [night, _] = light.night();
        let lamp = light.lamps()[0];
        assert!((lamp.color(0.0, night)[0] - night).abs() < 1e-6);
        let [near, hue] = lamp.color(1.0, night);
        assert!(near > night * 2.0);
        // Dim orange goes to red and plum, not to brown.
        let [_, dim] = lamp.color(0.2, night);
        assert!(dim < hue, "{dim} {hue}");
    }
}
