//! Periodic wave animations, edge glow pulses, and staggered wave timing.

use core::f32::consts::TAU;

use crate::lerp::clamp01;
use crate::policy::MotionMode;

/// Waveform shape for periodic motion effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WaveKind {
    #[default]
    Sine,
    Triangle,
    Pulse,
    Breathing,
}

/// Bounded periodic wave outputting values in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    pub kind: WaveKind,
    /// Oscillations per second.
    pub frequency_hz: f32,
    /// Phase offset in normalized cycles `[0.0, 1.0)`.
    pub phase: f32,
}

impl Wave {
    pub const fn new(kind: WaveKind, frequency_hz: f32, phase: f32) -> Self {
        Self {
            kind,
            frequency_hz,
            phase,
        }
    }

    /// Evaluates the waveform at time `t` seconds. Returns `0.0` in non-full motion modes.
    pub fn sample(self, time_s: f32, mode: MotionMode) -> f32 {
        if mode != MotionMode::Full {
            return 0.0;
        }
        let u = (time_s * self.frequency_hz.max(0.0) + self.phase).rem_euclid(1.0);
        match self.kind {
            WaveKind::Sine => 0.5 + 0.5 * (u * TAU).sin(),
            WaveKind::Triangle => {
                if u < 0.5 {
                    u * 2.0
                } else {
                    2.0 - u * 2.0
                }
            }
            WaveKind::Pulse => {
                // Smooth narrow bell pulse centered at u = 0.5.
                let s = (u * core::f32::consts::PI).sin();
                s * s * s * s
            }
            WaveKind::Breathing => {
                // Smooth asymmetric exhale/inhale curve.
                let s = 0.5 - 0.5 * (u * TAU).cos();
                s * s * (3.0 - 2.0 * s)
            }
        }
    }
}

/// Auto-hide edge glow pulse oscillator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeGlowWave {
    pub period_s: f32,
    pub min_intensity: f32,
    pub max_intensity: f32,
}

impl EdgeGlowWave {
    pub const fn new(period_s: f32, min_intensity: f32, max_intensity: f32) -> Self {
        Self {
            period_s,
            min_intensity,
            max_intensity,
        }
    }

    pub fn sample(self, elapsed_s: f32, mode: MotionMode) -> f32 {
        let min_i = clamp01(self.min_intensity);
        let max_i = clamp01(self.max_intensity).max(min_i);
        if mode != MotionMode::Full || self.period_s <= f32::EPSILON {
            return min_i;
        }
        let wave = Wave::new(WaveKind::Breathing, 1.0 / self.period_s, 0.0);
        min_i + (max_i - min_i) * wave.sample(elapsed_s, mode)
    }
}

/// Computes staggered entrance progress for sequential items (icons, cards, tray buttons).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaggerWave {
    /// Delay added per item index in seconds.
    pub step_delay_s: f32,
    /// Duration of each item's individual entrance in seconds.
    pub item_duration_s: f32,
}

impl StaggerWave {
    pub const fn new(step_delay_s: f32, item_duration_s: f32) -> Self {
        Self {
            step_delay_s,
            item_duration_s,
        }
    }

    pub fn progress(self, index: usize, elapsed_s: f32, mode: MotionMode) -> f32 {
        if mode == MotionMode::Instant {
            return 1.0;
        }
        let duration = self.item_duration_s.max(0.001);
        let delay = if mode == MotionMode::Reduced {
            0.0
        } else {
            index as f32 * self.step_delay_s.max(0.0)
        };
        clamp01((elapsed_s - delay) / duration)
    }
}
