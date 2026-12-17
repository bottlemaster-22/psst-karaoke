//! Glyph tiles for the atlas: the plain coverage for crisp text, a signed distance field the
//! shader turns into any amount of blur, and a soft halo for the glow. All made once per glyph,
//! so per-frame effects cost nothing on the CPU.

/// Reach of the fine distance in the alpha channel, in pixels: close to the outline, where a
/// magnified glyph's edge is decided, it is stored with eight times the precision.
pub const FINE: f32 = 4.0;

/// Builds an RGBA tile with `pad` pixels of margin around a `width`×`height` coverage mask:
/// R = coverage, G = signed distance (0.5 at the edge, ±`spread` px reach 1.0 and 0.0),
/// B = blurred coverage for glow, A = the signed distance again with a reach of [`FINE`].
pub fn glyph_tile(
    mask: &[u8],
    width: usize,
    height: usize,
    pad: usize,
    spread: f32,
    glow_sigma: f32,
) -> (usize, usize, Vec<u8>) {
    let tw = width + 2 * pad;
    let th = height + 2 * pad;
    let mut coverage = vec![0u8; tw * th];
    for y in 0..height {
        let src = &mask[y * width..(y + 1) * width];
        let row = (y + pad) * tw + pad;
        coverage[row..row + width].copy_from_slice(src);
    }
    let signed = signed_distances(&coverage, tw, th);
    let glow = gaussian_blur(&coverage, tw, th, glow_sigma);
    let encode = |d: f32, reach: f32| ((0.5 + d / (2.0 * reach)).clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut tile = vec![0u8; tw * th * 4];
    for i in 0..tw * th {
        tile[i * 4] = coverage[i];
        tile[i * 4 + 1] = encode(signed[i], spread);
        tile[i * 4 + 2] = glow[i];
        tile[i * 4 + 3] = encode(signed[i], FINE);
    }
    (tw, th, tile)
}

/// The signed distance from the centre of a pixel with coverage `a` to the outline crossing
/// it, positive inside, for an outline that is straight across the pixel with unit normal
/// (`nx`, `ny`) pointing inward.
///
/// Sweeping a straight edge across a unit square, the covered area grows as a triangle while
/// the edge cuts one corner, linearly while it crosses the middle, and as the complement of a
/// triangle at the far corner. Inverting those three pieces gives the edge's offset.
fn edge_offset(nx: f32, ny: f32, a: f32) -> f32 {
    let (mut gx, mut gy) = (nx.abs(), ny.abs());
    if gx < gy {
        std::mem::swap(&mut gx, &mut gy);
    }
    if gy < 1e-4 {
        return (a - 0.5) * gx;
    }
    let corner = 0.5 * gy / gx;
    if a < corner {
        (2.0 * gx * gy * a).sqrt() - 0.5 * (gx + gy)
    } else if a <= 1.0 - corner {
        (a - 0.5) * gx
    } else {
        0.5 * (gx + gy) - (2.0 * gx * gy * (1.0 - a)).sqrt()
    }
}

/// Half the length of the piece of outline each pixel holds.
const PIECE: f32 = 0.6;

/// Signed distance from each pixel's centre to the outline, positive inside, good to a small
/// fraction of a pixel. Each anti-aliased pixel places a short straight piece of the outline
/// from its coverage and the slope of the coverage around it; where a filled pixel meets an
/// empty one, the piece runs between them. Every other pixel then takes the nearest of those
/// pieces, passed along from its neighbours in sweeps over the tile.
fn signed_distances(coverage: &[u8], w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    let at = |x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            0.0
        } else {
            coverage[y as usize * w + x as usize] as f32 / 255.0
        }
    };
    // The nearest piece so far: its middle and its direction.
    let mut near = vec![[f32::NAN; 4]; n];
    let mut dist2 = vec![f32::INFINITY; n];
    let mut own = vec![f32::NAN; n];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (xi, yi) = (x as isize, y as isize);
            let (xf, yf) = (x as f32, y as f32);
            let c = coverage[i];
            if c > 0 && c < 255 {
                // The coverage rises toward the inside.
                let gx = at(xi + 1, yi - 1) + 2.0 * at(xi + 1, yi) + at(xi + 1, yi + 1)
                    - at(xi - 1, yi - 1)
                    - 2.0 * at(xi - 1, yi)
                    - at(xi - 1, yi + 1);
                let gy = at(xi - 1, yi + 1) + 2.0 * at(xi, yi + 1) + at(xi + 1, yi + 1)
                    - at(xi - 1, yi - 1)
                    - 2.0 * at(xi, yi - 1)
                    - at(xi + 1, yi - 1);
                let len = (gx * gx + gy * gy).sqrt();
                let (nx, ny) = if len > 1e-6 { (gx / len, gy / len) } else { (1.0, 0.0) };
                let d = edge_offset(nx, ny, c as f32 / 255.0);
                near[i] = [xf - nx * d, yf - ny * d, -ny, nx];
                dist2[i] = d * d;
                own[i] = d;
            } else {
                let other = if c == 255 { 0.0 } else { 1.0 };
                for (dx, dy) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                    if at(xi + dx, yi + dy) == other && dist2[i] > 0.25 {
                        near[i] = [xf + dx as f32 * 0.5, yf + dy as f32 * 0.5, -dy as f32, dx as f32];
                        dist2[i] = 0.25;
                    }
                }
            }
        }
    }
    let mut offer = |i: usize, j: usize, x: f32, y: f32| {
        let p = near[j];
        if p[0].is_nan() {
            return;
        }
        let (dx, dy) = (x - p[0], y - p[1]);
        let along = (dx * p[2] + dy * p[3]).clamp(-PIECE, PIECE);
        let (ex, ey) = (dx - p[2] * along, dy - p[3] * along);
        let d2 = ex * ex + ey * ey;
        if d2 < dist2[i] {
            dist2[i] = d2;
            near[i] = p;
        }
    };
    for _ in 0..2 {
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let (xf, yf) = (x as f32, y as f32);
                if x > 0 {
                    offer(i, i - 1, xf, yf);
                }
                if y > 0 {
                    offer(i, i - w, xf, yf);
                    if x > 0 {
                        offer(i, i - w - 1, xf, yf);
                    }
                    if x + 1 < w {
                        offer(i, i - w + 1, xf, yf);
                    }
                }
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                let i = y * w + x;
                let (xf, yf) = (x as f32, y as f32);
                if x + 1 < w {
                    offer(i, i + 1, xf, yf);
                }
                if y + 1 < h {
                    offer(i, i + w, xf, yf);
                    if x + 1 < w {
                        offer(i, i + w + 1, xf, yf);
                    }
                    if x > 0 {
                        offer(i, i + w - 1, xf, yf);
                    }
                }
            }
        }
    }
    (0..n)
        .map(|i| {
            let mag = dist2[i].sqrt().min(1e4);
            if !own[i].is_nan() {
                mag.copysign(own[i])
            } else if coverage[i] >= 128 {
                mag
            } else {
                -mag
            }
        })
        .collect()
}

/// A Gaussian blur approximated by three box blurs, each a running sum: the cost does not
/// grow with the radius, which matters for the large glyphs of Dynamic Lyrics. Pixels outside
/// the tile count as zero.
fn gaussian_blur(source: &[u8], width: usize, height: usize, sigma: f32) -> Vec<u8> {
    if sigma <= 0.1 || width == 0 || height == 0 {
        return source.to_vec();
    }
    let mut a: Vec<f32> = source.iter().map(|&v| v as f32).collect();
    let mut b = vec![0.0f32; a.len()];
    for radius in box_radii(sigma) {
        box_rows(&a, &mut b, width, height, radius);
        box_columns(&b, &mut a, width, height, radius);
    }
    a.iter()
        .map(|v| v.round().clamp(0.0, 255.0) as u8)
        .collect()
}

/// Radii of three boxes whose combined spread matches `sigma`.
fn box_radii(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor() as i32;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let (l, s) = (lower as f32, sigma);
    let m = ((12.0 * s * s - n * l * l - 4.0 * n * l - 3.0 * n) / (-4.0 * l - 4.0)).round() as i32;
    let mut radii = [0usize; 3];
    for (i, radius) in radii.iter_mut().enumerate() {
        let w = if (i as i32) < m { lower } else { upper };
        *radius = ((w - 1) / 2) as usize;
    }
    radii
}

fn box_rows(src: &[f32], dst: &mut [f32], width: usize, height: usize, radius: usize) {
    let scale = 1.0 / (2 * radius + 1) as f32;
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        let out = &mut dst[y * width..(y + 1) * width];
        let mut sum: f32 = row[..=radius.min(width - 1)].iter().sum();
        for x in 0..width {
            out[x] = sum * scale;
            if x + radius + 1 < width {
                sum += row[x + radius + 1];
            }
            if x >= radius {
                sum -= row[x - radius];
            }
        }
    }
}

fn box_columns(src: &[f32], dst: &mut [f32], width: usize, height: usize, radius: usize) {
    let scale = 1.0 / (2 * radius + 1) as f32;
    let mut sums: Vec<f32> = vec![0.0; width];
    for y in 0..=radius.min(height - 1) {
        for (x, sum) in sums.iter_mut().enumerate() {
            *sum += src[y * width + x];
        }
    }
    for y in 0..height {
        for x in 0..width {
            dst[y * width + x] = sums[x] * scale;
        }
        let add = y + radius + 1;
        for (x, sum) in sums.iter_mut().enumerate() {
            if add < height {
                *sum += src[add * width + x];
            }
            if y >= radius {
                *sum -= src[(y - radius) * width + x];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Coverage of a disc of radius `r` about (`cx`, `cy`), sampled 16×16 per pixel.
    fn disc(w: usize, h: usize, cx: f32, cy: f32, r: f32) -> Vec<u8> {
        let mut mask = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut hits = 0;
                for sy in 0..16 {
                    for sx in 0..16 {
                        let px = x as f32 + (sx as f32 + 0.5) / 16.0 - 0.5;
                        let py = y as f32 + (sy as f32 + 0.5) / 16.0 - 0.5;
                        if (px - cx).hypot(py - cy) <= r {
                            hits += 1;
                        }
                    }
                }
                mask[y * w + x] = ((hits as f32 / 256.0) * 255.0).round() as u8;
            }
        }
        mask
    }

    #[test]
    fn distances_find_the_outline_to_a_fraction_of_a_pixel() {
        let (w, h) = (48, 48);
        let (cx, cy, r) = (23.3, 24.6, 14.7);
        let mask = disc(w, h, cx, cy, r);
        let signed = signed_distances(&mask, w, h);
        let mut worst = 0.0f32;
        for y in 0..h {
            for x in 0..w {
                let truth = r - (x as f32 - cx).hypot(y as f32 - cy);
                if truth.abs() < FINE {
                    worst = worst.max((signed[y * w + x] - truth).abs());
                }
            }
        }
        assert!(worst < 0.12, "{worst}");
    }

    #[test]
    fn straight_edges_land_where_the_coverage_says() {
        // Half-planes at a few slopes.
        for angle in [0.0f32, 0.3, 0.7, 0.785, 1.2] {
            let (nx, ny) = (angle.cos(), angle.sin());
            for k in 0..=20 {
                let d = -0.6 + k as f32 * 0.06;
                // Coverage of the unit square about the origin where nx*x + ny*y + d >= 0.
                let mut hits = 0;
                for sy in 0..64 {
                    for sx in 0..64 {
                        let px = (sx as f32 + 0.5) / 64.0 - 0.5;
                        let py = (sy as f32 + 0.5) / 64.0 - 0.5;
                        if nx * px + ny * py + d >= 0.0 {
                            hits += 1;
                        }
                    }
                }
                let a = hits as f32 / 4096.0;
                if a > 0.0 && a < 1.0 {
                    let got = edge_offset(nx, ny, a);
                    assert!((got - d).abs() < 0.03, "angle {angle} d {d} a {a} got {got}");
                }
            }
        }
    }

    #[test]
    fn tile_puts_the_edge_at_half_and_falls_off_outside() {
        // A 10x10 filled square.
        let mask = vec![255u8; 100];
        let (tw, th, tile) = glyph_tile(&mask, 10, 10, 6, 4.0, 2.0);
        assert_eq!((tw, th), (22, 22));
        let at = |x: usize, y: usize, channel: usize| tile[(y * tw + x) * 4 + channel];
        // Coverage copied with the margin.
        assert_eq!(at(0, 0, 0), 0);
        assert_eq!(at(11, 11, 0), 255);
        // Deep inside is above half, beyond the reach outside is zero, and it falls off
        // monotonically.
        assert!(at(11, 11, 1) > 160);
        assert_eq!(at(0, 11, 1), 0);
        let row: Vec<u8> = (0..11).map(|x| at(x, 11, 1)).collect();
        assert!(row.windows(2).all(|p| p[0] <= p[1]), "{row:?}");
        // The edge sits near 0.5.
        let edge = at(6, 11, 1) as f32 / 255.0;
        assert!((edge - 0.5).abs() < 0.12, "{edge}");
        // The glow spreads outside the square.
        assert!(at(4, 11, 2) > 0);
    }

    #[test]
    fn box_blur_matches_a_gaussian_closely() {
        let (w, h) = (41, 41);
        let mut source = vec![0u8; w * h];
        source[20 * w + 20] = 255;
        for y in 18..23 {
            for x in 18..23 {
                source[y * w + x] = 255;
            }
        }
        let blurred = gaussian_blur(&source, w, h, 3.0);
        // Symmetric, peaked in the middle, spread out, and nothing gained or lost inside.
        assert_eq!(blurred[20 * w + 10], blurred[20 * w + 30]);
        assert_eq!(blurred[10 * w + 20], blurred[30 * w + 20]);
        assert!(blurred[20 * w + 20] > blurred[20 * w + 26]);
        assert!(blurred[20 * w + 27] > 0);
        let before: u32 = source.iter().map(|&v| v as u32).sum();
        let after: u32 = blurred.iter().map(|&v| v as u32).sum();
        assert!(
            (before as i64 - after as i64).abs() < before as i64 / 20,
            "{before} {after}"
        );
    }
}
