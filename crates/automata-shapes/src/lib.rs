//! Windows-independent geometry, color conversion, contrast, premultiplied BGRA,
//! shadow 9-grid metrics, and palette generation for VOLATILE.

#![forbid(unsafe_code)]

pub mod color;
pub mod geometry;
pub mod palette;

pub use color::{
    Color, ColorF, Hsl, Hsv, PremulBgra, contrast_ratio, ensure_contrast,
    readable_accent_from_samples, readable_foreground, relative_luminance,
};
pub use geometry::{
    BorderMode, BorderSpec, CornerRadii, Edge, Insets, NineGridMetrics, Point, Rect, ShadowBounds,
    ShadowColorMode, ShadowSpec, Size,
};
pub use palette::{HighContrastPalette, Palette, ThemeMode, generate_palette};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_operations_and_rtl_mirroring() {
        let outer = Rect::new(0.0, 0.0, 1000.0, 100.0);
        let child = Rect::new(20.0, 10.0, 120.0, 40.0);
        assert!(child.contains(Point::new(50.0, 25.0)));
        assert!(!child.contains(Point::new(150.0, 25.0)));
        let mirrored = child.mirror_x(outer);
        assert_eq!(mirrored.x, 860.0);
        assert_eq!(mirrored.y, 10.0);
        assert_eq!(mirrored.width, 120.0);
        let inter = child
            .intersection(Rect::new(100.0, 20.0, 80.0, 50.0))
            .unwrap();
        assert_eq!(inter, Rect::new(100.0, 20.0, 40.0, 30.0));
        assert!(
            child
                .intersection(Rect::new(300.0, 0.0, 10.0, 10.0))
                .is_none()
        );
    }

    #[test]
    fn corner_radii_and_shadow_geometry() {
        let r = CornerRadii::uniform(99.0).clamped(Size::new(40.0, 32.0));
        assert_eq!(r.top_left, 16.0);
        assert_eq!(r.bottom_right, 16.0);

        let spec = ShadowSpec {
            strength: 80,
            roundness: 100,
            spread_percent: 300,  // should clamp to 220
            offset_percent: -150, // should clamp to -100
            color_mode: ShadowColorMode::Accent,
            custom_hex: None,
            glow: true,
        };
        let rect = Rect::new(100.0, 100.0, 200.0, 44.0);
        let bounds = spec.bounds_for(rect, Edge::Bottom);
        assert_eq!(spec.clamped_spread_percent(), 220);
        assert_eq!(spec.clamped_offset_percent(), -100);
        assert!(bounds.outer.width > rect.width);
        assert!(bounds.outer.height > rect.height);
        let grid = bounds.nine_grid(rect, r);
        assert!(grid.left_slice > 0 && grid.top_slice > 0);
        assert!(grid.tex_width > grid.left_slice + grid.right_slice);
        assert!(grid.tex_height > grid.top_slice + grid.bottom_slice);
    }

    #[test]
    fn color_conversions_roundtrip() {
        let samples = [
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(0, 0, 255),
            Color::rgb(48, 128, 224),
            Color::rgb(212, 175, 55),
            Color::rgb(18, 18, 22),
            Color::rgb(245, 246, 250),
        ];
        for c in samples {
            let back_hsl = c.to_hsl().to_rgba(c.a);
            let back_hsv = c.to_hsv().to_rgba(c.a);
            assert!(
                (c.r as i32 - back_hsl.r as i32).abs() <= 1,
                "{c:?} -> {back_hsl:?}"
            );
            assert!(
                (c.g as i32 - back_hsl.g as i32).abs() <= 1,
                "{c:?} -> {back_hsl:?}"
            );
            assert!(
                (c.b as i32 - back_hsl.b as i32).abs() <= 1,
                "{c:?} -> {back_hsl:?}"
            );
            assert!(
                (c.r as i32 - back_hsv.r as i32).abs() <= 1,
                "{c:?} -> {back_hsv:?}"
            );
            assert!(
                (c.g as i32 - back_hsv.g as i32).abs() <= 1,
                "{c:?} -> {back_hsv:?}"
            );
            assert!(
                (c.b as i32 - back_hsv.b as i32).abs() <= 1,
                "{c:?} -> {back_hsv:?}"
            );
        }
    }

    #[test]
    fn hex_parsing_and_premul_bgra() {
        assert_eq!(Color::from_hex("#0AF"), Some(Color::rgb(0, 170, 255)));
        assert_eq!(
            Color::from_hex("112233"),
            Some(Color::rgb(0x11, 0x22, 0x33))
        );
        assert_eq!(
            Color::from_hex("#11223380"),
            Some(Color::rgba(0x11, 0x22, 0x33, 0x80))
        );
        assert_eq!(Color::from_hex("xyz"), None);
        assert_eq!(Color::from_hex("#12345"), None);

        let semi = Color::rgba(200, 100, 50, 128);
        let pm = semi.to_premul_bgra();
        assert_eq!(pm.a, 128);
        assert!((pm.r as i32 - 100).abs() <= 1);
        assert!((pm.g as i32 - 50).abs() <= 1);
        assert!((pm.b as i32 - 25).abs() <= 1);
        let un = pm.to_rgba();
        assert!((un.r as i32 - 200).abs() <= 2);
    }

    #[test]
    fn contrast_and_readable_accent() {
        let cr = contrast_ratio(Color::WHITE, Color::BLACK);
        assert!((cr - 21.0).abs() < 0.05);
        assert_eq!(readable_foreground(Color::rgb(20, 20, 25)), Color::WHITE);
        assert_eq!(
            readable_foreground(Color::rgb(240, 240, 245)),
            Color::rgb(17, 17, 20)
        );

        let dark_bg = Color::rgb(24, 24, 28);
        let accent = readable_accent_from_samples(
            &[
                Color::rgb(12, 14, 18),
                Color::rgb(35, 95, 210),
                Color::rgb(40, 100, 215),
            ],
            dark_bg,
            3.5,
        );
        assert!(contrast_ratio(accent, dark_bg) >= 3.5);
    }

    #[test]
    fn palettes_cover_dark_light_and_high_contrast() {
        let accent = Color::rgb(82, 148, 255);
        let dark = generate_palette(accent, ThemeMode::Dark, None);
        let light = generate_palette(accent, ThemeMode::Light, None);
        let hc = generate_palette(
            accent,
            ThemeMode::HighContrast,
            Some(&HighContrastPalette::default_dark()),
        );
        assert!(contrast_ratio(dark.text_primary, dark.surface) >= 4.5);
        assert!(contrast_ratio(light.text_primary, light.surface) >= 4.5);
        assert!(contrast_ratio(hc.text_primary, hc.surface) >= 7.0);
    }
}
