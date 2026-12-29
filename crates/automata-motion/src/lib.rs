//! Windows-independent motion math, spring physics, easing, wave generators,
//! transitions, and reduced-motion / instant-mode policy for VOLATILE.

#![forbid(unsafe_code)]

pub mod easing;
pub mod lerp;
pub mod policy;
pub mod spring;
pub mod tracks;
pub mod wave;

pub use easing::{CubicBezier, Easing};
pub use lerp::{clamp01, damp, inverse_lerp, lerp, lerp_angle, remap, smootherstep, smoothstep};
pub use policy::{MotionClock, MotionMode, MotionPolicy};
pub use spring::{Spring, Spring2D, SpringConfig};
pub use tracks::{AnimationTrack, RepeatMode, TrackStatus, Transition, TransitionKind, Tween};
pub use wave::{EdgeGlowWave, StaggerWave, Wave, WaveKind};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_critically_damped() {
        let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
        s.set_target(100.0);
        for _ in 0..240 {
            s.step(1.0 / 120.0, MotionMode::Full);
        }
        assert!(s.is_settled());
        assert!((s.value() - 100.0).abs() < 0.01);
        assert!(s.velocity().abs() < 0.05);
    }

    #[test]
    fn spring_instant_mode_snaps_immediately() {
        let mut s = Spring::new(10.0, SpringConfig::BOUNCY);
        s.set_target(250.0);
        s.step(0.001, MotionMode::Instant);
        assert_eq!(s.value(), 250.0);
        assert_eq!(s.velocity(), 0.0);
        assert!(s.is_settled());
    }

    #[test]
    fn spring_reduced_motion_avoids_overshoot() {
        let mut s = Spring::new(0.0, SpringConfig::BOUNCY);
        s.set_target(100.0);
        let mut max_val = 0.0f32;
        for _ in 0..240 {
            s.step(1.0 / 120.0, MotionMode::Reduced);
            max_val = max_val.max(s.value());
        }
        assert!(
            max_val <= 100.05,
            "reduced motion should not overshoot, got {max_val}"
        );
        assert!(s.is_settled());
    }

    #[test]
    fn easing_endpoints_exact() {
        let easings = [
            Easing::Linear,
            Easing::EaseInQuad,
            Easing::EaseOutQuad,
            Easing::EaseInOutQuad,
            Easing::EaseInCubic,
            Easing::EaseOutCubic,
            Easing::EaseInOutCubic,
            Easing::EaseInQuart,
            Easing::EaseOutQuart,
            Easing::EaseInOutQuart,
            Easing::EaseInQuint,
            Easing::EaseOutQuint,
            Easing::EaseInOutQuint,
            Easing::EaseInSine,
            Easing::EaseOutSine,
            Easing::EaseInOutSine,
            Easing::EaseInExpo,
            Easing::EaseOutExpo,
            Easing::EaseInOutExpo,
            Easing::EaseInCirc,
            Easing::EaseOutCirc,
            Easing::EaseInOutCirc,
            Easing::EaseInBack,
            Easing::EaseOutBack,
            Easing::EaseInOutBack,
            Easing::EaseInElastic,
            Easing::EaseOutElastic,
            Easing::EaseInOutElastic,
            Easing::EaseInBounce,
            Easing::EaseOutBounce,
            Easing::EaseInOutBounce,
            Easing::FluentStandard,
            Easing::FluentAccelerate,
            Easing::FluentDecelerate,
        ];
        for e in easings {
            assert!((e.sample(0.0)).abs() < 1e-4, "{e:?} at 0.0");
            assert!((e.sample(1.0) - 1.0).abs() < 1e-4, "{e:?} at 1.0");
        }
    }

    #[test]
    fn cubic_bezier_matches_linear_and_monotonic() {
        let lin = CubicBezier::new(0.25, 0.25, 0.75, 0.75);
        for i in 0..=20 {
            let t = i as f32 / 20.0;
            assert!((lin.sample(t) - t).abs() < 1e-3);
        }
        let fluent = CubicBezier::FLUENT_STANDARD;
        let mut prev = 0.0;
        for i in 1..=40 {
            let t = i as f32 / 40.0;
            let v = fluent.sample(t);
            assert!(v >= prev - 1e-4, "fluent standard should be monotonic");
            prev = v;
        }
    }

    #[test]
    fn transition_hover_press_emerge_sink_reveal_conceal() {
        let mut hover = Transition::new(TransitionKind::Hover, MotionPolicy::full());
        hover.trigger(true);
        let mut t = 0.0;
        while hover.status() == TrackStatus::Running {
            t = hover.advance(1.0 / 60.0);
        }
        assert!((t - 1.0).abs() < 1e-4);
        assert_eq!(hover.status(), TrackStatus::Completed);

        let mut conceal = Transition::new(TransitionKind::Conceal, MotionPolicy::instant());
        conceal.trigger(false);
        assert_eq!(conceal.value(), 0.0);
        assert_eq!(conceal.status(), TrackStatus::Completed);

        let mut emerge = Transition::new(TransitionKind::Emerge, MotionPolicy::full());
        emerge.trigger(true);
        let mid = emerge.advance(0.08);
        assert!(mid > 0.0 && mid < 1.0);
        emerge.cancel();
        assert_eq!(emerge.status(), TrackStatus::Cancelled);
        assert_eq!(emerge.advance(1.0), mid);
    }

    #[test]
    fn track_delay_ping_pong_and_retarget() {
        let mut track = AnimationTrack::new(0.0, 1.0, 0.2, Easing::Linear)
            .with_delay(0.1)
            .with_repeat(RepeatMode::PingPong(2));
        assert_eq!(track.advance(0.05), 0.0);
        assert_eq!(track.status(), TrackStatus::Pending);
        let v1 = track.advance(0.15);
        assert!((v1 - 0.5).abs() < 1e-3);
        assert_eq!(track.status(), TrackStatus::Running);
        let v2 = track.advance(0.2);
        assert!((v2 - 0.5).abs() < 1e-3);
        let v3 = track.advance(0.1);
        assert!((v3 - 0.0).abs() < 1e-3);
        assert_eq!(track.status(), TrackStatus::Completed);
    }

    #[test]
    fn waves_stay_bounded_and_stagger() {
        let glow = EdgeGlowWave::new(1.5, 0.15, 1.0);
        for i in 0..=100 {
            let v = glow.sample(i as f32 * 0.05, MotionMode::Full);
            assert!((0.15..=1.0).contains(&v));
        }
        assert_eq!(glow.sample(0.4, MotionMode::Instant), 0.15);

        let stagger = StaggerWave::new(0.05, 0.4);
        assert!(
            stagger.progress(0, 0.1, MotionMode::Full) > stagger.progress(3, 0.1, MotionMode::Full)
        );
        assert_eq!(stagger.progress(3, 0.0, MotionMode::Instant), 1.0);
    }

    #[test]
    fn lerp_and_damp_helpers() {
        assert!((lerp(10.0, 20.0, 0.25) - 12.5).abs() < 1e-5);
        assert!((inverse_lerp(10.0, 20.0, 12.5) - 0.25).abs() < 1e-5);
        assert!((remap(5.0, 0.0, 10.0, 100.0, 200.0) - 150.0).abs() < 1e-5);
        assert!((damp(0.0, 100.0, 10.0, 1.0) - 100.0).abs() < 0.01);
        assert!(
            (lerp_angle(350.0_f32.to_radians(), 10.0_f32.to_radians(), 0.5).to_degrees() - 360.0)
                .abs()
                < 0.5
                || lerp_angle(350.0_f32.to_radians(), 10.0_f32.to_radians(), 0.5)
                    .to_degrees()
                    .abs()
                    < 0.5
        );
    }
}
