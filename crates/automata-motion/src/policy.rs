//! Motion policy, reduced-motion handling, instant mode, and delta clamping.

/// System/user animation preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionMode {
    /// Full spring physics, easing, and ambient wave effects.
    #[default]
    Full,
    /// Windows reduced-motion mode: short, non-bouncy fades without parallax/waves.
    Reduced,
    /// Animations disabled: jump directly to targets in zero frames.
    Instant,
}

/// Policy controlling how animations adapt to accessibility and power settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionPolicy {
    pub mode: MotionMode,
    /// Multiplier for durations (e.g. `1.0` normal, `0.65` calm/snappy).
    pub duration_scale: f32,
}

impl MotionPolicy {
    pub const fn full() -> Self {
        Self {
            mode: MotionMode::Full,
            duration_scale: 1.0,
        }
    }

    pub const fn reduced() -> Self {
        Self {
            mode: MotionMode::Reduced,
            duration_scale: 0.55,
        }
    }

    pub const fn instant() -> Self {
        Self {
            mode: MotionMode::Instant,
            duration_scale: 0.0,
        }
    }

    pub const fn from_flags(animations_enabled: bool, prefers_reduced_motion: bool) -> Self {
        if !animations_enabled {
            Self::instant()
        } else if prefers_reduced_motion {
            Self::reduced()
        } else {
            Self::full()
        }
    }

    /// Resolves a nominal duration (in seconds) against this policy.
    #[inline]
    pub fn resolve_duration(self, nominal_s: f32) -> f32 {
        match self.mode {
            MotionMode::Instant => 0.0,
            MotionMode::Reduced => (nominal_s * self.duration_scale.min(0.65)).min(0.16),
            MotionMode::Full => (nominal_s * self.duration_scale.max(0.1)).max(0.001),
        }
    }

    #[inline]
    pub fn allows_ambient(self) -> bool {
        self.mode == MotionMode::Full
    }
}

impl Default for MotionPolicy {
    fn default() -> Self {
        Self::full()
    }
}

/// Monotonic animation clock with frame-delta clamping so resume-from-sleep never spikes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionClock {
    elapsed_s: f64,
    last_dt_s: f32,
    max_dt_s: f32,
}

impl MotionClock {
    pub const fn new() -> Self {
        Self {
            elapsed_s: 0.0,
            last_dt_s: 0.0,
            max_dt_s: 0.05,
        }
    }

    pub const fn with_max_dt(mut self, max_dt_s: f32) -> Self {
        self.max_dt_s = max_dt_s;
        self
    }

    /// Advances the clock by raw `dt_s` seconds and returns the clamped delta.
    pub fn tick(&mut self, dt_s: f32) -> f32 {
        let clamped = if dt_s.is_finite() {
            dt_s.clamp(0.0, self.max_dt_s.max(0.001))
        } else {
            0.0
        };
        self.elapsed_s += clamped as f64;
        self.last_dt_s = clamped;
        clamped
    }

    #[inline]
    pub fn elapsed(&self) -> f64 {
        self.elapsed_s
    }

    #[inline]
    pub fn last_dt(&self) -> f32 {
        self.last_dt_s
    }
}

impl Default for MotionClock {
    fn default() -> Self {
        Self::new()
    }
}
