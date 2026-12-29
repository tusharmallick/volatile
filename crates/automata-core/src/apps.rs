//! App grouping, multi-monitor `split_windows`, `next_audio_device`,
//! `smart_reveal`, desktop color tags, call-app detection, and clipboard secret
//! detection.

use automata_shapes::Color;

use crate::config::{CombineMode, MonitorFilterMode, PinnedAppConfig};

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

/// Multi-signal application identity resolver. Prefers Windows `AppUserModelID`
/// (AUMID), then normalized full executable path, then `exe_name + window_class`,
/// then `window_class`, and finally the window handle as last resort.
pub fn resolve_app_identity(
    aumid: Option<&str>,
    exe_path: Option<&str>,
    exe_name: &str,
    window_class: &str,
    hwnd: u64,
) -> String {
    if let Some(id) = aumid.map(str::trim).filter(|s| !s.is_empty()) {
        return format!("aumid:{}", id.to_ascii_lowercase());
    }
    if let Some(path) = exe_path.map(str::trim).filter(|s| !s.is_empty()) {
        let norm = path.replace('/', "\\").to_ascii_lowercase();
        // Distinguish generic host processes (e.g. ApplicationFrameHost, javaw, python) by class.
        let is_generic_host = exe_name.eq_ignore_ascii_case("applicationframehost.exe")
            || exe_name.eq_ignore_ascii_case("rundll32.exe")
            || exe_name.eq_ignore_ascii_case("dllhost.exe");
        if is_generic_host && !window_class.trim().is_empty() {
            return format!(
                "path:{norm}|cls:{}",
                window_class.trim().to_ascii_lowercase()
            );
        }
        return format!("path:{norm}");
    }
    let clean_exe = exe_name.trim().to_ascii_lowercase();
    let clean_cls = window_class.trim().to_ascii_lowercase();
    if !clean_exe.is_empty() && !clean_cls.is_empty() {
        return format!("exe:{clean_exe}|cls:{clean_cls}");
    }
    if !clean_exe.is_empty() {
        return format!("exe:{clean_exe}");
    }
    if !clean_cls.is_empty() {
        return format!("cls:{clean_cls}");
    }
    format!("hwnd:{hwnd}")
}

/// Unified taskbar button combining pinned applications and live running windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskbarEntry {
    pub id: String,
    pub app_id: String,
    pub display_name: String,
    pub executable: String,
    pub color_override: String,
    pub badge_count: u32,
    pub pinned: bool,
    pub active: bool,
    pub all_minimized: bool,
    pub windows: Vec<WindowInfo>,
}

/// Tracks stable first-seen / creation order for unpinned running windows and
/// app identities so `EnumWindows` Z-order changes (Alt-Tab) never swap taskbar
/// icon positions.
#[derive(Debug, Clone, Default)]
pub struct StableWindowOrder {
    app_order: Vec<String>,
    hwnd_order: Vec<u64>,
}

impl StableWindowOrder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates tracked order using current live windows (appending newly opened
    /// apps/windows to the end and pruning closed ones; never re-sorting existing slots).
    pub fn sync(&mut self, windows: &[WindowInfo]) {
        self.sync_with_creation_times(windows, &[]);
    }

    /// Updates tracked order, sorting any newly discovered windows among
    /// themselves by `(creation_time, hwnd)` (useful on initial startup snapshot
    /// when `EnumWindows` returns existing windows in Z-order).
    pub fn sync_with_creation_times(
        &mut self,
        windows: &[WindowInfo],
        creation_times: &[(u64, u64)],
    ) {
        let live_hwnds: Vec<u64> = windows.iter().map(|w| w.hwnd).collect();
        self.hwnd_order.retain(|h| live_hwnds.contains(h));

        let mut new_wins: Vec<&WindowInfo> = windows
            .iter()
            .filter(|w| !self.hwnd_order.contains(&w.hwnd))
            .collect();
        let created_of = |hwnd: u64| -> u64 {
            creation_times
                .iter()
                .find(|(h, _)| *h == hwnd)
                .map(|(_, t)| *t)
                .unwrap_or(0)
        };
        new_wins.sort_by_key(|w| {
            let ct = created_of(w.hwnd);
            (if ct == 0 { u64::MAX } else { ct }, w.hwnd)
        });
        for w in new_wins {
            self.hwnd_order.push(w.hwnd);
            let app_key = w.app_id.to_ascii_lowercase();
            if !app_key.is_empty() && !self.app_order.contains(&app_key) {
                self.app_order.push(app_key);
            }
        }

        let live_apps: Vec<String> = windows
            .iter()
            .map(|w| w.app_id.to_ascii_lowercase())
            .collect();
        self.app_order.retain(|a| live_apps.contains(a));
    }

    pub fn hwnd_rank(&self, hwnd: u64) -> usize {
        self.hwnd_order
            .iter()
            .position(|&h| h == hwnd)
            .unwrap_or(usize::MAX)
    }

    pub fn app_rank(&self, app_id: &str) -> usize {
        let key = app_id.to_ascii_lowercase();
        self.app_order
            .iter()
            .position(|a| a == &key)
            .unwrap_or(usize::MAX)
    }

    pub fn order_windows(&self, windows: &[WindowInfo]) -> Vec<WindowInfo> {
        let mut sorted = windows.to_vec();
        sorted.sort_by_key(|w| (self.hwnd_rank(w.hwnd), w.hwnd));
        sorted
    }
}

/// Merges pinned applications with live running windows according to `CombineMode`.
/// Pinned apps stay in fixed config order; unpinned running apps appear strictly
/// afterward in stable creation / first-seen order.
pub fn merged_taskbar_entries(
    pinned: &[PinnedAppConfig],
    windows: &[WindowInfo],
    combine: CombineMode,
    bar_is_full: bool,
) -> Vec<TaskbarEntry> {
    merged_taskbar_entries_ordered(pinned, windows, combine, bar_is_full, None)
}

/// Same as [`merged_taskbar_entries`], using `order` to guarantee Z-order focus
/// changes (Alt-Tab) never swap taskbar buttons.
pub fn merged_taskbar_entries_ordered(
    pinned: &[PinnedAppConfig],
    windows: &[WindowInfo],
    combine: CombineMode,
    bar_is_full: bool,
    order: Option<&StableWindowOrder>,
) -> Vec<TaskbarEntry> {
    let ordered_windows;
    let wins: &[WindowInfo] = if let Some(ord) = order {
        ordered_windows = ord.order_windows(windows);
        &ordered_windows
    } else {
        windows
    };

    let mut entries: Vec<TaskbarEntry> = pinned
        .iter()
        .map(|p| TaskbarEntry {
            id: p.id.clone(),
            app_id: p.executable.to_ascii_lowercase(),
            display_name: p.display_name.clone(),
            executable: p.executable.clone(),
            color_override: p.color_override.clone(),
            badge_count: p.badge_count,
            pinned: true,
            active: false,
            all_minimized: false,
            windows: Vec::new(),
        })
        .collect();

    let should_combine = match combine {
        CombineMode::Always => true,
        CombineMode::WhenFull => bar_is_full,
        CombineMode::ShowAll | CombineMode::Never => false,
    };

    let mut ungrouped_windows = Vec::new();
    for w in wins {
        if let Some(pin_slot) = entries
            .iter_mut()
            .find(|e| e.pinned && window_matches_pin(w, &e.id, &e.executable))
        {
            if should_combine || pin_slot.windows.is_empty() {
                pin_slot.windows.push(w.clone());
                pin_slot.active |= w.active;
                if pin_slot.app_id == pin_slot.executable.to_ascii_lowercase()
                    && !w.app_id.is_empty()
                {
                    pin_slot.app_id = w.app_id.clone();
                }
            } else {
                ungrouped_windows.push(w.clone());
            }
        } else {
            ungrouped_windows.push(w.clone());
        }
    }

    let groups = group_windows(&ungrouped_windows, combine, bar_is_full);
    let mut running_entries = Vec::with_capacity(groups.len());
    for g in groups {
        let first = g.windows.first();
        let exe = first.map(|w| w.exe_name.clone()).unwrap_or_default();
        let active = g.windows.iter().any(|w| w.active);
        let all_min = !g.windows.is_empty() && g.windows.iter().all(|w| w.minimized);
        running_entries.push(TaskbarEntry {
            id: format!("run:{}", g.key),
            app_id: g.app_id,
            display_name: g.display_label,
            executable: exe,
            color_override: String::new(),
            badge_count: 0,
            pinned: false,
            active,
            all_minimized: all_min,
            windows: g.windows,
        });
    }

    if let Some(ord) = order {
        running_entries.sort_by_key(|e| {
            let first_hwnd = e.windows.first().map(|w| w.hwnd).unwrap_or(u64::MAX);
            (
                ord.app_rank(&e.app_id),
                ord.hwnd_rank(first_hwnd),
                first_hwnd,
            )
        });
    }

    entries.extend(running_entries);

    for e in &mut entries {
        if !e.windows.is_empty() {
            e.all_minimized = e.windows.iter().all(|w| w.minimized);
        }
    }
    entries
}

fn window_matches_pin(w: &WindowInfo, pin_id: &str, pin_exe: &str) -> bool {
    let pin_low = pin_exe.trim().replace('/', "\\").to_ascii_lowercase();
    let base_exe = w.exe_name.to_ascii_lowercase();
    let app_low = w.app_id.to_ascii_lowercase();
    let id_low = pin_id.trim().to_ascii_lowercase();

    // 1. Exact stable App ID / AUMID / prefixed path match.
    if !pin_low.is_empty()
        && (pin_low.starts_with("aumid:")
            || pin_low.starts_with("path:")
            || pin_low.starts_with("exe:"))
    {
        return app_low == pin_low;
    }
    if !id_low.is_empty() && app_low == id_low {
        return true;
    }
    // 2. When pinned with a full executable path, match strictly by normalized full path.
    if pin_low.contains('\\') {
        let want_path = format!("path:{pin_low}");
        if app_low == want_path {
            return true;
        }
        if !app_low.starts_with("path:")
            && let Some(pin_base) = pin_low.rsplit('\\').next()
        {
            return !pin_base.is_empty() && base_exe == pin_base;
        }
        return false;
    }
    // 3. When pinned with a bare executable name, match strictly by exact basename.
    if !pin_low.is_empty() && base_exe == pin_low {
        return true;
    }
    // 4. Explicit Windows Settings host mapping.
    id_low == "settings"
        && (base_exe == "systemsettings.exe" || app_low.contains("windows.immersivecontrolpanel"))
}

/// Toggles pin state for an app entry. Returns `true` if now pinned, `false` if unpinned.
pub fn pin_or_unpin_app(pinned: &mut Vec<PinnedAppConfig>, entry: &TaskbarEntry) -> bool {
    pin_or_unpin_app_with_path(pinned, entry, None)
}

/// Toggles pin state, storing `full_exe_path` when available so unpinned apps
/// (e.g. Brave, Chrome, VS Code) relaunch and deduplicate reliably.
pub fn pin_or_unpin_app_with_path(
    pinned: &mut Vec<PinnedAppConfig>,
    entry: &TaskbarEntry,
    full_exe_path: Option<&str>,
) -> bool {
    let norm_full = full_exe_path
        .map(|p| p.trim().replace('/', "\\").to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(pos) = pinned.iter().position(|p| {
        let p_norm = p.executable.trim().replace('/', "\\").to_ascii_lowercase();
        let p_base = p_norm.rsplit('\\').next().unwrap_or(&p_norm);
        let e_base = entry
            .executable
            .trim()
            .replace('/', "\\")
            .rsplit('\\')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        p.id == entry.id
            || (!norm_full.is_empty() && p_norm == norm_full)
            || (!p_norm.contains('\\') && !e_base.is_empty() && p_base == e_base)
    }) {
        pinned.remove(pos);
        return false;
    }
    let clean_exe = full_exe_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&entry.executable);
    let base = clean_exe.rsplit(['\\', '/']).next().unwrap_or(clean_exe);
    let clean_id = strip_exe_ext(base).to_ascii_lowercase();
    let id = if clean_id.is_empty() {
        entry.app_id.clone()
    } else {
        clean_id
    };
    pinned.push(PinnedAppConfig {
        id,
        display_name: entry.display_name.clone(),
        executable: clean_exe.to_string(),
        color_override: entry.color_override.clone(),
        badge_count: 0,
    });
    true
}

/// Filters common non-app shortcuts (`Uninstall`, `Readme`, `Website`, etc.)
/// when scanning Windows Start Menu folders.
pub fn is_junk_start_shortcut(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() {
        return true;
    }
    const JUNK_TERMS: &[&str] = &[
        "uninstall",
        "remove ",
        "readme",
        "read me",
        "release notes",
        "changelog",
        "change log",
        "website",
        "web site",
        "homepage",
        "visit ",
        "donate",
        "documentation",
        "license",
        "update checker",
        "report a bug",
        "bug report",
        "faq",
        "user manual",
        "reference manual",
        "help file",
    ];
    JUNK_TERMS.iter().any(|term| low.contains(term))
}

/// Filters a global `pinned_apps` slice down to a monitor's configured pinned IDs
/// when `monitor_pinned_ids` is non-empty, preserving monitor order.
pub fn resolve_monitor_pinned_apps(
    global_pinned: &[PinnedAppConfig],
    monitor_pinned_ids: &[String],
) -> Vec<PinnedAppConfig> {
    if monitor_pinned_ids.is_empty() {
        return global_pinned.to_vec();
    }
    let mut out = Vec::with_capacity(monitor_pinned_ids.len());
    for wanted in monitor_pinned_ids {
        let w = wanted.trim().to_ascii_lowercase();
        if let Some(found) = global_pinned.iter().find(|p| {
            p.id.eq_ignore_ascii_case(&w)
                || p.executable.eq_ignore_ascii_case(&w)
                || p.display_name.eq_ignore_ascii_case(&w)
        }) {
            out.push(found.clone());
        }
    }
    out
}

/// Reorders a pinned application button cleanly.
pub fn reorder_pinned_app(pinned: &mut [PinnedAppConfig], from_idx: usize, to_idx: usize) -> bool {
    if from_idx >= pinned.len() || to_idx >= pinned.len() || from_idx == to_idx {
        return false;
    }
    if from_idx < to_idx {
        pinned[from_idx..=to_idx].rotate_left(1);
    } else {
        pinned[to_idx..=from_idx].rotate_right(1);
    }
    true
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
