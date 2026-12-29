//! `automata-motion` spring & transition driver for the live VOLATILE overlay.
//! Keeps the Win32 16ms animation timer strictly idle-off whenever all springs
//! and transitions have settled, and tracks bar vs. popup dirtiness separately
//! so hover/press motion avoids redundant full-panel repaints.

use std::time::Instant;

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

/// Which surface(s) visually changed during [`ShellAnimator::step`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StepDirty {
    pub(crate) bar: bool,
    pub(crate) popup: bool,
}

/// Manages hover, press, and popup reveal/conceal animations respecting
/// `MotionPolicy` (`Full`, `Reduced`, `Instant`).
#[derive(Debug, Clone)]
pub(crate) struct ShellAnimator {
    policy: MotionPolicy,
    hover_id: Option<String>,
    hover_is_popup: bool,
    hover_spring: Spring,
    press_id: Option<String>,
    press_is_popup: bool,
    press_spring: Spring,
    panel_transition: Transition,
    last_step: Option<Instant>,
}

impl ShellAnimator {
    pub(crate) fn new(policy: MotionPolicy) -> Self {
        Self {
            policy,
            hover_id: None,
            hover_is_popup: false,
            hover_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            press_id: None,
            press_is_popup: false,
            press_spring: Spring::new(0.0, SpringConfig::STIFF),
            panel_transition: Transition::new(TransitionKind::Reveal, policy),
            last_step: None,
        }
    }

    pub(crate) fn set_policy(&mut self, policy: MotionPolicy) {
        self.policy = policy;
        self.panel_transition.set_policy(policy);
    }

    /// Updates hovered target. Returns `true` ONLY if the hovered element ID
    /// actually changed (eliminating redundant redraws on every mouse pixel).
    pub(crate) fn set_hover(&mut self, id: Option<String>, is_popup: bool) -> bool {
        if self.hover_id == id && self.hover_is_popup == is_popup {
            return false;
        }
        self.hover_id = id;
        self.hover_is_popup = is_popup;
        if self.hover_id.is_some() {
            self.hover_spring.snap_to(0.25);
            self.hover_spring.set_target(1.0);
        } else {
            self.hover_spring.set_target(0.0);
        }
        self.last_step = Some(Instant::now());
        true
    }

    pub(crate) fn trigger_press(&mut self, id: String, is_popup: bool) {
        self.press_id = Some(id);
        self.press_is_popup = is_popup;
        self.press_spring.snap_to(1.0);
        self.press_spring.set_target(0.0);
        self.last_step = Some(Instant::now());
    }

    pub(crate) fn set_panel_open(&mut self, open: bool) {
        self.panel_transition.trigger(open);
        if open {
            // Prime panel visibility immediately so opening never flashes a near-invisible ghost.
            self.panel_transition.advance(0.08);
        }
        self.last_step = Some(Instant::now());
    }

    /// Advances active springs and transitions using elapsed wall-clock delta
    /// when `explicit_dt_s` is `None`, or a deterministic step in tests.
    pub(crate) fn step(&mut self, explicit_dt_s: Option<f32>) -> StepDirty {
        let dt = match explicit_dt_s {
            Some(d) => d.clamp(0.001, 0.05),
            None => match self.last_step {
                Some(prev) => prev.elapsed().as_secs_f32().clamp(0.001, 0.05),
                None => 1.0 / 60.0,
            },
        };
        self.last_step = Some(Instant::now());

        let prev_h = self.hover_spring.value();
        let prev_p = self.press_spring.value();
        let prev_panel = self.panel_transition.value();

        let h = self.hover_spring.step(dt, self.policy.mode);
        let p = self.press_spring.step(dt, self.policy.mode);
        let panel = self.panel_transition.advance(dt);

        if self.press_spring.is_settled() && p <= 0.01 {
            self.press_id = None;
        }

        let hover_changed = (h - prev_h).abs() > 0.006;
        let press_changed = (p - prev_p).abs() > 0.006;
        let panel_changed = (panel - prev_panel).abs() > 0.006;

        let bar =
            (hover_changed && !self.hover_is_popup) || (press_changed && !self.press_is_popup);
        let popup = panel_changed
            || (hover_changed && self.hover_is_popup)
            || (press_changed && self.press_is_popup);
        StepDirty { bar, popup }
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
