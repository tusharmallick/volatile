//! Standard easing curves and cubic Bezier solver.

use core::f32::consts::{PI, TAU};

use crate::lerp::clamp01;

/// Cubic Bezier curve defined by control points `(x1, y1)` and `(x2, y2)` with
/// implicit endpoints `(0, 0)` and `(1, 1)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    /// Windows 11 / Fluent standard curve (`0.2, 0.0, 0.0, 1.0`).
    pub const FLUENT_STANDARD: Self = Self::new(0.2, 0.0, 0.0, 1.0);
    /// Windows 11 / Fluent accelerate exit curve (`0.7, 0.0, 1.0, 0.5`).
    pub const FLUENT_ACCELERATE: Self = Self::new(0.7, 0.0, 1.0, 0.5);
    /// Windows 11 / Fluent decelerate entrance curve (`0.1, 0.9, 0.2, 1.0`).
    pub const FLUENT_DECELERATE: Self = Self::new(0.1, 0.9, 0.2, 1.0);

    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    #[inline]
    fn sample_coord(a: f32, b: f32, u: f32) -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * a + 3.0 * inv * u * u * b + u * u * u
    }

    #[inline]
    fn sample_deriv(a: f32, b: f32, u: f32) -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * a + 6.0 * inv * u * (b - a) + 3.0 * u * u * (1.0 - b)
    }

    /// Evaluates the Bezier curve at normalized time `t` in `[0.0, 1.0]`.
    pub fn sample(self, t: f32) -> f32 {
        let x = clamp01(t);
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let x1 = clamp01(self.x1);
        let x2 = clamp01(self.x2);

        // Newton-Raphson solver with bisection fallback.
        let mut u = x;
        for _ in 0..6 {
            let err = Self::sample_coord(x1, x2, u) - x;
            if err.abs() < 1e-5 {
                return Self::sample_coord(self.y1, self.y2, u);
            }
            let d = Self::sample_deriv(x1, x2, u);
            if d.abs() < 1e-6 {
                break;
            }
            let next = u - err / d;
            if !(0.0..=1.0).contains(&next) {
                break;
            }
            u = next;
        }

        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        u = x;
        for _ in 0..14 {
            let val = Self::sample_coord(x1, x2, u);
            if (val - x).abs() < 1e-5 {
                break;
            }
            if val < x {
                lo = u;
            } else {
                hi = u;
            }
            u = 0.5 * (lo + hi);
        }
        Self::sample_coord(self.y1, self.y2, u)
    }
}

/// Named easing functions used across VOLATILE animations.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Easing {
    Linear,
    EaseInQuad,
    EaseOutQuad,
    EaseInOutQuad,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    EaseInQuart,
    EaseOutQuart,
    EaseInOutQuart,
    EaseInQuint,
    EaseOutQuint,
    EaseInOutQuint,
    EaseInSine,
    EaseOutSine,
    EaseInOutSine,
    EaseInExpo,
    EaseOutExpo,
    EaseInOutExpo,
    EaseInCirc,
    EaseOutCirc,
    EaseInOutCirc,
    EaseInBack,
    EaseOutBack,
    EaseInOutBack,
    EaseInElastic,
    EaseOutElastic,
    EaseInOutElastic,
    EaseInBounce,
    EaseOutBounce,
    EaseInOutBounce,
    #[default]
    FluentStandard,
    FluentAccelerate,
    FluentDecelerate,
    Bezier(CubicBezier),
}

impl Easing {
    /// Evaluates the easing function at normalized time `t` clamped to `[0.0, 1.0]`.
    pub fn sample(self, t: f32) -> f32 {
        let t = clamp01(t);
        if t == 0.0 {
            return 0.0;
        }
        if t == 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::EaseInQuad => t * t,
            Self::EaseOutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::EaseInCubic => t * t * t,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::EaseInQuart => t * t * t * t,
            Self::EaseOutQuart => 1.0 - (1.0 - t).powi(4),
            Self::EaseInOutQuart => {
                if t < 0.5 {
                    8.0 * t.powi(4)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(4) * 0.5
                }
            }
            Self::EaseInQuint => t.powi(5),
            Self::EaseOutQuint => 1.0 - (1.0 - t).powi(5),
            Self::EaseInOutQuint => {
                if t < 0.5 {
                    16.0 * t.powi(5)
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(5) * 0.5
                }
            }
            Self::EaseInSine => 1.0 - (t * PI * 0.5).cos(),
            Self::EaseOutSine => (t * PI * 0.5).sin(),
            Self::EaseInOutSine => -((PI * t).cos() - 1.0) * 0.5,
            Self::EaseInExpo => 2.0_f32.powf(10.0 * t - 10.0),
            Self::EaseOutExpo => 1.0 - 2.0_f32.powf(-10.0 * t),
            Self::EaseInOutExpo => {
                if t < 0.5 {
                    2.0_f32.powf(20.0 * t - 10.0) * 0.5
                } else {
                    (2.0 - 2.0_f32.powf(-20.0 * t + 10.0)) * 0.5
                }
            }
            Self::EaseInCirc => 1.0 - (1.0 - t * t).max(0.0).sqrt(),
            Self::EaseOutCirc => (1.0 - (t - 1.0).powi(2)).max(0.0).sqrt(),
            Self::EaseInOutCirc => {
                if t < 0.5 {
                    (1.0 - (1.0 - (2.0 * t).powi(2)).max(0.0).sqrt()) * 0.5
                } else {
                    ((1.0 - (-2.0 * t + 2.0).powi(2)).max(0.0).sqrt() + 1.0) * 0.5
                }
            }
            Self::EaseInBack => {
                const C1: f32 = 1.701_58;
                const C3: f32 = C1 + 1.0;
                C3 * t * t * t - C1 * t * t
            }
            Self::EaseOutBack => {
                const C1: f32 = 1.701_58;
                const C3: f32 = C1 + 1.0;
                1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
            }
            Self::EaseInOutBack => {
                const C1: f32 = 1.701_58;
                const C2: f32 = C1 * 1.525;
                if t < 0.5 {
                    ((2.0 * t).powi(2) * ((C2 + 1.0) * 2.0 * t - C2)) * 0.5
                } else {
                    ((2.0 * t - 2.0).powi(2) * ((C2 + 1.0) * (t * 2.0 - 2.0) + C2) + 2.0) * 0.5
                }
            }
            Self::EaseInElastic => {
                const C4: f32 = TAU / 3.0;
                -2.0_f32.powf(10.0 * t - 10.0) * ((t * 10.0 - 10.75) * C4).sin()
            }
            Self::EaseOutElastic => {
                const C4: f32 = TAU / 3.0;
                2.0_f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * C4).sin() + 1.0
            }
            Self::EaseInOutElastic => {
                const C5: f32 = TAU / 4.5;
                if t < 0.5 {
                    -(2.0_f32.powf(20.0 * t - 10.0) * ((20.0 * t - 11.125) * C5).sin()) * 0.5
                } else {
                    (2.0_f32.powf(-20.0 * t + 10.0) * ((20.0 * t - 11.125) * C5).sin()) * 0.5 + 1.0
                }
            }
            Self::EaseInBounce => 1.0 - ease_out_bounce(1.0 - t),
            Self::EaseOutBounce => ease_out_bounce(t),
            Self::EaseInOutBounce => {
                if t < 0.5 {
                    (1.0 - ease_out_bounce(1.0 - 2.0 * t)) * 0.5
                } else {
                    (1.0 + ease_out_bounce(2.0 * t - 1.0)) * 0.5
                }
            }
            Self::FluentStandard => CubicBezier::FLUENT_STANDARD.sample(t),
            Self::FluentAccelerate => CubicBezier::FLUENT_ACCELERATE.sample(t),
            Self::FluentDecelerate => CubicBezier::FLUENT_DECELERATE.sample(t),
            Self::Bezier(b) => b.sample(t),
        }
    }
}

fn ease_out_bounce(mut t: f32) -> f32 {
    const N1: f32 = 7.5625;
    const D1: f32 = 2.75;
    if t < 1.0 / D1 {
        N1 * t * t
    } else if t < 2.0 / D1 {
        t -= 1.5 / D1;
        N1 * t * t + 0.75
    } else if t < 2.5 / D1 {
        t -= 2.25 / D1;
        N1 * t * t + 0.9375
    } else {
        t -= 2.625 / D1;
        N1 * t * t + 0.984_375
    }
}
