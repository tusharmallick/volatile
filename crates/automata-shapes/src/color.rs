//! Color types, RGB/RGBA/HSL/HSV conversion, WCAG contrast, readable accent
//! extraction, interpolation, and premultiplied BGRA helpers.

/// 8-bit sRGB color with straight (unpremultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const WINDOWS_BLUE: Self = Self::rgb(76, 154, 255);
    pub const AMBER: Self = Self::rgb(255, 185, 64);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    /// Multiplies this color's alpha channel by `factor` clamped to `[0.0, 1.0]`.
    pub fn scale_alpha(self, factor: f32) -> Self {
        let f = if factor.is_nan() {
            0.0
        } else {
            factor.clamp(0.0, 1.0)
        };
        let a = (self.a as f32 * f).round().clamp(0.0, 255.0) as u8;
        self.with_alpha(a)
    }

    /// Parses `#RGB`, `#RRGGBB`, or `#RRGGBBAA` (leading `#` optional).
    pub fn from_hex(input: &str) -> Option<Self> {
        let s = input.trim().strip_prefix('#').unwrap_or(input.trim());
        match s.len() {
            3 => {
                let r = parse_hex_nibble(s.as_bytes()[0])?;
                let g = parse_hex_nibble(s.as_bytes()[1])?;
                let b = parse_hex_nibble(s.as_bytes()[2])?;
                Some(Self::rgb(r * 17, g * 17, b * 17))
            }
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::rgba(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex_rgb(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_hex_rgba(self) -> String {
        format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
    }

    #[inline]
    pub fn to_f32(self) -> ColorF {
        ColorF {
            r: self.r as f32 / 255.0,
            g: self.g as f32 / 255.0,
            b: self.b as f32 / 255.0,
            a: self.a as f32 / 255.0,
        }
    }

    pub fn to_hsl(self) -> Hsl {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = 0.5 * (max + min);
        let delta = max - min;
        if delta <= 1e-6 {
            return Hsl { h: 0.0, s: 0.0, l };
        }
        let s = if l > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        let h = if (max - r).abs() <= 1e-6 {
            ((g - b) / delta).rem_euclid(6.0) * 60.0
        } else if (max - g).abs() <= 1e-6 {
            ((b - r) / delta + 2.0) * 60.0
        } else {
            ((r - g) / delta + 4.0) * 60.0
        };
        Hsl { h, s, l }
    }

    pub fn to_hsv(self) -> Hsv {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let s = if max <= 1e-6 { 0.0 } else { delta / max };
        let h = if delta <= 1e-6 {
            0.0
        } else if (max - r).abs() <= 1e-6 {
            ((g - b) / delta).rem_euclid(6.0) * 60.0
        } else if (max - g).abs() <= 1e-6 {
            ((b - r) / delta + 2.0) * 60.0
        } else {
            ((r - g) / delta + 4.0) * 60.0
        };
        Hsv { h, s, v: max }
    }

    /// Converts to premultiplied 8-bit BGRA for Direct2D / Windows.UI.Composition surfaces.
    #[inline]
    pub fn to_premul_bgra(self) -> PremulBgra {
        let a = self.a as u16;
        let r = ((self.r as u16 * a + 127) / 255) as u8;
        let g = ((self.g as u16 * a + 127) / 255) as u8;
        let b = ((self.b as u16 * a + 127) / 255) as u8;
        PremulBgra { b, g, r, a: self.a }
    }

    /// Porter-Duff `self over dst` alpha compositing in sRGB space.
    pub fn over(self, dst: Self) -> Self {
        let sa = self.a as f32 / 255.0;
        let da = dst.a as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            return Self::TRANSPARENT;
        }
        let blend = |sc: u8, dc: u8| -> u8 {
            let s = sc as f32 / 255.0;
            let d = dc as f32 / 255.0;
            let o = (s * sa + d * da * (1.0 - sa)) / out_a;
            (o * 255.0).round().clamp(0.0, 255.0) as u8
        };
        Self::rgba(
            blend(self.r, dst.r),
            blend(self.g, dst.g),
            blend(self.b, dst.b),
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    /// Linear interpolation between two colors in straight RGBA.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let u = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        let mix = |a: u8, b: u8| -> u8 {
            (a as f32 + (b as f32 - a as f32) * u)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Self::rgba(
            mix(self.r, other.r),
            mix(self.g, other.g),
            mix(self.b, other.b),
            mix(self.a, other.a),
        )
    }

    /// Interpolates in linearized RGB for perceptually smoother glass blends.
    pub fn lerp_linear(self, other: Self, t: f32) -> Self {
        let u = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        let mix_ch = |a: u8, b: u8| -> u8 {
            let la = srgb_to_linear(a as f32 / 255.0);
            let lb = srgb_to_linear(b as f32 / 255.0);
            let out = linear_to_srgb(la + (lb - la) * u);
            (out * 255.0).round().clamp(0.0, 255.0) as u8
        };
        let alpha = (self.a as f32 + (other.a as f32 - self.a as f32) * u)
            .round()
            .clamp(0.0, 255.0) as u8;
        Self::rgba(
            mix_ch(self.r, other.r),
            mix_ch(self.g, other.g),
            mix_ch(self.b, other.b),
            alpha,
        )
    }

    pub fn luminance(self) -> f32 {
        relative_luminance(self)
    }

    pub fn contrast_with(self, other: Self) -> f32 {
        contrast_ratio(self, other)
    }
}

/// Floating-point RGBA color in `[0.0, 1.0]`, compatible with Direct2D color structs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColorF {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorF {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_rgba8(self) -> Color {
        Color::rgba(
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }
}

/// Hue-Saturation-Lightness representation (`h` in `[0, 360)`, `s, l` in `[0, 1]`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsl {
    pub h: f32,
    pub s: f32,
    pub l: f32,
}

impl Hsl {
    pub const fn new(h: f32, s: f32, l: f32) -> Self {
        Self { h, s, l }
    }

    pub fn to_rgba(self, alpha: u8) -> Color {
        let h = self.h.rem_euclid(360.0);
        let s = self.s.clamp(0.0, 1.0);
        let l = self.l.clamp(0.0, 1.0);
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = l - c * 0.5;
        let (rp, gp, bp) = match h as u32 {
            0..60 => (c, x, 0.0),
            60..120 => (x, c, 0.0),
            120..180 => (0.0, c, x),
            180..240 => (0.0, x, c),
            240..300 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Color::rgba(
            ((rp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((gp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((bp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            alpha,
        )
    }
}

/// Hue-Saturation-Value representation (`h` in `[0, 360)`, `s, v` in `[0, 1]`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    pub const fn new(h: f32, s: f32, v: f32) -> Self {
        Self { h, s, v }
    }

    pub fn to_rgba(self, alpha: u8) -> Color {
        let h = self.h.rem_euclid(360.0);
        let s = self.s.clamp(0.0, 1.0);
        let v = self.v.clamp(0.0, 1.0);
        let c = v * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = v - c;
        let (rp, gp, bp) = match h as u32 {
            0..60 => (c, x, 0.0),
            60..120 => (x, c, 0.0),
            120..180 => (0.0, c, x),
            180..240 => (0.0, x, c),
            240..300 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Color::rgba(
            ((rp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((gp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((bp + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            alpha,
        )
    }
}

/// Premultiplied 8-bit BGRA pixel layout (`B, G, R, A` in memory order) for
/// Windows Composition surfaces, WIC bitmaps, and 9-grid shadow brushes.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PremulBgra {
    pub b: u8,
    pub g: u8,
    pub r: u8,
    pub a: u8,
}

impl PremulBgra {
    pub const TRANSPARENT: Self = Self {
        b: 0,
        g: 0,
        r: 0,
        a: 0,
    };

    #[inline]
    pub fn to_bytes(self) -> [u8; 4] {
        [self.b, self.g, self.r, self.a]
    }

    pub fn to_rgba(self) -> Color {
        if self.a == 0 {
            return Color::TRANSPARENT;
        }
        let a = self.a as f32;
        Color::rgba(
            ((self.r as f32 * 255.0) / a).round().clamp(0.0, 255.0) as u8,
            ((self.g as f32 * 255.0) / a).round().clamp(0.0, 255.0) as u8,
            ((self.b as f32 * 255.0) / a).round().clamp(0.0, 255.0) as u8,
            self.a,
        )
    }
}

fn parse_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// WCAG 2.1 relative luminance in `[0.0, 1.0]`.
pub fn relative_luminance(c: Color) -> f32 {
    let r = srgb_to_linear(c.r as f32 / 255.0);
    let g = srgb_to_linear(c.g as f32 / 255.0);
    let b = srgb_to_linear(c.b as f32 / 255.0);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Picks crisp light or dark ink for maximum readability over `background`.
pub fn readable_foreground(background: Color) -> Color {
    let dark_ink = Color::rgb(17, 17, 20);
    if contrast_ratio(Color::WHITE, background) >= contrast_ratio(dark_ink, background) {
        Color::WHITE
    } else {
        dark_ink
    }
}

/// Nudges `foreground`'s HSL lightness toward brighter or darker until it meets
/// `min_ratio` against `background`.
pub fn ensure_contrast(foreground: Color, background: Color, min_ratio: f32) -> Color {
    if contrast_ratio(foreground, background) >= min_ratio {
        return foreground;
    }
    let bg_lum = relative_luminance(background);
    let lighten = bg_lum < 0.5;
    let mut hsl = foreground.to_hsl();
    for _ in 0..40 {
        if lighten {
            hsl.l = (hsl.l + 0.025).min(0.96);
        } else {
            hsl.l = (hsl.l - 0.025).max(0.08);
        }
        let candidate = hsl.to_rgba(foreground.a);
        if contrast_ratio(candidate, background) >= min_ratio {
            return candidate;
        }
    }
    readable_foreground(background).with_alpha(foreground.a)
}

/// Extracts the most expressive, readable accent color from sampled wallpaper or
/// album-art pixels by clustering into 12 hue buckets weighted by saturation and
/// mid-lightness, then adjusting contrast against `background`.
pub fn readable_accent_from_samples(
    samples: &[Color],
    background: Color,
    min_contrast: f32,
) -> Color {
    if samples.is_empty() {
        return ensure_contrast(Color::WINDOWS_BLUE, background, min_contrast);
    }

    let mut bucket_weight = [0.0_f32; 12];
    let mut bucket_r = [0.0_f32; 12];
    let mut bucket_g = [0.0_f32; 12];
    let mut bucket_b = [0.0_f32; 12];

    for &px in samples {
        if px.a < 128 {
            continue;
        }
        let hsl = px.to_hsl();
        if hsl.s < 0.14 || hsl.l < 0.12 || hsl.l > 0.90 {
            continue;
        }
        let idx = ((hsl.h / 30.0).floor() as usize).min(11);
        let mid_bonus = 1.0 - (hsl.l - 0.52).abs() * 1.4;
        let w = (hsl.s * hsl.s) * mid_bonus.max(0.2);
        bucket_weight[idx] += w;
        bucket_r[idx] += px.r as f32 * w;
        bucket_g[idx] += px.g as f32 * w;
        bucket_b[idx] += px.b as f32 * w;
    }

    let mut best_idx = 0usize;
    let mut best_w = 0.0_f32;
    for (i, &w) in bucket_weight.iter().enumerate() {
        if w > best_w {
            best_w = w;
            best_idx = i;
        }
    }

    let seed = if best_w <= 1e-4 {
        Color::WINDOWS_BLUE
    } else {
        Color::rgb(
            (bucket_r[best_idx] / best_w).round().clamp(0.0, 255.0) as u8,
            (bucket_g[best_idx] / best_w).round().clamp(0.0, 255.0) as u8,
            (bucket_b[best_idx] / best_w).round().clamp(0.0, 255.0) as u8,
        )
    };
    let mut hsl = seed.to_hsl();
    hsl.s = hsl.s.clamp(0.45, 0.88);
    ensure_contrast(hsl.to_rgba(255), background, min_contrast)
}
