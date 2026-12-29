//! An exact model of a damped spring, to know where a moving value is and how fast it goes when it's interrupted. The
//! compositor runs the same spring; asking it for the position would give an answer a frame old.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Angular frequency, in radians per second.
    pub omega: f32,
    /// 1 doesn't overshoot, less does.
    pub damping: f32,
}

/// neosoft's `--spring-soft`: about 4% too far, and settled in half a second.
pub const SOFT: Spring = Spring {
    omega: 18.0,
    damping: 0.72,
};

impl Spring {
    /// The distance left to the target and the velocity after `t` seconds, starting `x0` away from it at `v0`.
    pub fn at(self, x0: f32, v0: f32, t: f32) -> (f32, f32) {
        let (w, z) = (self.omega, self.damping.clamp(0.01, 0.999));
        let wd = w * (1.0 - z * z).sqrt();
        let (sin, cos) = (wd * t).sin_cos();
        let decay = (-z * w * t).exp();
        let b = (v0 + z * w * x0) / wd;
        let x = decay * (x0 * cos + b * sin);
        let v = decay * ((b * wd - z * w * x0) * cos - (x0 * wd + z * w * b) * sin);
        (x, v)
    }
}

/// One value on a spring.
#[derive(Clone, Copy, Debug)]
pub struct Track {
    spring: Spring,
    target: f32,
    x0: f32,
    v0: f32,
    started: f64,
}

impl Track {
    pub fn resting(spring: Spring, value: f32) -> Self {
        Self {
            spring,
            target: value,
            x0: 0.0,
            v0: 0.0,
            started: 0.0,
        }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Position and velocity at `now`, in seconds.
    pub fn at(&self, now: f64) -> (f32, f32) {
        if self.x0 == 0.0 && self.v0 == 0.0 {
            return (self.target, 0.0);
        }
        let (x, v) = self
            .spring
            .at(self.x0, self.v0, (now - self.started).max(0.0) as f32);
        (self.target + x, v)
    }

    /// Aims at a new target from wherever the value is, at the speed it has. Gives that place and speed, or `None` when
    /// it's going there already.
    pub fn aim(&mut self, target: f32, now: f64) -> Option<(f32, f32)> {
        if target == self.target {
            return None;
        }
        let (x, v) = self.at(now);
        *self = Self {
            spring: self.spring,
            target,
            x0: x - target,
            v0: v,
            started: now,
        };
        Some((x, v))
    }

    pub fn jump(&mut self, value: f32) {
        *self = Self::resting(self.spring, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_where_it_is_and_settles_on_the_target() {
        let mut track = Track::resting(SOFT, 10.0);
        assert_eq!(track.aim(110.0, 5.0), Some((10.0, 0.0)));
        assert!((track.at(5.0).0 - 10.0).abs() < 1e-3);
        assert!((track.at(6.0).0 - 110.0).abs() < 0.1);
    }

    #[test]
    fn overshoots_a_little() {
        let mut track = Track::resting(SOFT, 0.0);
        track.aim(1.0, 0.0);
        let peak = (0..1000)
            .map(|i| track.at(i as f64 / 1000.0).0)
            .fold(0.0, f32::max);
        assert!((1.02..1.06).contains(&peak), "{peak}");
    }

    #[test]
    fn an_interruption_keeps_place_and_speed() {
        let mut track = Track::resting(SOFT, 0.0);
        track.aim(100.0, 0.0);
        let before = track.at(0.08);
        track.aim(-50.0, 0.08);
        let after = track.at(0.08);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 0.1);
    }

    #[test]
    fn velocity_is_the_slope_of_the_position() {
        let (a, b) = (SOFT.at(3.0, -40.0, 0.1), SOFT.at(3.0, -40.0, 0.1001));
        assert!(((b.0 - a.0) / 0.0001 - a.1).abs() < 0.5);
    }

    #[test]
    fn aiming_at_the_same_target_does_nothing() {
        let mut track = Track::resting(SOFT, 1.0);
        assert_eq!(track.aim(1.0, 0.0), None);
    }
}
