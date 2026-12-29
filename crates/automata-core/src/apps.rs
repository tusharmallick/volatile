//! App grouping, multi-monitor `split_windows`, `next_audio_device`,
//! `smart_reveal`, desktop color tags, call-app detection, and clipboard secret
//! detection.

use automata_shapes::Color;

use crate::config::{CombineMode, MonitorFilterMode};

/// Lightweight representation of a top-level window for core grouping logic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub hwnd: u64,
    pub app_id: String,
    pub title: String,
    pub exe_name: String,
    pub monitor_id: String,
    pub desktop_index: u32,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub active: bool,
    pub flashing: bool,
}

/// Group of windows displayed as one taskbar button (or ungrouped singletons).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppGroup {
    pub key: String,
    pub app_id: String,
    pub display_label: String,
    pub windows: Vec<WindowInfo>,
}

/// Filters windows belonging to a monitor according to `MonitorFilterMode`.
/// Returns `(visible_on_monitor, excluded_windows)`.
pub fn split_windows(
    windows: &[WindowInfo],
    monitor_id: &str,
    is_primary: bool,
    mode: MonitorFilterMode,
) -> (Vec<WindowInfo>, Vec<WindowInfo>) {
    let mut visible = Vec::new();
    let mut other = Vec::new();
    for w in windows {
        let include = match mode {
            MonitorFilterMode::Everywhere => true,
            MonitorFilterMode::MainAndOwn => is_primary || w.monitor_id == monitor_id,
            MonitorFilterMode::OnlyItsOwn => w.monitor_id == monitor_id,
        };
        if include {
            visible.push(w.clone());
        } else {
            other.push(w.clone());
        }
    }
    (visible, other)
}

/// Groups windows according to `CombineMode`.
pub fn group_windows(
    windows: &[WindowInfo],
    combine: CombineMode,
    bar_is_full: bool,
) -> Vec<AppGroup> {
    let should_combine = match combine {
        CombineMode::Always => true,
        CombineMode::WhenFull => bar_is_full,
        CombineMode::ShowAll | CombineMode::Never => false,
    };

    if !should_combine {
        return windows
            .iter()
            .map(|w| AppGroup {
                key: format!("{}:{}", w.app_id, w.hwnd),
                app_id: w.app_id.clone(),
                display_label: if w.title.is_empty() {
                    w.app_id.clone()
                } else {
                    w.title.clone()
                },
                windows: vec![w.clone()],
            })
            .collect();
    }

    let mut groups: Vec<AppGroup> = Vec::new();
    for w in windows {
        if let Some(existing) = groups
            .iter_mut()
            .find(|g| g.app_id.eq_ignore_ascii_case(&w.app_id))
        {
            existing.windows.push(w.clone());
        } else {
            groups.push(AppGroup {
                key: w.app_id.to_ascii_lowercase(),
                app_id: w.app_id.clone(),
                display_label: if w.exe_name.is_empty() {
                    w.app_id.clone()
                } else {
                    strip_exe_ext(&w.exe_name).to_string()
                },
                windows: vec![w.clone()],
            });
        }
    }
    groups
}

fn strip_exe_ext(name: &str) -> &str {
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name)
}

/// Audio output endpoint metadata used by `next_audio_device`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub available: bool,
}

/// Cycles to the next available audio output device after `current_id`.
pub fn next_audio_device<'a>(
    devices: &'a [AudioDevice],
    current_id: &str,
) -> Option<&'a AudioDevice> {
    let available: Vec<&AudioDevice> = devices.iter().filter(|d| d.available).collect();
    if available.is_empty() {
        return None;
    }
    if available.len() == 1 {
        return Some(available[0]);
    }
    let idx = available
        .iter()
        .position(|d| d.id == current_id)
        .unwrap_or(available.len() - 1);
    Some(available[(idx + 1) % available.len()])
}

/// Input context for smart auto-hide edge reveal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RevealContext {
    pub pointer_at_edge: bool,
    pub dragging_window: bool,
    pub dragging_external_payload: bool,
    pub has_amber_attention: bool,
    pub smart_reveal_enabled: bool,
}

/// Determines whether an auto-hidden taskbar should reveal.
///
/// Smart reveal suppresses accidental reveal while dragging a window near the
/// edge, while still revealing for external file/text drops and attention alerts.
pub fn should_smart_reveal(ctx: RevealContext) -> bool {
    if ctx.has_amber_attention {
        return true;
    }
    if !ctx.pointer_at_edge {
        return false;
    }
    if ctx.dragging_external_payload {
        return true;
    }
    if ctx.smart_reveal_enabled && ctx.dragging_window {
        return false;
    }
    true
}

/// Known call/meeting application kinds for honest Share Window workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallAppKind {
    Teams,
    Zoom,
    Discord,
    Slack,
    Webex,
    GoogleMeet,
    Skype,
}

impl CallAppKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Teams => "Microsoft Teams",
            Self::Zoom => "Zoom",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Webex => "Webex",
            Self::GoogleMeet => "Google Meet",
            Self::Skype => "Skype",
        }
    }
}

/// Detects whether a window belongs to a supported call/conferencing app.
pub fn detect_call_app(exe_name: &str, title: &str) -> Option<CallAppKind> {
    let exe = exe_name.to_ascii_lowercase();
    let t = title.to_ascii_lowercase();

    if exe.contains("ms-teams") || exe == "teams.exe" || t.contains("microsoft teams") {
        Some(CallAppKind::Teams)
    } else if exe.contains("zoom") || t.contains("zoom meeting") || t.contains("zoom workplace") {
        Some(CallAppKind::Zoom)
    } else if exe.contains("discord") {
        Some(CallAppKind::Discord)
    } else if exe.contains("slack") {
        Some(CallAppKind::Slack)
    } else if exe.contains("webex") || exe.contains("ciscocollab") || exe.contains("atmgr") {
        Some(CallAppKind::Webex)
    } else if t.contains("google meet") || t.contains("meet.google.com") || t.starts_with("meet - ")
    {
        Some(CallAppKind::GoogleMeet)
    } else if exe.contains("skype") || exe == "lync.exe" {
        Some(CallAppKind::Skype)
    } else {
        None
    }
}

/// Resolves a desktop tag color, falling back across a curated 8-color cycle.
pub fn desktop_tag_color(index: u32, configured_hex: Option<&str>) -> Color {
    if let Some(hex) = configured_hex
        && let Some(c) = Color::from_hex(hex)
    {
        return c;
    }
    const DEFAULTS: [Color; 8] = [
        Color::rgb(76, 154, 255),
        Color::rgb(138, 124, 255),
        Color::rgb(52, 206, 158),
        Color::rgb(255, 176, 68),
        Color::rgb(250, 108, 146),
        Color::rgb(70, 212, 232),
        Color::rgb(168, 214, 72),
        Color::rgb(255, 122, 92),
    ];
    DEFAULTS[(index as usize) % DEFAULTS.len()]
}

/// Heuristic detector for sensitive tokens / API keys / private keys so
/// clipboard history can skip secrets before writing to disk.
pub fn looks_like_secret(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let prefixes = [
        "sk-",
        "sk_live_",
        "sk_test_",
        "rk_live_",
        "pk_live_",
        "AKIA",
        "ASIA",
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "AIza",
        "ya29.",
        "Bearer ",
        "Basic ",
        "hf_",
        "glpat-",
        "npm_",
        "SG.",
    ];
    if prefixes.iter().any(|p| trimmed.starts_with(p)) && trimmed.len() >= 18 {
        return true;
    }
    if trimmed.contains("PRIVATE KEY-----") {
        return true;
    }
    // Single-line high-entropy secret-like token (no spaces, 32+ chars, mixes upper/lower/digits).
    if !trimmed.contains(char::is_whitespace) && trimmed.len() >= 32 && trimmed.len() <= 256 {
        let has_upper = trimmed.chars().any(|c| c.is_ascii_uppercase());
        let has_lower = trimmed.chars().any(|c| c.is_ascii_lowercase());
        let has_digit = trimmed.chars().any(|c| c.is_ascii_digit());
        let all_token_chars = trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '=' | '+' | '/'));
        let not_url = !trimmed.starts_with("http://") && !trimmed.starts_with("https://");
        if has_upper && has_lower && has_digit && all_token_chars && not_url {
            return true;
        }
    }
    false
}
