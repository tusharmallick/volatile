//! Damped harmonic oscillator spring physics for fluid shell motion.

use crate::policy::MotionMode;

/// Physical parameters for a 1D spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    /// Spring stiffness (`k`). Higher values snap faster.
    pub stiffness: f32,
    /// Viscous damping (`c`). Critical damping is `2 * sqrt(k * m)`.
    pub damping: f32,
    /// Mass (`m`). Must be positive.
    pub mass: f32,
    /// Displacement threshold under which the spring can settle.
    pub epsilon: f32,
    /// Velocity threshold under which the spring can settle.
    pub velocity_epsilon: f32,
}

impl SpringConfig {
    /// Crisp, responsive spring for hover and button press states (`zeta = 1.0`).
    pub const SNAPPY: Self = Self::new(360.0, 37.947_33, 1.0);
    /// Calm, natural spring for panel reveal and conceal (`zeta = 1.0`).
    pub const GENTLE: Self = Self::new(200.0, 28.284_271, 1.0);
    /// Playful slightly underdamped spring for dock emerge and stickers.
    pub const BOUNCY: Self = Self::new(280.0, 21.0, 1.0);
    /// Tight spring for micro-indicators and slider thumbs (`zeta = 1.0`).
    pub const STIFF: Self = Self::new(520.0, 45.607_018, 1.0);
    /// Soft overdamped spring suitable for reduced-motion fallback (no overshoot).
    pub const REDUCED: Self = Self::new(260.0, 38.053_864, 1.0);

    pub const fn new(stiffness: f32, damping: f32, mass: f32) -> Self {
        Self {
            stiffness,
            damping,
            mass,
            epsilon: 0.005,
            velocity_epsilon: 0.02,
        }
    }

    pub const fn with_tolerances(mut self, epsilon: f32, velocity_epsilon: f32) -> Self {
        self.epsilon = epsilon;
        self.velocity_epsilon = velocity_epsilon;
        self
    }

    /// Creates a critically damped spring (`zeta = 1.0`) for zero overshoot.
    pub fn critically_damped(stiffness: f32, mass: f32) -> Self {
        let safe_k = stiffness.max(1.0);
        let safe_m = mass.max(0.01);
        let damping = 2.0 * (safe_k * safe_m).sqrt();
        Self::new(safe_k, damping, safe_m)
    }

    /// Creates an overdamped spring (`zeta > 1.0`).
    pub fn overdamped(stiffness: f32, ratio: f32, mass: f32) -> Self {
        let safe_k = stiffness.max(1.0);
        let safe_m = mass.max(0.01);
        let damping = 2.0 * ratio.max(1.0) * (safe_k * safe_m).sqrt();
        Self::new(safe_k, damping, safe_m)
    }

    /// Damping ratio `zeta = c / (2 * sqrt(k * m))`.
    #[inline]
    pub fn damping_ratio(self) -> f32 {
        let denom = 2.0 * (self.stiffness.max(1e-6) * self.mass.max(1e-6)).sqrt();
        self.damping / denom
    }

    /// Returns a non-overshooting copy if the spring is underdamped.
    #[inline]
    pub fn without_overshoot(self) -> Self {
        if self.damping_ratio() < 1.0 {
            Self::overdamped(self.stiffness, 1.05, self.mass)
                .with_tolerances(self.epsilon, self.velocity_epsilon)
        } else {
            self
        }
    }
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self::SNAPPY
    }
}

/// 1D spring integrator using fixed substeps for stability at any refresh rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
    config: SpringConfig,
    settled: bool,
}

impl Spring {
    pub fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            config,
            settled: true,
        }
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.value
    }

    #[inline]
    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn config(&self) -> SpringConfig {
        self.config
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    pub fn set_config(&mut self, config: SpringConfig) {
        self.config = config;
        if (self.target - self.value).abs() > config.epsilon {
            self.settled = false;
        }
    }

    /// Retargets the spring without clearing velocity, enabling fluid interruption.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
        let dx = (target - self.value).abs();
        self.settled =
            dx <= self.config.epsilon && self.velocity.abs() <= self.config.velocity_epsilon;
    }

    /// Adds an instantaneous velocity impulse (for flicks or bounce feedback).
    pub fn impulse(&mut self, delta_velocity: f32) {
        self.velocity += delta_velocity;
        self.settled = false;
    }

    /// Immediately jumps to `value` with zero velocity.
    pub fn snap_to(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
        self.settled = true;
    }

    /// Immediately cancels active motion by locking target to current value.
    pub fn cancel(&mut self) {
        self.target = self.value;
        self.velocity = 0.0;
        self.settled = true;
    }

    /// Advances the spring by `dt` seconds according to `mode`.
    pub fn step(&mut self, dt: f32, mode: MotionMode) -> f32 {
        if self.settled {
            return self.value;
        }
        if mode == MotionMode::Instant {
            self.snap_to(self.target);
            return self.value;
        }
        let clamped_dt = dt.clamp(0.0, 0.1);
        if clamped_dt == 0.0 {
            return self.value;
        }
        let cfg = if mode == MotionMode::Reduced {
            self.config.without_overshoot()
        } else {
            self.config
        };
        let mass = cfg.mass.max(0.01);
        // Sub-step to <= 1/240s so stiff springs never explode on slow frames.
        let steps = ((clamped_dt / (1.0 / 240.0)).ceil() as u32).max(1);
        let h = clamped_dt / steps as f32;
        for _ in 0..steps {
            let displacement = self.value - self.target;
            let force = -cfg.stiffness * displacement - cfg.damping * self.velocity;
            let accel = force / mass;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if (self.target - self.value).abs() <= cfg.epsilon
            && self.velocity.abs() <= cfg.velocity_epsilon
        {
            self.snap_to(self.target);
        }
        self.value
    }
}

/// Paired X/Y spring for smooth icon positioning, previews, and popovers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring2D {
    pub x: Spring,
    pub y: Spring,
}

impl Spring2D {
    pub fn new(x: f32, y: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
    }

    pub fn snap_to(&mut self, x: f32, y: f32) {
        self.x.snap_to(x);
        self.y.snap_to(y);
    }

    pub fn step(&mut self, dt: f32, mode: MotionMode) -> (f32, f32) {
        (self.x.step(dt, mode), self.y.step(dt, mode))
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.y.is_settled()
    }
}
