//! Deterministic pure-Rust SDF glass rasterizer using the shared
//! `automata-compose` 9-grid shadow brush, rounded-rectangle geometry, rim
//! strokes, specular veil, crisp vector-style procedural icons, QR matrix
//! rendering, live `automata-motion` hover/press/panel FX, and Uniscribe/GDI
//! UTF-8 text masks.

use std::collections::HashMap;

use automata_compose::{GlassSpec, ShadowNineGridBitmap, build_shadow_nine_grid_bgra};
use automata_core::{Config, IndicatorStyle, QrCode};
use automata_shapes::{Color, CornerRadii, Edge, Insets, Palette, Rect, ShadowSpec, ThemeMode};

use crate::animator::AnimationSnapshot;
use crate::font::glyph_5x7;
use crate::layout::{NodeKind, ViewScene};

/// Straight RGBA8 framebuffer.
#[derive(Debug, Clone)]
pub(crate) struct Canvas {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

impl Canvas {
    pub(crate) fn new(width: u32, height: u32, bg: Color) -> Self {
        let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px[0] = bg.r;
            px[1] = bg.g;
            px[2] = bg.b;
            px[3] = bg.a;
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    #[inline]
    pub(crate) fn blend_pixel(&mut self, x: i32, y: i32, src: Color) {
        if src.a == 0 || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let dst = Color::rgba(
            self.rgba[idx],
            self.rgba[idx + 1],
            self.rgba[idx + 2],
            self.rgba[idx + 3],
        );
        let out = src.over(dst);
        self.rgba[idx] = out.r;
        self.rgba[idx + 1] = out.g;
        self.rgba[idx + 2] = out.b;
        self.rgba[idx + 3] = out.a;
    }

    pub(crate) fn fill_preview_backdrop(&mut self, light: bool, accent: Color) {
        let (w, h) = (self.width.max(1) as f32, self.height.max(1) as f32);
        for y in 0..self.height {
            let ty = y as f32 / h;
            for x in 0..self.width {
                let tx = x as f32 / w;
                let base = if light {
                    Color::rgb(220, 229, 244).lerp(Color::rgb(238, 242, 250), ty)
                } else {
                    Color::rgb(12, 16, 26).lerp(Color::rgb(20, 28, 44), ty)
                };
                let d1 = ((tx - 0.18).powi(2) + (ty - 0.25).powi(2)).sqrt();
                let d2 = ((tx - 0.82).powi(2) + (ty - 0.78).powi(2)).sqrt();
                let g1 = ((1.0 - d1 * 1.45).max(0.0).powi(2)) * if light { 0.22 } else { 0.24 };
                let g2 = ((1.0 - d2 * 1.55).max(0.0).powi(2)) * if light { 0.14 } else { 0.16 };
                let c = accent.with_alpha((g1 * 255.0) as u8).over(
                    Color::rgb(138, 108, 255)
                        .with_alpha((g2 * 255.0) as u8)
                        .over(base),
                );
                let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                self.rgba[idx] = c.r;
                self.rgba[idx + 1] = c.g;
                self.rgba[idx + 2] = c.b;
                self.rgba[idx + 3] = 255;
            }
        }
    }

    pub(crate) fn fill_rounded_rect(&mut self, rect: Rect, radii: CornerRadii, color: Color) {
        if color.a == 0 || rect.is_empty() {
            return;
        }
        let r = radii
            .max_radius()
            .min(rect.width * 0.5)
            .min(rect.height * 0.5);
        let x0 = (rect.left().floor() as i32 - 1).max(0);
        let y0 = (rect.top().floor() as i32 - 1).max(0);
        let x1 = (rect.right().ceil() as i32 + 1).min(self.width as i32);
        let y1 = (rect.bottom().ceil() as i32 + 1).min(self.height as i32);
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let hw = rect.width * 0.5;
        let hh = rect.height * 0.5;

        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let sdf = sd_round_box(px, py, hw, hh, r);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub(crate) fn stroke_rounded_rect(
        &mut self,
        rect: Rect,
        radii: CornerRadii,
        thickness: f32,
        color: Color,
    ) {
        if color.a == 0 || thickness <= 0.0 || rect.is_empty() {
            return;
        }
        let t = thickness * 0.5;
        let r = radii
            .max_radius()
            .min(rect.width * 0.5)
            .min(rect.height * 0.5);
        let x0 = (rect.left().floor() as i32 - 2).max(0);
        let y0 = (rect.top().floor() as i32 - 2).max(0);
        let x1 = (rect.right().ceil() as i32 + 2).min(self.width as i32);
        let y1 = (rect.bottom().ceil() as i32 + 2).min(self.height as i32);
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let hw = rect.width * 0.5;
        let hh = rect.height * 0.5;

        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let sdf = sd_round_box(px, py, hw, hh, r).abs() - t;
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub(crate) fn draw_shadow_nine_grid(
        &mut self,
        bmp: &ShadowNineGridBitmap,
        rect: Rect,
        offset_x: f32,
        offset_y: f32,
        opacity: f32,
    ) {
        let pad = bmp.metrics.pad as f32;
        let outer = rect.inflate(pad, pad).offset(offset_x, offset_y);
        let tw = bmp.metrics.tex_width as usize;
        let th = bmp.metrics.tex_height as usize;
        let ls = bmp.metrics.left_slice as f32;
        let ts = bmp.metrics.top_slice as f32;
        let rs = bmp.metrics.right_slice as f32;
        let bs = bmp.metrics.bottom_slice as f32;
        let x0 = outer.left().floor().max(0.0) as i32;
        let y0 = outer.top().floor().max(0.0) as i32;
        let x1 = outer.right().ceil().min(self.width as f32) as i32;
        let y1 = outer.bottom().ceil().min(self.height as f32) as i32;

        for y in y0..y1 {
            let ly = y as f32 - outer.top();
            let sy = map_9grid(ly, outer.height, ts, bs, th as f32) as usize;
            let sy = sy.min(th.saturating_sub(1));
            for x in x0..x1 {
                let lx = x as f32 - outer.left();
                let sx = map_9grid(lx, outer.width, ls, rs, tw as f32) as usize;
                let sx = sx.min(tw.saturating_sub(1));
                let pm = bmp.pixels[sy * tw + sx];
                if pm.a > 0 {
                    let c = pm.to_rgba().scale_alpha(opacity);
                    self.blend_pixel(x, y, c);
                }
            }
        }
    }

    pub(crate) fn fill_rounded_rect_vertical_gradient(
        &mut self,
        rect: Rect,
        radii: CornerRadii,
        top_color: Color,
        bottom_color: Color,
    ) {
        if (top_color.a == 0 && bottom_color.a == 0) || rect.is_empty() {
            return;
        }
        let r = radii
            .max_radius()
            .min(rect.width * 0.5)
            .min(rect.height * 0.5);
        let x0 = (rect.left().floor() as i32 - 1).max(0);
        let y0 = (rect.top().floor() as i32 - 1).max(0);
        let x1 = (rect.right().ceil() as i32 + 1).min(self.width as i32);
        let y1 = (rect.bottom().ceil() as i32 + 1).min(self.height as i32);
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let hw = rect.width * 0.5;
        let hh = rect.height * 0.5;
        let inv_h = 1.0 / rect.height.max(1.0);

        for y in y0..y1 {
            let py = y as f32 + 0.5 - cy;
            let ty = ((y as f32 + 0.5 - rect.top()) * inv_h).clamp(0.0, 1.0);
            let grad_t = (ty / 0.55).clamp(0.0, 1.0);
            let grad_c = top_color.lerp(bottom_color, grad_t * grad_t * (3.0 - 2.0 * grad_t));
            if grad_c.a == 0 {
                continue;
            }
            for x in x0..x1 {
                let px = x as f32 + 0.5 - cx;
                let sdf = sd_round_box(px, py, hw, hh, r);
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, grad_c.scale_alpha(cov));
                }
            }
        }
    }

    pub(crate) fn draw_text_mask(
        &mut self,
        mask: &[u8],
        w: u32,
        h: u32,
        x: i32,
        y: i32,
        color: Color,
    ) {
        let uw = w as usize;
        for py in 0..h as usize {
            for px in 0..uw {
                let a = mask[py * uw + px];
                if a > 0 {
                    let eff = color.scale_alpha(a as f32 / 255.0);
                    self.blend_pixel(x + px as i32, y + py as i32, eff);
                }
            }
        }
    }

    pub(crate) fn draw_text(&mut self, text: &str, x: i32, y: i32, scale: usize, color: Color) {
        let pt_px = match scale {
            0 | 1 => 12i32,
            2 => 21i32,
            _ => (scale as i32) * 10,
        };
        if let Some((mw, mh, mask)) =
            automata_compose::rasterize_text_alpha_mask(text, pt_px, scale >= 2)
        {
            self.draw_text_mask(&mask, mw, mh, x, y - 4, color);
            return;
        }
        let s = scale.max(1) as i32;
        let mut cx = x;
        for ch in text.chars() {
            let rows = glyph_5x7(ch);
            for (ry, &mask) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if (mask & (1 << (4 - rx))) != 0 {
                        for dy in 0..s {
                            for dx in 0..s {
                                self.blend_pixel(cx + rx * s + dx, y + ry as i32 * s + dy, color);
                            }
                        }
                    }
                }
            }
            cx += 6 * s;
        }
    }

    pub(crate) fn draw_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let x0 = ((cx - radius - 1.0).floor() as i32).max(0);
        let y0 = ((cy - radius - 1.0).floor() as i32).max(0);
        let x1 = ((cx + radius + 1.0).ceil() as i32).min(self.width as i32);
        let y1 = ((cy + radius + 1.0).ceil() as i32).min(self.height as i32);
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let dist = (dx * dx + dy * dy).sqrt() - radius;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color.scale_alpha(cov));
                }
            }
        }
    }

    pub(crate) fn draw_rect(&mut self, rect: Rect, color: Color) {
        let x0 = rect.left().round().max(0.0) as i32;
        let y0 = rect.top().round().max(0.0) as i32;
        let x1 = rect.right().round().min(self.width as f32) as i32;
        let y1 = rect.bottom().round().min(self.height as f32) as i32;
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend_pixel(x, y, color);
            }
        }
    }

    pub(crate) fn draw_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: Color,
    ) {
        let steps = ((x1 - x0).hypot(y1 - y0) * 2.0).ceil().max(1.0) as i32;
        let rad = (thickness * 0.5).max(0.55);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.draw_circle(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, rad, color);
        }
    }

    pub(crate) fn draw_text_centered(
        &mut self,
        text: &str,
        rect: Rect,
        scale: usize,
        color: Color,
    ) {
        let pt_px = match scale {
            0 | 1 => 12i32,
            2 => 21i32,
            _ => (scale as i32) * 10,
        };
        let (tw, th) = automata_compose::measure_text_cached(text, pt_px, scale >= 2);
        let tx = (rect.x + (rect.width - tw as f32) * 0.5).round() as i32;
        let ty = (rect.y + (rect.height - th as f32) * 0.5 + 3.0).round() as i32;
        self.draw_text(text, tx, ty, scale, color);
    }

    pub(crate) fn draw_rgba_icon(&mut self, iw: u32, ih: u32, rgba: &[u8], dst: Rect) {
        if iw == 0 || ih == 0 || rgba.len() < (iw as usize) * (ih as usize) * 4 || dst.is_empty() {
            return;
        }
        let x0 = dst.left().floor().max(0.0) as i32;
        let y0 = dst.top().floor().max(0.0) as i32;
        let x1 = dst.right().ceil().min(self.width as f32) as i32;
        let y1 = dst.bottom().ceil().min(self.height as f32) as i32;
        let sw = iw as f32;
        let sh = ih as f32;
        let max_sx = (iw - 1) as f32;
        let max_sy = (ih - 1) as f32;

        let sample = |sx: u32, sy: u32| -> [f32; 4] {
            let idx = ((sy as usize) * (iw as usize) + (sx as usize)) * 4;
            let a = rgba[idx + 3] as f32 / 255.0;
            // Premultiply for clean bilinear filtering without dark fringes.
            [
                rgba[idx] as f32 * a,
                rgba[idx + 1] as f32 * a,
                rgba[idx + 2] as f32 * a,
                a,
            ]
        };

        for y in y0..y1 {
            let v = (((y as f32 + 0.5 - dst.top()) / dst.height) * sh - 0.5).clamp(0.0, max_sy);
            let sy0 = v.floor() as u32;
            let sy1 = (sy0 + 1).min(ih - 1);
            let fy = v - sy0 as f32;
            for x in x0..x1 {
                let u = (((x as f32 + 0.5 - dst.left()) / dst.width) * sw - 0.5).clamp(0.0, max_sx);
                let sx0 = u.floor() as u32;
                let sx1 = (sx0 + 1).min(iw - 1);
                let fx = u - sx0 as f32;

                let p00 = sample(sx0, sy0);
                let p10 = sample(sx1, sy0);
                let p01 = sample(sx0, sy1);
                let p11 = sample(sx1, sy1);
                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;
                let a = p00[3] * w00 + p10[3] * w10 + p01[3] * w01 + p11[3] * w11;
                if a <= 0.004 {
                    continue;
                }
                let r = ((p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11) / a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let g = ((p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11) / a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = ((p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11) / a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let alpha = (a * 255.0).round().clamp(0.0, 255.0) as u8;
                self.blend_pixel(x, y, Color::rgba(r, g, b, alpha));
            }
        }
    }

    pub(crate) fn scale_all_alpha(&mut self, alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a >= 0.999 {
            return;
        }
        for px in self.rgba.as_chunks_mut::<4>().0 {
            px[3] = (px[3] as f32 * a).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Renders a scene cleanly (offline `--render` entry point).
pub(crate) fn render_scene(
    scene: &ViewScene,
    cfg: &Config,
    palette: &Palette,
    preview_wallpaper: bool,
) -> Canvas {
    render_scene_ex(scene, cfg, palette, preview_wallpaper, None, 1.0, None)
}

/// Cached native RGBA8 app icons keyed by resolved app identity or node id.
pub(crate) type IconMap = HashMap<String, (u32, u32, Vec<u8>)>;

/// Renders a scene with optional live spring FX and extracted native app icons.
pub(crate) fn render_scene_ex(
    scene: &ViewScene,
    cfg: &Config,
    palette: &Palette,
    preview_wallpaper: bool,
    fx: Option<&AnimationSnapshot>,
    master_alpha: f32,
    icon_map: Option<&IconMap>,
) -> Canvas {
    let mut canvas = Canvas::new(scene.width, scene.height, Color::TRANSPARENT);
    if preview_wallpaper {
        canvas.fill_preview_backdrop(palette.mode == ThemeMode::Light, palette.accent);
    }

    let edge: Edge = scene.edge.into();
    let shadow_spec: ShadowSpec = cfg.shadow_spec();
    let surf_rect = scene.bar_rect;
    let is_panel = scene.nodes.iter().any(|n| n.kind == NodeKind::PanelSurface);
    let mut glass = GlassSpec::from_config(
        &cfg.appearance,
        shadow_spec,
        surf_rect.size(),
        palette.accent,
        true,
        true,
        preview_wallpaper,
    );
    if is_panel {
        let max_panel_r = (cfg.appearance.corner_roundness.min(100) as f32 / 100.0) * 18.0;
        glass.radii = CornerRadii::uniform(max_panel_r.clamp(0.0, 18.0));
    }

    let shadow_bmp =
        cached_shadow_nine_grid(shadow_spec, surf_rect, glass.radii, edge, palette.accent);
    let bounds = shadow_spec.bounds_for(surf_rect, edge);
    canvas.draw_shadow_nine_grid(
        &shadow_bmp,
        surf_rect,
        bounds.offset_x,
        bounds.offset_y,
        glass.props.shadow_opacity,
    );

    let tint_base = if palette.mode == ThemeMode::Light {
        palette.surface_elevated
    } else {
        glass.surface_color
    };
    let tint_color = tint_base.with_alpha((glass.props.tint_alpha * 255.0).round() as u8);
    canvas.fill_rounded_rect(surf_rect, glass.radii, tint_color);

    let veil_top = Color::WHITE.with_alpha((glass.props.veil_alpha * 0.72 * 255.0).round() as u8);
    canvas.fill_rounded_rect_vertical_gradient(
        surf_rect.inset(Insets::uniform(1.0)),
        glass.radii,
        veil_top,
        Color::TRANSPARENT,
    );

    let rim_color = if palette.mode == ThemeMode::Light {
        palette.rim
    } else {
        glass.border.color
    };
    if glass.border.effective_thickness() > 0.0 {
        canvas.stroke_rounded_rect(
            surf_rect,
            glass.radii,
            glass.border.effective_thickness(),
            rim_color,
        );
    }

    for node in &scene.nodes {
        let hover_t = fx
            .filter(|s| s.hover_id.as_deref() == Some(node.id.as_str()))
            .map(|s| s.hover_amount)
            .unwrap_or(0.0);
        let press_t = fx
            .filter(|s| s.press_id.as_deref() == Some(node.id.as_str()))
            .map(|s| s.press_amount)
            .unwrap_or(0.0);

        let r = node.rect.offset(0.0, press_t * 1.5 - hover_t * 1.2);
        let center = r.center();

        // Draw unified subtle hover pill on interactive nodes.
        if hover_t > 0.01
            && !matches!(
                node.kind,
                NodeKind::BarSurface
                    | NodeKind::PanelSurface
                    | NodeKind::PanelHeader
                    | NodeKind::Divider
                    | NodeKind::QrMatrix
            )
        {
            canvas.fill_rounded_rect(
                r,
                CornerRadii::uniform(8.0_f32.min(r.height * 0.5)),
                palette.surface_hover.scale_alpha(hover_t),
            );
        }

        match node.kind {
            NodeKind::BarSurface | NodeKind::PanelSurface => {}
            NodeKind::Divider => {
                canvas.draw_rect(r, palette.divider);
            }
            NodeKind::StartButton => {
                if node.active {
                    canvas.fill_rounded_rect(r, CornerRadii::uniform(8.0), palette.surface_hover);
                }
                let sz = 5.0_f32;
                let gap = 2.0_f32;
                let total = sz * 2.0 + gap;
                let sx = center.x - total * 0.5;
                let sy = center.y - total * 0.5;
                let colors = [
                    palette.accent,
                    palette.accent.lerp(Color::WHITE, 0.25),
                    palette.accent.lerp(Color::WHITE, 0.15),
                    palette.accent.lerp(Color::WHITE, 0.35),
                ];
                let pts = [
                    (0.0, 0.0),
                    (sz + gap, 0.0),
                    (0.0, sz + gap),
                    (sz + gap, sz + gap),
                ];
                for ((dx, dy), col) in pts.into_iter().zip(colors) {
                    canvas.fill_rounded_rect(
                        Rect::new(sx + dx, sy + dy, sz, sz),
                        CornerRadii::uniform(1.6),
                        col,
                    );
                }
            }
            NodeKind::SearchBox => {
                canvas.fill_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    palette.surface_hover,
                );
                canvas.stroke_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    1.0,
                    if node.active {
                        palette.accent.with_alpha(150)
                    } else {
                        palette.divider
                    },
                );
                let mx = if scene.is_rtl {
                    r.right() - 14.0
                } else {
                    r.left() + 14.0
                };
                canvas.draw_circle(mx, center.y - 1.0, 4.5, palette.text_secondary);
                canvas.draw_circle(mx, center.y - 1.0, 2.8, tint_base);
                if r.width > 56.0 {
                    let tx = if scene.is_rtl {
                        r.left() + 10.0
                    } else {
                        r.left() + 26.0
                    };
                    canvas.draw_text(
                        &node.label,
                        tx as i32,
                        (center.y - 3.5) as i32,
                        1,
                        palette.text_secondary,
                    );
                }
            }
            NodeKind::DesktopDots => {
                let n = node.indicator_count.clamp(1, 5) as usize;
                let total_w = (n as f32 - 1.0) * 10.0;
                let start_x = center.x - total_w * 0.5;
                let dc = node.accent.unwrap_or(palette.accent);
                for i in 0..n {
                    let is_cur = node
                        .secondary
                        .parse::<usize>()
                        .ok()
                        .is_some_and(|v| v == i + 1);
                    canvas.draw_circle(
                        start_x + i as f32 * 10.0,
                        center.y,
                        if is_cur { 3.6 } else { 2.4 },
                        if is_cur { dc } else { palette.text_muted },
                    );
                }
            }
            NodeKind::TagBadge => {
                let col = node.accent.unwrap_or(palette.accent);
                canvas.fill_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    col.with_alpha(52),
                );
                canvas.stroke_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    1.0,
                    col.with_alpha(120),
                );
                canvas.draw_text(
                    &node.label,
                    (r.left() + 9.0) as i32,
                    (center.y - 3.5) as i32,
                    1,
                    palette.text_primary,
                );
            }
            NodeKind::AppButton => {
                let fallback_key = app_fallback_key(&node.id, &node.secondary);
                let ic_col = node
                    .accent
                    .unwrap_or_else(|| app_tile_color(fallback_key, palette.accent));
                if node.active {
                    canvas.fill_rounded_rect(r, CornerRadii::uniform(8.0), palette.surface_hover);
                }
                let icon_sz = (r.height.min(r.width) * 0.62).clamp(18.0, 36.0);
                let ix = if cfg.layout.show_app_labels && r.width > icon_sz + 24.0 {
                    if scene.is_rtl {
                        r.right() - icon_sz - 6.0
                    } else {
                        r.left() + 6.0
                    }
                } else {
                    center.x - icon_sz * 0.5
                };
                let iy =
                    center.y - icon_sz * 0.5 - if node.indicator_count > 0 { 1.5 } else { 0.0 };
                let icon_rect = Rect::new(ix, iy, icon_sz, icon_sz);
                let cached_icon = icon_map.and_then(|map| {
                    map.get(&node.secondary)
                        .or_else(|| map.get(&node.id))
                        .or_else(|| node.id.strip_prefix("app:").and_then(|k| map.get(k)))
                });
                if let Some((iw, ih, rgba)) = cached_icon {
                    canvas.draw_rgba_icon(*iw, *ih, rgba, icon_rect);
                } else {
                    draw_app_icon(&mut canvas, fallback_key, &node.label, icon_rect, ic_col);
                }
                if cfg.layout.show_app_labels && r.width > icon_sz + 24.0 {
                    let tx = if scene.is_rtl {
                        r.left() + 6.0
                    } else {
                        ix + icon_sz + 6.0
                    };
                    canvas.draw_text(
                        &node.label,
                        tx as i32,
                        (center.y - 3.5) as i32,
                        1,
                        palette.text_primary,
                    );
                }
                if node.indicator_count >= 2 {
                    let count_txt = if node.indicator_count > 9 {
                        "9+".to_string()
                    } else {
                        format!("{}", node.indicator_count)
                    };
                    let pill_w = if count_txt.len() > 1 { 17.0 } else { 13.0 };
                    let pill_r = Rect::new(
                        ix + icon_sz - pill_w * 0.65,
                        iy + icon_sz - 9.0,
                        pill_w,
                        12.0,
                    );
                    canvas.fill_rounded_rect(pill_r, CornerRadii::uniform(6.0), palette.accent);
                    canvas.draw_text_centered(&count_txt, pill_r, 1, palette.accent_text);
                }
                if node.indicator_count > 0
                    && cfg.appearance.indicator_style != IndicatorStyle::None
                {
                    let ind_col = if node.active {
                        palette.accent
                    } else {
                        palette.text_muted
                    };
                    match cfg.appearance.indicator_style {
                        IndicatorStyle::Dots => {
                            canvas.draw_circle(center.x, r.bottom() - 2.0, 2.0, ind_col);
                        }
                        IndicatorStyle::Lines => {
                            let lw = if node.active { 14.0 } else { 7.0 };
                            canvas.fill_rounded_rect(
                                Rect::new(center.x - lw * 0.5, r.bottom() - 3.0, lw, 2.4),
                                CornerRadii::uniform(1.2),
                                ind_col,
                            );
                        }
                        IndicatorStyle::Pill => {
                            let lw = if node.active { 16.0 } else { 9.0 };
                            canvas.fill_rounded_rect(
                                Rect::new(center.x - lw * 0.5, r.bottom() - 4.0, lw, 3.2),
                                CornerRadii::uniform(1.6),
                                ind_col,
                            );
                        }
                        IndicatorStyle::Glow => {
                            canvas.draw_circle(
                                center.x,
                                r.bottom() - 2.0,
                                4.5,
                                ind_col.with_alpha(90),
                            );
                            canvas.draw_circle(center.x, r.bottom() - 2.0, 2.0, ind_col);
                        }
                        IndicatorStyle::None => {}
                    }
                }
                if node.badge_count > 0 && cfg.taskbar.notification_badges {
                    canvas.draw_circle(ix + icon_sz, iy, 5.5, palette.danger);
                }
            }
            NodeKind::Sticker => {
                let col = node.accent.unwrap_or(palette.accent);
                canvas.fill_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    col.with_alpha(64),
                );
                canvas.draw_circle(center.x, center.y, 4.5, col);
            }
            NodeKind::DynamicPill => {
                let bg_alpha = if palette.mode == ThemeMode::Light {
                    18
                } else {
                    92
                };
                let pill_border = if node.active {
                    palette.amber.with_alpha(190)
                } else {
                    palette.accent.with_alpha(120)
                };
                canvas.fill_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    Color::rgba(0, 0, 0, bg_alpha),
                );
                canvas.stroke_rounded_rect(
                    r,
                    CornerRadii::uniform(r.height * 0.5),
                    1.0,
                    pill_border,
                );
                let dot_x = if scene.is_rtl {
                    r.right() - 11.0
                } else {
                    r.left() + 11.0
                };
                canvas.draw_circle(
                    dot_x,
                    center.y,
                    3.2,
                    if node.active {
                        palette.amber
                    } else {
                        palette.accent
                    },
                );
                let tx = if scene.is_rtl {
                    r.left() + 8.0
                } else {
                    r.left() + 20.0
                };
                canvas.draw_text(
                    &node.label,
                    tx as i32,
                    (center.y - 3.5) as i32,
                    1,
                    palette.text_primary,
                );
            }
            NodeKind::WidgetsButton => {
                // Asymmetric 2x2 dashboard widget glyph.
                canvas.fill_rounded_rect(
                    Rect::new(center.x - 7.5, center.y - 7.5, 6.5, 8.5),
                    CornerRadii::uniform(1.8),
                    palette.accent,
                );
                canvas.fill_rounded_rect(
                    Rect::new(center.x + 1.0, center.y - 7.5, 6.5, 5.0),
                    CornerRadii::uniform(1.6),
                    palette.text_secondary,
                );
                canvas.fill_rounded_rect(
                    Rect::new(center.x - 7.5, center.y + 2.5, 6.5, 5.0),
                    CornerRadii::uniform(1.6),
                    palette.text_muted,
                );
                canvas.fill_rounded_rect(
                    Rect::new(center.x + 1.0, center.y - 1.0, 6.5, 8.5),
                    CornerRadii::uniform(1.8),
                    palette.text_secondary,
                );
            }
            NodeKind::ClipboardButton => {
                // Distinct clipboard icon (board + top clip + ruled lines).
                let board = Rect::new(center.x - 6.0, center.y - 5.5, 12.0, 13.5);
                canvas.stroke_rounded_rect(
                    board,
                    CornerRadii::uniform(2.0),
                    1.3,
                    palette.text_secondary,
                );
                canvas.fill_rounded_rect(
                    Rect::new(center.x - 3.2, center.y - 7.8, 6.4, 3.6),
                    CornerRadii::uniform(1.4),
                    palette.accent,
                );
                canvas.draw_rect(
                    Rect::new(center.x - 3.2, center.y - 1.0, 6.4, 1.4),
                    palette.text_secondary,
                );
                canvas.draw_rect(
                    Rect::new(center.x - 3.2, center.y + 2.2, 4.6, 1.4),
                    palette.text_muted,
                );
            }
            NodeKind::QuickSettingsButton => {
                canvas.fill_rounded_rect(r, CornerRadii::uniform(8.0), palette.surface_hover);
                let compact = r.width < 58.0;
                if compact {
                    // Compact stacked signal + battery for narrow vertical bars.
                    canvas.draw_circle(center.x - 8.0, center.y - 1.0, 2.0, palette.text_primary);
                    canvas.stroke_rounded_rect(
                        Rect::new(center.x - 1.0, center.y - 4.0, 12.0, 8.0),
                        CornerRadii::uniform(2.0),
                        1.1,
                        palette.text_secondary,
                    );
                    canvas.fill_rounded_rect(
                        Rect::new(center.x + 1.0, center.y - 2.2, 7.0, 4.4),
                        CornerRadii::uniform(1.0),
                        palette.success,
                    );
                } else {
                    // Wi-Fi arcs
                    let wx = center.x - 18.0;
                    canvas.draw_circle(wx, center.y + 3.5, 1.6, palette.text_primary);
                    canvas.draw_line(
                        wx - 3.0,
                        center.y + 1.0,
                        wx,
                        center.y - 1.0,
                        1.3,
                        palette.text_primary,
                    );
                    canvas.draw_line(
                        wx,
                        center.y - 1.0,
                        wx + 3.0,
                        center.y + 1.0,
                        1.3,
                        palette.text_primary,
                    );
                    canvas.draw_line(
                        wx - 5.2,
                        center.y - 2.0,
                        wx,
                        center.y - 4.6,
                        1.2,
                        palette.text_secondary,
                    );
                    canvas.draw_line(
                        wx,
                        center.y - 4.6,
                        wx + 5.2,
                        center.y - 2.0,
                        1.2,
                        palette.text_secondary,
                    );
                    // Speaker cone + wave
                    let sx = center.x - 3.0;
                    canvas.fill_rounded_rect(
                        Rect::new(sx - 2.5, center.y - 2.5, 3.0, 5.0),
                        CornerRadii::uniform(0.8),
                        palette.text_secondary,
                    );
                    canvas.draw_line(
                        sx + 0.5,
                        center.y - 2.5,
                        sx + 3.0,
                        center.y - 4.8,
                        1.3,
                        palette.text_secondary,
                    );
                    canvas.draw_line(
                        sx + 0.5,
                        center.y + 2.5,
                        sx + 3.0,
                        center.y + 4.8,
                        1.3,
                        palette.text_secondary,
                    );
                    canvas.draw_line(
                        sx + 3.0,
                        center.y - 4.8,
                        sx + 3.0,
                        center.y + 4.8,
                        1.2,
                        palette.text_secondary,
                    );
                    // Battery outline + charge fill + positive nub
                    let batt = Rect::new(center.x + 8.0, center.y - 4.5, 15.0, 9.0);
                    canvas.stroke_rounded_rect(
                        batt,
                        CornerRadii::uniform(2.0),
                        1.1,
                        palette.text_secondary,
                    );
                    canvas.fill_rounded_rect(
                        Rect::new(batt.x + 2.0, batt.y + 2.0, 9.5, 5.0),
                        CornerRadii::uniform(1.0),
                        palette.success,
                    );
                    canvas.draw_rect(
                        Rect::new(batt.right() + 0.5, center.y - 2.0, 1.8, 4.0),
                        palette.text_secondary,
                    );
                }
            }
            NodeKind::Clock => {
                if r.width < 58.0 && node.label.contains(':') {
                    // Compact stacked HH / MM for vertical Left/Right taskbar edges.
                    let (hh, mm) = node.label.split_once(':').unwrap_or((&node.label, ""));
                    canvas.draw_text_centered(
                        hh,
                        Rect::new(r.x, r.y + 1.0, r.width, r.height * 0.5),
                        1,
                        palette.text_primary,
                    );
                    canvas.draw_text_centered(
                        mm,
                        Rect::new(r.x, r.y + r.height * 0.45, r.width, r.height * 0.5),
                        1,
                        palette.text_secondary,
                    );
                } else {
                    canvas.draw_text_centered(
                        &node.label,
                        Rect::new(r.x, r.y + 1.0, r.width, r.height * 0.54),
                        1,
                        palette.text_primary,
                    );
                    canvas.draw_text_centered(
                        &node.secondary,
                        Rect::new(r.x, r.y + r.height * 0.44, r.width, r.height * 0.52),
                        1,
                        palette.text_muted,
                    );
                }
            }
            NodeKind::ShowDesktop => {
                canvas.draw_rect(
                    Rect::new(center.x, r.top() + 6.0, 2.0, (r.height - 12.0).max(4.0)),
                    palette.divider,
                );
            }
            NodeKind::PanelHeader => {
                canvas.draw_text(
                    &node.label,
                    (r.left() + 2.0) as i32,
                    (r.top() + 8.0) as i32,
                    2,
                    palette.text_primary,
                );
                canvas.draw_rect(
                    Rect::new(r.left(), r.bottom() - 1.0, r.width, 1.0),
                    palette.divider,
                );
            }
            NodeKind::SidebarItem => {
                let bg = if node.active {
                    palette.accent_soft
                } else {
                    Color::TRANSPARENT
                };
                canvas.fill_rounded_rect(r, CornerRadii::uniform(7.0), bg);
                if node.active {
                    let bar_x = if scene.is_rtl {
                        r.right() - 4.0
                    } else {
                        r.left() + 2.0
                    };
                    canvas.fill_rounded_rect(
                        Rect::new(bar_x, r.top() + 6.0, 3.0, (r.height - 12.0).max(6.0)),
                        CornerRadii::uniform(1.5),
                        palette.accent,
                    );
                }
                let tc = if node.active {
                    palette.text_primary
                } else {
                    palette.text_secondary
                };
                canvas.draw_text(
                    &node.label,
                    (r.left() + 12.0) as i32,
                    (center.y - 3.5) as i32,
                    1,
                    tc,
                );
            }
            NodeKind::Card | NodeKind::SettingRow => {
                canvas.fill_rounded_rect(r, CornerRadii::uniform(10.0), palette.surface_hover);
                canvas.stroke_rounded_rect(r, CornerRadii::uniform(10.0), 1.0, palette.divider);
                let card_icon = if node.kind == NodeKind::Card && node.id.starts_with("launch:") {
                    icon_map.and_then(|map| {
                        map.get(&node.id)
                            .or_else(|| node.id.strip_prefix("launch:").and_then(|k| map.get(k)))
                    })
                } else {
                    None
                };
                let text_x = if let Some((iw, ih, rgba)) = card_icon {
                    let isz = (r.height * 0.56).clamp(16.0, 26.0);
                    let iy = r.y + (r.height - isz) * 0.5;
                    canvas.draw_rgba_icon(*iw, *ih, rgba, Rect::new(r.left() + 10.0, iy, isz, isz));
                    r.left() + 10.0 + isz + 10.0
                } else {
                    r.left() + 14.0
                };
                canvas.draw_text(
                    &node.label,
                    text_x as i32,
                    (r.top() + if r.height < 48.0 { 10.0 } else { 11.0 }) as i32,
                    1,
                    palette.text_primary,
                );
                if !node.secondary.is_empty() && r.height >= 44.0 {
                    let sx = if r.width > 260.0 && node.kind == NodeKind::SettingRow {
                        (r.right() - 120.0).max(text_x)
                    } else {
                        text_x
                    };
                    let sy = if r.width > 260.0 && node.kind == NodeKind::SettingRow {
                        r.top() + 11.0
                    } else {
                        r.top() + 28.0
                    };
                    canvas.draw_text(
                        &node.secondary,
                        sx as i32,
                        sy as i32,
                        1,
                        palette.text_secondary,
                    );
                }
            }
            NodeKind::Button => {
                let bg = if node.active {
                    palette.accent
                } else {
                    palette.surface_hover
                };
                let tc = if node.active {
                    palette.accent_text
                } else {
                    palette.text_primary
                };
                canvas.fill_rounded_rect(r, CornerRadii::uniform(7.0), bg);
                canvas.stroke_rounded_rect(r, CornerRadii::uniform(7.0), 1.0, palette.divider);
                if node.id.starts_with("ctx:") {
                    canvas.draw_text(
                        &node.label,
                        (r.left() + 12.0) as i32,
                        (center.y - 3.5) as i32,
                        1,
                        tc,
                    );
                } else {
                    canvas.draw_text_centered(&node.label, r, 1, tc);
                }
            }
            NodeKind::Toggle => {
                let bg = if node.active {
                    palette.accent
                } else {
                    palette.surface_hover
                };
                canvas.fill_rounded_rect(r, CornerRadii::uniform(10.0), bg);
                canvas.stroke_rounded_rect(r, CornerRadii::uniform(10.0), 1.0, palette.divider);
                let tc = if node.active {
                    palette.accent_text
                } else {
                    palette.text_primary
                };
                canvas.draw_text(
                    &node.label,
                    (r.left() + 12.0) as i32,
                    (r.top() + 16.0) as i32,
                    1,
                    tc,
                );
                canvas.draw_text(
                    &node.secondary,
                    (r.left() + 12.0) as i32,
                    (r.top() + 34.0) as i32,
                    1,
                    tc.scale_alpha(0.78),
                );
            }
            NodeKind::Slider => {
                canvas.fill_rounded_rect(r, CornerRadii::uniform(10.0), palette.surface_hover);
                canvas.stroke_rounded_rect(r, CornerRadii::uniform(10.0), 1.0, palette.divider);
                canvas.draw_text(
                    &node.label,
                    (r.left() + 14.0) as i32,
                    (r.top() + 10.0) as i32,
                    1,
                    palette.text_primary,
                );
                canvas.draw_text(
                    &node.secondary,
                    (r.right() - 56.0) as i32,
                    (r.top() + 10.0) as i32,
                    1,
                    palette.text_secondary,
                );
                let track = Rect::new(
                    r.left() + 14.0,
                    r.bottom() - 12.0,
                    (r.width - 28.0).max(20.0),
                    4.0,
                );
                canvas.fill_rounded_rect(track, CornerRadii::uniform(2.0), palette.divider);
                let pct = (node.value_0_100.unwrap_or(50) as f32 / 100.0).clamp(0.0, 1.0);
                let fill = Rect::new(track.x, track.y, (track.width * pct).max(4.0), track.height);
                canvas.fill_rounded_rect(fill, CornerRadii::uniform(2.0), palette.accent);
                canvas.draw_circle(fill.right(), track.center().y, 5.5, palette.accent);
            }
            NodeKind::WeekdayHeader => {
                let col = if node.active {
                    palette.text_primary
                } else {
                    palette.text_muted
                };
                if node.secondary == "left" {
                    canvas.draw_text(
                        &node.label,
                        r.left() as i32,
                        (center.y - 3.5) as i32,
                        1,
                        col,
                    );
                } else {
                    canvas.draw_text_centered(&node.label, r, 1, col);
                }
            }
            NodeKind::CalendarCell => {
                let bg = if node.active {
                    palette.accent
                } else {
                    palette
                        .surface_hover
                        .scale_alpha(if node.secondary == "dim" { 0.35 } else { 0.85 })
                };
                canvas.fill_rounded_rect(r, CornerRadii::uniform(8.0), bg);
                let tc = if node.active {
                    palette.accent_text
                } else if node.secondary == "dim" {
                    palette.text_muted
                } else {
                    palette.text_primary
                };
                canvas.draw_text_centered(&node.label, r, 1, tc);
            }
            NodeKind::QrMatrix => {
                canvas.fill_rounded_rect(r, CornerRadii::uniform(12.0), Color::WHITE);
                if let Ok(qr) = QrCode::encode_text(&node.label) {
                    let quiet = 2usize;
                    let total_modules = (qr.size + quiet * 2) as f32;
                    let cell = (r.width.min(r.height) / total_modules).floor().max(1.0);
                    let used = cell * total_modules;
                    let ox = r.x + (r.width - used) * 0.5;
                    let oy = r.y + (r.height - used) * 0.5;
                    for my in 0..qr.size {
                        for mx in 0..qr.size {
                            if qr.get(mx, my) {
                                canvas.draw_rect(
                                    Rect::new(
                                        ox + (mx + quiet) as f32 * cell,
                                        oy + (my + quiet) as f32 * cell,
                                        cell,
                                        cell,
                                    ),
                                    Color::BLACK,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    canvas.scale_all_alpha(master_alpha);
    canvas
}

fn sd_round_box(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

fn map_9grid(coord: f32, total_dst: f32, start_slice: f32, end_slice: f32, total_src: f32) -> f32 {
    if coord < start_slice {
        coord
    } else if coord >= total_dst - end_slice {
        total_src - (total_dst - coord)
    } else {
        let mid_dst = (total_dst - start_slice - end_slice).max(1.0);
        let mid_src = (total_src - start_slice - end_slice).max(1.0);
        start_slice + ((coord - start_slice) / mid_dst) * mid_src
    }
}

fn app_fallback_key<'a>(node_id: &'a str, secondary: &'a str) -> &'a str {
    let raw = node_id.strip_prefix("app:").unwrap_or(node_id);
    if matches!(raw, "explorer" | "terminal" | "browser" | "settings") {
        return raw;
    }
    let s = secondary.to_ascii_lowercase();
    if s.contains("explorer.exe") {
        "explorer"
    } else if s.contains("wt.exe") || s.contains("windowsterminal") {
        "terminal"
    } else if s.contains("msedge.exe") || s.contains("chrome.exe") || s.contains("firefox.exe") {
        "browser"
    } else if s.contains("systemsettings.exe") || s.contains("settings") {
        "settings"
    } else {
        secondary
    }
}

fn app_tile_color(id: &str, fallback: Color) -> Color {
    match id {
        "explorer" => Color::rgb(242, 184, 62),
        "terminal" => Color::rgb(42, 48, 60),
        "browser" => Color::rgb(28, 134, 214),
        "settings" => Color::rgb(96, 108, 128),
        _ => fallback,
    }
}

fn draw_app_icon(canvas: &mut Canvas, id: &str, label: &str, rect: Rect, tile_color: Color) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let s = rect.width;

    match id {
        "explorer" => {
            // Windows folder icon: dark gold back tab + warm bright front flap.
            canvas.fill_rounded_rect(
                Rect::new(rect.x + 1.0, rect.y + s * 0.14, s * 0.44, s * 0.24),
                CornerRadii::uniform(2.5),
                Color::rgb(212, 146, 22),
            );
            canvas.fill_rounded_rect(
                Rect::new(rect.x + 1.0, rect.y + s * 0.24, s - 2.0, s * 0.64),
                CornerRadii::uniform(3.5),
                Color::rgb(252, 200, 74),
            );
            canvas.fill_rounded_rect(
                Rect::new(rect.x + 2.0, rect.y + s * 0.34, s - 4.0, s * 0.20),
                CornerRadii::uniform(2.0),
                Color::rgba(255, 255, 255, 76),
            );
            canvas.draw_rect(
                Rect::new(rect.x + 2.0, rect.y + s * 0.72, s - 4.0, 2.0),
                Color::rgb(52, 142, 228),
            );
        }
        "terminal" => {
            canvas.fill_rounded_rect(rect, CornerRadii::uniform(5.0), tile_color);
            canvas.stroke_rounded_rect(
                rect,
                CornerRadii::uniform(5.0),
                1.0,
                Color::rgba(255, 255, 255, 58),
            );
            // Crisp >_ prompt
            canvas.draw_line(
                rect.x + s * 0.24,
                rect.y + s * 0.34,
                rect.x + s * 0.44,
                cy,
                1.8,
                Color::rgb(112, 222, 255),
            );
            canvas.draw_line(
                rect.x + s * 0.44,
                cy,
                rect.x + s * 0.24,
                rect.y + s * 0.66,
                1.8,
                Color::rgb(112, 222, 255),
            );
            canvas.draw_line(
                rect.x + s * 0.50,
                rect.y + s * 0.66,
                rect.x + s * 0.76,
                rect.y + s * 0.66,
                1.8,
                Color::WHITE,
            );
        }
        "browser" => {
            // Crisp globe/wave sphere emblem.
            canvas.draw_circle(cx, cy, s * 0.46, Color::rgb(30, 118, 206));
            canvas.draw_circle(
                cx + s * 0.08,
                cy - s * 0.08,
                s * 0.34,
                Color::rgb(56, 198, 226),
            );
            canvas.draw_circle(
                cx + s * 0.08,
                cy + s * 0.04,
                s * 0.18,
                Color::rgb(24, 96, 178),
            );
            canvas.draw_circle(
                cx - s * 0.08,
                cy - s * 0.14,
                s * 0.16,
                Color::rgba(148, 240, 212, 165),
            );
        }
        "settings" => {
            canvas.fill_rounded_rect(rect, CornerRadii::uniform(5.5), tile_color);
            canvas.stroke_rounded_rect(
                rect,
                CornerRadii::uniform(5.5),
                1.0,
                Color::rgba(255, 255, 255, 48),
            );
            // 8-tooth gear glyph
            let outer = s * 0.31;
            for i in 0..8 {
                let ang = (i as f32) * core::f32::consts::FRAC_PI_4;
                canvas.draw_circle(
                    cx + ang.cos() * outer,
                    cy + ang.sin() * outer,
                    2.0,
                    Color::WHITE,
                );
            }
            canvas.draw_circle(cx, cy, s * 0.25, Color::WHITE);
            canvas.draw_circle(cx, cy, s * 0.12, tile_color);
        }
        _ => {
            canvas.fill_rounded_rect(rect, CornerRadii::uniform(5.5), tile_color);
            canvas.stroke_rounded_rect(
                rect,
                CornerRadii::uniform(5.5),
                1.0,
                Color::rgba(255, 255, 255, 52),
            );
            let ch = label
                .chars()
                .next()
                .unwrap_or('A')
                .to_ascii_uppercase()
                .to_string();
            canvas.draw_text_centered(&ch, rect, 1, Color::WHITE);
        }
    }
}

fn cached_shadow_nine_grid(
    spec: ShadowSpec,
    inner_rect: Rect,
    radii: CornerRadii,
    edge: Edge,
    accent: Color,
) -> ShadowNineGridBitmap {
    use std::cell::RefCell;
    use std::collections::HashMap;

    type Key = (u8, u8, u16, i16, bool, u8, u16, u8, u32);
    thread_local! {
        static CACHE: RefCell<HashMap<Key, ShadowNineGridBitmap>> = RefCell::new(HashMap::new());
    }
    let cm = match spec.color_mode {
        automata_shapes::ShadowColorMode::Black => 0u8,
        automata_shapes::ShadowColorMode::Accent => 1u8,
        automata_shapes::ShadowColorMode::Custom => 2u8,
    };
    let ed = match edge {
        Edge::Bottom => 0u8,
        Edge::Top => 1u8,
        Edge::Left => 2u8,
        Edge::Right => 3u8,
    };
    let custom_bits = spec
        .custom_hex
        .unwrap_or(accent)
        .to_premul_bgra()
        .to_bytes();
    let col_key = u32::from_le_bytes(custom_bits);
    let key = (
        spec.strength,
        spec.roundness,
        spec.spread_percent,
        spec.offset_percent,
        spec.glow,
        cm,
        (radii.max_radius() * 2.0).round() as u16,
        ed,
        col_key,
    );
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let built = build_shadow_nine_grid_bgra(spec, inner_rect, radii, edge, accent);
    CACHE.with(|c| {
        let mut m = c.borrow_mut();
        if m.len() >= 16 {
            m.clear();
        }
        m.insert(key, built.clone());
    });
    built
}
