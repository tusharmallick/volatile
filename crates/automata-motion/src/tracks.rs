//! Tweens, cancellable animation tracks, and semantic shell transitions.

use crate::easing::Easing;
use crate::lerp::{clamp01, lerp};
use crate::policy::{MotionMode, MotionPolicy};

/// Lifecycle state of an animation track or transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrackStatus {
    #[default]
    Idle,
    Pending,
    Running,
    Completed,
    Cancelled,
}

/// Repetition behavior for [`AnimationTrack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Once,
    Count(u32),
    PingPong(u32),
    Loop,
    PingPongLoop,
}

/// Stateless eased interpolation from `from` to `to`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub easing: Easing,
}

impl Tween {
    pub const fn new(from: f32, to: f32, easing: Easing) -> Self {
        Self { from, to, easing }
    }

    #[inline]
    pub fn sample(self, progress: f32) -> f32 {
        lerp(self.from, self.to, self.easing.sample(progress))
    }
}

/// Stateful, cancellable animation track supporting delays and repetition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationTrack {
    tween: Tween,
    delay_s: f32,
    duration_s: f32,
    elapsed_s: f32,
    repeat: RepeatMode,
    status: TrackStatus,
    current_value: f32,
}

impl AnimationTrack {
    pub fn new(from: f32, to: f32, duration_s: f32, easing: Easing) -> Self {
        Self {
            tween: Tween::new(from, to, easing),
            delay_s: 0.0,
            duration_s: duration_s.max(0.0),
            elapsed_s: 0.0,
            repeat: RepeatMode::Once,
            status: if duration_s <= 0.0 {
                TrackStatus::Completed
            } else {
                TrackStatus::Running
            },
            current_value: if duration_s <= 0.0 { to } else { from },
        }
    }

    pub fn with_delay(mut self, delay_s: f32) -> Self {
        self.delay_s = delay_s.max(0.0);
        if self.delay_s > 0.0 && self.status != TrackStatus::Completed {
            self.status = TrackStatus::Pending;
        }
        self
    }

    pub fn with_repeat(mut self, repeat: RepeatMode) -> Self {
        self.repeat = repeat;
        self
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.current_value
    }

    #[inline]
    pub fn status(&self) -> TrackStatus {
        self.status
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        matches!(self.status, TrackStatus::Pending | TrackStatus::Running)
    }

    /// Cancels this track in place; subsequent `advance` calls return the frozen value.
    pub fn cancel(&mut self) {
        if self.is_active() {
            self.status = TrackStatus::Cancelled;
        }
    }

    /// Immediately finishes at the final endpoint.
    pub fn complete(&mut self) {
        self.current_value = match self.repeat {
            RepeatMode::PingPong(n) if n % 2 == 0 => self.tween.from,
            _ => self.tween.to,
        };
        self.status = TrackStatus::Completed;
    }

    /// Restarts the track from `from` with its current timing settings.
    pub fn restart(&mut self) {
        self.elapsed_s = 0.0;
        self.current_value = self.tween.from;
        self.status = if self.duration_s <= 0.0 {
            self.current_value = self.tween.to;
            TrackStatus::Completed
        } else if self.delay_s > 0.0 {
            TrackStatus::Pending
        } else {
            TrackStatus::Running
        };
    }

    /// Advances the track by `dt_s` seconds and returns the sampled value.
    pub fn advance(&mut self, dt_s: f32) -> f32 {
        if !self.is_active() {
            return self.current_value;
        }
        self.elapsed_s += dt_s.max(0.0);
        if self.elapsed_s < self.delay_s {
            self.status = TrackStatus::Pending;
            self.current_value = self.tween.from;
            return self.current_value;
        }
        if self.duration_s <= f32::EPSILON {
            self.complete();
            return self.current_value;
        }

        let active_t = self.elapsed_s - self.delay_s;
        let cycle = active_t / self.duration_s;

        match self.repeat {
            RepeatMode::Once => {
                if cycle >= 1.0 {
                    self.current_value = self.tween.to;
                    self.status = TrackStatus::Completed;
                } else {
                    self.status = TrackStatus::Running;
                    self.current_value = self.tween.sample(cycle);
                }
            }
            RepeatMode::Count(n) => {
                let total = n.max(1) as f32;
                if cycle >= total {
                    self.current_value = self.tween.to;
                    self.status = TrackStatus::Completed;
                } else {
                    self.status = TrackStatus::Running;
                    self.current_value = self.tween.sample(cycle.fract());
                }
            }
            RepeatMode::PingPong(n) => {
                let total = n.max(1) as f32;
                if cycle >= total {
                    self.current_value = if n.max(1) % 2 == 0 {
                        self.tween.from
                    } else {
                        self.tween.to
                    };
                    self.status = TrackStatus::Completed;
                } else {
                    self.status = TrackStatus::Running;
                    let idx = cycle.floor() as u32;
                    let local = cycle.fract();
                    let u = if idx % 2 == 0 { local } else { 1.0 - local };
                    self.current_value = self.tween.sample(u);
                }
            }
            RepeatMode::Loop => {
                self.status = TrackStatus::Running;
                self.current_value = self.tween.sample(cycle.fract());
            }
            RepeatMode::PingPongLoop => {
                self.status = TrackStatus::Running;
                let idx = cycle.floor() as u32;
                let local = cycle.fract();
                let u = if idx % 2 == 0 { local } else { 1.0 - local };
                self.current_value = self.tween.sample(u);
            }
        }
        self.current_value
    }
}

/// Semantic UI transition presets used across taskbar controls and panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    Hover,
    Press,
    Emerge,
    Sink,
    Reveal,
    Conceal,
}

impl TransitionKind {
    /// Returns `(duration_s, enter_easing, exit_easing)`.
    pub const fn spec(self) -> (f32, Easing, Easing) {
        match self {
            Self::Hover => (0.14, Easing::FluentDecelerate, Easing::FluentStandard),
            Self::Press => (0.09, Easing::EaseOutCubic, Easing::EaseOutBack),
            Self::Emerge => (0.24, Easing::EaseOutBack, Easing::FluentAccelerate),
            Self::Sink => (0.18, Easing::FluentAccelerate, Easing::FluentDecelerate),
            Self::Reveal => (0.22, Easing::FluentDecelerate, Easing::FluentAccelerate),
            Self::Conceal => (0.16, Easing::FluentAccelerate, Easing::FluentDecelerate),
        }
    }
}

/// Interruptible `[0.0, 1.0]` transition suitable for hover, press, emerge, sink,
/// reveal, and conceal states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    kind: TransitionKind,
    policy: MotionPolicy,
    value: f32,
    target: f32,
    track: Option<AnimationTrack>,
    status: TrackStatus,
}

impl Transition {
    pub fn new(kind: TransitionKind, policy: MotionPolicy) -> Self {
        Self {
            kind,
            policy,
            value: 0.0,
            target: 0.0,
            track: None,
            status: TrackStatus::Idle,
        }
    }

    pub fn set_policy(&mut self, policy: MotionPolicy) {
        self.policy = policy;
        if policy.mode == MotionMode::Instant && self.track.is_some() {
            self.value = self.target;
            self.track = None;
            self.status = TrackStatus::Completed;
        }
    }

    #[inline]
    pub fn kind(&self) -> TransitionKind {
        self.kind
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.value
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn status(&self) -> TrackStatus {
        self.status
    }

    /// Retargets smoothly toward `active` (`true` -> `1.0`, `false` -> `0.0`).
    pub fn trigger(&mut self, active: bool) {
        self.set_target(if active { 1.0 } else { 0.0 });
    }

    /// Retargets smoothly toward any normalized target in `[0.0, 1.0]`.
    pub fn set_target(&mut self, raw_target: f32) {
        let next = clamp01(raw_target);
        if (next - self.target).abs() <= f32::EPSILON && self.track.is_some() {
            return;
        }
        self.target = next;
        let distance = (next - self.value).abs();
        if distance <= f32::EPSILON {
            self.value = next;
            self.track = None;
            self.status = TrackStatus::Completed;
            return;
        }
        let (nominal, enter, exit) = self.kind.spec();
        let duration = self.policy.resolve_duration(nominal) * distance;
        if duration <= f32::EPSILON || self.policy.mode == MotionMode::Instant {
            self.value = next;
            self.track = None;
            self.status = TrackStatus::Completed;
            return;
        }
        let easing = if self.policy.mode == MotionMode::Reduced {
            Easing::FluentStandard
        } else if next > self.value {
            enter
        } else {
            exit
        };
        self.track = Some(AnimationTrack::new(self.value, next, duration, easing));
        self.status = TrackStatus::Running;
    }

    pub fn cancel(&mut self) {
        if let Some(track) = self.track.as_mut() {
            track.cancel();
        }
        self.track = None;
        self.status = TrackStatus::Cancelled;
    }

    pub fn advance(&mut self, dt_s: f32) -> f32 {
        if let Some(track) = self.track.as_mut() {
            self.value = track.advance(dt_s);
            self.status = track.status();
            if !track.is_active() {
                self.track = None;
            }
        }
        self.value
    }
}
