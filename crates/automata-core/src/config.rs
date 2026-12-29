//! Centralized TOML/JSON configuration, per-value lenient parsing, validation,
//! repair, reset, migration, and unknown-key preservation for VOLATILE.

use std::collections::BTreeMap;

use automata_shapes::{Color, Edge, ShadowColorMode, ShadowSpec};
use serde::{Deserialize, Serialize};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigTheme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackdropMode {
    #[default]
    Live,
    Acrylic,
    Mica,
    Wallpaper,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigBorderMode {
    Off,
    #[default]
    Normal,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSourceMode {
    #[default]
    Default,
    Accent,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentMode {
    #[default]
    Wallpaper,
    Windows,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndicatorStyle {
    #[default]
    Dots,
    Lines,
    Pill,
    Glow,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigShadowColor {
    #[default]
    Black,
    Accent,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarAlignment {
    #[default]
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockEdge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl From<DockEdge> for Edge {
    fn from(value: DockEdge) -> Self {
        match value {
            DockEdge::Bottom => Edge::Bottom,
            DockEdge::Top => Edge::Top,
            DockEdge::Left => Edge::Left,
            DockEdge::Right => Edge::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitedStripMode {
    #[default]
    Off,
    WhenMaximized,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    #[default]
    Auto,
    Desktop,
    Tablet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizePreset {
    #[default]
    Standard,
    Compact,
    Tablet,
}

impl SizePreset {
    /// Returns `(bar_height, icon_slot, spacing_metric)` in DIPs.
    pub const fn metrics(self) -> (f32, f32, f32) {
        match self {
            Self::Standard => (40.0, 46.0, 42.0),
            Self::Compact => (32.0, 38.0, 34.0),
            Self::Tablet => (48.0, 54.0, 50.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoHideMode {
    #[default]
    Never,
    WhenInWay,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombineMode {
    #[default]
    Always,
    ShowAll,
    WhenFull,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorFilterMode {
    #[default]
    Everywhere,
    MainAndOwn,
    OnlyItsOwn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MiddleClickAction {
    #[default]
    NewWindow,
    CloseWindow,
    MinimizeWindow,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollAction {
    #[default]
    Volume,
    Desktops,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    Hidden,
    IconOnly,
    #[default]
    SearchBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartStyle {
    #[default]
    AppMark,
    Squares,
    CustomPicture,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartPosition {
    #[default]
    AtButton,
    AtPill,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartSize {
    Small,
    #[default]
    Normal,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Bing,
    Google,
    Brave,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillRestingState {
    #[default]
    Greeting,
    Date,
    Weather,
    OwnWords,
    Dot,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtlOverride {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickerKind {
    #[default]
    Preset,
    Emoji,
    Text,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickerStyle {
    Bare,
    #[default]
    Pill,
    Circle,
    Badge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickerAnchor {
    ByStart,
    #[default]
    EndOfApps,
    ByClock,
    OnPill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileTrigger {
    #[default]
    Manual,
    Gaming,
    FocusApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub theme: ConfigTheme,
    pub backdrop: BackdropMode,
    pub tint_strength: u8,
    pub bar_opacity: u8,
    pub surface_color: String,
    pub corner_roundness: u8,
    pub border_mode: ConfigBorderMode,
    pub border_thickness: f32,
    pub border_color_mode: ColorSourceMode,
    pub border_custom_hex: String,
    pub accent_mode: AccentMode,
    pub accent_custom_hex: String,
    pub app_icon_tint: bool,
    pub indicator_style: IndicatorStyle,
    pub app_color_overrides: BTreeMap<String, String>,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: ConfigTheme::Dark,
            backdrop: BackdropMode::Live,
            tint_strength: 62,
            bar_opacity: 84,
            surface_color: "#181A20".to_string(),
            corner_roundness: 88,
            border_mode: ConfigBorderMode::Normal,
            border_thickness: 1.0,
            border_color_mode: ColorSourceMode::Default,
            border_custom_hex: "#FFFFFF".to_string(),
            accent_mode: AccentMode::Wallpaper,
            accent_custom_hex: "#4C9AFF".to_string(),
            app_icon_tint: false,
            indicator_style: IndicatorStyle::Dots,
            app_color_overrides: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowConfig {
    pub strength: u8,
    pub roundness: u8,
    pub spread_percent: u16,
    pub offset_percent: i16,
    pub color_mode: ConfigShadowColor,
    pub custom_hex: String,
    pub glow: bool,
}

impl Default for ShadowConfig {
    fn default() -> Self {
        Self {
            strength: 45,
            roundness: 100,
            spread_percent: 100,
            offset_percent: 100,
            color_mode: ConfigShadowColor::Black,
            custom_hex: "#4C9AFF".to_string(),
            glow: false,
        }
    }
}

impl ShadowConfig {
    pub fn to_spec(&self) -> ShadowSpec {
        ShadowSpec {
            strength: self.strength,
            roundness: self.roundness,
            spread_percent: self.spread_percent,
            offset_percent: self.offset_percent,
            color_mode: match self.color_mode {
                ConfigShadowColor::Black => ShadowColorMode::Black,
                ConfigShadowColor::Accent => ShadowColorMode::Accent,
                ConfigShadowColor::Custom => ShadowColorMode::Custom,
            },
            custom_hex: Color::from_hex(&self.custom_hex),
            glow: self.glow,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub alignment: BarAlignment,
    pub edge: DockEdge,
    pub floating_dock: bool,
    pub dock_distance: u8,
    pub united_strip: UnitedStripMode,
    pub size_mode: SizeMode,
    pub size_preset: SizePreset,
    pub ui_scale: u16,
    pub icon_size: u8,
    pub app_spacing: i8,
    pub show_dividers: bool,
    pub group_start_search_tag: bool,
    pub group_apps_stacks: bool,
    pub group_utilities: bool,
    pub locked: bool,
    pub zone_order: Vec<String>,
    pub auto_hide: AutoHideMode,
    pub reveal_delay_ms: u16,
    pub edge_glow_pulse: bool,
    pub hidden_indicator_line: bool,
    pub amber_attention: bool,
    pub smart_reveal: bool,
    pub show_app_labels: bool,
    pub label_max_width: u16,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            alignment: BarAlignment::Center,
            edge: DockEdge::Bottom,
            floating_dock: true,
            dock_distance: 8,
            united_strip: UnitedStripMode::Off,
            size_mode: SizeMode::Auto,
            size_preset: SizePreset::Standard,
            ui_scale: 100,
            icon_size: 22,
            app_spacing: 2,
            show_dividers: true,
            group_start_search_tag: true,
            group_apps_stacks: true,
            group_utilities: true,
            locked: false,
            zone_order: vec![
                "left".to_string(),
                "middle".to_string(),
                "right".to_string(),
            ],
            auto_hide: AutoHideMode::Never,
            reveal_delay_ms: 140,
            edge_glow_pulse: true,
            hidden_indicator_line: true,
            amber_attention: true,
            smart_reveal: true,
            show_app_labels: false,
            label_max_width: 96,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarConfig {
    pub combine_mode: CombineMode,
    pub middle_click: MiddleClickAction,
    pub show_desktop_button: bool,
    pub scroll_on_bar: ScrollAction,
    pub scroll_on_icon: bool,
    pub scroll_on_volume: bool,
    pub notification_badges: bool,
    pub progress_bars: bool,
    pub icon_flashing: bool,
    pub recycle_bin_drop: bool,
}

impl Default for TaskbarConfig {
    fn default() -> Self {
        Self {
            combine_mode: CombineMode::Always,
            middle_click: MiddleClickAction::NewWindow,
            show_desktop_button: true,
            scroll_on_bar: ScrollAction::Volume,
            scroll_on_icon: true,
            scroll_on_volume: true,
            notification_badges: true,
            progress_bars: true,
            icon_flashing: true,
            recycle_bin_drop: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartSearchConfig {
    pub search_mode: SearchMode,
    pub search_highlights: bool,
    pub weather_badge: bool,
    pub day_badge: bool,
    pub start_style: StartStyle,
    pub start_custom_picture: String,
    pub start_position: StartPosition,
    pub start_size: StartSize,
    pub search_engine: SearchEngine,
    pub custom_search_url: String,
    pub local_file_search: bool,
}

impl Default for StartSearchConfig {
    fn default() -> Self {
        Self {
            search_mode: SearchMode::SearchBox,
            search_highlights: false,
            weather_badge: true,
            day_badge: true,
            start_style: StartStyle::AppMark,
            start_custom_picture: String::new(),
            start_position: StartPosition::AtButton,
            start_size: StartSize::Normal,
            search_engine: SearchEngine::DuckDuckGo,
            custom_search_url: String::new(),
            local_file_search: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PillConfig {
    pub enabled: bool,
    pub resting_state: PillRestingState,
    pub own_words: String,
    pub lyrics_enabled: bool,
    pub album_tint: bool,
    pub marquee: bool,
    pub progress_line: bool,
    pub twofa_auto_copy: bool,
    pub download_alerts: bool,
    pub screenshot_previews: bool,
    pub lock_key_hints: bool,
    pub audio_device_hints: bool,
}

impl Default for PillConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            resting_state: PillRestingState::Greeting,
            own_words: String::new(),
            lyrics_enabled: false,
            album_tint: true,
            marquee: true,
            progress_line: true,
            twofa_auto_copy: false,
            download_alerts: true,
            screenshot_previews: true,
            lock_key_hints: true,
            audio_device_hints: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetsConfig {
    pub enabled: bool,
    pub weather_enabled: bool,
    pub hourly_enabled: bool,
    pub system_enabled: bool,
    pub calendar_enabled: bool,
    pub news_enabled: bool,
    pub rss_enabled: bool,
    pub todo_enabled: bool,
    pub screen_time_enabled: bool,
    pub lunar_calendar: bool,
    pub card_order: Vec<String>,
    pub rss_feeds: Vec<String>,
}

impl Default for WidgetsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            weather_enabled: true,
            hourly_enabled: true,
            system_enabled: true,
            calendar_enabled: true,
            news_enabled: false,
            rss_enabled: true,
            todo_enabled: true,
            screen_time_enabled: false,
            lunar_calendar: false,
            card_order: vec![
                "weather".to_string(),
                "hourly".to_string(),
                "system".to_string(),
                "calendar".to_string(),
                "rss".to_string(),
                "todo".to_string(),
                "screen_time".to_string(),
            ],
            rss_feeds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemConfig {
    pub cpu_monitor: bool,
    pub ram_monitor: bool,
    pub gpu_monitor: bool,
    pub net_monitor: bool,
    pub audio_quick_swap: bool,
    pub tray_overflow: bool,
    pub pinned_tray_icons: Vec<String>,
    pub hidden_tray_icons: Vec<String>,
    pub tray_order: Vec<String>,
}

impl Default for SystemConfig {
    fn default() -> Self {
        Self {
            cpu_monitor: false,
            ram_monitor: false,
            gpu_monitor: false,
            net_monitor: false,
            audio_quick_swap: true,
            tray_overflow: true,
            pinned_tray_icons: Vec::new(),
            hidden_tray_icons: Vec::new(),
            tray_order: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    pub enabled: bool,
    pub max_items: u16,
    pub encrypt_at_rest: bool,
    pub skip_secrets: bool,
    pub ocr_enabled: bool,
    pub qr_enabled: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_items: 50,
            encrypt_at_rest: true,
            skip_secrets: true,
            ocr_enabled: true,
            qr_enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonalizationConfig {
    pub tag_enabled: bool,
    pub tag_text: String,
    pub tag_emoji: String,
    pub tag_color: String,
}

impl Default for PersonalizationConfig {
    fn default() -> Self {
        Self {
            tag_enabled: false,
            tag_text: String::new(),
            tag_emoji: "✨".to_string(),
            tag_color: "#4C9AFF".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccessibilityConfig {
    pub animations_enabled: bool,
    pub reduced_motion: bool,
    pub high_contrast_override: bool,
    pub keyboard_nav: bool,
    pub screen_reader_hints: bool,
    pub touch_inertia: bool,
    pub osk_avoidance: bool,
    pub rtl_override: RtlOverride,
}

impl Default for AccessibilityConfig {
    fn default() -> Self {
        Self {
            animations_enabled: true,
            reduced_motion: false,
            high_contrast_override: false,
            keyboard_nav: true,
            screen_reader_hints: true,
            touch_inertia: true,
            osk_avoidance: true,
            rtl_override: RtlOverride::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyConfig {
    pub safe_mode_default: bool,
    pub crash_guard_enabled: bool,
    pub crash_guard_threshold: u8,
    pub crash_guard_window_s: u16,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            safe_mode_default: false,
            crash_guard_enabled: true,
            crash_guard_threshold: 3,
            crash_guard_window_s: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdvancedConfig {
    pub log_level: LogLevel,
    pub updater_disabled: bool,
    pub debug_metrics: bool,
    pub config_backup_count: u8,
}

impl Default for AdvancedConfig {
    fn default() -> Self {
        Self {
            log_level: LogLevel::Info,
            updater_disabled: true,
            debug_metrics: false,
            config_backup_count: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorConfig {
    pub id: String,
    pub enabled: bool,
    pub auto_hide: AutoHideMode,
    pub hidden_islands: Vec<String>,
    pub pinned_apps: Vec<String>,
    pub filter_mode: MonitorFilterMode,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            id: "primary".to_string(),
            enabled: true,
            auto_hide: AutoHideMode::Never,
            hidden_islands: Vec::new(),
            pinned_apps: Vec::new(),
            filter_mode: MonitorFilterMode::Everywhere,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopConfig {
    pub index: u32,
    pub label: String,
    pub color_hex: String,
    pub pinned_apps: Vec<String>,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            index: 0,
            label: "Desktop 1".to_string(),
            color_hex: "#4C9AFF".to_string(),
            pinned_apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StickerConfig {
    pub id: String,
    pub kind: StickerKind,
    pub value: String,
    pub style: StickerStyle,
    pub anchor: StickerAnchor,
    pub scale: f32,
    pub caption: String,
    pub tint_hex: String,
    pub action_target: String,
    pub order: u32,
}

impl Default for StickerConfig {
    fn default() -> Self {
        Self {
            id: "sticker-1".to_string(),
            kind: StickerKind::Preset,
            value: "sparkles".to_string(),
            style: StickerStyle::Pill,
            anchor: StickerAnchor::EndOfApps,
            scale: 1.0,
            caption: String::new(),
            tint_hex: String::new(),
            action_target: String::new(),
            order: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub name: String,
    pub trigger: ProfileTrigger,
    pub focus_apps: Vec<String>,
    pub preset: String,
    pub backdrop: Option<BackdropMode>,
    pub auto_hide: Option<AutoHideMode>,
    pub bar_opacity: Option<u8>,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            trigger: ProfileTrigger::Manual,
            focus_apps: Vec::new(),
            preset: "default".to_string(),
            backdrop: None,
            auto_hide: None,
            bar_opacity: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppFolderConfig {
    pub id: String,
    pub name: String,
    pub apps: Vec<String>,
}

impl Default for AppFolderConfig {
    fn default() -> Self {
        Self {
            id: "folder-1".to_string(),
            name: "Folder".to_string(),
            apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PinnedAppConfig {
    pub id: String,
    pub display_name: String,
    pub executable: String,
    pub color_override: String,
    pub badge_count: u32,
}

/// Root VOLATILE configuration persisted to `%APPDATA%\VOLATILE\config.toml`.
///
/// Field ordering places all scalar fields before structured `[table]` sections
/// and `[[array_of_tables]]` sections so TOML never hits `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub language: String,
    pub active_profile: String,
    pub calm_mode: bool,

    pub appearance: AppearanceConfig,
    pub shadow: ShadowConfig,
    pub layout: LayoutConfig,
    pub taskbar: TaskbarConfig,
    pub start_search: StartSearchConfig,
    pub pill: PillConfig,
    pub widgets: WidgetsConfig,
    pub system: SystemConfig,
    pub clipboard: ClipboardConfig,
    pub personalization: PersonalizationConfig,
    pub accessibility: AccessibilityConfig,
    pub privacy: PrivacyConfig,
    pub advanced: AdvancedConfig,

    pub monitors: Vec<MonitorConfig>,
    pub desktops: Vec<DesktopConfig>,
    pub stickers: Vec<StickerConfig>,
    pub profiles: Vec<ProfileConfig>,
    pub app_folders: Vec<AppFolderConfig>,
    pub pinned_apps: Vec<PinnedAppConfig>,

    #[serde(skip)]
    pub unknown_keys: BTreeMap<String, toml::Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            language: "en".to_string(),
            active_profile: "Default".to_string(),
            calm_mode: false,
            appearance: AppearanceConfig::default(),
            shadow: ShadowConfig::default(),
            layout: LayoutConfig::default(),
            taskbar: TaskbarConfig::default(),
            start_search: StartSearchConfig::default(),
            pill: PillConfig::default(),
            widgets: WidgetsConfig::default(),
            system: SystemConfig::default(),
            clipboard: ClipboardConfig::default(),
            personalization: PersonalizationConfig::default(),
            accessibility: AccessibilityConfig::default(),
            privacy: PrivacyConfig::default(),
            advanced: AdvancedConfig::default(),
            monitors: vec![MonitorConfig::default()],
            desktops: vec![DesktopConfig::default()],
            stickers: Vec::new(),
            profiles: vec![ProfileConfig::default()],
            app_folders: Vec::new(),
            pinned_apps: default_pinned_apps(),
            unknown_keys: BTreeMap::new(),
        }
    }
}

fn default_pinned_apps() -> Vec<PinnedAppConfig> {
    vec![
        PinnedAppConfig {
            id: "explorer".to_string(),
            display_name: "Explorer".to_string(),
            executable: "explorer.exe".to_string(),
            color_override: String::new(),
            badge_count: 0,
        },
        PinnedAppConfig {
            id: "terminal".to_string(),
            display_name: "Terminal".to_string(),
            executable: "wt.exe".to_string(),
            color_override: String::new(),
            badge_count: 0,
        },
        PinnedAppConfig {
            id: "browser".to_string(),
            display_name: "Edge".to_string(),
            executable: "msedge.exe".to_string(),
            color_override: String::new(),
            badge_count: 0,
        },
        PinnedAppConfig {
            id: "settings".to_string(),
            display_name: "Settings".to_string(),
            executable: "ms-settings:".to_string(),
            color_override: String::new(),
            badge_count: 0,
        },
    ]
}

/// Outcome of lenient parsing: recovered config plus per-field diagnostic messages.
#[derive(Debug, Clone, PartialEq)]
pub struct ParseOutcome {
    pub config: Config,
    pub warnings: Vec<String>,
}

const KNOWN_TOP_LEVEL_KEYS: &[&str] = &[
    "schema_version",
    "language",
    "active_profile",
    "calm_mode",
    "appearance",
    "shadow",
    "layout",
    "taskbar",
    "start_search",
    "pill",
    "widgets",
    "system",
    "clipboard",
    "personalization",
    "accessibility",
    "privacy",
    "advanced",
    "monitors",
    "desktops",
    "stickers",
    "profiles",
    "app_folders",
    "pinned_apps",
];

impl Config {
    /// Parses TOML leniently: migrates older schema versions, recovers valid
    /// keys when individual fields fail validation/types, preserves unknown keys,
    /// and repairs out-of-range values.
    pub fn from_toml_lenient(input: &str) -> ParseOutcome {
        let mut warnings = Vec::new();
        let raw_table = match toml::from_str::<toml::Table>(input) {
            Ok(t) => t,
            Err(err) => {
                warnings.push(format!("TOML syntax error, loaded defaults: {err}"));
                return ParseOutcome {
                    config: Config::default(),
                    warnings,
                };
            }
        };

        let mut value = toml::Value::Table(raw_table);
        migrate_toml(&mut value, &mut warnings);

        let mut unknown = BTreeMap::new();
        if let toml::Value::Table(ref tbl) = value {
            for (k, v) in tbl {
                if !KNOWN_TOP_LEVEL_KEYS.contains(&k.as_str()) {
                    unknown.insert(k.clone(), v.clone());
                }
            }
        }

        let mut cfg = match value.clone().try_into::<Config>() {
            Ok(c) => c,
            Err(err) => {
                warnings.push(format!("Strict parse fallback ({err}); recovering per key"));
                recover_toml_per_key(&value, &mut warnings)
            }
        };
        cfg.unknown_keys = unknown;
        let repair_notes = cfg.repair();
        warnings.extend(repair_notes);
        ParseOutcome {
            config: cfg,
            warnings,
        }
    }

    /// Serializes to TOML with strict scalar-before-table ordering so
    /// `ValueAfterTable` can never occur, while preserving unknown keys.
    pub fn to_toml_string(&self) -> Result<String, toml::ser::Error> {
        let mut table = toml::Value::try_from(self)?;
        if let toml::Value::Table(ref mut map) = table {
            for (k, v) in &self.unknown_keys {
                if !KNOWN_TOP_LEVEL_KEYS.contains(&k.as_str()) {
                    map.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
        }
        toml::to_string_pretty(&table)
    }

    pub fn to_json_string(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json_lenient(input: &str) -> ParseOutcome {
        let mut warnings = Vec::new();
        let json_val = match serde_json::from_str::<serde_json::Value>(input) {
            Ok(v) => v,
            Err(err) => {
                warnings.push(format!("JSON syntax error, loaded defaults: {err}"));
                return ParseOutcome {
                    config: Config::default(),
                    warnings,
                };
            }
        };
        let mut cfg = match serde_json::from_value::<Config>(json_val.clone()) {
            Ok(c) => c,
            Err(err) => {
                warnings.push(format!(
                    "JSON strict parse fallback ({err}); recovering per key"
                ));
                recover_json_per_key(&json_val, &mut warnings)
            }
        };
        warnings.extend(cfg.repair());
        ParseOutcome {
            config: cfg,
            warnings,
        }
    }

    /// Clamps ranges, fixes malformed hex colors/URLs, repairs stickers, and
    /// guarantees safe defaults for local builds. Returns repair messages.
    pub fn repair(&mut self) -> Vec<String> {
        let mut notes = Vec::new();
        let defaults = Config::default();

        if self.schema_version == 0 {
            self.schema_version = CURRENT_SCHEMA_VERSION;
            notes.push("Upgraded schema_version to 1".to_string());
        }
        if self.language.trim().is_empty() {
            self.language = defaults.language;
            notes.push("Reset empty language to 'en'".to_string());
        }
        if self.active_profile.trim().is_empty() {
            self.active_profile = "Default".to_string();
        }

        // Appearance
        self.appearance.tint_strength = self.appearance.tint_strength.clamp(30, 95);
        self.appearance.bar_opacity = self.appearance.bar_opacity.min(100);
        self.appearance.corner_roundness = self.appearance.corner_roundness.min(100);
        if !self.appearance.border_thickness.is_finite() {
            self.appearance.border_thickness = 1.0;
        }
        self.appearance.border_thickness = self.appearance.border_thickness.clamp(0.5, 3.0);
        repair_hex(
            &mut self.appearance.surface_color,
            "#181A20",
            "appearance.surface_color",
            &mut notes,
        );
        repair_hex(
            &mut self.appearance.border_custom_hex,
            "#FFFFFF",
            "appearance.border_custom_hex",
            &mut notes,
        );
        repair_hex(
            &mut self.appearance.accent_custom_hex,
            "#4C9AFF",
            "appearance.accent_custom_hex",
            &mut notes,
        );
        self.appearance
            .app_color_overrides
            .retain(|_, v| Color::from_hex(v).is_some());

        // Shadow
        self.shadow.strength = self.shadow.strength.min(100);
        self.shadow.roundness = self.shadow.roundness.min(100);
        self.shadow.spread_percent = self.shadow.spread_percent.clamp(25, 220);
        self.shadow.offset_percent = self.shadow.offset_percent.clamp(-100, 250);
        repair_hex(
            &mut self.shadow.custom_hex,
            "#4C9AFF",
            "shadow.custom_hex",
            &mut notes,
        );

        // Layout
        self.layout.dock_distance = self.layout.dock_distance.min(24);
        self.layout.ui_scale = self.layout.ui_scale.clamp(70, 150);
        self.layout.icon_size = self.layout.icon_size.clamp(16, 32);
        self.layout.app_spacing = self.layout.app_spacing.clamp(-4, 14);
        self.layout.reveal_delay_ms = self.layout.reveal_delay_ms.min(1000);
        self.layout.label_max_width = self.layout.label_max_width.clamp(48, 160);
        let valid_zones = ["left", "middle", "right"];
        let mut dedup_zones = Vec::new();
        for z in &self.layout.zone_order {
            if valid_zones.contains(&z.as_str()) && !dedup_zones.contains(z) {
                dedup_zones.push(z.clone());
            }
        }
        for z in valid_zones {
            if !dedup_zones.iter().any(|x| x == z) {
                dedup_zones.push(z.to_string());
            }
        }
        self.layout.zone_order = dedup_zones;

        // Start & Search
        if !self.start_search.custom_search_url.is_empty()
            && (!crate::feed::is_valid_http_url(&self.start_search.custom_search_url)
                || !self.start_search.custom_search_url.contains("%s"))
        {
            notes.push("Cleared invalid start_search.custom_search_url".to_string());
            self.start_search.custom_search_url.clear();
        }

        // Widgets RSS URLs
        let orig_feeds = self.widgets.rss_feeds.len();
        self.widgets
            .rss_feeds
            .retain(|u| crate::feed::is_valid_http_url(u));
        if self.widgets.rss_feeds.len() != orig_feeds {
            notes.push("Removed RSS feed URLs with unsupported schemes".to_string());
        }

        // Clipboard
        self.clipboard.max_items = self.clipboard.max_items.clamp(5, 500);

        // Personalization
        repair_hex(
            &mut self.personalization.tag_color,
            "#4C9AFF",
            "personalization.tag_color",
            &mut notes,
        );

        // Privacy / Crash guard
        self.privacy.crash_guard_threshold = self.privacy.crash_guard_threshold.clamp(2, 10);
        self.privacy.crash_guard_window_s = self.privacy.crash_guard_window_s.clamp(10, 300);

        // Advanced: updater is always disabled in local builds.
        if !self.advanced.updater_disabled {
            self.advanced.updater_disabled = true;
            notes.push("Enforced advanced.updater_disabled = true for local build".to_string());
        }
        self.advanced.config_backup_count = self.advanced.config_backup_count.clamp(1, 20);

        // Ensure at least one monitor & one profile.
        if self.monitors.is_empty() {
            self.monitors.push(MonitorConfig::default());
        }
        if self.profiles.is_empty() {
            self.profiles.push(ProfileConfig::default());
        }
        for d in &mut self.desktops {
            if Color::from_hex(&d.color_hex).is_none() {
                d.color_hex = "#4C9AFF".to_string();
            }
        }

        // Repair stickers
        notes.extend(crate::presets::repair_stickers(&mut self.stickers));

        notes
    }

    /// Resets the specified dotted setting keys (e.g. `"appearance.tint_strength"`)
    /// back to their default values. Returns keys that were successfully reset.
    pub fn reset(&mut self, keys: &[&str]) -> Vec<String> {
        let mut reset_ok = Vec::new();
        let Ok(mut current) = serde_json::to_value(&*self) else {
            return reset_ok;
        };
        let Ok(defaults) = serde_json::to_value(Config::default()) else {
            return reset_ok;
        };

        for &key in keys {
            if let Some(def_val) = json_get_path(&defaults, key).cloned()
                && json_set_path(&mut current, key, def_val)
            {
                reset_ok.push(key.to_string());
            }
        }

        if !reset_ok.is_empty()
            && let Ok(mut updated) = serde_json::from_value::<Config>(current)
        {
            updated.unknown_keys = std::mem::take(&mut self.unknown_keys);
            *self = updated;
            let _ = self.repair();
        }
        reset_ok
    }

    /// Convenience helper resolving the current `ShadowSpec`.
    pub fn shadow_spec(&self) -> ShadowSpec {
        self.shadow.to_spec()
    }
}

fn repair_hex(field: &mut String, fallback: &str, name: &str, notes: &mut Vec<String>) {
    if Color::from_hex(field).is_none() {
        *field = fallback.to_string();
        notes.push(format!("Reset invalid hex color {name} to {fallback}"));
    }
}

fn migrate_toml(value: &mut toml::Value, warnings: &mut Vec<String>) {
    if let toml::Value::Table(tbl) = value {
        let ver = tbl
            .get("schema_version")
            .and_then(toml::Value::as_integer)
            .unwrap_or(0);
        if ver < 1 {
            // Migrate legacy v0 flat keys if present.
            if let Some(opacity) = tbl.remove("opacity") {
                let app = tbl
                    .entry("appearance")
                    .or_insert_with(|| toml::Value::Table(toml::Table::new()));
                if let toml::Value::Table(app_tbl) = app {
                    app_tbl.entry("bar_opacity").or_insert(opacity);
                }
                warnings
                    .push("Migrated legacy key 'opacity' -> 'appearance.bar_opacity'".to_string());
            }
            tbl.insert("schema_version".to_string(), toml::Value::Integer(1));
        }
    }
}

fn recover_toml_per_key(value: &toml::Value, warnings: &mut Vec<String>) -> Config {
    let Ok(mut json_target) = serde_json::to_value(Config::default()) else {
        return Config::default();
    };
    let Ok(json_src) = serde_json::to_value(value) else {
        return Config::default();
    };
    merge_json_leaf_by_leaf(&mut json_target, &json_src, "", warnings);
    serde_json::from_value(json_target).unwrap_or_default()
}

fn recover_json_per_key(src: &serde_json::Value, warnings: &mut Vec<String>) -> Config {
    let Ok(mut target) = serde_json::to_value(Config::default()) else {
        return Config::default();
    };
    merge_json_leaf_by_leaf(&mut target, src, "", warnings);
    serde_json::from_value(target).unwrap_or_default()
}

fn merge_json_leaf_by_leaf(
    target: &mut serde_json::Value,
    src: &serde_json::Value,
    prefix: &str,
    warnings: &mut Vec<String>,
) {
    match (target, src) {
        (serde_json::Value::Object(t_map), serde_json::Value::Object(s_map)) => {
            for (k, sv) in s_map {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                if let Some(tv) = t_map.get_mut(k) {
                    if tv.is_object() && sv.is_object() {
                        merge_json_leaf_by_leaf(tv, sv, &path, warnings);
                    } else if json_same_kind(tv, sv) {
                        *tv = sv.clone();
                    } else {
                        warnings.push(format!("Ignored invalid value type for '{path}'"));
                    }
                }
            }
        }
        (t, s) if json_same_kind(t, s) => {
            *t = s.clone();
        }
        _ => {}
    }
}

fn json_same_kind(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    matches!(
        (a, b),
        (serde_json::Value::Bool(_), serde_json::Value::Bool(_))
            | (serde_json::Value::Number(_), serde_json::Value::Number(_))
            | (serde_json::Value::String(_), serde_json::Value::String(_))
            | (serde_json::Value::Array(_), serde_json::Value::Array(_))
            | (serde_json::Value::Object(_), serde_json::Value::Object(_))
    )
}

pub(crate) fn json_get_path<'a>(
    root: &'a serde_json::Value,
    path: &str,
) -> Option<&'a serde_json::Value> {
    let mut cur = root;
    for seg in path.split('.') {
        cur = cur.as_object()?.get(seg)?;
    }
    Some(cur)
}

pub(crate) fn json_set_path(
    root: &mut serde_json::Value,
    path: &str,
    new_val: serde_json::Value,
) -> bool {
    let segs: Vec<&str> = path.split('.').collect();
    if segs.is_empty() {
        return false;
    }
    let mut cur = root;
    for &seg in &segs[..segs.len() - 1] {
        match cur.as_object_mut().and_then(|m| m.get_mut(seg)) {
            Some(next) => cur = next,
            None => return false,
        }
    }
    if let Some(map) = cur.as_object_mut() {
        map.insert(segs[segs.len() - 1].to_string(), new_val);
        true
    } else {
        false
    }
}
