//! Pure, Windows-independent layout engine supporting all four screen edges,
//! multiple resolutions, standard/compact/tablet presets, floating docks,
//! three drag-and-drop zones, vertical orientation adaptation, RTL mirroring,
//! live interactive popup contexts, UI Automation names/values, and text
//! truncation tracking.

use automata_core::{
    BarAlignment, CombineMode, Config, DockEdge, Localizer, PillRestingState, SearchMode,
    SimpleDate, StableWindowOrder, StartStyle, StickerAnchor, WindowInfo, desktop_tag_color,
    keys_of, merged_taskbar_entries_ordered,
};
use automata_shapes::{Color, Insets, Rect};

use crate::panels::{
    ActiveTimer, StartAppItem, TodoItem, display_setting_value, eval_start_search_all,
    page_from_slug, setting_slider_value,
};

/// Semantic kind of a laid-out UI element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    BarSurface,
    Divider,
    StartButton,
    SearchBox,
    DesktopDots,
    TagBadge,
    AppButton,
    Sticker,
    DynamicPill,
    WidgetsButton,
    QuickSettingsButton,
    ClipboardButton,
    Clock,
    ShowDesktop,
    PanelSurface,
    PanelHeader,
    SidebarItem,
    Card,
    SettingRow,
    Toggle,
    Slider,
    Button,
    CalendarCell,
    WeekdayHeader,
    QrMatrix,
}

/// Single laid-out interactive or visual element with accessibility metadata.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayoutNode {
    pub(crate) kind: NodeKind,
    pub(crate) id: String,
    pub(crate) rect: Rect,
    pub(crate) label: String,
    pub(crate) secondary: String,
    #[allow(dead_code)]
    pub(crate) accessible_name: String,
    #[allow(dead_code)]
    pub(crate) accessible_value: String,
    pub(crate) accent: Option<Color>,
    pub(crate) active: bool,
    pub(crate) badge_count: u32,
    pub(crate) indicator_count: u32,
    #[allow(dead_code)]
    pub(crate) truncated: bool,
    pub(crate) value_0_100: Option<u8>,
}

/// Recorded truncation emitted to stdout by `volatile.exe --render`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TruncatedText {
    pub(crate) node_id: String,
    pub(crate) original: String,
    pub(crate) rendered: String,
}

/// Dynamic live data passed when laying out interactive popup panels.
#[derive(Debug, Clone)]
pub(crate) struct PanelContext<'a> {
    pub(crate) today: SimpleDate,
    pub(crate) cal_year: i32,
    pub(crate) cal_month: u8,
    pub(crate) start_query: &'a str,
    pub(crate) start_favorites: &'a [StartAppItem],
    pub(crate) installed_apps: &'a [StartAppItem],
    pub(crate) start_scroll: usize,
    pub(crate) todos: &'a [TodoItem],
    pub(crate) volume_pct: u8,
    pub(crate) muted: bool,
    pub(crate) net_connected: bool,
    pub(crate) net_label: &'a str,
    pub(crate) clipboard_items: &'a [(u64, String, bool)],
    pub(crate) clipboard_qr_text: Option<&'a str>,
    pub(crate) active_timer: Option<&'a ActiveTimer>,
    pub(crate) context_items: &'a [(String, String, bool)],
    pub(crate) status_note: &'a str,
    pub(crate) time_text: &'a str,
}

impl Default for PanelContext<'static> {
    fn default() -> Self {
        Self {
            today: SimpleDate {
                year: 2026,
                month: 12,
                day: 29,
            },
            cal_year: 2026,
            cal_month: 12,
            start_query: "",
            start_favorites: &[],
            installed_apps: &[],
            start_scroll: 0,
            todos: &[],
            volume_pct: 68,
            muted: false,
            net_connected: true,
            net_label: "Connected",
            clipboard_items: &[],
            clipboard_qr_text: None,
            active_timer: None,
            context_items: &[],
            status_note: "",
            time_text: "20:40",
        }
    }
}

/// Complete scene produced by the shared layout engine for both live overlay
/// painting and offline deterministic PNG rendering.
#[derive(Debug, Clone)]
pub(crate) struct ViewScene {
    #[allow(dead_code)]
    pub(crate) view_name: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) edge: DockEdge,
    pub(crate) is_rtl: bool,
    pub(crate) bar_rect: Rect,
    pub(crate) nodes: Vec<LayoutNode>,
    pub(crate) truncations: Vec<TruncatedText>,
}

impl ViewScene {
    pub(crate) fn hit_test(&self, x: f32, y: f32) -> Option<&LayoutNode> {
        let pt = automata_shapes::Point::new(x, y);
        self.nodes.iter().rev().find(|n| {
            !matches!(
                n.kind,
                NodeKind::BarSurface | NodeKind::PanelSurface | NodeKind::Divider
            ) && n.rect.contains(pt)
        })
    }
}

/// Dynamic bar inputs shared by offline rendering and the live shell.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BarDynamic<'a> {
    pub(crate) active_desktop: u32,
    pub(crate) is_rtl: bool,
    pub(crate) dpi_scale: f32,
    pub(crate) window_order: Option<&'a StableWindowOrder>,
    pub(crate) pinned_override: Option<&'a [automata_core::PinnedAppConfig]>,
    pub(crate) hidden_islands: &'a [String],
    pub(crate) time_text: &'a str,
    pub(crate) date_text: &'a str,
    pub(crate) pill_override: Option<&'a str>,
    pub(crate) greeting_key: &'a str,
    pub(crate) has_active_timer: bool,
}

/// Computes the primary taskbar/dock layout for any monitor rectangle and edge.
pub(crate) fn compute_bar_scene(
    view_name: &str,
    surface_w: u32,
    surface_h: u32,
    cfg: &Config,
    loc: &Localizer,
    windows: &[WindowInfo],
    dyn_bar: BarDynamic<'_>,
) -> ViewScene {
    let BarDynamic {
        active_desktop,
        is_rtl,
        dpi_scale,
        window_order,
        pinned_override,
        hidden_islands,
        time_text,
        date_text,
        pill_override,
        greeting_key,
        has_active_timer,
    } = dyn_bar;
    let is_hidden = |name: &str| hidden_islands.iter().any(|h| h.eq_ignore_ascii_case(name));
    let active_pins = pinned_override.unwrap_or(&cfg.pinned_apps);
    let edge = cfg.layout.edge;
    let dpi = dpi_scale.clamp(0.75, 3.0);
    let scale = (cfg.layout.ui_scale.clamp(70, 150) as f32 / 100.0) * dpi;
    let (base_h, base_slot, _spacing_metric) = cfg.layout.size_preset.metrics();
    let thickness = (base_h * scale).round().clamp(28.0, 140.0);
    let slot = (base_slot * scale).round().clamp(30.0, 144.0);
    let float_pad = if cfg.layout.floating_dock {
        (cfg.layout.dock_distance.min(24) as f32 * scale).round()
    } else {
        0.0
    };
    let screen = Rect::new(0.0, 0.0, surface_w as f32, surface_h as f32);
    let item_gap = (cfg.layout.app_spacing.clamp(-4, 14) as f32 * scale).round();

    let mut nodes = Vec::new();
    let mut truncations = Vec::new();

    if matches!(edge, DockEdge::Bottom | DockEdge::Top) {
        let bar_y = if edge == DockEdge::Bottom {
            (screen.height - thickness - float_pad).max(0.0)
        } else {
            float_pad.min((screen.height - thickness).max(0.0))
        };
        let outer_margin = if cfg.layout.floating_dock { 16.0 } else { 0.0 };
        let max_bar_w = (screen.width - outer_margin * 2.0).max(200.0);

        type ZoneItem = (
            NodeKind,
            String,
            f32,
            String,
            String,
            Option<Color>,
            bool,
            u32,
            u32,
        );
        let mut left_items: Vec<ZoneItem> = Vec::new();
        let mut mid_items: Vec<ZoneItem> = Vec::new();
        let mut right_items: Vec<ZoneItem> = Vec::new();

        if cfg.start_search.start_style != StartStyle::Hidden && !is_hidden("start") {
            left_items.push((
                NodeKind::StartButton,
                "start".into(),
                slot,
                loc.t("nav.start").into(),
                String::new(),
                None,
                false,
                0,
                0,
            ));
        }
        if !is_hidden("search") {
            match cfg.start_search.search_mode {
                SearchMode::Hidden => {}
                SearchMode::IconOnly => {
                    left_items.push((
                        NodeKind::SearchBox,
                        "search".into(),
                        slot * 0.9,
                        loc.t("nav.search").into(),
                        String::new(),
                        None,
                        false,
                        0,
                        0,
                    ));
                }
                SearchMode::SearchBox => {
                    let sw = (146.0 * scale).min(max_bar_w * 0.18).max(72.0);
                    left_items.push((
                        NodeKind::SearchBox,
                        "search".into(),
                        sw,
                        loc.t("nav.search").into(),
                        String::new(),
                        None,
                        false,
                        0,
                        0,
                    ));
                }
            }
        }
        if cfg.personalization.tag_enabled && !cfg.personalization.tag_text.trim().is_empty() {
            let tw = (76.0 * scale).max(52.0);
            left_items.push((
                NodeKind::TagBadge,
                "tag".into(),
                tw,
                cfg.personalization.tag_text.clone(),
                cfg.personalization.tag_emoji.clone(),
                Color::from_hex(&cfg.personalization.tag_color),
                false,
                0,
                0,
            ));
        }
        let desktop_count = cfg.desktops.len().clamp(1, 5);
        if desktop_count > 1 || cfg.layout.alignment == BarAlignment::Center {
            let dw = (desktop_count.max(2) as f32 * 14.0 + 16.0) * scale;
            let dc = desktop_tag_color(
                active_desktop,
                cfg.desktops
                    .get(active_desktop as usize)
                    .map(|d| d.color_hex.as_str()),
            );
            left_items.push((
                NodeKind::DesktopDots,
                "desktops".into(),
                dw,
                loc.t("nav.desktops").into(),
                format!("{}", active_desktop + 1),
                Some(dc),
                false,
                0,
                desktop_count as u32,
            ));
        }

        let label_extra = if cfg.layout.show_app_labels {
            (cfg.layout.label_max_width.clamp(48, 160) as f32 * scale * 0.72).round()
        } else {
            0.0
        };
        let mut entries = merged_taskbar_entries_ordered(
            active_pins,
            windows,
            cfg.taskbar.combine_mode,
            false,
            window_order,
        );
        if cfg.taskbar.combine_mode == CombineMode::WhenFull {
            let est_mid = entries.len() as f32 * (slot + label_extra + item_gap.max(0.0));
            if est_mid > max_bar_w * 0.62 {
                entries = merged_taskbar_entries_ordered(
                    active_pins,
                    windows,
                    cfg.taskbar.combine_mode,
                    true,
                    window_order,
                );
            }
        }
        let mut emitted_pinned = false;
        let mut emitted_pr_div = false;
        for entry in &entries {
            if entry.pinned {
                emitted_pinned = true;
            } else if emitted_pinned && !emitted_pr_div && cfg.layout.show_dividers {
                mid_items.push((
                    NodeKind::Divider,
                    "div-pinned-running".into(),
                    (9.0 * scale).max(6.0),
                    String::new(),
                    String::new(),
                    None,
                    false,
                    0,
                    0,
                ));
                emitted_pr_div = true;
            }
            let accent = Color::from_hex(&entry.color_override);
            mid_items.push((
                NodeKind::AppButton,
                format!("app:{}", entry.id),
                slot + label_extra,
                entry.display_name.clone(),
                entry.app_id.clone(),
                accent,
                entry.active,
                entry.badge_count,
                entry.windows.len() as u32,
            ));
        }

        for st in &cfg.stickers {
            let target = match st.anchor {
                StickerAnchor::ByStart => &mut left_items,
                StickerAnchor::EndOfApps => &mut mid_items,
                StickerAnchor::ByClock | StickerAnchor::OnPill => &mut right_items,
            };
            target.push((
                NodeKind::Sticker,
                format!("sticker:{}", st.id),
                (30.0 * st.scale.clamp(0.7, 1.6) * scale).round(),
                if st.caption.is_empty() {
                    st.value.clone()
                } else {
                    st.caption.clone()
                },
                st.value.clone(),
                Color::from_hex(&st.tint_hex),
                false,
                0,
                0,
            ));
        }

        if cfg.pill.enabled && !is_hidden("pill") {
            let pill_label = if let Some(ov) = pill_override {
                ov.to_string()
            } else {
                match cfg.pill.resting_state {
                    PillRestingState::Greeting => loc.t(greeting_key).to_string(),
                    PillRestingState::Date => date_text.to_string(),
                    // Online weather is deferred under the core-first zero-cost directive.
                    PillRestingState::Weather => String::new(),
                    PillRestingState::OwnWords => {
                        if cfg.pill.own_words.is_empty() {
                            loc.t("app.name").to_string()
                        } else {
                            cfg.pill.own_words.clone()
                        }
                    }
                    PillRestingState::Dot => "•".to_string(),
                    PillRestingState::Nothing => String::new(),
                }
            };
            if !pill_label.is_empty() {
                let pw = if cfg.pill.resting_state == PillRestingState::Dot && !has_active_timer {
                    28.0 * scale
                } else {
                    (144.0 * scale).min(max_bar_w * 0.22)
                };
                right_items.push((
                    NodeKind::DynamicPill,
                    "pill".into(),
                    pw,
                    pill_label,
                    if has_active_timer {
                        "timer".into()
                    } else {
                        "live".into()
                    },
                    None,
                    has_active_timer,
                    0,
                    0,
                ));
            }
        }

        if cfg.widgets.enabled && !is_hidden("widgets") {
            right_items.push((
                NodeKind::WidgetsButton,
                "widgets".into(),
                slot * 0.85,
                loc.t("nav.widgets").into(),
                String::new(),
                None,
                false,
                0,
                0,
            ));
        }
        right_items.push((
            NodeKind::QuickSettingsButton,
            "quick-settings".into(),
            (66.0 * scale).max(52.0),
            loc.t("nav.quick_settings").into(),
            "wifi vol".into(),
            None,
            false,
            0,
            0,
        ));
        if cfg.clipboard.enabled && !is_hidden("clipboard") {
            right_items.push((
                NodeKind::ClipboardButton,
                "clipboard".into(),
                slot * 0.78,
                loc.t("nav.clipboard").into(),
                String::new(),
                None,
                false,
                0,
                0,
            ));
        }
        let clock_w = (74.0 * scale).max(58.0);
        right_items.push((
            NodeKind::Clock,
            "clock".into(),
            clock_w,
            time_text.into(),
            date_text.into(),
            None,
            false,
            0,
            0,
        ));
        if cfg.taskbar.show_desktop_button {
            right_items.push((
                NodeKind::ShowDesktop,
                "show-desktop".into(),
                (12.0 * scale).max(10.0),
                loc.t("nav.show_desktop").into(),
                String::new(),
                None,
                false,
                0,
                0,
            ));
        }

        let gap_pad = 6.0 * scale;
        let div_w = if cfg.layout.show_dividers {
            11.0 * scale
        } else {
            4.0 * scale
        };
        let sum_zone = |items: &[ZoneItem]| -> f32 {
            if items.is_empty() {
                0.0
            } else {
                items.iter().map(|i| i.2).sum::<f32>()
                    + (items.len().saturating_sub(1) as f32) * item_gap.max(0.0)
            }
        };

        let left_w = sum_zone(&left_items);
        let mid_w = sum_zone(&mid_items);
        let right_w = sum_zone(&right_items);
        let natural_w = gap_pad * 2.0 + left_w + div_w + mid_w + div_w + right_w;
        let bar_w = if cfg.layout.alignment == BarAlignment::Left && !cfg.layout.floating_dock {
            screen.width
        } else {
            natural_w.min(max_bar_w).max(200.0)
        };
        let bar_x = if cfg.layout.alignment == BarAlignment::Left {
            outer_margin
        } else {
            ((screen.width - bar_w) * 0.5).max(outer_margin)
        };
        let bar_rect = Rect::new(bar_x, bar_y, bar_w, thickness);

        let avail_items_w = (bar_w - gap_pad * 2.0 - div_w * 2.0).max(120.0);
        let content_sum = (left_w + mid_w + right_w).max(1.0);
        let compress = (avail_items_w / content_sum).min(1.0);

        nodes.push(LayoutNode {
            kind: NodeKind::BarSurface,
            id: "bar-surface".into(),
            rect: bar_rect,
            label: loc.t("app.name").into(),
            secondary: String::new(),
            accessible_name: loc.t("app.name").into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });

        let mut cursor_x = bar_rect.x + gap_pad;
        let ordered_zones = &cfg.layout.zone_order;
        let emit_zone = |zone_name: &str,
                         nodes: &mut Vec<LayoutNode>,
                         truncs: &mut Vec<TruncatedText>,
                         cursor_x: &mut f32,
                         add_div: bool| {
            let items = match zone_name {
                "left" => &left_items,
                "middle" => &mid_items,
                _ => &right_items,
            };
            for (kind, id, raw_w, label, secondary, accent, active, badge, ind) in items {
                let w = (*raw_w * compress).max(8.0);
                let raw_rect = if *kind == NodeKind::Divider {
                    Rect::new(
                        *cursor_x + (w - 1.0) * 0.5,
                        bar_rect.y + 10.0,
                        1.0,
                        (bar_rect.height - 20.0).max(6.0),
                    )
                } else {
                    Rect::new(
                        *cursor_x,
                        bar_rect.y + 4.0,
                        w,
                        (bar_rect.height - 8.0).max(16.0),
                    )
                };
                let rect = if is_rtl {
                    raw_rect.mirror_x(bar_rect)
                } else {
                    raw_rect
                };
                let font_scale = if scale >= 1.25 { 2 } else { 1 };
                let max_text_w = match kind {
                    NodeKind::SearchBox => (w - 28.0).max(10.0),
                    NodeKind::DynamicPill => (w - 24.0).max(10.0),
                    NodeKind::TagBadge => (w - 14.0).max(10.0),
                    NodeKind::AppButton if cfg.layout.show_app_labels => (w - slot * 0.85).max(8.0),
                    _ => w - 4.0,
                };
                let (rendered_label, was_trunc) = if matches!(
                    kind,
                    NodeKind::SearchBox | NodeKind::DynamicPill | NodeKind::TagBadge
                ) || (*kind == NodeKind::AppButton
                    && cfg.layout.show_app_labels)
                {
                    crate::font::truncate_text(label, max_text_w, font_scale)
                } else {
                    (label.clone(), false)
                };
                if was_trunc {
                    truncs.push(TruncatedText {
                        node_id: id.clone(),
                        original: label.clone(),
                        rendered: rendered_label.clone(),
                    });
                }
                nodes.push(LayoutNode {
                    kind: *kind,
                    id: id.clone(),
                    rect,
                    label: rendered_label,
                    secondary: secondary.clone(),
                    accessible_name: label.clone(),
                    accessible_value: secondary.clone(),
                    accent: *accent,
                    active: *active,
                    badge_count: *badge,
                    indicator_count: *ind,
                    truncated: was_trunc,
                    value_0_100: None,
                });
                *cursor_x += w + item_gap.max(0.0) * compress;
            }
            if add_div && cfg.layout.show_dividers {
                let div_raw = Rect::new(
                    *cursor_x + 4.0 * compress,
                    bar_rect.y + 10.0,
                    1.0,
                    (bar_rect.height - 20.0).max(6.0),
                );
                let div_rect = if is_rtl {
                    div_raw.mirror_x(bar_rect)
                } else {
                    div_raw
                };
                nodes.push(LayoutNode {
                    kind: NodeKind::Divider,
                    id: format!("div-{zone_name}"),
                    rect: div_rect,
                    label: String::new(),
                    secondary: String::new(),
                    accessible_name: String::new(),
                    accessible_value: String::new(),
                    accent: None,
                    active: false,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
                *cursor_x += div_w * compress;
            } else if add_div {
                *cursor_x += div_w * compress;
            }
        };

        for (zi, zone) in ordered_zones.iter().enumerate() {
            emit_zone(
                zone,
                &mut nodes,
                &mut truncations,
                &mut cursor_x,
                zi + 1 < ordered_zones.len(),
            );
        }

        for n in &mut nodes {
            if n.kind != NodeKind::BarSurface {
                let r = n.rect;
                let left = r.left().max(bar_rect.left());
                let right = r.right().min(bar_rect.right());
                n.rect = Rect::from_ltrb(
                    left,
                    r.top().max(bar_rect.top()),
                    right,
                    r.bottom().min(bar_rect.bottom()),
                );
            }
        }

        return ViewScene {
            view_name: view_name.to_string(),
            width: surface_w,
            height: surface_h,
            edge,
            is_rtl,
            bar_rect,
            nodes,
            truncations,
        };
    }

    // Vertical docked edge (Left / Right)
    let v_entries = merged_taskbar_entries_ordered(
        active_pins,
        windows,
        cfg.taskbar.combine_mode,
        true,
        window_order,
    );
    let bar_w = (thickness + 24.0 * dpi)
        .clamp(58.0 * dpi, 136.0)
        .min(screen.width.max(48.0));
    let bar_x = if edge == DockEdge::Left {
        float_pad.min((screen.width - bar_w).max(0.0))
    } else {
        (screen.width - bar_w - float_pad).max(0.0)
    };
    let v_margin = if cfg.layout.floating_dock { 16.0 } else { 0.0 };
    let max_bar_h = (screen.height - v_margin * 2.0).max(200.0);
    let slot_v = (slot * 0.94).round().max(36.0);
    let count = 2 + v_entries.len() + 4; // start, search, apps, widgets, qs, clipboard, clock
    let natural_h = count as f32 * (slot_v + 6.0) + 28.0;
    let bar_h = natural_h.min(max_bar_h);
    let bar_y = ((screen.height - bar_h) * 0.5).max(v_margin);
    let bar_rect = Rect::new(bar_x, bar_y, bar_w, bar_h);

    nodes.push(LayoutNode {
        kind: NodeKind::BarSurface,
        id: "bar-surface".into(),
        rect: bar_rect,
        label: loc.t("app.name").into(),
        secondary: String::new(),
        accessible_name: loc.t("app.name").into(),
        accessible_value: String::new(),
        accent: None,
        active: false,
        badge_count: 0,
        indicator_count: 0,
        truncated: false,
        value_0_100: None,
    });

    let step = ((bar_h - 16.0) / count.max(1) as f32).max(26.0);
    let item_h = (step - 4.0).max(22.0);
    let mut cy = bar_y + 8.0;
    let mut push_v =
        |kind: NodeKind, id: &str, label: &str, secondary: &str, active: bool, ind: u32| {
            nodes.push(LayoutNode {
                kind,
                id: id.into(),
                rect: Rect::new(bar_x + 5.0, cy, (bar_w - 10.0).max(24.0), item_h),
                label: label.into(),
                secondary: secondary.into(),
                accessible_name: label.into(),
                accessible_value: secondary.into(),
                accent: None,
                active,
                badge_count: 0,
                indicator_count: ind,
                truncated: false,
                value_0_100: None,
            });
            cy += step;
        };

    push_v(
        NodeKind::StartButton,
        "start",
        loc.t("nav.start"),
        "",
        false,
        0,
    );
    push_v(
        NodeKind::SearchBox,
        "search",
        loc.t("nav.search"),
        "",
        false,
        0,
    );
    for entry in &v_entries {
        push_v(
            NodeKind::AppButton,
            &format!("app:{}", entry.id),
            &entry.display_name,
            &entry.app_id,
            entry.active,
            entry.windows.len() as u32,
        );
    }
    push_v(
        NodeKind::WidgetsButton,
        "widgets",
        loc.t("nav.widgets"),
        "",
        false,
        0,
    );
    push_v(
        NodeKind::QuickSettingsButton,
        "quick-settings",
        loc.t("nav.quick_settings"),
        "",
        false,
        0,
    );
    push_v(
        NodeKind::ClipboardButton,
        "clipboard",
        loc.t("nav.clipboard"),
        "",
        false,
        0,
    );
    push_v(NodeKind::Clock, "clock", time_text, date_text, false, 0);

    ViewScene {
        view_name: view_name.to_string(),
        width: surface_w,
        height: surface_h,
        edge,
        is_rtl,
        bar_rect,
        nodes,
        truncations,
    }
}

/// Fits a source rectangle of size `(src_w, src_h)` centered inside `bounds`
/// while preserving aspect ratio (never stretches live DWM thumbnails).
pub(crate) fn fit_aspect_rect(src_w: i32, src_h: i32, bounds: Rect) -> Rect {
    if src_w <= 0 || src_h <= 0 || bounds.is_empty() {
        return bounds;
    }
    let sw = src_w as f32;
    let sh = src_h as f32;
    let scale = (bounds.width / sw).min(bounds.height / sh);
    let rw = (sw * scale).max(1.0);
    let rh = (sh * scale).max(1.0);
    Rect::new(
        bounds.x + (bounds.width - rw) * 0.5,
        bounds.y + (bounds.height - rh) * 0.5,
        rw,
        rh,
    )
}

/// Computes the live DWM hover thumbnail preview popover scene plus the exact
/// client-coordinate destination slot for each window's DWM thumbnail.
pub(crate) fn compute_preview_scene(
    cfg: &Config,
    is_rtl: bool,
    windows: &[WindowInfo],
    monitor_max_w: u32,
) -> (ViewScene, Vec<(u64, Rect)>) {
    let shown = windows.len().clamp(1, 4);
    let pad = 10.0_f32;
    let gap = 10.0_f32;
    let max_total = (monitor_max_w as f32 - 32.0).max(220.0);
    let card_w = ((max_total - pad * 2.0 - gap * (shown as f32 - 1.0)) / shown as f32)
        .clamp(150.0, 216.0)
        .floor();
    let card_h = 152.0_f32;
    let total_w = (pad * 2.0 + shown as f32 * card_w + (shown as f32 - 1.0) * gap).ceil() as u32;
    let total_h = (pad * 2.0 + card_h).ceil() as u32;
    let panel = Rect::new(0.0, 0.0, total_w as f32, total_h as f32);

    let mut nodes = vec![LayoutNode {
        kind: NodeKind::PanelSurface,
        id: "panel-surface".into(),
        rect: panel,
        label: "preview".into(),
        secondary: String::new(),
        accessible_name: "Window previews".into(),
        accessible_value: String::new(),
        accent: None,
        active: false,
        badge_count: 0,
        indicator_count: 0,
        truncated: false,
        value_0_100: None,
    }];
    let mut slots = Vec::with_capacity(shown);

    for (i, win) in windows.iter().take(shown).enumerate() {
        let raw_card = Rect::new(pad + i as f32 * (card_w + gap), pad, card_w, card_h);
        let card = if is_rtl {
            raw_card.mirror_x(panel)
        } else {
            raw_card
        };
        nodes.push(LayoutNode {
            kind: NodeKind::Card,
            id: format!("prev:win:{}", win.hwnd),
            rect: card,
            label: String::new(),
            secondary: String::new(),
            accessible_name: win.title.clone(),
            accessible_value: String::new(),
            accent: None,
            active: win.active,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });

        let close_w = 22.0_f32;
        let close_rect = if is_rtl {
            Rect::new(card.left() + 6.0, card.top() + 5.0, close_w, 20.0)
        } else {
            Rect::new(
                card.right() - close_w - 6.0,
                card.top() + 5.0,
                close_w,
                20.0,
            )
        };
        let title_x = if is_rtl {
            close_rect.right() + 6.0
        } else {
            card.left() + 8.0
        };
        let title_w = (card.width - close_w - 22.0).max(40.0);
        let (title_disp, _) = crate::font::truncate_text(&win.title, title_w, 1);
        nodes.push(LayoutNode {
            kind: NodeKind::WeekdayHeader,
            id: format!("prev:title:{}", win.hwnd),
            rect: Rect::new(title_x, card.top() + 5.0, title_w, 20.0),
            label: title_disp,
            secondary: "left".into(),
            accessible_name: win.title.clone(),
            accessible_value: String::new(),
            accent: None,
            active: win.active,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: format!("prev:close:{}", win.hwnd),
            rect: close_rect,
            label: "X".into(),
            secondary: String::new(),
            accessible_name: format!("Close {}", win.title),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });

        let thumb_slot = Rect::new(
            card.left() + 6.0,
            card.top() + 30.0,
            (card.width - 12.0).max(40.0),
            (card.height - 38.0).max(40.0),
        );
        if win.minimized {
            nodes.push(LayoutNode {
                kind: NodeKind::WeekdayHeader,
                id: format!("prev:min:{}", win.hwnd),
                rect: thumb_slot,
                label: "Minimized".into(),
                secondary: String::new(),
                accessible_name: "Window is minimized".into(),
                accessible_value: String::new(),
                accent: None,
                active: false,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
        slots.push((win.hwnd, thumb_slot));
    }

    (
        ViewScene {
            view_name: "preview".into(),
            width: total_w,
            height: total_h,
            edge: cfg.layout.edge,
            is_rtl,
            bar_rect: panel,
            nodes,
            truncations: Vec::new(),
        },
        slots,
    )
}

/// Offline / default wrapper around [`compute_panel_scene_with_ctx`].
pub(crate) fn compute_panel_scene(
    view_name: &str,
    surface_w: u32,
    surface_h: u32,
    cfg: &Config,
    loc: &Localizer,
    is_rtl: bool,
) -> ViewScene {
    compute_panel_scene_with_ctx(
        view_name,
        surface_w,
        surface_h,
        cfg,
        loc,
        is_rtl,
        &PanelContext::default(),
    )
}

/// Computes interactive panel scenes for `settings-*`, `start`, `widgets`,
/// `quick-settings`, `clock`, and `clipboard`.
pub(crate) fn compute_panel_scene_with_ctx(
    view_name: &str,
    surface_w: u32,
    surface_h: u32,
    cfg: &Config,
    loc: &Localizer,
    is_rtl: bool,
    ctx: &PanelContext<'_>,
) -> ViewScene {
    if view_name == "app-context" {
        let panel = Rect::new(
            8.0,
            8.0,
            (surface_w as f32 - 16.0).max(80.0),
            (surface_h as f32 - 16.0).max(40.0),
        );
        let mut ctx_nodes = vec![LayoutNode {
            kind: NodeKind::PanelSurface,
            id: "panel-surface".into(),
            rect: panel,
            label: "app-context".into(),
            secondary: String::new(),
            accessible_name: "App context menu".into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        }];
        let row_h = 30.0_f32;
        for (i, (id, label, active)) in ctx.context_items.iter().enumerate() {
            let y = panel.y + 8.0 + i as f32 * (row_h + 4.0);
            if y + row_h > panel.bottom() - 4.0 {
                break;
            }
            let (rendered, tr) = crate::font::truncate_text(label, panel.width - 36.0, 1);
            ctx_nodes.push(LayoutNode {
                kind: NodeKind::Button,
                id: id.clone(),
                rect: Rect::new(panel.x + 8.0, y, (panel.width - 16.0).max(40.0), row_h),
                label: rendered,
                secondary: String::new(),
                accessible_name: label.clone(),
                accessible_value: String::new(),
                accent: None,
                active: *active,
                badge_count: 0,
                indicator_count: 0,
                truncated: tr,
                value_0_100: None,
            });
        }
        return ViewScene {
            view_name: view_name.to_string(),
            width: surface_w,
            height: surface_h,
            edge: cfg.layout.edge,
            is_rtl,
            bar_rect: panel,
            nodes: ctx_nodes,
            truncations: Vec::new(),
        };
    }

    let container = Rect::new(0.0, 0.0, surface_w as f32, surface_h as f32);
    let panel = container.inset(Insets::uniform(24.0));
    let mut nodes = Vec::new();
    let mut truncations = Vec::new();

    nodes.push(LayoutNode {
        kind: NodeKind::PanelSurface,
        id: "panel-surface".into(),
        rect: panel,
        label: view_name.into(),
        secondary: String::new(),
        accessible_name: view_name.into(),
        accessible_value: String::new(),
        accent: None,
        active: false,
        badge_count: 0,
        indicator_count: 0,
        truncated: false,
        value_0_100: None,
    });

    let header_rect = Rect::new(panel.x + 20.0, panel.y + 16.0, panel.width - 40.0, 38.0);
    let header_title = match view_name {
        "start" => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.start")),
        "widgets" => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.widgets")),
        "quick-settings" => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.quick_settings")),
        "clock" => format!(
            "{}  —  {}  {:04}-{:02}",
            loc.t("app.name"),
            loc.t("clock.tab.calendar"),
            ctx.cal_year,
            ctx.cal_month
        ),
        "clipboard" => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.clipboard")),
        _ => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.settings")),
    };
    nodes.push(LayoutNode {
        kind: NodeKind::PanelHeader,
        id: "panel-header".into(),
        rect: header_rect,
        label: header_title.clone(),
        secondary: if ctx.status_note.is_empty() {
            if is_rtl { "RTL".into() } else { "LTR".into() }
        } else {
            ctx.status_note.into()
        },
        accessible_name: header_title,
        accessible_value: String::new(),
        accent: None,
        active: false,
        badge_count: 0,
        indicator_count: 0,
        truncated: false,
        value_0_100: None,
    });

    // Close button on every panel header.
    let close_raw = Rect::new(
        header_rect.right() - 28.0,
        header_rect.top() + 3.0,
        28.0,
        26.0,
    );
    nodes.push(LayoutNode {
        kind: NodeKind::Button,
        id: "panel:close".into(),
        rect: if is_rtl {
            close_raw.mirror_x(panel)
        } else {
            close_raw
        },
        label: "X".into(),
        secondary: String::new(),
        accessible_name: loc.t("action.close").into(),
        accessible_value: String::new(),
        accent: None,
        active: false,
        badge_count: 0,
        indicator_count: 0,
        truncated: false,
        value_0_100: None,
    });

    let body = Rect::from_ltrb(
        panel.x + 20.0,
        panel.y + 66.0,
        panel.right() - 20.0,
        panel.bottom() - 20.0,
    );

    if view_name.starts_with("settings") {
        let slug = view_name.strip_prefix("settings-").unwrap_or("appearance");
        let active_page = page_from_slug(slug);

        // Reset button beside Close.
        let reset_raw = Rect::new(
            header_rect.right() - 104.0,
            header_rect.top() + 3.0,
            68.0,
            26.0,
        );
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "settings:reset".into(),
            rect: if is_rtl {
                reset_raw.mirror_x(panel)
            } else {
                reset_raw
            },
            label: loc.t("settings.reset").into(),
            secondary: String::new(),
            accessible_name: loc.t("settings.reset").into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });

        let side_w = 196.0_f32.min(body.width * 0.28);
        let row_h =
            ((body.height - 8.0) / automata_core::SettingsPage::ALL.len() as f32).clamp(22.0, 32.0);
        for (i, &page) in automata_core::SettingsPage::ALL.iter().enumerate() {
            let raw = Rect::new(body.x, body.y + i as f32 * row_h, side_w, row_h - 3.0);
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            let title = loc.t(page.title_key());
            let (rendered, tr) = crate::font::truncate_text(title, rect.width - 20.0, 1);
            if tr {
                truncations.push(TruncatedText {
                    node_id: format!("sidebar:{}", page.slug()),
                    original: title.into(),
                    rendered: rendered.clone(),
                });
            }
            nodes.push(LayoutNode {
                kind: NodeKind::SidebarItem,
                id: format!("sidebar:{}", page.slug()),
                rect,
                label: rendered,
                secondary: String::new(),
                accessible_name: title.into(),
                accessible_value: String::new(),
                accent: None,
                active: page == active_page,
                badge_count: 0,
                indicator_count: 0,
                truncated: tr,
                value_0_100: None,
            });
        }

        let content = Rect::from_ltrb(body.x + side_w + 18.0, body.y, body.right(), body.bottom());
        let keys = keys_of(active_page);
        let visible_rows = keys.len().min(10);
        let setting_h = ((content.height - 6.0) / visible_rows.max(1) as f32).clamp(34.0, 48.0);
        for (i, &k) in keys.iter().take(visible_rows).enumerate() {
            let raw = Rect::new(
                content.x,
                content.y + i as f32 * setting_h,
                content.width,
                setting_h - 6.0,
            );
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            let pretty = k.replace(['.', '_'], " ");
            let slider = setting_slider_value(cfg, k);
            let val_text = display_setting_value(cfg, k);
            nodes.push(LayoutNode {
                kind: if slider.is_some() {
                    NodeKind::Slider
                } else {
                    NodeKind::SettingRow
                },
                id: format!("setting:{k}"),
                rect,
                label: pretty.clone(),
                secondary: val_text.clone(),
                accessible_name: pretty,
                accessible_value: val_text,
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: slider,
            });
        }
    } else if view_name == "start" {
        let search_rect = Rect::new(body.x, body.y, body.width, 40.0);
        let search_display = if ctx.start_query.is_empty() {
            loc.t("nav.search_placeholder").to_string()
        } else {
            ctx.start_query.to_string()
        };
        nodes.push(LayoutNode {
            kind: NodeKind::SearchBox,
            id: "start:search".into(),
            rect: search_rect,
            label: search_display,
            secondary: String::new(),
            accessible_name: loc.t("nav.search").into(),
            accessible_value: ctx.start_query.into(),
            accent: None,
            active: true,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });

        let eval = eval_start_search_all(
            ctx.start_query,
            ctx.today,
            ctx.start_favorites,
            ctx.installed_apps,
        );
        let mut top_y = body.y + 48.0;

        if let Some(calc) = eval.calc_text {
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: "start:calc".into(),
                rect: Rect::new(body.x, top_y, body.width, 44.0),
                label: format!("Calculator  {calc}"),
                secondary: "Press Enter to copy result".into(),
                accessible_name: calc,
                accessible_value: String::new(),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
            top_y += 50.0;
        }
        if let Some((secs, ref label)) = eval.timer_secs {
            let lbl = if label.is_empty() {
                "Timer".to_string()
            } else {
                label.clone()
            };
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: "start:timer".into(),
                rect: Rect::new(body.x, top_y, body.width, 44.0),
                label: format!("Start timer: {lbl} ({secs}s)"),
                secondary: "Click or press Enter to start".into(),
                accessible_name: lbl,
                accessible_value: format!("{secs}s"),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
            top_y += 50.0;
        }

        let footer_y = body.bottom() - 34.0;
        let query_empty = ctx.start_query.trim().is_empty();
        let cols = 3usize;
        let gap = 10.0_f32;
        let cw = (body.width - gap * (cols as f32 - 1.0)) / cols as f32;

        if query_empty && !ctx.start_favorites.is_empty() {
            nodes.push(LayoutNode {
                kind: NodeKind::WeekdayHeader,
                id: "start:lbl-fav".into(),
                rect: Rect::new(body.x, top_y, body.width, 18.0),
                label: "Quick launch".into(),
                secondary: "left".into(),
                accessible_name: "Quick launch".into(),
                accessible_value: String::new(),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
            top_y += 20.0;
            let fav_h = 36.0;
            for (slot_i, app) in ctx.start_favorites.iter().take(6).enumerate() {
                let r = slot_i / cols;
                let c = slot_i % cols;
                let raw = Rect::new(
                    body.x + c as f32 * (cw + gap),
                    top_y + r as f32 * (fav_h + 6.0),
                    cw,
                    fav_h,
                );
                let rect = if is_rtl { raw.mirror_x(body) } else { raw };
                let (rendered, _) = crate::font::truncate_text(&app.name, rect.width - 44.0, 1);
                nodes.push(LayoutNode {
                    kind: NodeKind::Card,
                    id: format!("launch:{}", app.target),
                    rect,
                    label: rendered,
                    secondary: String::new(),
                    accessible_name: app.name.clone(),
                    accessible_value: app.target.clone(),
                    accent: None,
                    active: slot_i == 0,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
            }
            top_y += 2.0 * (fav_h + 6.0) + 6.0;
        }

        let all_count = eval.matched_apps.len();
        let header_lbl = if query_empty {
            format!("All apps ({all_count})")
        } else {
            format!("Matches ({all_count})")
        };
        nodes.push(LayoutNode {
            kind: NodeKind::WeekdayHeader,
            id: "start:lbl-all".into(),
            rect: Rect::new(body.x, top_y, body.width, 18.0),
            label: header_lbl,
            secondary: "left".into(),
            accessible_name: "Installed apps".into(),
            accessible_value: format!("{all_count}"),
            accent: None,
            active: true,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        top_y += 20.0;

        let avail_h = (footer_y - 8.0 - top_y).max(40.0);
        let row_h = 44.0_f32;
        let visible_rows = ((avail_h + 6.0) / (row_h + 6.0)).floor().max(1.0) as usize;
        let page_items = visible_rows * cols;
        let max_scroll = all_count.saturating_sub(page_items);
        let clamped_scroll = (ctx.start_scroll.min(max_scroll) / cols) * cols;

        if all_count == 0 {
            let empty_msg = if query_empty {
                "No Start Menu shortcuts scanned — click Refresh"
            } else {
                "No matching apps"
            };
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: "start:empty".into(),
                rect: Rect::new(body.x, top_y, body.width, 46.0),
                label: empty_msg.into(),
                secondary: String::new(),
                accessible_name: empty_msg.into(),
                accessible_value: String::new(),
                accent: None,
                active: false,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        } else {
            for (slot_i, app) in eval
                .matched_apps
                .iter()
                .skip(clamped_scroll)
                .take(page_items)
                .enumerate()
            {
                let r = slot_i / cols;
                let c = slot_i % cols;
                let raw = Rect::new(
                    body.x + c as f32 * (cw + gap),
                    top_y + r as f32 * (row_h + 6.0),
                    cw,
                    row_h,
                );
                let rect = if is_rtl { raw.mirror_x(body) } else { raw };
                let (rendered, _) = crate::font::truncate_text(&app.name, rect.width - 46.0, 1);
                nodes.push(LayoutNode {
                    kind: NodeKind::Card,
                    id: format!("launch:{}", app.target),
                    rect,
                    label: rendered,
                    secondary: app.keywords.clone(),
                    accessible_name: app.name.clone(),
                    accessible_value: app.target.clone(),
                    accent: None,
                    active: !query_empty && slot_i == 0,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
            }
        }

        // Bottom settings + refresh + paging controls
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "start:open-settings".into(),
            rect: Rect::new(body.x, footer_y, 128.0, 32.0),
            label: loc.t("nav.settings").into(),
            secondary: String::new(),
            accessible_name: loc.t("nav.settings").into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "start:refresh".into(),
            rect: Rect::new(body.x + 138.0, footer_y, 92.0, 32.0),
            label: "Refresh".into(),
            secondary: String::new(),
            accessible_name: "Refresh app list".into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        if all_count > page_items {
            let end_idx = (clamped_scroll + page_items).min(all_count);
            nodes.push(LayoutNode {
                kind: NodeKind::WeekdayHeader,
                id: "start:page-info".into(),
                rect: Rect::new(body.right() - 208.0, footer_y + 4.0, 118.0, 24.0),
                label: format!("{}-{end_idx} of {all_count}", clamped_scroll + 1),
                secondary: String::new(),
                accessible_name: "Page range".into(),
                accessible_value: String::new(),
                accent: None,
                active: false,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
            nodes.push(LayoutNode {
                kind: NodeKind::Button,
                id: "start:prev".into(),
                rect: Rect::new(body.right() - 82.0, footer_y, 38.0, 32.0),
                label: "<".into(),
                secondary: String::new(),
                accessible_name: "Previous apps".into(),
                accessible_value: String::new(),
                accent: None,
                active: clamped_scroll > 0,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
            nodes.push(LayoutNode {
                kind: NodeKind::Button,
                id: "start:next".into(),
                rect: Rect::new(body.right() - 38.0, footer_y, 38.0, 32.0),
                label: ">".into(),
                secondary: String::new(),
                accessible_name: "Next apps".into(),
                accessible_value: String::new(),
                accent: None,
                active: end_idx < all_count,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
    } else if view_name == "widgets" {
        let hijri = ctx.today.to_hijri();
        let cal_sub = if cfg.widgets.lunar_calendar {
            format!(
                "{}  ·  {} {}, {} AH",
                ctx.today.format_iso(),
                hijri.day,
                hijri.month_name(),
                hijri.year
            )
        } else {
            format!("{}  ·  Hijri toggle in Settings", ctx.today.format_iso())
        };
        let open_todos = ctx.todos.iter().filter(|t| !t.done).count();
        let todo_summary = format!("{open_todos} open · click cards to toggle");
        let cards = [
            (
                "weather",
                loc.t("widgets.weather"),
                "Deferred in core-first offline mode",
            ),
            (
                "hourly",
                loc.t("widgets.hourly"),
                "No external weather API configured",
            ),
            (
                "system",
                loc.t("widgets.system"),
                "On-demand only (idle polling OFF)",
            ),
            ("calendar", loc.t("widgets.calendar"), &cal_sub),
            (
                "rss",
                loc.t("widgets.rss"),
                "Zero-dep RSS 2.0 & Atom · HTTPS-only",
            ),
            ("todo", loc.t("widgets.todo"), &todo_summary),
        ];
        let cols = 2usize;
        let cw = (body.width - 14.0) * 0.5;
        let ch = (body.height - 28.0) / 3.0;
        for (i, (id, title, sub)) in cards.iter().enumerate() {
            let r = i / cols;
            let c = i % cols;
            let raw = Rect::new(
                body.x + c as f32 * (cw + 14.0),
                body.y + r as f32 * (ch + 14.0),
                cw,
                ch,
            );
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            let card_id = if *id == "todo" {
                "widget:todo-cycle".to_string()
            } else {
                format!("card:{id}")
            };
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: card_id,
                rect,
                label: (*title).into(),
                secondary: (*sub).into(),
                accessible_name: (*title).into(),
                accessible_value: (*sub).into(),
                accent: None,
                active: *id == "todo",
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
    } else if view_name == "quick-settings" {
        let dark_on = cfg.appearance.theme == automata_core::ConfigTheme::Dark;
        let toggles = [
            (
                "qs:wifi",
                loc.t("qs.wifi"),
                ctx.net_label,
                ctx.net_connected,
            ),
            ("qs:bluetooth", loc.t("qs.bluetooth"), "Settings", false),
            ("qs:vpn", loc.t("qs.vpn"), "Settings", false),
            ("qs:hotspot", loc.t("qs.hotspot"), "Settings", false),
            ("qs:airplane", loc.t("qs.airplane"), "Settings", false),
            ("qs:nightlight", loc.t("qs.night_light"), "Settings", false),
            (
                "qs:dark_mode",
                loc.t("qs.dark_mode"),
                if dark_on { "On" } else { "Off" },
                dark_on,
            ),
            (
                "qs:calm_mode",
                "Calm mode",
                if cfg.calm_mode { "On" } else { "Off" },
                cfg.calm_mode,
            ),
            (
                "qs:mute",
                "Mute",
                if ctx.muted { "Muted" } else { "Active" },
                ctx.muted,
            ),
        ];
        let cols = 3usize;
        let tw = (body.width - 24.0) / 3.0;
        let th = 58.0;
        for (i, (id, label, sub, on)) in toggles.iter().enumerate() {
            let r = i / cols;
            let c = i % cols;
            let raw = Rect::new(
                body.x + c as f32 * (tw + 12.0),
                body.y + r as f32 * (th + 12.0),
                tw,
                th,
            );
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            nodes.push(LayoutNode {
                kind: NodeKind::Toggle,
                id: (*id).into(),
                rect,
                label: (*label).into(),
                secondary: (*sub).into(),
                accessible_name: (*label).into(),
                accessible_value: (*sub).into(),
                accent: None,
                active: *on,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
        nodes.push(LayoutNode {
            kind: NodeKind::Slider,
            id: "qs:volume".into(),
            rect: Rect::new(body.x, body.y + 224.0, body.width, 42.0),
            label: loc.t("qs.sound").into(),
            secondary: if ctx.muted {
                "Muted".into()
            } else {
                format!("{}%", ctx.volume_pct)
            },
            accessible_name: loc.t("qs.sound").into(),
            accessible_value: format!("{}%", ctx.volume_pct),
            accent: None,
            active: !ctx.muted,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: Some(ctx.volume_pct),
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "qs:sound-settings".into(),
            rect: Rect::new(body.x, body.y + 280.0, 170.0, 34.0),
            label: "Open Sound settings".into(),
            secondary: String::new(),
            accessible_name: "Open Sound settings".into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "qs:open-settings".into(),
            rect: Rect::new(body.x + 184.0, body.y + 280.0, 148.0, 34.0),
            label: loc.t("nav.settings").into(),
            secondary: String::new(),
            accessible_name: loc.t("nav.settings").into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
    } else if view_name == "clock" {
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "cal:prev".into(),
            rect: Rect::new(body.x, body.y, 40.0, 28.0),
            label: "<".into(),
            secondary: String::new(),
            accessible_name: "Previous month".into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "cal:next".into(),
            rect: Rect::new(body.x + 48.0, body.y, 40.0, 28.0),
            label: ">".into(),
            secondary: String::new(),
            accessible_name: "Next month".into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        let hijri = ctx.today.to_hijri();
        let today_label = if cfg.widgets.lunar_calendar {
            format!(
                "{}  ·  {}  ({} {}, {} AH)",
                ctx.time_text,
                ctx.today.format_iso(),
                hijri.day,
                hijri.month_name(),
                hijri.year
            )
        } else {
            format!("{}  ·  {}", ctx.time_text, ctx.today.format_iso())
        };
        nodes.push(LayoutNode {
            kind: NodeKind::WeekdayHeader,
            id: "cal:now".into(),
            rect: Rect::new(
                body.x + 100.0,
                body.y,
                (body.width - 310.0).max(160.0),
                28.0,
            ),
            label: today_label,
            secondary: "left".into(),
            accessible_name: ctx.time_text.into(),
            accessible_value: ctx.today.format_iso(),
            accent: None,
            active: true,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        if let Some(timer) = ctx.active_timer {
            nodes.push(LayoutNode {
                kind: NodeKind::Button,
                id: "cal:clear-timer".into(),
                rect: Rect::new(body.right() - 210.0, body.y, 210.0, 28.0),
                label: format!("Timer: {} (clear)", timer.format_pill()),
                secondary: String::new(),
                accessible_name: "Clear active timer".into(),
                accessible_value: timer.format_pill(),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
        let weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        let cell_w = body.width / 7.0;
        for (c, wd) in weekdays.iter().enumerate() {
            let raw = Rect::new(
                body.x + c as f32 * cell_w + 2.0,
                body.y + 34.0,
                cell_w - 4.0,
                20.0,
            );
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            nodes.push(LayoutNode {
                kind: NodeKind::WeekdayHeader,
                id: format!("cal:wd-{c}"),
                rect,
                label: (*wd).into(),
                secondary: String::new(),
                accessible_name: (*wd).into(),
                accessible_value: String::new(),
                accent: None,
                active: false,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
        let grid = SimpleDate::month_grid(ctx.cal_year, ctx.cal_month);
        let cell_h = (body.height - 62.0) / 6.0;
        for (r, row) in grid.iter().enumerate() {
            for (c, date) in row.iter().enumerate() {
                let raw = Rect::new(
                    body.x + c as f32 * cell_w + 2.0,
                    body.y + 56.0 + r as f32 * cell_h + 2.0,
                    cell_w - 4.0,
                    cell_h - 4.0,
                );
                let rect = if is_rtl { raw.mirror_x(body) } else { raw };
                let today = *date == ctx.today;
                nodes.push(LayoutNode {
                    kind: NodeKind::CalendarCell,
                    id: format!("cal:{}", date.format_iso()),
                    rect,
                    label: format!("{}", date.day),
                    secondary: if date.month == ctx.cal_month {
                        String::new()
                    } else {
                        "dim".into()
                    },
                    accessible_name: date.format_iso(),
                    accessible_value: if today { "today".into() } else { String::new() },
                    accent: None,
                    active: today,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
            }
        }
    } else if view_name == "clipboard" {
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "clip:qr".into(),
            rect: Rect::new(body.x, body.y, 120.0, 30.0),
            label: if ctx.clipboard_qr_text.is_some() {
                "Hide QR".into()
            } else {
                "Show QR".into()
            },
            secondary: String::new(),
            accessible_name: "Toggle QR code".into(),
            accessible_value: String::new(),
            accent: None,
            active: ctx.clipboard_qr_text.is_some(),
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Button,
            id: "clip:clear".into(),
            rect: Rect::new(body.x + 132.0, body.y, 100.0, 30.0),
            label: loc.t("action.clear").into(),
            secondary: String::new(),
            accessible_name: loc.t("action.clear").into(),
            accessible_value: String::new(),
            accent: None,
            active: false,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: None,
        });
        if let Some(qr_text) = ctx.clipboard_qr_text {
            let side = (body.height - 60.0).clamp(120.0, 240.0);
            nodes.push(LayoutNode {
                kind: NodeKind::QrMatrix,
                id: "clip:qr-matrix".into(),
                rect: Rect::new(body.center().x - side * 0.5, body.y + 48.0, side, side),
                label: qr_text.into(),
                secondary: String::new(),
                accessible_name: "QR Code".into(),
                accessible_value: qr_text.into(),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        } else if ctx.clipboard_items.is_empty() {
            let defaults = [
                ("DPAPI Protected", "Windows user-key encryption at rest"),
                ("Secret Skipping", "API keys & private keys never persisted"),
                ("Windows.Media.Ocr", "On-demand local text extraction"),
                ("QR Code Generator", "Zero-dependency local QR matrix"),
            ];
            let cols = 2usize;
            let cw = (body.width - 14.0) * 0.5;
            let ch = 84.0;
            for (i, (title, sub)) in defaults.iter().enumerate() {
                let r = i / cols;
                let c = i % cols;
                nodes.push(LayoutNode {
                    kind: NodeKind::Card,
                    id: format!("clip:info-{i}"),
                    rect: Rect::new(
                        body.x + c as f32 * (cw + 14.0),
                        body.y + 44.0 + r as f32 * (ch + 14.0),
                        cw,
                        ch,
                    ),
                    label: (*title).into(),
                    secondary: (*sub).into(),
                    accessible_name: (*title).into(),
                    accessible_value: (*sub).into(),
                    accent: None,
                    active: i == 0,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
            }
        } else {
            for (i, (id, preview, pinned)) in ctx.clipboard_items.iter().take(6).enumerate() {
                nodes.push(LayoutNode {
                    kind: NodeKind::Card,
                    id: format!("clip:copy:{id}"),
                    rect: Rect::new(body.x, body.y + 44.0 + i as f32 * 56.0, body.width, 48.0),
                    label: preview.clone(),
                    secondary: if *pinned {
                        "Pinned · click to copy".into()
                    } else {
                        "Click to copy back to clipboard".into()
                    },
                    accessible_name: preview.clone(),
                    accessible_value: String::new(),
                    accent: None,
                    active: i == 0,
                    badge_count: 0,
                    indicator_count: 0,
                    truncated: false,
                    value_0_100: None,
                });
            }
        }
    }

    ViewScene {
        view_name: view_name.to_string(),
        width: surface_w,
        height: surface_h,
        edge: cfg.layout.edge,
        is_rtl,
        bar_rect: panel,
        nodes,
        truncations,
    }
}
