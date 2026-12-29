//! Pure, Windows-independent per-monitor auto-hide & smart-reveal state
//! machine driven by `automata-motion` springs and `automata-core::should_smart_reveal`.
//! Keeps animations idle-off whenever settled (zero idle polling).

use std::time::Instant;

use automata_core::{AutoHideMode, RevealContext, should_smart_reveal};
use automata_motion::{MotionPolicy, Spring, SpringConfig};

/// Default delay before sliding the bar back off-edge after the pointer leaves.
pub(crate) const DEFAULT_HIDE_DELAY_MS: u32 = 380;

/// Discrete visibility phase for one monitor's taskbar overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HidePhase {
    Shown,
    WaitingReveal,
    WaitingHide,
    Hidden,
}

/// Action returned by [`AutoHideController`] telling the Win32 overlay host
/// which one-shot timer (if any) to arm or cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct HideTimerAction {
    pub(crate) reveal_delay_ms: Option<Option<u32>>,
    pub(crate) hide_delay_ms: Option<Option<u32>>,
}

/// Per-monitor auto-hide state machine + spring slide progress (`1.0` = shown, `0.0` = hidden).
#[derive(Debug, Clone)]
pub(crate) struct AutoHideController {
    phase: HidePhase,
    spring: Spring,
    policy: MotionPolicy,
    last_step: Option<Instant>,
    pub(crate) pointer_at_edge: bool,
    pub(crate) pointer_on_bar: bool,
    pub(crate) popup_open: bool,
    pub(crate) dragging_app: bool,
}

/// Per-monitor inputs evaluated by [`AutoHideController::evaluate`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct HideInputs {
    pub(crate) mode: AutoHideMode,
    pub(crate) obstructed_or_fullscreen: bool,
    pub(crate) dragging_window: bool,
    pub(crate) dragging_external_payload: bool,
    pub(crate) has_amber_attention: bool,
    pub(crate) smart_reveal_enabled: bool,
    pub(crate) reveal_delay_ms: u16,
    pub(crate) force_instant_reveal: bool,
}

impl AutoHideController {
    pub(crate) fn new(policy: MotionPolicy, start_hidden: bool) -> Self {
        let initial = if start_hidden { 0.0 } else { 1.0 };
        Self {
            phase: if start_hidden {
                HidePhase::Hidden
            } else {
                HidePhase::Shown
            },
            spring: Spring::new(initial, SpringConfig::SNAPPY),
            policy,
            last_step: None,
            pointer_at_edge: false,
            pointer_on_bar: false,
            popup_open: false,
            dragging_app: false,
        }
    }

    pub(crate) fn set_policy(&mut self, policy: MotionPolicy) {
        self.policy = policy;
    }

    pub(crate) fn phase(&self) -> HidePhase {
        self.phase
    }

    /// Slide visibility progress in `0.0..=1.0` (`1.0` = fully visible).
    pub(crate) fn progress(&self) -> f32 {
        self.spring.value().clamp(0.0, 1.0)
    }

    pub(crate) fn is_animating(&self) -> bool {
        !self.spring.is_settled()
    }

    /// Recomputes desired visibility state from mode, window obstruction,
    /// drag/drop flags, attention alerts, and reveal/hide delays.
    pub(crate) fn evaluate(&mut self, inp: HideInputs) -> HideTimerAction {
        let mut timers = HideTimerAction::default();
        let should_auto_hide = match inp.mode {
            AutoHideMode::Never => inp.obstructed_or_fullscreen,
            AutoHideMode::WhenInWay => inp.obstructed_or_fullscreen,
            AutoHideMode::Always => true,
        };

        if !should_auto_hide || self.popup_open || self.dragging_app {
            if self.phase != HidePhase::Shown {
                self.phase = HidePhase::Shown;
                self.spring.set_target(1.0);
                self.last_step = Some(Instant::now());
            }
            timers.reveal_delay_ms = Some(None);
            timers.hide_delay_ms = Some(None);
            return timers;
        }

        let reveal_ctx = RevealContext {
            pointer_at_edge: self.pointer_at_edge || self.pointer_on_bar,
            dragging_window: inp.dragging_window,
            dragging_external_payload: inp.dragging_external_payload,
            has_amber_attention: inp.has_amber_attention,
            smart_reveal_enabled: inp.smart_reveal_enabled,
        };

        if should_smart_reveal(reveal_ctx) || self.pointer_on_bar {
            timers.hide_delay_ms = Some(None);
            if self.pointer_on_bar
                || inp.force_instant_reveal
                || inp.has_amber_attention
                || inp.dragging_external_payload
                || inp.reveal_delay_ms == 0
            {
                timers.reveal_delay_ms = Some(None);
                if self.phase != HidePhase::Shown {
                    self.phase = HidePhase::Shown;
                    self.spring.set_target(1.0);
                    self.last_step = Some(Instant::now());
                }
            } else if self.phase == HidePhase::Hidden || self.phase == HidePhase::WaitingHide {
                self.phase = HidePhase::WaitingReveal;
                timers.reveal_delay_ms = Some(Some(inp.reveal_delay_ms as u32));
            }
            return timers;
        }

        // Pointer is away and no override wants reveal -> transition toward Hidden.
        timers.reveal_delay_ms = Some(None);
        match self.phase {
            HidePhase::Shown => {
                self.phase = HidePhase::WaitingHide;
                timers.hide_delay_ms = Some(Some(DEFAULT_HIDE_DELAY_MS));
            }
            HidePhase::WaitingReveal => {
                self.phase = HidePhase::Hidden;
                self.spring.set_target(0.0);
                self.last_step = Some(Instant::now());
                timers.hide_delay_ms = Some(None);
            }
            HidePhase::WaitingHide | HidePhase::Hidden => {}
        }
        timers
    }

    /// Fires when the one-shot reveal delay timer elapses.
    pub(crate) fn on_reveal_timer(&mut self) {
        if self.phase == HidePhase::WaitingReveal {
            self.phase = HidePhase::Shown;
            self.spring.set_target(1.0);
            self.last_step = Some(Instant::now());
        }
    }

    /// Fires when the one-shot hide delay timer elapses.
    pub(crate) fn on_hide_timer(&mut self) {
        if self.phase == HidePhase::WaitingHide && !self.pointer_on_bar && !self.popup_open {
            self.phase = HidePhase::Hidden;
            self.spring.set_target(0.0);
            self.last_step = Some(Instant::now());
        }
    }

    /// Advances the spring animation. Returns `true` if progress visually changed.
    pub(crate) fn step(&mut self, explicit_dt_s: Option<f32>) -> bool {
        let dt = match explicit_dt_s {
            Some(d) => d.clamp(0.001, 0.05),
            None => match self.last_step {
                Some(prev) => prev.elapsed().as_secs_f32().clamp(0.001, 0.05),
                None => 1.0 / 60.0,
            },
        };
        self.last_step = Some(Instant::now());
        let prev = self.spring.value();
        let next = self.spring.step(dt, self.policy.mode);
        (next - prev).abs() > 0.004
    }
}
