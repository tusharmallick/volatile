//! Pure, Windows-independent layout engine supporting all four screen edges,
//! multiple resolutions, standard/compact/tablet presets, floating docks,
//! three drag-and-drop zones, vertical orientation adaptation, RTL mirroring,
//! UI Automation names/values, and text truncation tracking.

use automata_core::{
    BarAlignment, Config, DockEdge, Localizer, PillRestingState, SearchMode, SettingsPage,
    SizePreset, StartStyle, StickerAnchor, WindowInfo, desktop_tag_color, keys_of,
};
use automata_shapes::{Color, Rect};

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
    CalendarCell,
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

/// Computes the primary taskbar/dock layout for any monitor rectangle and edge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_bar_scene(
    view_name: &str,
    surface_w: u32,
    surface_h: u32,
    cfg: &Config,
    loc: &Localizer,
    windows: &[WindowInfo],
    active_desktop: u32,
    is_rtl: bool,
    time_text: &str,
    date_text: &str,
) -> ViewScene {
    let edge = cfg.layout.edge;
    let scale = (cfg.layout.ui_scale.clamp(70, 150) as f32) / 100.0;
    let (base_h, base_slot, _spacing_metric) = cfg.layout.size_preset.metrics();
    let thickness = (base_h * scale).round().clamp(28.0, 76.0);
    let slot = (base_slot * scale).round().clamp(30.0, 78.0);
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

        // Compute zone widths dynamically.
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

        // Start button (unless hidden)
        if cfg.start_search.start_style != StartStyle::Hidden {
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
        // Search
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
                    if cfg.start_search.weather_badge {
                        "21°".into()
                    } else {
                        String::new()
                    },
                    None,
                    false,
                    0,
                    0,
                ));
            }
        }
        // Personalization tag badge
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
        // Virtual desktop indicator dots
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

        // Apps zone (pinned apps + open window counts)
        let label_extra = if cfg.layout.show_app_labels {
            (cfg.layout.label_max_width.clamp(48, 160) as f32 * scale * 0.72).round()
        } else {
            0.0
        };
        for pin in &cfg.pinned_apps {
            let matching_wins = windows
                .iter()
                .filter(|w| {
                    w.app_id.eq_ignore_ascii_case(&pin.executable)
                        || w.exe_name.eq_ignore_ascii_case(&pin.executable)
                        || w.app_id.eq_ignore_ascii_case(&pin.id)
                })
                .count() as u32;
            let is_active = windows.iter().any(|w| {
                w.active
                    && (w.exe_name.eq_ignore_ascii_case(&pin.executable)
                        || w.app_id.eq_ignore_ascii_case(&pin.id))
            });
            let accent = Color::from_hex(&pin.color_override);
            mid_items.push((
                NodeKind::AppButton,
                format!("app:{}", pin.id),
                slot + label_extra,
                pin.display_name.clone(),
                pin.id.clone(),
                accent,
                is_active,
                pin.badge_count,
                matching_wins.max(if pin.id == "explorer" || pin.id == "terminal" {
                    1
                } else {
                    0
                }),
            ));
        }

        // Stickers (anchored near end of apps by default)
        for st in &cfg.stickers {
            let target = match st.anchor {
                StickerAnchor::ByStart => &mut left_items,
                StickerAnchor::EndOfApps => &mut mid_items,
                StickerAnchor::ByClock => &mut right_items,
                StickerAnchor::OnPill => &mut right_items,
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

        // Dynamic Pill
        if cfg.pill.enabled {
            let pill_label = match cfg.pill.resting_state {
                PillRestingState::Greeting => loc.t("pill.greeting.afternoon").to_string(),
                PillRestingState::Date => date_text.to_string(),
                PillRestingState::Weather => "21° Clear".to_string(),
                PillRestingState::OwnWords => {
                    if cfg.pill.own_words.is_empty() {
                        loc.t("app.name").to_string()
                    } else {
                        cfg.pill.own_words.clone()
                    }
                }
                PillRestingState::Dot => "•".to_string(),
                PillRestingState::Nothing => String::new(),
            };
            if cfg.pill.resting_state != PillRestingState::Nothing {
                let pw = if cfg.pill.resting_state == PillRestingState::Dot {
                    28.0 * scale
                } else {
                    (136.0 * scale).min(max_bar_w * 0.22)
                };
                right_items.push((
                    NodeKind::DynamicPill,
                    "pill".into(),
                    pw,
                    pill_label,
                    "live".into(),
                    None,
                    false,
                    0,
                    0,
                ));
            }
        }

        // Utility controls
        if cfg.widgets.enabled {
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
        if cfg.clipboard.enabled {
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
        let clock_w = (72.0 * scale).max(58.0);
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
                (10.0 * scale).max(8.0),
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

        // Compute scale factor if bar must shrink to fit narrow resolutions.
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
                let raw_rect = Rect::new(
                    *cursor_x,
                    bar_rect.y + 4.0,
                    w,
                    (bar_rect.height - 8.0).max(16.0),
                );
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

        // Clamp every node strictly inside bar_rect.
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
    let bar_w = (thickness + 10.0).clamp(44.0, 84.0);
    let bar_x = if edge == DockEdge::Left {
        float_pad.min((screen.width - bar_w).max(0.0))
    } else {
        (screen.width - bar_w - float_pad).max(0.0)
    };
    let v_margin = if cfg.layout.floating_dock { 16.0 } else { 0.0 };
    let max_bar_h = (screen.height - v_margin * 2.0).max(200.0);
    let slot_v = (slot * 0.92).round().max(30.0);
    let count = 2 + cfg.pinned_apps.len() + 3; // start, search, apps, widgets, qs, clock
    let natural_h = count as f32 * (slot_v + 4.0) + 28.0;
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

    let step = ((bar_h - 16.0) / count.max(1) as f32).max(22.0);
    let item_h = (step - 4.0).max(18.0);
    let mut cy = bar_y + 8.0;
    let mut push_v = |kind: NodeKind, id: &str, label: &str, secondary: &str, active: bool| {
        nodes.push(LayoutNode {
            kind,
            id: id.into(),
            rect: Rect::new(bar_x + 5.0, cy, (bar_w - 10.0).max(20.0), item_h),
            label: label.into(),
            secondary: secondary.into(),
            accessible_name: label.into(),
            accessible_value: secondary.into(),
            accent: None,
            active,
            badge_count: 0,
            indicator_count: 0,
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
    );
    push_v(
        NodeKind::SearchBox,
        "search",
        loc.t("nav.search"),
        "",
        false,
    );
    for pin in &cfg.pinned_apps {
        let active = windows
            .iter()
            .any(|w| w.active && w.exe_name.eq_ignore_ascii_case(&pin.executable));
        push_v(
            NodeKind::AppButton,
            &format!("app:{}", pin.id),
            &pin.display_name,
            &pin.id,
            active,
        );
    }
    push_v(
        NodeKind::WidgetsButton,
        "widgets",
        loc.t("nav.widgets"),
        "",
        false,
    );
    push_v(
        NodeKind::QuickSettingsButton,
        "quick-settings",
        loc.t("nav.quick_settings"),
        "",
        false,
    );
    push_v(NodeKind::Clock, "clock", time_text, date_text, false);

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

/// Computes rich panel scenes for `settings-*`, `start`, `widgets`,
/// `quick-settings`, `clock`, and `clipboard`.
pub(crate) fn compute_panel_scene(
    view_name: &str,
    surface_w: u32,
    surface_h: u32,
    cfg: &Config,
    loc: &Localizer,
    is_rtl: bool,
) -> ViewScene {
    let container = Rect::new(0.0, 0.0, surface_w as f32, surface_h as f32);
    let panel = container.inset(automata_shapes::Insets::uniform(28.0));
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
        "clock" => format!("{}  —  {}", loc.t("app.name"), loc.t("clock.tab.calendar")),
        "clipboard" => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.clipboard")),
        _ => format!("{}  —  {}", loc.t("app.name"), loc.t("nav.settings")),
    };
    nodes.push(LayoutNode {
        kind: NodeKind::PanelHeader,
        id: "panel-header".into(),
        rect: header_rect,
        label: header_title.clone(),
        secondary: if is_rtl { "RTL".into() } else { "LTR".into() },
        accessible_name: header_title,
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
        let active_page = match slug {
            "look" | "appearance" => SettingsPage::Appearance,
            "layout" => SettingsPage::Layout,
            "taskbar" => SettingsPage::Taskbar,
            "applications" => SettingsPage::Applications,
            "multitasking" => SettingsPage::Multitasking,
            "start" | "start_search" => SettingsPage::StartAndSearch,
            "widgets" => SettingsPage::Widgets,
            "system" => SettingsPage::System,
            "personalization" => SettingsPage::Personalization,
            "stickers" => SettingsPage::Stickers,
            "profiles" => SettingsPage::Profiles,
            "accessibility" => SettingsPage::Accessibility,
            "language" => SettingsPage::Language,
            "privacy" => SettingsPage::PrivacyAndSecurity,
            "advanced" => SettingsPage::Advanced,
            _ => SettingsPage::Appearance,
        };

        let side_w = 196.0_f32.min(body.width * 0.28);
        let row_h = ((body.height - 8.0) / SettingsPage::ALL.len() as f32).clamp(22.0, 32.0);
        for (i, &page) in SettingsPage::ALL.iter().enumerate() {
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
            let slider = setting_preview_value(cfg, k);
            nodes.push(LayoutNode {
                kind: if slider.is_some() {
                    NodeKind::Slider
                } else {
                    NodeKind::SettingRow
                },
                id: format!("setting:{k}"),
                rect,
                label: pretty.clone(),
                secondary: setting_preview_text(cfg, k),
                accessible_name: pretty,
                accessible_value: setting_preview_text(cfg, k),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: slider,
            });
        }
    } else if view_name == "widgets" {
        let cards = [
            (
                "weather",
                loc.t("widgets.weather"),
                "21° Clear · Feels 20° · H 24° L 16°",
            ),
            (
                "hourly",
                loc.t("widgets.hourly"),
                "14h 21°  15h 22°  16h 21°  17h 19°  18h 17°",
            ),
            (
                "system",
                loc.t("widgets.system"),
                "On-demand only (idle polling OFF)",
            ),
            (
                "calendar",
                loc.t("widgets.calendar"),
                "Tue 29 Dec 2026  ·  Hijri optional",
            ),
            (
                "rss",
                loc.t("widgets.rss"),
                "Zero-dep RSS 2.0 & Atom · HTTPS-only",
            ),
            ("todo", loc.t("widgets.todo"), "3 tasks remaining today"),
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
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: format!("card:{id}"),
                rect,
                label: (*title).into(),
                secondary: (*sub).into(),
                accessible_name: (*title).into(),
                accessible_value: (*sub).into(),
                accent: None,
                active: true,
                badge_count: 0,
                indicator_count: 0,
                truncated: false,
                value_0_100: None,
            });
        }
    } else if view_name == "quick-settings" {
        let toggles = [
            (loc.t("qs.wifi"), "Connected", true),
            (loc.t("qs.bluetooth"), "Settings", false),
            (loc.t("qs.vpn"), "Settings", false),
            (loc.t("qs.hotspot"), "Settings", false),
            (loc.t("qs.airplane"), "Settings", false),
            (loc.t("qs.night_light"), "Settings", false),
            (loc.t("qs.dark_mode"), "On", true),
            (loc.t("qs.power_mode"), "Balanced", false),
            (loc.t("qs.color_picker"), "Ready", false),
        ];
        let cols = 3usize;
        let tw = (body.width - 24.0) / 3.0;
        let th = 58.0;
        for (i, (label, sub, on)) in toggles.iter().enumerate() {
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
                id: format!("qs:{i}"),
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
        let s1 = Rect::new(body.x, body.y + 224.0, body.width, 40.0);
        let s2 = Rect::new(body.x, body.y + 276.0, body.width, 40.0);
        nodes.push(LayoutNode {
            kind: NodeKind::Slider,
            id: "qs:volume".into(),
            rect: s1,
            label: loc.t("qs.sound").into(),
            secondary: "68%".into(),
            accessible_name: loc.t("qs.sound").into(),
            accessible_value: "68%".into(),
            accent: None,
            active: true,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: Some(68),
        });
        nodes.push(LayoutNode {
            kind: NodeKind::Slider,
            id: "qs:brightness".into(),
            rect: s2,
            label: loc.t("qs.brightness").into(),
            secondary: "80%".into(),
            accessible_name: loc.t("qs.brightness").into(),
            accessible_value: "80%".into(),
            accent: None,
            active: true,
            badge_count: 0,
            indicator_count: 0,
            truncated: false,
            value_0_100: Some(80),
        });
    } else if view_name == "clock" {
        let grid = automata_core::SimpleDate::month_grid(2026, 12);
        let cell_w = body.width / 7.0;
        let cell_h = (body.height - 46.0) / 6.0;
        for (r, row) in grid.iter().enumerate() {
            for (c, date) in row.iter().enumerate() {
                let raw = Rect::new(
                    body.x + c as f32 * cell_w + 2.0,
                    body.y + 38.0 + r as f32 * cell_h + 2.0,
                    cell_w - 4.0,
                    cell_h - 4.0,
                );
                let rect = if is_rtl { raw.mirror_x(body) } else { raw };
                let today = date.year == 2026 && date.month == 12 && date.day == 29;
                nodes.push(LayoutNode {
                    kind: NodeKind::CalendarCell,
                    id: format!("cal:{}", date.format_iso()),
                    rect,
                    label: format!("{}", date.day),
                    secondary: if date.month == 12 {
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
    } else {
        // Start / Clipboard generic crisp card grid
        let items = if view_name == "clipboard" {
            vec![
                ("DPAPI Protected", "AES/Windows user-key encryption at rest"),
                ("Secret Skipping", "API keys & private keys never persisted"),
                ("Windows.Media.Ocr", "On-demand local text extraction"),
                ("QR Code Generator", "Zero-dependency local QR matrix"),
            ]
        } else {
            vec![
                ("Explorer", "File manager"),
                ("Terminal", "Windows Terminal"),
                ("Edge", "Browser"),
                ("Settings", "System preferences"),
                ("Calculator", "Math & date math"),
                ("Timers", "Natural language timer"),
            ]
        };
        let cols = 3usize;
        let cw = (body.width - 24.0) / 3.0;
        let ch = 88.0;
        for (i, (title, sub)) in items.iter().enumerate() {
            let r = i / cols;
            let c = i % cols;
            let raw = Rect::new(
                body.x + c as f32 * (cw + 12.0),
                body.y + r as f32 * (ch + 12.0),
                cw,
                ch,
            );
            let rect = if is_rtl { raw.mirror_x(body) } else { raw };
            nodes.push(LayoutNode {
                kind: NodeKind::Card,
                id: format!("item:{i}"),
                rect,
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

fn setting_preview_value(cfg: &Config, key: &str) -> Option<u8> {
    match key {
        "appearance.tint_strength" => Some(cfg.appearance.tint_strength),
        "appearance.bar_opacity" => Some(cfg.appearance.bar_opacity),
        "appearance.corner_roundness" => Some(cfg.appearance.corner_roundness),
        "shadow.strength" => Some(cfg.shadow.strength),
        "shadow.roundness" => Some(cfg.shadow.roundness),
        "shadow.spread_percent" => {
            Some(((cfg.shadow.spread_percent.saturating_sub(25)) * 100 / 195).min(100) as u8)
        }
        "shadow.offset_percent" => {
            Some(((cfg.shadow.offset_percent + 100) * 100 / 350).clamp(0, 100) as u8)
        }
        _ => None,
    }
}

fn setting_preview_text(cfg: &Config, key: &str) -> String {
    match key {
        "appearance.theme" => format!("{:?}", cfg.appearance.theme),
        "appearance.backdrop" => format!("{:?}", cfg.appearance.backdrop),
        "appearance.tint_strength" => format!("{}%", cfg.appearance.tint_strength),
        "appearance.bar_opacity" => format!("{}%", cfg.appearance.bar_opacity),
        "appearance.surface_color" => cfg.appearance.surface_color.clone(),
        "appearance.corner_roundness" => format!("{}%", cfg.appearance.corner_roundness),
        "appearance.border_mode" => format!("{:?}", cfg.appearance.border_mode),
        "appearance.border_thickness" => format!("{:.1} px", cfg.appearance.border_thickness),
        "appearance.border_color_mode" => format!("{:?}", cfg.appearance.border_color_mode),
        "appearance.border_custom_hex" => cfg.appearance.border_custom_hex.clone(),
        "appearance.accent_mode" => format!("{:?}", cfg.appearance.accent_mode),
        "appearance.accent_custom_hex" => cfg.appearance.accent_custom_hex.clone(),
        "appearance.app_icon_tint" => bool_label(cfg.appearance.app_icon_tint),
        "appearance.indicator_style" => format!("{:?}", cfg.appearance.indicator_style),
        "shadow.strength" => format!("{}%", cfg.shadow.strength),
        "shadow.roundness" => format!("{}%", cfg.shadow.roundness),
        "shadow.spread_percent" => format!("{}%", cfg.shadow.spread_percent),
        "shadow.offset_percent" => format!("{}%", cfg.shadow.offset_percent),
        "shadow.color_mode" => format!("{:?}", cfg.shadow.color_mode),
        "shadow.custom_hex" => cfg.shadow.custom_hex.clone(),
        "shadow.glow" => bool_label(cfg.shadow.glow),
        "layout.edge" => format!("{:?}", cfg.layout.edge),
        "layout.size_preset" => match cfg.layout.size_preset {
            SizePreset::Standard => "Standard (40 px)".into(),
            SizePreset::Compact => "Compact (32 px)".into(),
            SizePreset::Tablet => "Tablet (48 px)".into(),
        },
        "language" => cfg.language.clone(),
        _ => "Active".into(),
    }
}

fn bool_label(v: bool) -> String {
    if v { "On".into() } else { "Off".into() }
}
