//! Glass layer styling, single-property-set opacity coupling, documented
//! backdrop fallbacks, and premultiplied BGRA 9-grid shadow brush generation.

use automata_core::{AppearanceConfig, BackdropMode, ColorSourceMode, ConfigBorderMode};
use automata_shapes::{
    BorderMode, BorderSpec, Color, CornerRadii, Edge, NineGridMetrics, PremulBgra, Rect,
    ShadowSpec, Size,
};

/// Single-property-set animation parameters that keep backdrop, tint, veil,
/// rim, and shadow fading strictly synchronized with overall `bar_opacity`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassPropertySet {
    /// Master opacity `0.0..=1.0` derived from `bar_opacity` (0–100%).
    pub master_opacity: f32,
    /// Tint strength `0.30..=0.95`.
    pub tint_strength: f32,
    /// Computed effective backdrop strength (fades smoothly to 0 with `master_opacity`).
    pub backdrop_strength: f32,
    /// Computed effective tint fill alpha `0.0..=1.0`.
    pub tint_alpha: f32,
    /// Computed subtle specular veil alpha `0.0..=1.0`.
    pub veil_alpha: f32,
    /// Computed rim alpha `0.0..=1.0`.
    pub rim_alpha: f32,
    /// Computed shadow opacity multiplier `0.0..=1.0`.
    pub shadow_opacity: f32,
}

impl GlassPropertySet {
    pub fn from_params(
        bar_opacity_pct: u8,
        tint_strength_pct: u8,
        shadow_strength_pct: u8,
    ) -> Self {
        let master = (bar_opacity_pct.min(100) as f32) / 100.0;
        let tint_strength = (tint_strength_pct.clamp(30, 95) as f32) / 100.0;
        // Both backdrop and tint fade smoothly as master opacity approaches 0.
        let backdrop_strength = master * (0.35 + 0.65 * master);
        let tint_alpha = master * tint_strength;
        let veil_alpha = master * 0.14;
        let rim_alpha = master.sqrt();
        let shadow_opacity =
            ((shadow_strength_pct.min(100) as f32) / 100.0) * (0.25 + 0.75 * master);
        Self {
            master_opacity: master,
            tint_strength,
            backdrop_strength,
            tint_alpha,
            veil_alpha,
            rim_alpha,
            shadow_opacity,
        }
    }

    /// Windows.UI.Composition expression strings referencing the single shared
    /// `CompositionPropertySet` (`props.master_opacity`, `props.tint_strength`).
    pub const EXPR_BACKDROP_OPACITY: &'static str =
        "props.master_opacity * (0.35 + 0.65 * props.master_opacity)";
    pub const EXPR_TINT_OPACITY: &'static str = "props.master_opacity * props.tint_strength";
    pub const EXPR_VEIL_OPACITY: &'static str = "props.master_opacity * 0.14";
    pub const EXPR_RIM_OPACITY: &'static str = "Pow(props.master_opacity, 0.5)";
}

/// Complete resolved glass layer specification shared by Composition, D2D, and
/// offline deterministic rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct GlassSpec {
    pub requested_backdrop: BackdropMode,
    pub effective_backdrop: BackdropMode,
    pub fallback_reason: Option<&'static str>,
    pub surface_color: Color,
    pub radii: CornerRadii,
    pub border: BorderSpec,
    pub shadow: ShadowSpec,
    pub props: GlassPropertySet,
    pub blur_sigma_px: f32,
}

/// Seven-layer single-property-set glass component structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassLayer {
    Shadow,
    Backdrop,
    Tint,
    Veil,
    Rim,
    ClippedContent,
    UnclippedAbove,
}

impl GlassLayer {
    /// Strict back-to-front paint order matching the VOLATILE glass spec.
    pub const ORDER: [GlassLayer; 7] = [
        Self::Shadow,
        Self::Backdrop,
        Self::Tint,
        Self::Veil,
        Self::Rim,
        Self::ClippedContent,
        Self::UnclippedAbove,
    ];
}

/// Resolves backdrop mode honestly without fabricating fake blur or screenshots.
pub fn resolve_backdrop_mode(
    requested: BackdropMode,
    dwm_composition_active: bool,
    win11_system_backdrop_available: bool,
    wallpaper_sampled: bool,
) -> (BackdropMode, Option<&'static str>) {
    match requested {
        BackdropMode::Solid => (BackdropMode::Solid, None),
        BackdropMode::Wallpaper => {
            if wallpaper_sampled {
                (BackdropMode::Wallpaper, None)
            } else {
                (
                    BackdropMode::Solid,
                    Some("Wallpaper sample unavailable; using tinted Solid fallback"),
                )
            }
        }
        BackdropMode::Mica => {
            if dwm_composition_active && win11_system_backdrop_available {
                (BackdropMode::Mica, None)
            } else {
                (
                    BackdropMode::Solid,
                    Some(
                        "Windows 11 Mica backdrop requires DWM build 22621+; using tinted Solid fallback",
                    ),
                )
            }
        }
        BackdropMode::Acrylic => {
            if dwm_composition_active && win11_system_backdrop_available {
                (BackdropMode::Acrylic, None)
            } else {
                (
                    BackdropMode::Solid,
                    Some("System Acrylic backdrop unavailable; using tinted Solid fallback"),
                )
            }
        }
        BackdropMode::Live => {
            if dwm_composition_active {
                (BackdropMode::Live, None)
            } else {
                (
                    BackdropMode::Solid,
                    Some("DWM live composition inactive; using tinted Solid fallback"),
                )
            }
        }
    }
}

impl GlassSpec {
    pub fn from_config(
        appearance: &AppearanceConfig,
        shadow: ShadowSpec,
        size: Size,
        accent: Color,
        dwm_composition_active: bool,
        win11_backdrop_available: bool,
        wallpaper_sampled: bool,
    ) -> Self {
        let (effective_backdrop, fallback_reason) = resolve_backdrop_mode(
            appearance.backdrop,
            dwm_composition_active,
            win11_backdrop_available,
            wallpaper_sampled,
        );
        let surface_color =
            Color::from_hex(&appearance.surface_color).unwrap_or(Color::rgb(24, 26, 32));
        let radii = CornerRadii::from_percent(appearance.corner_roundness, size);
        let border_mode = match appearance.border_mode {
            ConfigBorderMode::Off => BorderMode::Off,
            ConfigBorderMode::Normal => BorderMode::Normal,
            ConfigBorderMode::Clear => BorderMode::Clear,
        };
        let border_base = match appearance.border_color_mode {
            ColorSourceMode::Default => {
                if border_mode == BorderMode::Clear {
                    Color::rgba(255, 255, 255, 76)
                } else {
                    Color::rgba(255, 255, 255, 44)
                }
            }
            ColorSourceMode::Accent => accent.with_alpha(132),
            ColorSourceMode::Custom => Color::from_hex(&appearance.border_custom_hex)
                .unwrap_or(Color::WHITE)
                .with_alpha(140),
        };
        let props = GlassPropertySet::from_params(
            appearance.bar_opacity,
            appearance.tint_strength,
            shadow.strength,
        );
        let border = BorderSpec::new(
            border_mode,
            appearance.border_thickness,
            border_base.scale_alpha(props.rim_alpha),
        );
        let blur_sigma_px = match effective_backdrop {
            BackdropMode::Live => 22.0,
            BackdropMode::Acrylic => 28.0,
            BackdropMode::Mica => 36.0,
            BackdropMode::Wallpaper => 18.0,
            BackdropMode::Solid => 0.0,
        } * props.backdrop_strength;

        Self {
            requested_backdrop: appearance.backdrop,
            effective_backdrop,
            fallback_reason,
            surface_color,
            radii,
            border,
            shadow,
            props,
            blur_sigma_px,
        }
    }
}

/// Premultiplied BGRA 9-grid bitmap backing a `CompositionNineGridBrush` shadow.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowNineGridBitmap {
    pub metrics: NineGridMetrics,
    /// `metrics.tex_width * metrics.tex_height` premultiplied BGRA pixels.
    pub pixels: Vec<PremulBgra>,
}

/// Generates a premultiplied BGRA 9-grid rounded-rectangle drop shadow / glow
/// brush texture suitable for `CompositionNineGridBrush` and software rendering.
pub fn build_shadow_nine_grid_bgra(
    spec: ShadowSpec,
    inner_rect: Rect,
    radii: CornerRadii,
    edge: Edge,
    accent: Color,
) -> ShadowNineGridBitmap {
    let bounds = spec.bounds_for(inner_rect, edge);
    let metrics = bounds.nine_grid(inner_rect, radii);
    let w = metrics.tex_width as usize;
    let h = metrics.tex_height as usize;
    let mut pixels = vec![PremulBgra::TRANSPARENT; w * h];

    let tint = spec.resolve_color(accent);
    if tint.a == 0 {
        return ShadowNineGridBitmap { metrics, pixels };
    }

    let pad = metrics.pad as f32;
    let half_w = (w as f32 - pad * 2.0).max(1.0) * 0.5;
    let half_h = (h as f32 - pad * 2.0).max(1.0) * 0.5;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let r = metrics.corner_radius.min(half_w).min(half_h);
    let blur = metrics.blur_radius.max(1.0);

    for y in 0..h {
        let py = y as f32 + 0.5 - cy;
        for x in 0..w {
            let px = x as f32 + 0.5 - cx;
            // Signed distance to rounded rectangle box.
            let qx = px.abs() - (half_w - r);
            let qy = py.abs() - (half_h - r);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let inside = qx.max(qy).min(0.0);
            let sdf = outside + inside - r;

            // Smooth Gaussian-like falloff outside the rounded box edge.
            let falloff = if sdf <= 0.0 {
                1.0
            } else {
                let norm = sdf / blur;
                (-2.6 * norm * norm).exp()
            };
            let a = (tint.a as f32 * falloff).round().clamp(0.0, 255.0) as u8;
            pixels[y * w + x] = tint.with_alpha(a).to_premul_bgra();
        }
    }

    ShadowNineGridBitmap { metrics, pixels }
}
