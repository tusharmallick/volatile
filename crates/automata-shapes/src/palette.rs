//! Theme modes, Windows High Contrast palette support, and cohesive glass
//! palette generation.

use crate::color::{Color, ensure_contrast, readable_foreground};

/// Active visual theme mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    HighContrast,
}

/// System color slots mirrored from Windows High Contrast themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighContrastPalette {
    pub window: Color,
    pub window_text: Color,
    pub highlight: Color,
    pub highlight_text: Color,
    pub button_face: Color,
    pub button_text: Color,
    pub hot_light: Color,
    pub gray_text: Color,
}

impl HighContrastPalette {
    pub const fn default_dark() -> Self {
        Self {
            window: Color::rgb(0, 0, 0),
            window_text: Color::rgb(255, 255, 255),
            highlight: Color::rgb(26, 235, 255),
            highlight_text: Color::rgb(0, 0, 0),
            button_face: Color::rgb(0, 0, 0),
            button_text: Color::rgb(255, 255, 255),
            hot_light: Color::rgb(255, 255, 0),
            gray_text: Color::rgb(63, 242, 63),
        }
    }

    pub const fn default_light() -> Self {
        Self {
            window: Color::rgb(255, 255, 255),
            window_text: Color::rgb(0, 0, 0),
            highlight: Color::rgb(55, 0, 110),
            highlight_text: Color::rgb(255, 255, 255),
            button_face: Color::rgb(255, 255, 255),
            button_text: Color::rgb(0, 0, 0),
            hot_light: Color::rgb(0, 0, 159),
            gray_text: Color::rgb(96, 0, 0),
        }
    }
}

impl Default for HighContrastPalette {
    fn default() -> Self {
        Self::default_dark()
    }
}

/// Complete color palette used by taskbar islands, popovers, widgets, Start
/// menu, Settings, and offline renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub mode: ThemeMode,
    pub surface: Color,
    pub surface_elevated: Color,
    pub surface_hover: Color,
    pub surface_pressed: Color,
    pub veil: Color,
    pub rim: Color,
    pub divider: Color,
    pub shadow: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub amber: Color,
    pub danger: Color,
    pub success: Color,
}

/// Generates a cohesive palette from an accent color, theme mode, and optional
/// Windows High Contrast palette.
pub fn generate_palette(
    accent_seed: Color,
    mode: ThemeMode,
    high_contrast: Option<&HighContrastPalette>,
) -> Palette {
    match mode {
        ThemeMode::HighContrast => {
            let hc = high_contrast.copied().unwrap_or_default();
            Palette {
                mode,
                surface: hc.window,
                surface_elevated: hc.button_face,
                surface_hover: hc.highlight,
                surface_pressed: hc.highlight,
                veil: Color::TRANSPARENT,
                rim: hc.window_text,
                divider: hc.window_text,
                shadow: Color::TRANSPARENT,
                text_primary: hc.window_text,
                text_secondary: hc.hot_light,
                text_muted: hc.gray_text,
                accent: hc.highlight,
                accent_soft: hc.highlight,
                accent_text: hc.highlight_text,
                amber: hc.hot_light,
                danger: hc.hot_light,
                success: hc.gray_text,
            }
        }
        ThemeMode::Dark => {
            let surface = Color::rgb(24, 26, 32);
            let accent = ensure_contrast(accent_seed.with_alpha(255), surface, 3.6);
            Palette {
                mode,
                surface,
                surface_elevated: Color::rgb(34, 37, 46),
                surface_hover: Color::rgba(255, 255, 255, 22),
                surface_pressed: Color::rgba(255, 255, 255, 14),
                veil: Color::rgba(255, 255, 255, 12),
                rim: Color::rgba(255, 255, 255, 42),
                divider: Color::rgba(255, 255, 255, 32),
                shadow: Color::rgba(0, 0, 0, 128),
                text_primary: Color::rgb(244, 246, 250),
                text_secondary: Color::rgba(220, 225, 236, 200),
                text_muted: Color::rgba(176, 184, 202, 165),
                accent,
                accent_soft: accent.with_alpha(48),
                accent_text: readable_foreground(accent),
                amber: Color::rgb(255, 190, 72),
                danger: Color::rgb(244, 96, 102),
                success: Color::rgb(78, 206, 134),
            }
        }
        ThemeMode::Light => {
            let surface = Color::rgb(242, 245, 250);
            let accent = ensure_contrast(accent_seed.with_alpha(255), surface, 3.6);
            Palette {
                mode,
                surface,
                surface_elevated: Color::rgb(252, 253, 255),
                surface_hover: Color::rgba(18, 24, 36, 16),
                surface_pressed: Color::rgba(18, 24, 36, 26),
                veil: Color::rgba(255, 255, 255, 96),
                rim: Color::rgba(18, 24, 36, 36),
                divider: Color::rgba(18, 24, 36, 30),
                shadow: Color::rgba(14, 20, 32, 72),
                text_primary: Color::rgb(20, 24, 32),
                text_secondary: Color::rgba(46, 54, 68, 215),
                text_muted: Color::rgba(90, 98, 114, 190),
                accent,
                accent_soft: accent.with_alpha(42),
                accent_text: readable_foreground(accent),
                amber: Color::rgb(198, 116, 0),
                danger: Color::rgb(200, 48, 56),
                success: Color::rgb(22, 138, 76),
            }
        }
    }
}
