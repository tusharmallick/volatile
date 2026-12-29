//! Style presets, taskbar profile manager (with previous-profile restore),
//! 16 built-in stickers, and sticker CRUD + repair.

use crate::config::{
    BackdropMode, ColorSourceMode, Config, ConfigBorderMode, ConfigShadowColor, IndicatorStyle,
    ProfileConfig, StickerConfig, StickerKind,
};
use crate::feed::is_valid_http_url;
use automata_shapes::Color;

/// Curated visual style presets. Applying a preset NEVER modifies pinned apps
/// or island/zone ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylePreset {
    Default,
    FloatGlow,
    Minimal,
    Neon,
    Pastel,
    Crisp,
}

impl StylePreset {
    pub const ALL: &'static [StylePreset] = &[
        Self::Default,
        Self::FloatGlow,
        Self::Minimal,
        Self::Neon,
        Self::Pastel,
        Self::Crisp,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::FloatGlow => "float_glow",
            Self::Minimal => "minimal",
            Self::Neon => "neon",
            Self::Pastel => "pastel",
            Self::Crisp => "crisp",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::FloatGlow => "Float Glow",
            Self::Minimal => "Minimal",
            Self::Neon => "Neon",
            Self::Pastel => "Pastel",
            Self::Crisp => "Crisp",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "default" => Some(Self::Default),
            "float_glow" | "float glow" => Some(Self::FloatGlow),
            "minimal" => Some(Self::Minimal),
            "neon" => Some(Self::Neon),
            "pastel" => Some(Self::Pastel),
            "crisp" => Some(Self::Crisp),
            _ => None,
        }
    }

    /// Applies visual styling properties to `cfg` without touching `pinned_apps`
    /// or `layout.zone_order`.
    pub fn apply(self, cfg: &mut Config) {
        match self {
            Self::Default => {
                cfg.appearance.backdrop = BackdropMode::Live;
                cfg.appearance.tint_strength = 62;
                cfg.appearance.bar_opacity = 84;
                cfg.appearance.corner_roundness = 88;
                cfg.appearance.border_mode = ConfigBorderMode::Normal;
                cfg.appearance.border_thickness = 1.0;
                cfg.appearance.border_color_mode = ColorSourceMode::Default;
                cfg.appearance.indicator_style = IndicatorStyle::Dots;
                cfg.shadow.strength = 45;
                cfg.shadow.spread_percent = 100;
                cfg.shadow.offset_percent = 100;
                cfg.shadow.color_mode = ConfigShadowColor::Black;
                cfg.shadow.glow = false;
                cfg.layout.floating_dock = true;
                cfg.layout.dock_distance = 8;
            }
            Self::FloatGlow => {
                cfg.appearance.backdrop = BackdropMode::Acrylic;
                cfg.appearance.tint_strength = 58;
                cfg.appearance.bar_opacity = 80;
                cfg.appearance.corner_roundness = 100;
                cfg.appearance.border_mode = ConfigBorderMode::Normal;
                cfg.appearance.border_thickness = 1.25;
                cfg.appearance.border_color_mode = ColorSourceMode::Accent;
                cfg.appearance.indicator_style = IndicatorStyle::Glow;
                cfg.shadow.strength = 68;
                cfg.shadow.spread_percent = 165;
                cfg.shadow.offset_percent = 40;
                cfg.shadow.color_mode = ConfigShadowColor::Accent;
                cfg.shadow.glow = true;
                cfg.layout.floating_dock = true;
                cfg.layout.dock_distance = 12;
            }
            Self::Minimal => {
                cfg.appearance.backdrop = BackdropMode::Mica;
                cfg.appearance.tint_strength = 44;
                cfg.appearance.bar_opacity = 68;
                cfg.appearance.corner_roundness = 72;
                cfg.appearance.border_mode = ConfigBorderMode::Clear;
                cfg.appearance.border_thickness = 0.75;
                cfg.appearance.border_color_mode = ColorSourceMode::Default;
                cfg.appearance.indicator_style = IndicatorStyle::Lines;
                cfg.shadow.strength = 18;
                cfg.shadow.spread_percent = 80;
                cfg.shadow.offset_percent = 60;
                cfg.shadow.color_mode = ConfigShadowColor::Black;
                cfg.shadow.glow = false;
                cfg.layout.floating_dock = true;
                cfg.layout.dock_distance = 6;
            }
            Self::Neon => {
                cfg.appearance.backdrop = BackdropMode::Live;
                cfg.appearance.tint_strength = 78;
                cfg.appearance.bar_opacity = 90;
                cfg.appearance.surface_color = "#10121C".to_string();
                cfg.appearance.corner_roundness = 92;
                cfg.appearance.border_mode = ConfigBorderMode::Normal;
                cfg.appearance.border_thickness = 1.5;
                cfg.appearance.border_color_mode = ColorSourceMode::Custom;
                cfg.appearance.border_custom_hex = "#36E8FF".to_string();
                cfg.appearance.indicator_style = IndicatorStyle::Pill;
                cfg.shadow.strength = 75;
                cfg.shadow.spread_percent = 185;
                cfg.shadow.offset_percent = 0;
                cfg.shadow.color_mode = ConfigShadowColor::Custom;
                cfg.shadow.custom_hex = "#36E8FF".to_string();
                cfg.shadow.glow = true;
            }
            Self::Pastel => {
                cfg.appearance.backdrop = BackdropMode::Acrylic;
                cfg.appearance.tint_strength = 54;
                cfg.appearance.bar_opacity = 82;
                cfg.appearance.surface_color = "#2A2635".to_string();
                cfg.appearance.corner_roundness = 100;
                cfg.appearance.border_mode = ConfigBorderMode::Normal;
                cfg.appearance.border_thickness = 1.0;
                cfg.appearance.border_color_mode = ColorSourceMode::Custom;
                cfg.appearance.border_custom_hex = "#F4C2DA".to_string();
                cfg.appearance.indicator_style = IndicatorStyle::Dots;
                cfg.shadow.strength = 36;
                cfg.shadow.spread_percent = 130;
                cfg.shadow.offset_percent = 70;
                cfg.shadow.color_mode = ConfigShadowColor::Custom;
                cfg.shadow.custom_hex = "#E8B4D8".to_string();
                cfg.shadow.glow = true;
            }
            Self::Crisp => {
                cfg.appearance.backdrop = BackdropMode::Solid;
                cfg.appearance.tint_strength = 92;
                cfg.appearance.bar_opacity = 96;
                cfg.appearance.corner_roundness = 28;
                cfg.appearance.border_mode = ConfigBorderMode::Normal;
                cfg.appearance.border_thickness = 1.0;
                cfg.appearance.border_color_mode = ColorSourceMode::Default;
                cfg.appearance.indicator_style = IndicatorStyle::Lines;
                cfg.shadow.strength = 32;
                cfg.shadow.spread_percent = 75;
                cfg.shadow.offset_percent = 110;
                cfg.shadow.color_mode = ConfigShadowColor::Black;
                cfg.shadow.glow = false;
                cfg.layout.floating_dock = false;
                cfg.layout.dock_distance = 0;
            }
        }
    }
}

/// Manages manual, gaming, and app-focused taskbar profile switching with
/// automatic previous-profile save and restore.
#[derive(Debug, Clone, Default)]
pub struct ProfileManager {
    saved_previous: Option<String>,
}

impl ProfileManager {
    pub fn new() -> Self {
        Self {
            saved_previous: None,
        }
    }

    pub fn saved_previous(&self) -> Option<&str> {
        self.saved_previous.as_deref()
    }

    pub fn switch_manual(&mut self, cfg: &mut Config, profile_name: &str) -> bool {
        if let Some(profile) = cfg
            .profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(profile_name))
            .cloned()
        {
            self.saved_previous = None;
            apply_profile(cfg, &profile);
            true
        } else {
            false
        }
    }

    /// Evaluates automatic gaming/focus-app profiles; saves and restores the
    /// prior active profile when entering/leaving the automatic context.
    pub fn evaluate_auto(&mut self, cfg: &mut Config, is_gaming: bool, active_exe: &str) -> bool {
        let exe_low = active_exe.to_ascii_lowercase();
        let target = if is_gaming {
            cfg.profiles
                .iter()
                .find(|p| p.trigger == crate::config::ProfileTrigger::Gaming)
                .cloned()
        } else {
            cfg.profiles
                .iter()
                .find(|p| {
                    p.trigger == crate::config::ProfileTrigger::FocusApp
                        && p.focus_apps.iter().any(|app| {
                            !app.is_empty() && exe_low.contains(&app.to_ascii_lowercase())
                        })
                })
                .cloned()
        };

        match target {
            Some(p) => {
                if !cfg.active_profile.eq_ignore_ascii_case(&p.name) {
                    if self.saved_previous.is_none() {
                        self.saved_previous = Some(cfg.active_profile.clone());
                    }
                    apply_profile(cfg, &p);
                    return true;
                }
            }
            None => {
                if let Some(prev) = self.saved_previous.take()
                    && let Some(p) = cfg
                        .profiles
                        .iter()
                        .find(|x| x.name.eq_ignore_ascii_case(&prev))
                        .cloned()
                {
                    apply_profile(cfg, &p);
                    return true;
                }
            }
        }
        false
    }
}

fn apply_profile(cfg: &mut Config, profile: &ProfileConfig) {
    cfg.active_profile = profile.name.clone();
    if let Some(preset) = StylePreset::from_id(&profile.preset) {
        preset.apply(cfg);
    }
    if let Some(b) = profile.backdrop {
        cfg.appearance.backdrop = b;
    }
    if let Some(ah) = profile.auto_hide {
        cfg.layout.auto_hide = ah;
    }
    if let Some(op) = profile.bar_opacity {
        cfg.appearance.bar_opacity = op.min(100);
    }
}

/// Built-in sticker preset entry (16 curated presets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinSticker {
    pub id: &'static str,
    pub label: &'static str,
    pub glyph: &'static str,
    pub default_hex: &'static str,
}

pub const BUILTIN_STICKERS: [BuiltinSticker; 16] = [
    BuiltinSticker {
        id: "sakura",
        label: "Sakura",
        glyph: "🌸",
        default_hex: "#F49AC2",
    },
    BuiltinSticker {
        id: "sparkles",
        label: "Sparkles",
        glyph: "✨",
        default_hex: "#FFD966",
    },
    BuiltinSticker {
        id: "cat",
        label: "Cat",
        glyph: "🐱",
        default_hex: "#FFB878",
    },
    BuiltinSticker {
        id: "coffee",
        label: "Coffee",
        glyph: "☕",
        default_hex: "#C89B6E",
    },
    BuiltinSticker {
        id: "music",
        label: "Music",
        glyph: "🎵",
        default_hex: "#8E9BFF",
    },
    BuiltinSticker {
        id: "rocket",
        label: "Rocket",
        glyph: "🚀",
        default_hex: "#60C5FF",
    },
    BuiltinSticker {
        id: "moon",
        label: "Moon",
        glyph: "🌙",
        default_hex: "#C7CEFF",
    },
    BuiltinSticker {
        id: "heart",
        label: "Heart",
        glyph: "❤️",
        default_hex: "#FF6B8A",
    },
    BuiltinSticker {
        id: "bolt",
        label: "Bolt",
        glyph: "⚡",
        default_hex: "#FFE047",
    },
    BuiltinSticker {
        id: "leaf",
        label: "Leaf",
        glyph: "🍃",
        default_hex: "#6FD88B",
    },
    BuiltinSticker {
        id: "star",
        label: "Star",
        glyph: "⭐",
        default_hex: "#FFD042",
    },
    BuiltinSticker {
        id: "fire",
        label: "Fire",
        glyph: "🔥",
        default_hex: "#FF7B47",
    },
    BuiltinSticker {
        id: "game",
        label: "Game",
        glyph: "🎮",
        default_hex: "#9B7CFF",
    },
    BuiltinSticker {
        id: "clover",
        label: "Clover",
        glyph: "🍀",
        default_hex: "#52D17A",
    },
    BuiltinSticker {
        id: "gem",
        label: "Gem",
        glyph: "💎",
        default_hex: "#5CE1FF",
    },
    BuiltinSticker {
        id: "cloud",
        label: "Cloud",
        glyph: "☁️",
        default_hex: "#D7E6FA",
    },
];

pub fn builtin_sticker(id: &str) -> Option<&'static BuiltinSticker> {
    BUILTIN_STICKERS
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(id.trim()))
}

/// Adds a sticker and assigns a unique ID and sequential order.
pub fn add_sticker(list: &mut Vec<StickerConfig>, mut sticker: StickerConfig) -> String {
    if sticker.id.trim().is_empty() || list.iter().any(|s| s.id == sticker.id) {
        let mut n = list.len() + 1;
        while list.iter().any(|s| s.id == format!("sticker-{n}")) {
            n += 1;
        }
        sticker.id = format!("sticker-{n}");
    }
    sticker.order = list.len() as u32;
    let id = sticker.id.clone();
    list.push(sticker);
    let _ = repair_stickers(list);
    id
}

pub fn update_sticker(list: &mut [StickerConfig], updated: StickerConfig) -> bool {
    if let Some(slot) = list.iter_mut().find(|s| s.id == updated.id) {
        *slot = updated;
        let _ = repair_stickers(list);
        true
    } else {
        false
    }
}

pub fn remove_sticker(list: &mut Vec<StickerConfig>, id: &str) -> bool {
    let before = list.len();
    list.retain(|s| s.id != id);
    if list.len() != before {
        let _ = repair_stickers(list);
        true
    } else {
        false
    }
}

pub fn reorder_sticker(list: &mut [StickerConfig], from_idx: usize, to_idx: usize) -> bool {
    if from_idx >= list.len() || to_idx >= list.len() || from_idx == to_idx {
        return false;
    }
    if from_idx < to_idx {
        list[from_idx..=to_idx].rotate_left(1);
    } else {
        list[to_idx..=from_idx].rotate_right(1);
    }
    for (idx, s) in list.iter_mut().enumerate() {
        s.order = idx as u32;
    }
    true
}

/// Validates and repairs sticker entries: clamps scale (`0.7..=1.6`), fixes
/// empty preset IDs, clears invalid tints or unsafe action target URLs, and
/// normalizes order indices.
pub fn repair_stickers(list: &mut [StickerConfig]) -> Vec<String> {
    let mut notes = Vec::new();
    list.sort_by_key(|s| s.order);
    for (idx, s) in list.iter_mut().enumerate() {
        s.order = idx as u32;
        if s.id.trim().is_empty() {
            s.id = format!("sticker-{}", idx + 1);
            notes.push(format!("Assigned missing id to sticker #{idx}"));
        }
        if !s.scale.is_finite() {
            s.scale = 1.0;
        }
        let clamped = s.scale.clamp(0.7, 1.6);
        if (clamped - s.scale).abs() > f32::EPSILON {
            s.scale = clamped;
            notes.push(format!("Clamped scale for sticker '{}'", s.id));
        }
        if s.kind == StickerKind::Preset && builtin_sticker(&s.value).is_none() {
            s.value = "sparkles".to_string();
            notes.push(format!("Reset unknown preset on sticker '{}'", s.id));
        }
        if s.kind == StickerKind::Image {
            let lower = s.value.to_ascii_lowercase();
            let valid_ext = lower.ends_with(".png")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".webp")
                || lower.ends_with(".ico");
            if !valid_ext {
                s.kind = StickerKind::Preset;
                s.value = "sparkles".to_string();
                notes.push(format!(
                    "Replaced unsupported image extension on sticker '{}'",
                    s.id
                ));
            }
        }
        if !s.tint_hex.is_empty() && Color::from_hex(&s.tint_hex).is_none() {
            s.tint_hex.clear();
            notes.push(format!("Cleared invalid tint color on sticker '{}'", s.id));
        }
        if !s.action_target.is_empty() && !is_safe_sticker_target(&s.action_target) {
            s.action_target.clear();
            notes.push(format!("Cleared unsafe target on sticker '{}'", s.id));
        }
    }
    notes
}

fn is_safe_sticker_target(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() || t.contains('\0') {
        return false;
    }
    if is_valid_http_url(t) {
        return true;
    }
    // Allow Windows drive-letter local paths (e.g. C:\Tools\app.exe or C:/...)
    let bytes = t.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return true;
    }
    // Allow explicit Windows settings deep links; reject other URI schemes (javascript:, data:, file:, etc.).
    if t.to_ascii_lowercase().starts_with("ms-settings:") {
        return true;
    }
    !t.contains(':')
}
