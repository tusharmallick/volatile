//! Native Direct2D, DirectWrite, Windows.UI.Composition, and DWM glass
//! rendering layer for VOLATILE.
//!
//! All COM/graphics `unsafe` calls in the rendering layer are isolated in
//! `native.rs` and `thumbnails.rs`. `glass.rs` is pure safe math shared with
//! the offline deterministic PNG renderer.

pub mod glass;
pub mod native;
pub mod thumbnails;

pub use glass::{
    GlassLayer, GlassPropertySet, GlassSpec, ShadowNineGridBitmap, build_shadow_nine_grid_bgra,
    resolve_backdrop_mode,
};
pub use native::{
    GraphicsDevice, apply_dwm_window_style, is_dwm_composition_enabled, measure_text_cached,
    rasterize_text_alpha_mask,
};
pub use thumbnails::{
    D2DERR_RECREATE_TARGET, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DwmThumbnail,
    ThumbnailManager, is_device_lost_hresult,
};

#[cfg(test)]
mod tests {
    use super::*;
    use automata_core::{AppearanceConfig, BackdropMode};
    use automata_shapes::{Color, CornerRadii, Edge, Rect, ShadowSpec, Size};

    #[test]
    fn glass_property_set_fades_tint_and_backdrop_with_opacity() {
        let full = GlassPropertySet::from_params(100, 80, 60);
        let half = GlassPropertySet::from_params(50, 80, 60);
        let zero = GlassPropertySet::from_params(0, 80, 60);

        assert!((full.tint_alpha - 0.80).abs() < 1e-4);
        assert!(half.tint_alpha < full.tint_alpha);
        assert!(half.backdrop_strength < full.backdrop_strength);
        assert_eq!(zero.tint_alpha, 0.0);
        assert_eq!(zero.backdrop_strength, 0.0);
        assert_eq!(zero.veil_alpha, 0.0);
    }

    #[test]
    fn documented_backdrop_fallbacks() {
        let (mode, reason) = resolve_backdrop_mode(BackdropMode::Mica, true, false, false);
        assert_eq!(mode, BackdropMode::Solid);
        assert!(reason.is_some());

        let (mode_wp, reason_wp) =
            resolve_backdrop_mode(BackdropMode::Wallpaper, true, true, false);
        assert_eq!(mode_wp, BackdropMode::Solid);
        assert!(reason_wp.is_some());

        let (mode_ok, reason_ok) = resolve_backdrop_mode(BackdropMode::Acrylic, true, true, false);
        assert_eq!(mode_ok, BackdropMode::Acrylic);
        assert!(reason_ok.is_none());
    }

    #[test]
    fn shadow_nine_grid_brush_generates_premultiplied_bgra() {
        let spec = ShadowSpec {
            strength: 70,
            roundness: 100,
            spread_percent: 120,
            offset_percent: 80,
            ..ShadowSpec::default()
        };
        let rect = Rect::new(0.0, 0.0, 320.0, 44.0);
        let radii = CornerRadii::from_percent(100, rect.size());
        let bmp = build_shadow_nine_grid_bgra(spec, rect, radii, Edge::Bottom, Color::WINDOWS_BLUE);
        assert_eq!(
            bmp.pixels.len(),
            (bmp.metrics.tex_width * bmp.metrics.tex_height) as usize
        );
        // Verify premultiplied invariant (R,G,B <= A) everywhere and non-empty center.
        for px in &bmp.pixels {
            assert!(px.r <= px.a && px.g <= px.a && px.b <= px.a);
        }
        let mid = bmp.pixels[bmp.pixels.len() / 2];
        assert!(mid.a > 0);
    }

    #[test]
    fn graphics_device_and_glass_spec_build() {
        let app = AppearanceConfig::default();
        let spec = GlassSpec::from_config(
            &app,
            ShadowSpec::default(),
            Size::new(640.0, 44.0),
            Color::WINDOWS_BLUE,
            is_dwm_composition_enabled(),
            true,
            false,
        );
        assert_eq!(GlassLayer::ORDER.len(), 7);
        assert!(spec.border.thickness >= 0.5 && spec.border.thickness <= 3.0);
        assert!(is_device_lost_hresult(D2DERR_RECREATE_TARGET));
        assert!(is_device_lost_hresult(DXGI_ERROR_DEVICE_REMOVED));
        assert!(!is_device_lost_hresult(0));
        let dev = GraphicsDevice::create().expect("D2D/DirectWrite factories should initialize");
        assert_eq!(dev.generation, 1);
    }
}
