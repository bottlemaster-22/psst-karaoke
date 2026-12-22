//! Curves things move along, all of them over 0..1.

/// `x` held to 0..1.
pub fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Slow, fast, slow.
pub fn smooth(x: f32) -> f32 {
    let x = sat(x);
    x * x * (3.0 - 2.0 * x)
}

/// Slower still at both ends.
pub fn smoother(x: f32) -> f32 {
    let x = sat(x);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

/// Off at once, long in settling.
pub fn out(x: f32) -> f32 {
    1.0 - (1.0 - sat(x)).powi(3)
}

/// Off like a shot.
pub fn out_fast(x: f32) -> f32 {
    let x = sat(x);
    if x >= 1.0 {
        1.0
    } else {
        1.0 - (2.0f32).powf(-10.0 * x)
    }
}

/// Gathering speed.
pub fn into(x: f32) -> f32 {
    let x = sat(x);
    x * x * x
}

/// Past the mark and back to it.
pub fn past(x: f32) -> f32 {
    let x = sat(x) - 1.0;
    let c = 1.9;
    1.0 + (c + 1.0) * x * x * x + c * x * x
}

/// Swings about the mark, less each time.
pub fn springy(x: f32) -> f32 {
    let x = x.max(0.0);
    1.0 - (-7.0 * x).exp() * (13.0 * x).cos()
}

/// Falls onto the mark and bounces.
pub fn bounce(x: f32) -> f32 {
    let x = sat(x);
    let (n, d) = (7.5625, 2.75);
    if x < 1.0 / d {
        n * x * x
    } else if x < 2.0 / d {
        let x = x - 1.5 / d;
        n * x * x + 0.75
    } else if x < 2.5 / d {
        let x = x - 2.25 / d;
        n * x * x + 0.9375
    } else {
        let x = x - 2.625 / d;
        n * x * x + 0.984_375
    }
}

/// A number 0..1 that belongs to `i` under `seed`.
pub fn rand(seed: u32, i: u32) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// The same, -1..1.
pub fn either(seed: u32, i: u32) -> f32 {
    rand(seed, i) * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_on_the_mark() {
        for (name, f) in [
            ("smooth", smooth as fn(f32) -> f32),
            ("smoother", smoother),
            ("out", out),
            ("out_fast", out_fast),
            ("into", into),
            ("past", past),
            ("bounce", bounce),
        ] {
            assert!(f(0.0).abs() < 0.01, "{name} starts at {}", f(0.0));
            assert!((f(1.0) - 1.0).abs() < 0.01, "{name} ends at {}", f(1.0));
            assert!((f(5.0) - 1.0).abs() < 0.01, "{name} stays there");
        }
        assert!((springy(2.0) - 1.0).abs() < 0.01);
    }
}
