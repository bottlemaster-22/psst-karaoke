//! Glyph tiles for the atlas: the plain coverage for crisp text, a signed distance field the
//! shader turns into any amount of blur, and a soft halo for the glow. All made once per glyph,
//! so per-frame effects cost nothing on the CPU.

const FAR: f64 = 1e10;

/// Builds an RGBA tile with `pad` pixels of margin around a `width`×`height` coverage mask:
/// R = coverage, G = signed distance (0.5 at the edge, ±`spread` px reach 1.0 and 0.0),
/// B = blurred coverage for glow, A = 255.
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

    let mut to_inside: Vec<f64> = coverage
        .iter()
        .map(|&c| if c >= 128 { 0.0 } else { FAR })
        .collect();
    let mut to_outside: Vec<f64> = coverage
        .iter()
        .map(|&c| if c >= 128 { FAR } else { 0.0 })
        .collect();
    squared_distances(&mut to_inside, tw, th);
    squared_distances(&mut to_outside, tw, th);

    let glow = gaussian_blur(&coverage, tw, th, glow_sigma);

    let mut tile = vec![0u8; tw * th * 4];
    for i in 0..tw * th {
        let c = coverage[i];
        let signed = if c > 0 && c < 255 {
            // Anti-aliased edge pixels know the edge to a fraction of a pixel.
            c as f32 / 255.0 - 0.5
        } else if c >= 128 {
            to_outside[i].sqrt() as f32 - 0.5
        } else {
            -(to_inside[i].sqrt() as f32 - 0.5)
        };
        let distance = (0.5 + signed / (2.0 * spread)).clamp(0.0, 1.0);
        tile[i * 4] = c;
        tile[i * 4 + 1] = (distance * 255.0).round() as u8;
        tile[i * 4 + 2] = glow[i];
        tile[i * 4 + 3] = 255;
    }
    (tw, th, tile)
}

/// Exact squared Euclidean distance transform (Felzenszwalb and Huttenlocher), in place: zeros
/// are the sources, `FAR` everything else.
fn squared_distances(grid: &mut [f64], width: usize, height: usize) {
    let n = width.max(height);
    let mut f = vec![0.0; n];
    let mut d = vec![0.0; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0; n + 1];
    for x in 0..width {
        for y in 0..height {
            f[y] = grid[y * width + x];
        }
        transform_1d(&f[..height], &mut d[..height], &mut v, &mut z);
        for y in 0..height {
            grid[y * width + x] = d[y];
        }
    }
    for y in 0..height {
        let row = &mut grid[y * width..(y + 1) * width];
        f[..width].copy_from_slice(row);
        transform_1d(&f[..width], &mut d[..width], &mut v, &mut z);
        row.copy_from_slice(&d[..width]);
    }
}

fn transform_1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        let qf = q as f64;
        let intersection = |p: usize| {
            let pf = p as f64;
            ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf)
        };
        let mut s = intersection(v[k]);
        while s <= z[k] {
            k -= 1;
            s = intersection(v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        let qf = q as f64;
        while z[k + 1] < qf {
            k += 1;
        }
        let p = v[k] as f64;
        *out = (qf - p) * (qf - p) + f[v[k]];
    }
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

    #[test]
    fn distances_match_brute_force() {
        let (w, h) = (13, 9);
        let sources = [(2usize, 3usize), (10, 7), (6, 0)];
        let mut grid = vec![FAR; w * h];
        for &(x, y) in &sources {
            grid[y * w + x] = 0.0;
        }
        squared_distances(&mut grid, w, h);
        for y in 0..h {
            for x in 0..w {
                let brute = sources
                    .iter()
                    .map(|&(sx, sy)| {
                        let dx = x as f64 - sx as f64;
                        let dy = y as f64 - sy as f64;
                        dx * dx + dy * dy
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!((grid[y * w + x] - brute).abs() < 1e-6, "{x},{y}");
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
