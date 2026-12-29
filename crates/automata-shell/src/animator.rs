//! `automata-motion` spring & transition driver for the live VOLATILE overlay.
//! Keeps the Win32 16ms animation timer strictly idle-off whenever all springs
//! and transitions have settled.

use automata_motion::{
    MotionPolicy, Spring, SpringConfig, TrackStatus, Transition, TransitionKind,
};

/// Frame animation outputs consumed by `canvas.rs` when painting bar/popups.
#[derive(Debug, Clone)]
pub(crate) struct AnimationSnapshot {
    pub(crate) hover_id: Option<String>,
    pub(crate) hover_amount: f32,
    pub(crate) press_id: Option<String>,
    pub(crate) press_amount: f32,
    pub(crate) panel_progress: f32,
}

/// Manages hover, press, and popup reveal/conceal animations respecting
/// `MotionPolicy` (`Full`, `Reduced`, `Instant`).
#[derive(Debug, Clone)]
pub(crate) struct ShellAnimator {
    policy: MotionPolicy,
    hover_id: Option<String>,
    hover_spring: Spring,
    press_id: Option<String>,
    press_spring: Spring,
    panel_transition: Transition,
}

impl ShellAnimator {
    pub(crate) fn new(policy: MotionPolicy) -> Self {
        Self {
            policy,
            hover_id: None,
            hover_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            press_id: None,
            press_spring: Spring::new(0.0, SpringConfig::STIFF),
            panel_transition: Transition::new(TransitionKind::Reveal, policy),
        }
    }

    pub(crate) fn set_policy(&mut self, policy: MotionPolicy) {
        self.policy = policy;
        self.panel_transition.set_policy(policy);
    }

    pub(crate) fn set_hover(&mut self, id: Option<String>) {
        if self.hover_id == id {
            return;
        }
        self.hover_id = id;
        if self.hover_id.is_some() {
            self.hover_spring.snap_to(0.15);
            self.hover_spring.set_target(1.0);
        } else {
            self.hover_spring.set_target(0.0);
        }
    }

    pub(crate) fn trigger_press(&mut self, id: String) {
        self.press_id = Some(id);
        self.press_spring.snap_to(1.0);
        self.press_spring.set_target(0.0);
    }

    pub(crate) fn set_panel_open(&mut self, open: bool) {
        self.panel_transition.trigger(open);
    }

    /// Advances active springs and transitions by `dt_s` seconds.
    /// Returns `true` if any value changed visually and requires a redraw.
    pub(crate) fn step(&mut self, dt_s: f32) -> bool {
        let prev_h = self.hover_spring.value();
        let prev_p = self.press_spring.value();
        let prev_panel = self.panel_transition.value();

        let h = self.hover_spring.step(dt_s, self.policy.mode);
        let p = self.press_spring.step(dt_s, self.policy.mode);
        let panel = self.panel_transition.advance(dt_s);

        if self.press_spring.is_settled() && p <= 0.01 {
            self.press_id = None;
        }

        (h - prev_h).abs() > 0.002
            || (p - prev_p).abs() > 0.002
            || (panel - prev_panel).abs() > 0.002
    }

    /// Returns `true` only while at least one spring/transition is still running.
    pub(crate) fn is_animating(&self) -> bool {
        !self.hover_spring.is_settled()
            || !self.press_spring.is_settled()
            || self.panel_transition.status() == TrackStatus::Running
    }

    pub(crate) fn snapshot(&self) -> AnimationSnapshot {
        AnimationSnapshot {
            hover_id: self.hover_id.clone(),
            hover_amount: self.hover_spring.value().clamp(0.0, 1.0),
            press_id: self.press_id.clone(),
            press_amount: self.press_spring.value().clamp(0.0, 1.0),
            panel_progress: self.panel_transition.value().clamp(0.0, 1.0),
        }
    }
}
