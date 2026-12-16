//! Damped springs, solved exactly for any time step so they never blow up on a slow frame.

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Angular frequency (rad/s).
    omega: f32,
    /// Damping ratio, at most 1.
    zeta: f32,
}

impl Spring {
    /// `frequency` in Hz; `damping` from 0 (wobbly) to 1 (no overshoot).
    pub fn new(value: f32, frequency: f32, damping: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            omega: std::f32::consts::TAU * frequency,
            zeta: damping.clamp(0.0, 1.0),
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let x0 = self.value - self.target;
        let v0 = self.velocity;
        if x0 == 0.0 && v0 == 0.0 {
            return;
        }
        let w = self.omega;
        let z = self.zeta;
        let (x, v) = if z >= 0.999 {
            // Critically damped.
            let e = (-w * dt).exp();
            let b = v0 + w * x0;
            ((x0 + b * dt) * e, (v0 - w * b * dt) * e)
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            let e = (-z * w * dt).exp();
            let (s, c) = (wd * dt).sin_cos();
            let x = e * (x0 * c + (v0 + z * w * x0) / wd * s);
            let v = e * (v0 * c - (w * w * x0 + z * w * v0) / wd * s);
            (x, v)
        };
        self.value = self.target + x;
        self.velocity = v;
    }

    /// Close enough to rest that drawing more frames would not show any change.
    pub fn settled(&self, epsilon: f32) -> bool {
        (self.value - self.target).abs() < epsilon && self.velocity.abs() < epsilon * 4.0
    }

    /// Snaps to the target once settled, so it stops costing anything.
    pub fn settle(&mut self, epsilon: f32) -> bool {
        if self.settled(epsilon) {
            self.value = self.target;
            self.velocity = 0.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_target_regardless_of_frame_rate() {
        for steps_per_second in [30.0, 60.0, 144.0, 7.0] {
            for damping in [0.6, 0.85, 1.0] {
                let mut spring = Spring::new(0.0, 2.0, damping);
                spring.target = 100.0;
                let dt = 1.0 / steps_per_second;
                let mut t = 0.0;
                while t < 3.0 {
                    spring.step(dt);
                    assert!(spring.value.is_finite());
                    t += dt;
                }
                assert!(
                    spring.settled(0.05),
                    "{steps_per_second} {damping} {spring:?}"
                );
            }
        }
    }

    #[test]
    fn same_result_for_one_big_step_or_many_small() {
        let mut a = Spring::new(0.0, 1.5, 0.7);
        let mut b = a;
        a.target = 1.0;
        b.target = 1.0;
        a.step(0.5);
        for _ in 0..50 {
            b.step(0.01);
        }
        assert!((a.value - b.value).abs() < 1e-3, "{} {}", a.value, b.value);
    }
}
