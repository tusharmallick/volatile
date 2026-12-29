//! Crash guard, persistent recovery state, Explorer taskbar visibility
//! restoration, and lost-strip detection.
//!
//! Safety note: never injects into or patches Explorer. Only uses documented
//! window lookup (`FindWindowW`) and `ShowWindow` to restore native taskbar
//! visibility when VOLATILE exits, runs `--restore`, or recovers after a crash.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, SW_HIDE, SW_SHOW, ShowWindow,
};
use windows::core::w;

/// Persistent crash-protection state written to `%LOCALAPPDATA%\VOLATILE\recovery.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RecoveryState {
    pub native_taskbar_hidden: bool,
    pub appbar_registered: bool,
    pub auto_hide_blocked: bool,
    pub last_clean_exit: bool,
    pub recent_start_timestamps: Vec<u64>,
}

fn unix_now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl RecoveryState {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Evaluates startup crash history. Returns `true` if rapid crashes were
    /// detected and hiding the native taskbar must remain blocked.
    pub fn record_startup(&mut self, threshold: u8, window_s: u16) -> bool {
        let now = unix_now_s();
        let cutoff = now.saturating_sub(window_s as u64);
        let crashed_previous = !self.last_clean_exit && !self.recent_start_timestamps.is_empty();
        if crashed_previous {
            self.recent_start_timestamps.retain(|&ts| ts >= cutoff);
            self.recent_start_timestamps.push(now);
            if self.recent_start_timestamps.len() >= threshold.max(2) as usize {
                self.auto_hide_blocked = true;
            }
        } else {
            self.recent_start_timestamps.clear();
            self.recent_start_timestamps.push(now);
        }
        self.last_clean_exit = false;
        self.auto_hide_blocked
    }

    /// Clears crash counters and records a clean shutdown.
    pub fn record_clean_shutdown(&mut self) {
        self.native_taskbar_hidden = false;
        self.appbar_registered = false;
        self.last_clean_exit = true;
        self.recent_start_timestamps.clear();
    }

    /// Resets the crash-guard block after the user explicitly chooses `--restore`
    /// or manually re-enables taskbar replacement.
    pub fn clear_guard_block(&mut self) {
        self.auto_hide_blocked = false;
        self.recent_start_timestamps.clear();
    }
}

/// Shows the primary and all secondary native Windows taskbars.
/// Returns the number of taskbar windows restored to visible state.
pub fn restore_native_taskbars() -> usize {
    let mut restored = 0usize;
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None)
            && !primary.is_invalid()
        {
            let _ = ShowWindow(primary, SW_SHOW);
            restored += 1;
        }
        let mut prev = HWND::default();
        loop {
            match FindWindowExW(None, Some(prev), w!("Shell_SecondaryTrayWnd"), None) {
                Ok(sec) if !sec.is_invalid() => {
                    let _ = ShowWindow(sec, SW_SHOW);
                    restored += 1;
                    prev = sec;
                }
                _ => break,
            }
        }
    }
    restored
}

/// Hides the native Windows taskbars. Callers MUST check safe mode (`--try`)
/// and crash-guard (`auto_hide_blocked`) before invoking this.
pub fn hide_native_taskbars() -> usize {
    let mut hidden = 0usize;
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None)
            && !primary.is_invalid()
        {
            let _ = ShowWindow(primary, SW_HIDE);
            hidden += 1;
        }
        let mut prev = HWND::default();
        loop {
            match FindWindowExW(None, Some(prev), w!("Shell_SecondaryTrayWnd"), None) {
                Ok(sec) if !sec.is_invalid() => {
                    let _ = ShowWindow(sec, SW_HIDE);
                    hidden += 1;
                    prev = sec;
                }
                _ => break,
            }
        }
    }
    hidden
}

/// Returns `true` if Explorer's primary taskbar exists and is currently visible.
pub fn is_native_taskbar_visible() -> bool {
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None)
            && !primary.is_invalid()
        {
            return IsWindowVisible(primary).as_bool();
        }
    }
    false
}

/// Returns `true` if Explorer's taskbar window is missing (e.g., Explorer restart
/// in progress).
pub fn is_explorer_taskbar_missing() -> bool {
    unsafe {
        match FindWindowW(w!("Shell_TrayWnd"), None) {
            Ok(h) => h.is_invalid(),
            Err(_) => true,
        }
    }
}
