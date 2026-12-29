//! Settings page catalog, key completeness mapping, search, and default lookup.

use crate::config::Config;
use crate::search::fuzzy_score;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    Appearance,
    Layout,
    Taskbar,
    Applications,
    Multitasking,
    StartAndSearch,
    Widgets,
    System,
    Personalization,
    Stickers,
    Profiles,
    Accessibility,
    Language,
    PrivacyAndSecurity,
    Advanced,
}

impl SettingsPage {
    pub const ALL: &'static [SettingsPage] = &[
        Self::Appearance,
        Self::Layout,
        Self::Taskbar,
        Self::Applications,
        Self::Multitasking,
        Self::StartAndSearch,
        Self::Widgets,
        Self::System,
        Self::Personalization,
        Self::Stickers,
        Self::Profiles,
        Self::Accessibility,
        Self::Language,
        Self::PrivacyAndSecurity,
        Self::Advanced,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Layout => "layout",
            Self::Taskbar => "taskbar",
            Self::Applications => "applications",
            Self::Multitasking => "multitasking",
            Self::StartAndSearch => "start_search",
            Self::Widgets => "widgets",
            Self::System => "system",
            Self::Personalization => "personalization",
            Self::Stickers => "stickers",
            Self::Profiles => "profiles",
            Self::Accessibility => "accessibility",
            Self::Language => "language",
            Self::PrivacyAndSecurity => "privacy",
            Self::Advanced => "advanced",
        }
    }

    pub const fn title_key(self) -> &'static str {
        match self {
            Self::Appearance => "settings.page.appearance",
            Self::Layout => "settings.page.layout",
            Self::Taskbar => "settings.page.taskbar",
            Self::Applications => "settings.page.applications",
            Self::Multitasking => "settings.page.multitasking",
            Self::StartAndSearch => "settings.page.start_search",
            Self::Widgets => "settings.page.widgets",
            Self::System => "settings.page.system",
            Self::Personalization => "settings.page.personalization",
            Self::Stickers => "settings.page.stickers",
            Self::Profiles => "settings.page.profiles",
            Self::Accessibility => "settings.page.accessibility",
            Self::Language => "settings.page.language",
            Self::PrivacyAndSecurity => "settings.page.privacy",
            Self::Advanced => "settings.page.advanced",
        }
    }
}

/// Returns every user-editable dotted configuration key belonging to `page`.
/// Every returned key MUST resolve to a non-null default inside `Config::default()`.
pub fn keys_of(page: SettingsPage) -> &'static [&'static str] {
    match page {
        SettingsPage::Appearance => &[
            "appearance.theme",
            "appearance.backdrop",
            "appearance.tint_strength",
            "appearance.bar_opacity",
            "appearance.surface_color",
            "appearance.corner_roundness",
            "appearance.border_mode",
            "appearance.border_thickness",
            "appearance.border_color_mode",
            "appearance.border_custom_hex",
            "appearance.accent_mode",
            "appearance.accent_custom_hex",
            "appearance.app_icon_tint",
            "appearance.indicator_style",
            "appearance.app_color_overrides",
            "shadow.strength",
            "shadow.roundness",
            "shadow.spread_percent",
            "shadow.offset_percent",
            "shadow.color_mode",
            "shadow.custom_hex",
            "shadow.glow",
        ],
        SettingsPage::Layout => &[
            "layout.alignment",
            "layout.edge",
            "layout.floating_dock",
            "layout.dock_distance",
            "layout.united_strip",
            "layout.size_mode",
            "layout.size_preset",
            "layout.ui_scale",
            "layout.icon_size",
            "layout.app_spacing",
            "layout.show_dividers",
            "layout.group_start_search_tag",
            "layout.group_apps_stacks",
            "layout.group_utilities",
            "layout.locked",
            "layout.zone_order",
            "layout.show_app_labels",
            "layout.label_max_width",
        ],
        SettingsPage::Taskbar => &[
            "layout.auto_hide",
            "layout.reveal_delay_ms",
            "layout.edge_glow_pulse",
            "layout.hidden_indicator_line",
            "layout.amber_attention",
            "layout.smart_reveal",
            "taskbar.show_desktop_button",
            "taskbar.scroll_on_bar",
            "taskbar.scroll_on_icon",
            "taskbar.scroll_on_volume",
            "taskbar.notification_badges",
            "taskbar.progress_bars",
            "taskbar.icon_flashing",
            "taskbar.recycle_bin_drop",
            "calm_mode",
        ],
        SettingsPage::Applications => &[
            "taskbar.combine_mode",
            "taskbar.middle_click",
            "pinned_apps",
            "app_folders",
        ],
        SettingsPage::Multitasking => &["monitors", "desktops"],
        SettingsPage::StartAndSearch => &[
            "start_search.search_mode",
            "start_search.search_highlights",
            "start_search.weather_badge",
            "start_search.day_badge",
            "start_search.start_style",
            "start_search.start_custom_picture",
            "start_search.start_position",
            "start_search.start_size",
            "start_search.search_engine",
            "start_search.custom_search_url",
            "start_search.local_file_search",
        ],
        SettingsPage::Widgets => &[
            "widgets.enabled",
            "widgets.weather_enabled",
            "widgets.hourly_enabled",
            "widgets.system_enabled",
            "widgets.calendar_enabled",
            "widgets.news_enabled",
            "widgets.rss_enabled",
            "widgets.todo_enabled",
            "widgets.screen_time_enabled",
            "widgets.lunar_calendar",
            "widgets.card_order",
            "widgets.rss_feeds",
        ],
        SettingsPage::System => &[
            "system.cpu_monitor",
            "system.ram_monitor",
            "system.gpu_monitor",
            "system.net_monitor",
            "system.audio_quick_swap",
            "system.tray_overflow",
            "system.pinned_tray_icons",
            "system.hidden_tray_icons",
            "system.tray_order",
            "pill.enabled",
            "pill.resting_state",
            "pill.own_words",
            "pill.lyrics_enabled",
            "pill.album_tint",
            "pill.marquee",
            "pill.progress_line",
            "pill.download_alerts",
            "pill.screenshot_previews",
            "pill.lock_key_hints",
            "pill.audio_device_hints",
        ],
        SettingsPage::Personalization => &[
            "personalization.tag_enabled",
            "personalization.tag_text",
            "personalization.tag_emoji",
            "personalization.tag_color",
        ],
        SettingsPage::Stickers => &["stickers"],
        SettingsPage::Profiles => &["active_profile", "profiles"],
        SettingsPage::Accessibility => &[
            "accessibility.animations_enabled",
            "accessibility.reduced_motion",
            "accessibility.high_contrast_override",
            "accessibility.keyboard_nav",
            "accessibility.screen_reader_hints",
            "accessibility.touch_inertia",
            "accessibility.osk_avoidance",
            "accessibility.rtl_override",
        ],
        SettingsPage::Language => &["language"],
        SettingsPage::PrivacyAndSecurity => &[
            "clipboard.enabled",
            "clipboard.max_items",
            "clipboard.encrypt_at_rest",
            "clipboard.skip_secrets",
            "clipboard.ocr_enabled",
            "clipboard.qr_enabled",
            "pill.twofa_auto_copy",
            "privacy.safe_mode_default",
            "privacy.crash_guard_enabled",
            "privacy.crash_guard_threshold",
            "privacy.crash_guard_window_s",
        ],
        SettingsPage::Advanced => &[
            "advanced.log_level",
            "advanced.debug_metrics",
            "advanced.config_backup_count",
        ],
    }
}

/// Configuration keys intentionally kept out of user-resettable page forms
/// (schema/internal/safety-locked fields).
pub fn stays() -> &'static [&'static str] {
    &["schema_version", "advanced.updater_disabled"]
}

/// Descriptor returned by [`search_settings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingHit {
    pub page: SettingsPage,
    pub key: &'static str,
    pub score: i32,
}

/// Searches all registered settings across all 15 pages using fuzzy matching.
pub fn search_settings(query: &str) -> Vec<SettingHit> {
    let q = query.trim();
    let mut hits = Vec::new();
    for &page in SettingsPage::ALL {
        for &key in keys_of(page) {
            if q.is_empty() {
                hits.push(SettingHit {
                    page,
                    key,
                    score: 0,
                });
            } else {
                let hay = format!("{} {}", page.slug(), key.replace(['.', '_'], " "));
                if let Some(score) = fuzzy_score(q, &hay) {
                    hits.push(SettingHit { page, key, score });
                }
            }
        }
    }
    hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.key.cmp(b.key)));
    hits
}

/// Collects every dotted leaf/collection key from `Config::default()` for
/// completeness tests.
pub fn collect_config_keys(cfg: &Config) -> Vec<String> {
    let Ok(val) = serde_json::to_value(cfg) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let serde_json::Value::Object(map) = val {
        for (k, v) in map {
            match v {
                serde_json::Value::Object(sub) if !sub.is_empty() => {
                    for sk in sub.keys() {
                        out.push(format!("{k}.{sk}"));
                    }
                }
                _ => out.push(k),
            }
        }
    }
    out.sort();
    out
}

/// Checks whether a dotted key exists with a non-null default inside `Config`.
pub fn default_value_is_non_null(key: &str) -> bool {
    let Ok(defaults) = serde_json::to_value(Config::default()) else {
        return false;
    };
    matches!(
        crate::config::json_get_path(&defaults, key),
        Some(v) if !v.is_null()
    )
}
