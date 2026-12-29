//! Interpolation and smoothing utilities.

/// Clamps a value to `[0.0, 1.0]`, treating `NaN` as `0.0`.
#[inline]
pub fn clamp01(t: f32) -> f32 {
    if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) }
}

/// Linear interpolation between `a` and `b` using unclamped `t`.
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Linear interpolation between `a` and `b` using `t` clamped to `[0.0, 1.0]`.
#[inline]
pub fn lerp_clamped(a: f32, b: f32, t: f32) -> f32 {
    lerp(a, b, clamp01(t))
}

/// Inverse linear interpolation: returns where `value` falls between `a` and `b`.
#[inline]
pub fn inverse_lerp(a: f32, b: f32, value: f32) -> f32 {
    let span = b - a;
    if span.abs() <= f32::EPSILON {
        0.0
    } else {
        (value - a) / span
    }
}

/// Remaps `value` from `[in_min, in_max]` into `[out_min, out_max]` (clamped).
#[inline]
pub fn remap(value: f32, in_min: f32, in_max: f32, out_min: f32, out_max: f32) -> f32 {
    lerp(
        out_min,
        out_max,
        clamp01(inverse_lerp(in_min, in_max, value)),
    )
}

/// Hermite smoothstep interpolation over `[0.0, 1.0]`.
#[inline]
pub fn smoothstep(t: f32) -> f32 {
    let x = clamp01(t);
    x * x * (3.0 - 2.0 * x)
}

/// Ken Perlin's quintic smootherstep interpolation over `[0.0, 1.0]`.
#[inline]
pub fn smootherstep(t: f32) -> f32 {
    let x = clamp01(t);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

/// Frame-rate-independent exponential smoothing toward `target`.
///
/// Higher `lambda` converges faster (`lambda` around `8.0..24.0` feels responsive).
#[inline]
pub fn damp(current: f32, target: f32, lambda: f32, dt: f32) -> f32 {
    if dt <= 0.0 || lambda <= 0.0 {
        return current;
    }
    let alpha = 1.0 - (-lambda * dt).exp();
    lerp(current, target, alpha)
}

/// Shortest-path interpolation between two angles in radians.
#[inline]
pub fn lerp_angle(a_rad: f32, b_rad: f32, t: f32) -> f32 {
    let two_pi = core::f32::consts::TAU;
    let diff = (b_rad - a_rad + core::f32::consts::PI).rem_euclid(two_pi) - core::f32::consts::PI;
    a_rad + diff * clamp01(t)
}
