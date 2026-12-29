//! Core geometry primitives, edge orientation, corner radii, borders, and
//! shadow 9-grid geometry.

use crate::color::Color;

/// 2D point in DIPs (device-independent pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }

    pub fn distance_to(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}

/// 2D extent in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    #[inline]
    pub fn min_side(self) -> f32 {
        self.width.min(self.height).max(0.0)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// Axis-aligned padding / margin insets in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Insets {
    pub const ZERO: Self = Self::uniform(0.0);

    pub const fn uniform(v: f32) -> Self {
        Self {
            left: v,
            top: v,
            right: v,
            bottom: v,
        }
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self {
            left: horizontal,
            top: vertical,
            right: horizontal,
            bottom: vertical,
        }
    }

    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[inline]
    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    #[inline]
    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }
}

/// Axis-aligned rectangle in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };

    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_ltrb(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            x: left,
            y: top,
            width: (right - left).max(0.0),
            height: (bottom - top).max(0.0),
        }
    }

    #[inline]
    pub fn left(self) -> f32 {
        self.x
    }

    #[inline]
    pub fn top(self) -> f32 {
        self.y
    }

    #[inline]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[inline]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[inline]
    pub fn center(self) -> Point {
        Point::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    #[inline]
    pub fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    #[inline]
    pub fn contains(self, pt: Point) -> bool {
        pt.x >= self.x && pt.x < self.right() && pt.y >= self.y && pt.y < self.bottom()
    }

    #[inline]
    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    #[inline]
    pub fn inset(self, insets: Insets) -> Self {
        Self::new(
            self.x + insets.left,
            self.y + insets.top,
            (self.width - insets.horizontal()).max(0.0),
            (self.height - insets.vertical()).max(0.0),
        )
    }

    #[inline]
    pub fn inflate(self, dx: f32, dy: f32) -> Self {
        Self::new(
            self.x - dx,
            self.y - dy,
            (self.width + dx * 2.0).max(0.0),
            (self.height + dy * 2.0).max(0.0),
        )
    }

    pub fn intersection(self, other: Self) -> Option<Self> {
        let l = self.left().max(other.left());
        let t = self.top().max(other.top());
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        if r > l && b > t {
            Some(Self::from_ltrb(l, t, r, b))
        } else {
            None
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::from_ltrb(
            self.left().min(other.left()),
            self.top().min(other.top()),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    /// Mirrors this rectangle horizontally inside `container` for RTL layout.
    pub fn mirror_x(self, container: Self) -> Self {
        let rel_left = self.x - container.x;
        let mirrored_left = container.right() - rel_left - self.width;
        Self::new(mirrored_left, self.y, self.width, self.height)
    }

    pub fn round_px(self) -> Self {
        Self::from_ltrb(
            self.left().round(),
            self.top().round(),
            self.right().round(),
            self.bottom().round(),
        )
    }
}

/// Screen edge where the taskbar is docked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl Edge {
    #[inline]
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }

    #[inline]
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Unit vector pointing from the docked screen edge inward toward the desktop.
    #[inline]
    pub fn inward_normal(self) -> Point {
        match self {
            Self::Bottom => Point::new(0.0, -1.0),
            Self::Top => Point::new(0.0, 1.0),
            Self::Left => Point::new(1.0, 0.0),
            Self::Right => Point::new(-1.0, 0.0),
        }
    }
}

/// Per-corner radii in DIPs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CornerRadii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl CornerRadii {
    pub const ZERO: Self = Self::uniform(0.0);

    pub const fn uniform(r: f32) -> Self {
        Self {
            top_left: r,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        }
    }

    pub const fn new(top_left: f32, top_right: f32, bottom_right: f32, bottom_left: f32) -> Self {
        Self {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    /// Computes uniform corner radius from a normalized percentage `0..=100`
    /// where `100` yields a full pill (`min_side * 0.5`).
    pub fn from_percent(roundness_percent: u8, size: Size) -> Self {
        let pct = (roundness_percent.min(100) as f32) / 100.0;
        let max_r = size.min_side() * 0.5;
        Self::uniform(max_r * pct)
    }

    pub fn clamped(self, size: Size) -> Self {
        let max_r = size.min_side() * 0.5;
        Self {
            top_left: self.top_left.clamp(0.0, max_r),
            top_right: self.top_right.clamp(0.0, max_r),
            bottom_right: self.bottom_right.clamp(0.0, max_r),
            bottom_left: self.bottom_left.clamp(0.0, max_r),
        }
    }

    pub fn max_radius(self) -> f32 {
        self.top_left
            .max(self.top_right)
            .max(self.bottom_right)
            .max(self.bottom_left)
    }
}

/// Glass rim / border visibility mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderMode {
    Off,
    #[default]
    Normal,
    Clear,
}

/// Glass rim / border specification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderSpec {
    pub mode: BorderMode,
    /// Clamped to `0.5..=3.0` px.
    pub thickness: f32,
    pub color: Color,
}

impl BorderSpec {
    pub const MIN_THICKNESS: f32 = 0.5;
    pub const MAX_THICKNESS: f32 = 3.0;

    pub fn new(mode: BorderMode, thickness: f32, color: Color) -> Self {
        Self {
            mode,
            thickness: thickness.clamp(Self::MIN_THICKNESS, Self::MAX_THICKNESS),
            color,
        }
    }

    #[inline]
    pub fn effective_thickness(self) -> f32 {
        if self.mode == BorderMode::Off {
            0.0
        } else {
            self.thickness
                .clamp(Self::MIN_THICKNESS, Self::MAX_THICKNESS)
        }
    }
}

impl Default for BorderSpec {
    fn default() -> Self {
        Self::new(BorderMode::Normal, 1.0, Color::rgba(255, 255, 255, 42))
    }
}

/// Source color selector for glass drop shadows and glows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowColorMode {
    #[default]
    Black,
    Accent,
    Custom,
}

/// Complete customizable shadow specification shared by core config, compose
/// 9-grid brush builder, and offline renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowSpec {
    /// Opacity strength in `0..=100`.
    pub strength: u8,
    /// Corner roundness in `0..=100`.
    pub roundness: u8,
    /// Blur/spread percentage in `25..=220`.
    pub spread_percent: u16,
    /// Directional offset percentage in `-100..=250`.
    pub offset_percent: i16,
    /// Base color mode.
    pub color_mode: ShadowColorMode,
    /// Custom hex RGB color when `color_mode == ShadowColorMode::Custom`.
    pub custom_hex: Option<Color>,
    /// Enables colored ambient glow bleed around the rim.
    pub glow: bool,
}

impl ShadowSpec {
    pub const MIN_SPREAD: u16 = 25;
    pub const MAX_SPREAD: u16 = 220;
    pub const MIN_OFFSET: i16 = -100;
    pub const MAX_OFFSET: i16 = 250;

    pub const fn new() -> Self {
        Self {
            strength: 45,
            roundness: 100,
            spread_percent: 100,
            offset_percent: 100,
            color_mode: ShadowColorMode::Black,
            custom_hex: None,
            glow: false,
        }
    }

    #[inline]
    pub fn clamped_strength(self) -> u8 {
        self.strength.min(100)
    }

    #[inline]
    pub fn clamped_roundness(self) -> u8 {
        self.roundness.min(100)
    }

    #[inline]
    pub fn clamped_spread_percent(self) -> u16 {
        self.spread_percent
            .clamp(Self::MIN_SPREAD, Self::MAX_SPREAD)
    }

    #[inline]
    pub fn clamped_offset_percent(self) -> i16 {
        self.offset_percent
            .clamp(Self::MIN_OFFSET, Self::MAX_OFFSET)
    }

    /// Resolves the effective shadow tint color with alpha derived from `strength`.
    pub fn resolve_color(self, accent: Color) -> Color {
        let base = match self.color_mode {
            ShadowColorMode::Black => Color::BLACK,
            ShadowColorMode::Accent => accent,
            ShadowColorMode::Custom => self.custom_hex.unwrap_or(Color::BLACK),
        };
        let strength_f = self.clamped_strength() as f32 / 100.0;
        let max_alpha = if self.glow { 0.62 } else { 0.50 };
        let alpha = (strength_f * max_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        Color::rgba(base.r, base.g, base.b, alpha)
    }

    /// Computes outer shadow bounds and blur radius for `rect` docked near `edge`.
    pub fn bounds_for(self, rect: Rect, edge: Edge) -> ShadowBounds {
        let spread = self.clamped_spread_percent() as f32 / 100.0;
        let offset_scale = self.clamped_offset_percent() as f32 / 100.0;
        let blur_radius = (12.0 * spread).max(2.0);
        let pad = (blur_radius * 1.35).ceil();
        let shift = 4.0 * offset_scale;
        let (dx, dy) = match edge {
            Edge::Bottom => (0.0, shift),
            Edge::Top => (0.0, shift),
            Edge::Left => (shift, 0.0),
            Edge::Right => (-shift, 0.0),
        };
        let outer = rect.inflate(pad, pad).offset(dx, dy);
        ShadowBounds {
            outer,
            blur_radius,
            offset_x: dx,
            offset_y: dy,
            pad,
        }
    }
}

impl Default for ShadowSpec {
    fn default() -> Self {
        Self::new()
    }
}

/// Computed shadow drawing geometry around a surface rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowBounds {
    pub outer: Rect,
    pub blur_radius: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub pad: f32,
}

impl ShadowBounds {
    /// Computes minimal integer 9-grid bitmap metrics for premultiplied BGRA
    /// compositor brushes (`CompositionNineGridBrush`).
    pub fn nine_grid(self, _inner: Rect, radii: CornerRadii) -> NineGridMetrics {
        let corner = radii.max_radius().ceil() as u32;
        let pad = self.pad.ceil() as u32;
        let slice = (pad + corner).max(4);
        let center = 4_u32;
        let tex_size = slice * 2 + center;
        NineGridMetrics {
            tex_width: tex_size,
            tex_height: tex_size,
            left_slice: slice,
            top_slice: slice,
            right_slice: slice,
            bottom_slice: slice,
            pad,
            corner_radius: radii.max_radius(),
            blur_radius: self.blur_radius,
        }
    }
}

/// Slice insets and texture size for a 9-grid shadow brush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NineGridMetrics {
    pub tex_width: u32,
    pub tex_height: u32,
    pub left_slice: u32,
    pub top_slice: u32,
    pub right_slice: u32,
    pub bottom_slice: u32,
    pub pad: u32,
    pub corner_radius: f32,
    pub blur_radius: f32,
}
