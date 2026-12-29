//! Interactive state & mutation logic for Start, Widgets, Quick Settings,
//! Clock, Clipboard (with DPAPI persistence + QR preview), and all 15 editable
//! Settings pages persisted to `%APPDATA%\VOLATILE\config.toml`.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use automata_core::{
    AccentMode, AutoHideMode, BackdropMode, BarAlignment, ColorSourceMode, CombineMode, Config,
    ConfigBorderMode, ConfigShadowColor, ConfigTheme, DockEdge, IndicatorStyle, PillRestingState,
    QrCode, RtlOverride, SUPPORTED_LANGUAGES, SearchCandidate, SearchMode, SettingsPage,
    SimpleDate, SizePreset, StartStyle, evaluate_query, keys_of, parse_timer, rank_matches,
};
use serde::{Deserialize, Serialize};

/// Target state for the live right-click taskbar app context menu.
#[derive(Debug, Clone)]
pub(crate) struct AppContextTarget {
    pub(crate) monitor_id: String,
    pub(crate) entry: automata_core::TaskbarEntry,
    pub(crate) full_exe_path: Option<String>,
    pub(crate) anchor_x: i32,
    pub(crate) anchor_y: i32,
}

/// Currently open interactive popup panel anchored to the taskbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivePanel {
    Start,
    Widgets,
    QuickSettings,
    Clock,
    Clipboard,
    AppContextMenu,
    Settings(SettingsPage),
}

impl ActivePanel {
    pub(crate) fn view_slug(self) -> String {
        match self {
            Self::Start => "start".to_string(),
            Self::Widgets => "widgets".to_string(),
            Self::QuickSettings => "quick-settings".to_string(),
            Self::Clock => "clock".to_string(),
            Self::Clipboard => "clipboard".to_string(),
            Self::AppContextMenu => "app-context".to_string(),
            Self::Settings(p) => format!("settings-{}", p.slug()),
        }
    }
}

/// Interactive todo item persisted to `%LOCALAPPDATA%\VOLATILE\stash.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TodoItem {
    pub(crate) id: u64,
    pub(crate) text: String,
    pub(crate) done: bool,
}

pub(crate) fn default_todos() -> Vec<TodoItem> {
    vec![
        TodoItem {
            id: 1,
            text: "Review VOLATILE settings".into(),
            done: false,
        },
        TodoItem {
            id: 2,
            text: "Test safe mode (--try)".into(),
            done: true,
        },
        TodoItem {
            id: 3,
            text: "Try Arabic RTL preview".into(),
            done: false,
        },
    ]
}

pub(crate) fn load_todos(path: &Path) -> Vec<TodoItem> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return default_todos();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| default_todos())
}

pub(crate) fn save_todos(path: &Path, todos: &[TodoItem]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(todos) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// Persists `cfg` safely via atomic temp-file rename to `%APPDATA%\VOLATILE\config.toml`.
pub(crate) fn save_config(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let toml_text = cfg.to_toml_string().map_err(|e| e.to_string())?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, toml_text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Active timer started via Start menu natural-language command (e.g. `10m tea`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveTimer {
    pub(crate) label: String,
    pub(crate) end_unix_s: u64,
}

impl ActiveTimer {
    pub(crate) fn remaining_secs(&self) -> u64 {
        self.end_unix_s.saturating_sub(unix_now_s())
    }

    pub(crate) fn format_pill(&self) -> String {
        let rem = self.remaining_secs();
        let h = rem / 3600;
        let m = (rem % 3600) / 60;
        let s = rem % 60;
        let clock = if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m:02}:{s:02}")
        };
        if self.label.is_empty() {
            clock
        } else {
            format!("{} {clock}", self.label)
        }
    }
}

pub(crate) fn unix_now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Quick launch app entry for legacy unit tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct StartAppEntry {
    pub(crate) name: &'static str,
    pub(crate) target: &'static str,
    pub(crate) keywords: &'static str,
}

#[cfg(test)]
pub(crate) const START_APPS: [StartAppEntry; 7] = [
    StartAppEntry {
        name: "Explorer",
        target: "explorer.exe",
        keywords: "files folders",
    },
    StartAppEntry {
        name: "Terminal",
        target: "wt.exe",
        keywords: "shell powershell cmd",
    },
    StartAppEntry {
        name: "Edge",
        target: "msedge.exe",
        keywords: "browser web",
    },
    StartAppEntry {
        name: "Settings",
        target: "ms-settings:",
        keywords: "system preferences",
    },
    StartAppEntry {
        name: "Calculator",
        target: "calc.exe",
        keywords: "math numbers",
    },
    StartAppEntry {
        name: "Notepad",
        target: "notepad.exe",
        keywords: "text notes editor",
    },
    StartAppEntry {
        name: "Task Manager",
        target: "taskmgr.exe",
        keywords: "cpu memory processes",
    },
];

/// Dynamic launch entry for Start Menu (quick-launch favorites or scanned apps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartAppItem {
    pub(crate) name: String,
    pub(crate) target: String,
    pub(crate) keywords: String,
}

/// Builds the 6 Quick Launch cards using the detected default browser instead
/// of hardcoding Microsoft Edge.
pub(crate) fn build_quick_launch_favorites(
    default_browser: Option<(&str, &str)>,
    installed: &[StartAppItem],
) -> Vec<StartAppItem> {
    let (browser_name, browser_exe) = default_browser.unwrap_or(("Edge", "msedge.exe"));
    // Prefer the user's real Start Menu shortcut for the detected browser if present.
    let browser_target = installed
        .iter()
        .find(|a| {
            a.name.eq_ignore_ascii_case(browser_name)
                || a.name
                    .to_ascii_lowercase()
                    .starts_with(&browser_name.to_ascii_lowercase())
        })
        .map(|a| a.target.clone())
        .unwrap_or_else(|| browser_exe.to_string());

    vec![
        StartAppItem {
            name: "Explorer".into(),
            target: "explorer.exe".into(),
            keywords: "files folders".into(),
        },
        StartAppItem {
            name: "Terminal".into(),
            target: "wt.exe".into(),
            keywords: "shell powershell cmd".into(),
        },
        StartAppItem {
            name: browser_name.into(),
            target: browser_target,
            keywords: "browser web internet".into(),
        },
        StartAppItem {
            name: "Settings".into(),
            target: "ms-settings:".into(),
            keywords: "system preferences".into(),
        },
        StartAppItem {
            name: "Calculator".into(),
            target: "calc.exe".into(),
            keywords: "math numbers".into(),
        },
        StartAppItem {
            name: "Notepad".into(),
            target: "notepad.exe".into(),
            keywords: "text notes editor".into(),
        },
    ]
}

/// Evaluates Start menu search text across calculator, natural-language timers,
/// quick-launch favorites, and the full scanned installed-app index.
#[derive(Debug, Clone, Default)]
pub(crate) struct StartSearchAllResult {
    pub(crate) calc_text: Option<String>,
    pub(crate) timer_secs: Option<(u64, String)>,
    pub(crate) matched_apps: Vec<StartAppItem>,
}

pub(crate) fn eval_start_search_all(
    query: &str,
    today: SimpleDate,
    favorites: &[StartAppItem],
    installed: &[StartAppItem],
) -> StartSearchAllResult {
    let q = query.trim();
    if q.is_empty() {
        return StartSearchAllResult {
            calc_text: None,
            timer_secs: None,
            matched_apps: installed.to_vec(),
        };
    }
    let calc_text = evaluate_query(q, today).map(|r| format!("= {}", r.format_compact()));
    let timer_secs = parse_timer(q).map(|t| (t.duration_secs, t.label));

    let mut pool: Vec<StartAppItem> = Vec::with_capacity(favorites.len() + installed.len());
    for item in favorites.iter().chain(installed.iter()) {
        if !pool
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&item.name) && p.target == item.target)
        {
            pool.push(item.clone());
        }
    }
    let candidates: Vec<SearchCandidate<'_>> = pool
        .iter()
        .map(|a| SearchCandidate {
            id: &a.target,
            name: &a.name,
            keywords: &a.keywords,
        })
        .collect();
    let matched_apps = rank_matches(q, &candidates)
        .into_iter()
        .map(|(i, _)| pool[i].clone())
        .collect();

    StartSearchAllResult {
        calc_text,
        timer_secs,
        matched_apps,
    }
}

/// Evaluates Start menu search text into optional calc result, timer preview,
/// and ranked app hits (retained for unit tests).
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub(crate) struct StartSearchResult {
    pub(crate) calc_text: Option<String>,
    pub(crate) timer_secs: Option<(u64, String)>,
    #[allow(dead_code)]
    pub(crate) app_indices: Vec<usize>,
}

#[cfg(test)]
pub(crate) fn eval_start_search(query: &str, today: SimpleDate) -> StartSearchResult {
    let q = query.trim();
    if q.is_empty() {
        return StartSearchResult {
            calc_text: None,
            timer_secs: None,
            app_indices: (0..START_APPS.len()).collect(),
        };
    }
    let calc_text = evaluate_query(q, today).map(|r| format!("= {}", r.format_compact()));
    let timer_secs = parse_timer(q).map(|t| (t.duration_secs, t.label));
    let candidates: Vec<SearchCandidate<'_>> = START_APPS
        .iter()
        .map(|a| SearchCandidate {
            id: a.target,
            name: a.name,
            keywords: a.keywords,
        })
        .collect();
    let app_indices = rank_matches(q, &candidates)
        .into_iter()
        .map(|(i, _)| i)
        .collect();
    StartSearchResult {
        calc_text,
        timer_secs,
        app_indices,
    }
}

/// Optional QR matrix rendered inside the Clipboard popup when toggled.
pub(crate) fn build_clipboard_qr(text: &str) -> Option<QrCode> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 216 {
        return None;
    }
    QrCode::encode_text(trimmed).ok()
}

/// Returns human-readable display string for any registered config key.
pub(crate) fn display_setting_value(cfg: &Config, key: &str) -> String {
    match key {
        "appearance.theme" => format!("{:?}", cfg.appearance.theme),
        "appearance.backdrop" => format!("{:?}", cfg.appearance.backdrop),
        "appearance.tint_strength" => format!("{}%", cfg.appearance.tint_strength),
        "appearance.bar_opacity" => format!("{}%", cfg.appearance.bar_opacity),
        "appearance.surface_color" => cfg.appearance.surface_color.clone(),
        "appearance.corner_roundness" => format!("{}%", cfg.appearance.corner_roundness),
        "appearance.border_mode" => format!("{:?}", cfg.appearance.border_mode),
        "appearance.border_thickness" => format!("{:.1} px", cfg.appearance.border_thickness),
        "appearance.border_color_mode" => format!("{:?}", cfg.appearance.border_color_mode),
        "appearance.border_custom_hex" => cfg.appearance.border_custom_hex.clone(),
        "appearance.accent_mode" => format!("{:?}", cfg.appearance.accent_mode),
        "appearance.accent_custom_hex" => cfg.appearance.accent_custom_hex.clone(),
        "appearance.app_icon_tint" => on_off(cfg.appearance.app_icon_tint),
        "appearance.indicator_style" => format!("{:?}", cfg.appearance.indicator_style),
        "shadow.strength" => format!("{}%", cfg.shadow.strength),
        "shadow.roundness" => format!("{}%", cfg.shadow.roundness),
        "shadow.spread_percent" => format!("{}%", cfg.shadow.spread_percent),
        "shadow.offset_percent" => format!("{}%", cfg.shadow.offset_percent),
        "shadow.color_mode" => format!("{:?}", cfg.shadow.color_mode),
        "shadow.custom_hex" => cfg.shadow.custom_hex.clone(),
        "shadow.glow" => on_off(cfg.shadow.glow),
        "layout.alignment" => format!("{:?}", cfg.layout.alignment),
        "layout.edge" => format!("{:?}", cfg.layout.edge),
        "layout.floating_dock" => on_off(cfg.layout.floating_dock),
        "layout.dock_distance" => format!("{} px", cfg.layout.dock_distance),
        "layout.size_preset" => match cfg.layout.size_preset {
            SizePreset::Standard => "Standard (40 px)".into(),
            SizePreset::Compact => "Compact (32 px)".into(),
            SizePreset::Tablet => "Tablet (48 px)".into(),
        },
        "layout.ui_scale" => format!("{}%", cfg.layout.ui_scale),
        "layout.icon_size" => format!("{} px", cfg.layout.icon_size),
        "layout.app_spacing" => format!("{} px", cfg.layout.app_spacing),
        "layout.show_dividers" => on_off(cfg.layout.show_dividers),
        "layout.locked" => on_off(cfg.layout.locked),
        "layout.auto_hide" => format!("{:?}", cfg.layout.auto_hide),
        "layout.reveal_delay_ms" => format!("{} ms", cfg.layout.reveal_delay_ms),
        "layout.edge_glow_pulse" => on_off(cfg.layout.edge_glow_pulse),
        "layout.hidden_indicator_line" => on_off(cfg.layout.hidden_indicator_line),
        "layout.amber_attention" => on_off(cfg.layout.amber_attention),
        "layout.smart_reveal" => on_off(cfg.layout.smart_reveal),
        "layout.show_app_labels" => on_off(cfg.layout.show_app_labels),
        "layout.label_max_width" => format!("{} px", cfg.layout.label_max_width),
        "taskbar.combine_mode" => format!("{:?}", cfg.taskbar.combine_mode),
        "taskbar.show_desktop_button" => on_off(cfg.taskbar.show_desktop_button),
        "taskbar.notification_badges" => on_off(cfg.taskbar.notification_badges),
        "taskbar.progress_bars" => on_off(cfg.taskbar.progress_bars),
        "taskbar.icon_flashing" => on_off(cfg.taskbar.icon_flashing),
        "taskbar.recycle_bin_drop" => on_off(cfg.taskbar.recycle_bin_drop),
        "calm_mode" => on_off(cfg.calm_mode),
        "start_search.search_mode" => format!("{:?}", cfg.start_search.search_mode),
        "start_search.weather_badge" => on_off(cfg.start_search.weather_badge),
        "start_search.day_badge" => on_off(cfg.start_search.day_badge),
        "start_search.start_style" => format!("{:?}", cfg.start_search.start_style),
        "widgets.enabled" => on_off(cfg.widgets.enabled),
        "widgets.lunar_calendar" => on_off(cfg.widgets.lunar_calendar),
        "widgets.weather_enabled" => on_off(cfg.widgets.weather_enabled),
        "widgets.system_enabled" => on_off(cfg.widgets.system_enabled),
        "widgets.calendar_enabled" => on_off(cfg.widgets.calendar_enabled),
        "widgets.rss_enabled" => on_off(cfg.widgets.rss_enabled),
        "widgets.todo_enabled" => on_off(cfg.widgets.todo_enabled),
        "pill.enabled" => on_off(cfg.pill.enabled),
        "pill.resting_state" => format!("{:?}", cfg.pill.resting_state),
        "clipboard.enabled" => on_off(cfg.clipboard.enabled),
        "clipboard.max_items" => format!("{}", cfg.clipboard.max_items),
        "clipboard.encrypt_at_rest" => on_off(cfg.clipboard.encrypt_at_rest),
        "clipboard.skip_secrets" => on_off(cfg.clipboard.skip_secrets),
        "clipboard.ocr_enabled" => on_off(cfg.clipboard.ocr_enabled),
        "clipboard.qr_enabled" => on_off(cfg.clipboard.qr_enabled),
        "accessibility.animations_enabled" => on_off(cfg.accessibility.animations_enabled),
        "accessibility.reduced_motion" => on_off(cfg.accessibility.reduced_motion),
        "accessibility.high_contrast_override" => on_off(cfg.accessibility.high_contrast_override),
        "accessibility.rtl_override" => format!("{:?}", cfg.accessibility.rtl_override),
        "language" => cfg.language.clone(),
        _ => "Active".into(),
    }
}

/// Returns normalized `0..=100` slider position if `key` is a numeric slider.
pub(crate) fn setting_slider_value(cfg: &Config, key: &str) -> Option<u8> {
    match key {
        "appearance.tint_strength" => Some(
            ((cfg.appearance.tint_strength.saturating_sub(30)) as u16 * 100 / 65).min(100) as u8,
        ),
        "appearance.bar_opacity" => Some(cfg.appearance.bar_opacity.min(100)),
        "appearance.corner_roundness" => Some(cfg.appearance.corner_roundness.min(100)),
        "shadow.strength" => Some(cfg.shadow.strength.min(100)),
        "shadow.roundness" => Some(cfg.shadow.roundness.min(100)),
        "shadow.spread_percent" => {
            Some(((cfg.shadow.spread_percent.saturating_sub(25)) * 100 / 195).min(100) as u8)
        }
        "shadow.offset_percent" => {
            Some(((cfg.shadow.offset_percent + 100) * 100 / 350).clamp(0, 100) as u8)
        }
        "layout.dock_distance" => Some((cfg.layout.dock_distance as u16 * 100 / 24).min(100) as u8),
        "layout.ui_scale" => {
            Some(((cfg.layout.ui_scale.saturating_sub(70)) * 100 / 80).min(100) as u8)
        }
        "layout.icon_size" => {
            Some(((cfg.layout.icon_size.saturating_sub(16)) as u16 * 100 / 16).min(100) as u8)
        }
        "layout.label_max_width" => {
            Some(((cfg.layout.label_max_width.saturating_sub(48)) * 100 / 112).min(100) as u8)
        }
        "layout.reveal_delay_ms" => {
            Some((cfg.layout.reveal_delay_ms as u32 * 100 / 1000).min(100) as u8)
        }
        "clipboard.max_items" => {
            Some(((cfg.clipboard.max_items.saturating_sub(5)) as u32 * 100 / 495).min(100) as u8)
        }
        _ => None,
    }
}

/// Applies an interactive click (with optional normalized horizontal ratio for
/// sliders) to `key` on `cfg`. Returns `true` if `cfg` changed.
pub(crate) fn apply_setting_interaction(cfg: &mut Config, key: &str, ratio_0_1: f32) -> bool {
    let r = ratio_0_1.clamp(0.0, 1.0);
    match key {
        // Sliders
        "appearance.tint_strength" => {
            cfg.appearance.tint_strength = (30.0 + r * 65.0).round() as u8
        }
        "appearance.bar_opacity" => cfg.appearance.bar_opacity = (r * 100.0).round() as u8,
        "appearance.corner_roundness" => {
            cfg.appearance.corner_roundness = (r * 100.0).round() as u8
        }
        "shadow.strength" => cfg.shadow.strength = (r * 100.0).round() as u8,
        "shadow.roundness" => cfg.shadow.roundness = (r * 100.0).round() as u8,
        "shadow.spread_percent" => cfg.shadow.spread_percent = (25.0 + r * 195.0).round() as u16,
        "shadow.offset_percent" => cfg.shadow.offset_percent = (-100.0 + r * 350.0).round() as i16,
        "layout.dock_distance" => cfg.layout.dock_distance = (r * 24.0).round() as u8,
        "layout.ui_scale" => cfg.layout.ui_scale = (70.0 + r * 80.0).round() as u16,
        "layout.icon_size" => cfg.layout.icon_size = (16.0 + r * 16.0).round() as u8,
        "layout.label_max_width" => cfg.layout.label_max_width = (48.0 + r * 112.0).round() as u16,
        "layout.reveal_delay_ms" => cfg.layout.reveal_delay_ms = (r * 1000.0).round() as u16,
        "clipboard.max_items" => cfg.clipboard.max_items = (5.0 + r * 495.0).round() as u16,

        // Booleans
        "appearance.app_icon_tint" => cfg.appearance.app_icon_tint = !cfg.appearance.app_icon_tint,
        "shadow.glow" => cfg.shadow.glow = !cfg.shadow.glow,
        "layout.floating_dock" => cfg.layout.floating_dock = !cfg.layout.floating_dock,
        "layout.show_dividers" => cfg.layout.show_dividers = !cfg.layout.show_dividers,
        "layout.locked" => cfg.layout.locked = !cfg.layout.locked,
        "layout.edge_glow_pulse" => cfg.layout.edge_glow_pulse = !cfg.layout.edge_glow_pulse,
        "layout.hidden_indicator_line" => {
            cfg.layout.hidden_indicator_line = !cfg.layout.hidden_indicator_line
        }
        "layout.amber_attention" => cfg.layout.amber_attention = !cfg.layout.amber_attention,
        "layout.smart_reveal" => cfg.layout.smart_reveal = !cfg.layout.smart_reveal,
        "layout.show_app_labels" => cfg.layout.show_app_labels = !cfg.layout.show_app_labels,
        "taskbar.show_desktop_button" => {
            cfg.taskbar.show_desktop_button = !cfg.taskbar.show_desktop_button
        }
        "taskbar.notification_badges" => {
            cfg.taskbar.notification_badges = !cfg.taskbar.notification_badges
        }
        "taskbar.progress_bars" => cfg.taskbar.progress_bars = !cfg.taskbar.progress_bars,
        "taskbar.icon_flashing" => cfg.taskbar.icon_flashing = !cfg.taskbar.icon_flashing,
        "taskbar.recycle_bin_drop" => cfg.taskbar.recycle_bin_drop = !cfg.taskbar.recycle_bin_drop,
        "calm_mode" => cfg.calm_mode = !cfg.calm_mode,
        "start_search.weather_badge" => {
            cfg.start_search.weather_badge = !cfg.start_search.weather_badge
        }
        "start_search.day_badge" => cfg.start_search.day_badge = !cfg.start_search.day_badge,
        "widgets.enabled" => cfg.widgets.enabled = !cfg.widgets.enabled,
        "widgets.lunar_calendar" => cfg.widgets.lunar_calendar = !cfg.widgets.lunar_calendar,
        "widgets.weather_enabled" => cfg.widgets.weather_enabled = !cfg.widgets.weather_enabled,
        "widgets.system_enabled" => cfg.widgets.system_enabled = !cfg.widgets.system_enabled,
        "widgets.calendar_enabled" => cfg.widgets.calendar_enabled = !cfg.widgets.calendar_enabled,
        "widgets.rss_enabled" => cfg.widgets.rss_enabled = !cfg.widgets.rss_enabled,
        "widgets.todo_enabled" => cfg.widgets.todo_enabled = !cfg.widgets.todo_enabled,
        "pill.enabled" => cfg.pill.enabled = !cfg.pill.enabled,
        "clipboard.enabled" => cfg.clipboard.enabled = !cfg.clipboard.enabled,
        "clipboard.encrypt_at_rest" => {
            cfg.clipboard.encrypt_at_rest = !cfg.clipboard.encrypt_at_rest
        }
        "clipboard.skip_secrets" => cfg.clipboard.skip_secrets = !cfg.clipboard.skip_secrets,
        "clipboard.ocr_enabled" => cfg.clipboard.ocr_enabled = !cfg.clipboard.ocr_enabled,
        "clipboard.qr_enabled" => cfg.clipboard.qr_enabled = !cfg.clipboard.qr_enabled,
        "accessibility.animations_enabled" => {
            cfg.accessibility.animations_enabled = !cfg.accessibility.animations_enabled
        }
        "accessibility.reduced_motion" => {
            cfg.accessibility.reduced_motion = !cfg.accessibility.reduced_motion
        }
        "accessibility.high_contrast_override" => {
            cfg.accessibility.high_contrast_override = !cfg.accessibility.high_contrast_override
        }

        // Enum cycles
        "appearance.theme" => {
            cfg.appearance.theme = match cfg.appearance.theme {
                ConfigTheme::Dark => ConfigTheme::Light,
                ConfigTheme::Light => ConfigTheme::System,
                ConfigTheme::System => ConfigTheme::Dark,
            };
        }
        "appearance.backdrop" => {
            cfg.appearance.backdrop = match cfg.appearance.backdrop {
                BackdropMode::Live => BackdropMode::Acrylic,
                BackdropMode::Acrylic => BackdropMode::Mica,
                BackdropMode::Mica => BackdropMode::Wallpaper,
                BackdropMode::Wallpaper => BackdropMode::Solid,
                BackdropMode::Solid => BackdropMode::Live,
            };
        }
        "appearance.border_mode" => {
            cfg.appearance.border_mode = match cfg.appearance.border_mode {
                ConfigBorderMode::Off => ConfigBorderMode::Normal,
                ConfigBorderMode::Normal => ConfigBorderMode::Clear,
                ConfigBorderMode::Clear => ConfigBorderMode::Off,
            };
        }
        "appearance.border_color_mode" => {
            cfg.appearance.border_color_mode = match cfg.appearance.border_color_mode {
                ColorSourceMode::Default => ColorSourceMode::Accent,
                ColorSourceMode::Accent => ColorSourceMode::Custom,
                ColorSourceMode::Custom => ColorSourceMode::Default,
            };
        }
        "appearance.accent_mode" => {
            cfg.appearance.accent_mode = match cfg.appearance.accent_mode {
                AccentMode::Wallpaper => AccentMode::Windows,
                AccentMode::Windows => AccentMode::Custom,
                AccentMode::Custom => AccentMode::Wallpaper,
            };
        }
        "appearance.indicator_style" => {
            cfg.appearance.indicator_style = match cfg.appearance.indicator_style {
                IndicatorStyle::Dots => IndicatorStyle::Lines,
                IndicatorStyle::Lines => IndicatorStyle::Pill,
                IndicatorStyle::Pill => IndicatorStyle::Glow,
                IndicatorStyle::Glow => IndicatorStyle::None,
                IndicatorStyle::None => IndicatorStyle::Dots,
            };
        }
        "shadow.color_mode" => {
            cfg.shadow.color_mode = match cfg.shadow.color_mode {
                ConfigShadowColor::Black => ConfigShadowColor::Accent,
                ConfigShadowColor::Accent => ConfigShadowColor::Custom,
                ConfigShadowColor::Custom => ConfigShadowColor::Black,
            };
        }
        "layout.alignment" => {
            cfg.layout.alignment = match cfg.layout.alignment {
                BarAlignment::Center => BarAlignment::Left,
                BarAlignment::Left => BarAlignment::Center,
            };
        }
        "layout.edge" => {
            cfg.layout.edge = match cfg.layout.edge {
                DockEdge::Bottom => DockEdge::Top,
                DockEdge::Top => DockEdge::Left,
                DockEdge::Left => DockEdge::Right,
                DockEdge::Right => DockEdge::Bottom,
            };
        }
        "layout.size_preset" => {
            cfg.layout.size_preset = match cfg.layout.size_preset {
                SizePreset::Standard => SizePreset::Compact,
                SizePreset::Compact => SizePreset::Tablet,
                SizePreset::Tablet => SizePreset::Standard,
            };
        }
        "layout.auto_hide" => {
            cfg.layout.auto_hide = match cfg.layout.auto_hide {
                AutoHideMode::Never => AutoHideMode::WhenInWay,
                AutoHideMode::WhenInWay => AutoHideMode::Always,
                AutoHideMode::Always => AutoHideMode::Never,
            };
        }
        "taskbar.combine_mode" => {
            cfg.taskbar.combine_mode = match cfg.taskbar.combine_mode {
                CombineMode::Always => CombineMode::ShowAll,
                CombineMode::ShowAll => CombineMode::WhenFull,
                CombineMode::WhenFull => CombineMode::Never,
                CombineMode::Never => CombineMode::Always,
            };
        }
        "start_search.search_mode" => {
            cfg.start_search.search_mode = match cfg.start_search.search_mode {
                SearchMode::Hidden => SearchMode::IconOnly,
                SearchMode::IconOnly => SearchMode::SearchBox,
                SearchMode::SearchBox => SearchMode::Hidden,
            };
        }
        "start_search.start_style" => {
            cfg.start_search.start_style = match cfg.start_search.start_style {
                StartStyle::AppMark => StartStyle::Squares,
                StartStyle::Squares => StartStyle::CustomPicture,
                StartStyle::CustomPicture => StartStyle::Hidden,
                StartStyle::Hidden => StartStyle::AppMark,
            };
        }
        "pill.resting_state" => {
            cfg.pill.resting_state = match cfg.pill.resting_state {
                PillRestingState::Greeting => PillRestingState::Date,
                PillRestingState::Date => PillRestingState::Weather,
                PillRestingState::Weather => PillRestingState::OwnWords,
                PillRestingState::OwnWords => PillRestingState::Dot,
                PillRestingState::Dot => PillRestingState::Nothing,
                PillRestingState::Nothing => PillRestingState::Greeting,
            };
        }
        "accessibility.rtl_override" => {
            cfg.accessibility.rtl_override = match cfg.accessibility.rtl_override {
                RtlOverride::Auto => RtlOverride::Ltr,
                RtlOverride::Ltr => RtlOverride::Rtl,
                RtlOverride::Rtl => RtlOverride::Auto,
            };
        }
        "language" => {
            let idx = SUPPORTED_LANGUAGES
                .iter()
                .position(|&c| c.eq_ignore_ascii_case(&cfg.language))
                .unwrap_or(0);
            cfg.language = SUPPORTED_LANGUAGES[(idx + 1) % SUPPORTED_LANGUAGES.len()].to_string();
        }
        _ => return false,
    }
    let _ = cfg.repair();
    true
}

pub(crate) fn reset_page(cfg: &mut Config, page: SettingsPage) {
    let _ = cfg.reset(keys_of(page));
}

pub(crate) fn page_from_slug(slug: &str) -> SettingsPage {
    match slug {
        "look" | "appearance" => SettingsPage::Appearance,
        "layout" => SettingsPage::Layout,
        "taskbar" => SettingsPage::Taskbar,
        "applications" => SettingsPage::Applications,
        "multitasking" => SettingsPage::Multitasking,
        "start" | "start_search" => SettingsPage::StartAndSearch,
        "widgets" => SettingsPage::Widgets,
        "system" => SettingsPage::System,
        "personalization" => SettingsPage::Personalization,
        "stickers" => SettingsPage::Stickers,
        "profiles" => SettingsPage::Profiles,
        "accessibility" => SettingsPage::Accessibility,
        "language" => SettingsPage::Language,
        "privacy" => SettingsPage::PrivacyAndSecurity,
        "advanced" => SettingsPage::Advanced,
        _ => SettingsPage::Appearance,
    }
}

fn on_off(v: bool) -> String {
    if v { "On".into() } else { "Off".into() }
}
