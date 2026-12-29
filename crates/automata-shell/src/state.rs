//! Application state, catalog loading, config persistence, live multi-monitor
//! interactive shell loop (per-monitor overlay bars & AppBars, live auto-hide
//! & smart reveal, pinned app drag-to-reorder, real right-click app context
//! menus, minute clock, WinEvent tracking, spring animations, Start/Widgets/
//! Quick Settings/Clock/Clipboard/editable Settings), and offline renderer.

use std::collections::HashMap;
use std::path::PathBuf;

use automata_compose::{ThumbnailManager, apply_dwm_window_style};
use automata_core::{
    AutoHideMode, Catalog, Config, DockEdge, Localizer, MonitorConfig, SettingsPage, SimpleDate,
    StableWindowOrder, TaskbarEntry, WindowInfo, catalog_filename, merged_taskbar_entries_ordered,
    pin_or_unpin_app_with_path, reorder_pinned_app, resolve_monitor_pinned_apps, split_windows,
};
use automata_motion::MotionPolicy;
use automata_platform::{
    AppBarSpec, AppPaths, BarFrameUpdate, ClipboardStore, LocalClockSnapshot, MonitorDescriptor,
    MultiOverlayEvent, MultiOverlayOutput, OverlayFrame, PopupUpdate, PreviewUpdate, RecoveryState,
    activate_window, active_high_contrast_palette, active_preview_hwnd, clamp_rect_to_monitors,
    close_window, detect_default_browser, enumerate_installed_apps, enumerate_monitors,
    enumerate_windows, extract_window_icon_rgba, get_master_volume, hide_native_taskbars,
    is_left_mouse_down, launch_app, minimize_window, open_network_settings, open_safe_uri,
    open_sound_settings, prefers_reduced_motion, query_network_status, query_process_creation_time,
    query_process_exe_path_for_hwnd, query_tablet_posture, read_clipboard_text,
    restore_native_taskbars, run_multi_layered_overlay, set_master_mute, set_master_volume,
    system_uses_light_theme, windows_accent_color, write_clipboard_text,
};
use automata_shapes::{Color, CornerRadii, Edge, Palette, Rect, ThemeMode, generate_palette};

use crate::animator::ShellAnimator;
use crate::autohide::{AutoHideController, HideInputs, HidePhase};
use crate::canvas::{Canvas, render_scene, render_scene_ex};
use crate::cli::RenderArgs;
use crate::layout::{
    BarDynamic, NodeKind, PanelContext, ViewScene, compute_bar_scene, compute_panel_scene,
    compute_panel_scene_with_ctx, compute_preview_scene, fit_aspect_rect,
};
use crate::panels::{
    ActivePanel, ActiveTimer, AppContextTarget, StartAppItem, TodoItem, apply_setting_interaction,
    build_clipboard_qr, build_quick_launch_favorites, eval_start_search_all, load_todos,
    page_from_slug, reset_page, save_config, save_todos, unix_now_s,
};
use crate::png::write_rgba_png;

pub(crate) fn load_localizer(code: &str) -> Localizer {
    let candidates = [
        PathBuf::from("src").join("lang"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("lang")))
            .unwrap_or_else(|| PathBuf::from("src/lang")),
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("src")
            .join("lang"),
    ];
    let dir = candidates
        .iter()
        .find(|p| p.join("en.txt").exists())
        .cloned()
        .unwrap_or_else(|| PathBuf::from("src/lang"));
    let en_text = std::fs::read_to_string(dir.join("en.txt")).unwrap_or_default();
    let en = Catalog::parse("en", &en_text);
    let safe_code = code.trim().to_ascii_lowercase().replace('_', "-");
    if safe_code == "en" || safe_code.is_empty() {
        return Localizer::english_only(en);
    }
    let path = dir.join(catalog_filename(&safe_code));
    match std::fs::read_to_string(&path) {
        Ok(text) => Localizer::new(Catalog::parse(&safe_code, &text), en),
        Err(_) => Localizer::english_only(en),
    }
}

pub(crate) fn build_palette(
    cfg: &Config,
    light_override: Option<bool>,
    hc_active: Option<automata_shapes::HighContrastPalette>,
) -> Palette {
    let accent = match cfg.appearance.accent_mode {
        automata_core::AccentMode::Custom => {
            Color::from_hex(&cfg.appearance.accent_custom_hex).unwrap_or(Color::WINDOWS_BLUE)
        }
        automata_core::AccentMode::Windows => windows_accent_color().unwrap_or(Color::WINDOWS_BLUE),
        automata_core::AccentMode::Wallpaper => Color::WINDOWS_BLUE,
    };
    let mode = if cfg.accessibility.high_contrast_override || hc_active.is_some() {
        ThemeMode::HighContrast
    } else if light_override.unwrap_or(cfg.appearance.theme == automata_core::ConfigTheme::Light) {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    generate_palette(accent, mode, hc_active.as_ref())
}

pub(crate) fn run_offline_render(args: &RenderArgs) -> Result<(), String> {
    let mut cfg = Config::default();
    if let Some(ref lang) = args.lang {
        cfg.language = lang.clone();
    }
    let loc = load_localizer(&cfg.language);
    let is_rtl = args.rtl || loc.is_rtl();
    let palette = build_palette(&cfg, Some(args.light_theme), None);

    let (w, h, scene) = if args.view == "bar" {
        let sample_windows = sample_render_windows();
        let sc = compute_bar_scene(
            "bar",
            1280,
            88,
            &cfg,
            &loc,
            &sample_windows,
            BarDynamic {
                active_desktop: 0,
                is_rtl,
                dpi_scale: 1.0,
                window_order: None,
                pinned_override: None,
                hidden_islands: &[],
                time_text: "20:40",
                date_text: "29 Dec",
                pill_override: None,
                greeting_key: "pill.greeting.afternoon",
                has_active_timer: false,
            },
        );
        (1280, 88, sc)
    } else if args.view == "start" {
        let favs = build_quick_launch_favorites(None, &[]);
        let sample_apps = vec![
            StartAppItem {
                name: "Brave".into(),
                target: "brave.exe".into(),
                keywords: "Browser".into(),
            },
            StartAppItem {
                name: "Chrome".into(),
                target: "chrome.exe".into(),
                keywords: "Browser".into(),
            },
            StartAppItem {
                name: "Command Prompt".into(),
                target: "cmd.exe".into(),
                keywords: "Windows System".into(),
            },
            StartAppItem {
                name: "PowerShell".into(),
                target: "powershell.exe".into(),
                keywords: "Windows PowerShell".into(),
            },
            StartAppItem {
                name: "Spotify".into(),
                target: "shell:AppsFolder\\Spotify".into(),
                keywords: "App Store UWP".into(),
            },
            StartAppItem {
                name: "Visual Studio Code".into(),
                target: "code.exe".into(),
                keywords: "Development".into(),
            },
        ];
        let ctx = PanelContext {
            start_favorites: &favs,
            installed_apps: &sample_apps,
            ..PanelContext::default()
        };
        let sc = compute_panel_scene_with_ctx(&args.view, 720, 490, &cfg, &loc, is_rtl, &ctx);
        (720, 490, sc)
    } else if args.view == "app-context" {
        let items = vec![
            ("ctx:new".into(), "New window".into(), false),
            ("ctx:pin".into(), "Unpin from taskbar".into(), false),
            ("ctx:toggle-min".into(), "Minimize".into(), false),
            ("ctx:refresh-icon".into(), "Refresh icon".into(), false),
            ("ctx:close".into(), "Close".into(), false),
        ];
        let ctx = PanelContext {
            context_items: &items,
            ..PanelContext::default()
        };
        let sc = compute_panel_scene_with_ctx(&args.view, 240, 196, &cfg, &loc, is_rtl, &ctx);
        (240, 196, sc)
    } else if args.view == "preview" {
        let wins = sample_render_windows();
        let (sc, _) = compute_preview_scene(&cfg, is_rtl, &wins, 1280);
        (sc.width, sc.height, sc)
    } else {
        let sc = compute_panel_scene(&args.view, 920, 560, &cfg, &loc, is_rtl);
        (920, 560, sc)
    };

    for t in &scene.truncations {
        println!(
            "TRUNCATED {}: {:?} -> {:?}",
            t.node_id, t.original, t.rendered
        );
    }

    let canvas = render_scene(&scene, &cfg, &palette, true);
    write_rgba_png(&args.output_path, w, h, &canvas.rgba)?;
    println!(
        "Rendered '{}' ({}x{}, {}, {}, lang={}) -> {}",
        args.view,
        w,
        h,
        if args.light_theme { "light" } else { "dark" },
        if is_rtl { "rtl" } else { "ltr" },
        loc.meta().code,
        args.output_path
    );
    Ok(())
}

pub(crate) fn run_restore() -> Result<(), String> {
    let paths = AppPaths::discover();
    let mut rec = RecoveryState::load(&paths.recovery_file);
    let restored = restore_native_taskbars();
    rec.record_clean_shutdown();
    rec.clear_guard_block();
    let _ = rec.save(&paths.recovery_file);
    println!("VOLATILE restored native Windows taskbar ({restored} window(s) shown).");
    Ok(())
}

struct MonitorBarState {
    monitor: MonitorDescriptor,
    mon_cfg: MonitorConfig,
    windows: Vec<WindowInfo>,
    merged_entries: Vec<TaskbarEntry>,
    scene: ViewScene,
    auto_hide: AutoHideController,
    edge_strip_active: bool,
}

#[derive(Debug, Clone)]
struct AppDragState {
    monitor_id: String,
    entry_id: String,
    from_idx: usize,
    start_x: i32,
    start_y: i32,
    dragging: bool,
    target_idx: Option<usize>,
    insert_rect: Option<Rect>,
}

#[derive(Debug, Clone)]
struct PreviewTarget {
    monitor_id: String,
    entry_id: String,
    anchor_x: i32,
    anchor_y: i32,
    windows: Vec<WindowInfo>,
}

struct LiveShell {
    paths: AppPaths,
    cfg: Config,
    loc: Localizer,
    palette: Palette,
    motion: MotionPolicy,
    animator: ShellAnimator,
    clock: LocalClockSnapshot,
    all_windows: Vec<WindowInfo>,
    window_order: StableWindowOrder,
    icon_cache: HashMap<String, (u32, u32, Vec<u8>)>,
    start_icon_cache: HashMap<String, (u32, u32, Vec<u8>)>,
    start_favorites: Vec<StartAppItem>,
    installed_apps: Vec<StartAppItem>,
    start_scroll: usize,
    monitors: Vec<MonitorDescriptor>,
    bars: Vec<MonitorBarState>,
    replace_explorer: bool,
    window_dragging: bool,
    drag_state: Option<AppDragState>,
    active_panel: Option<ActivePanel>,
    popup_monitor_id: String,
    popup_scene: Option<ViewScene>,
    context_target: Option<AppContextTarget>,
    thumbnails: ThumbnailManager,
    pending_preview: Option<(String, String, i32, i32)>,
    preview_target: Option<PreviewTarget>,
    preview_scene: Option<ViewScene>,
    preview_slots: Vec<(u64, Rect)>,
    preview_hover_id: Option<String>,
    pointer_on_preview: bool,
    preview_styled_dark: Option<bool>,
    start_query: String,
    todos: Vec<TodoItem>,
    clip: ClipboardStore,
    clip_qr_text: Option<String>,
    active_timer: Option<ActiveTimer>,
    cal_year: i32,
    cal_month: u8,
    status_note: String,
    volume_pct: u8,
    muted: bool,
    net_connected: bool,
    net_label: String,
}

fn resolve_monitor_config(cfg: &Config, mon: &MonitorDescriptor) -> MonitorConfig {
    cfg.monitors
        .iter()
        .find(|m| m.id == mon.id)
        .or_else(|| {
            if mon.is_primary {
                cfg.monitors.iter().find(|m| m.id == "primary")
            } else {
                None
            }
        })
        .cloned()
        .unwrap_or_else(|| MonitorConfig {
            id: mon.id.clone(),
            enabled: true,
            auto_hide: cfg.layout.auto_hide,
            hidden_islands: Vec::new(),
            pinned_apps: Vec::new(),
            filter_mode: automata_core::MonitorFilterMode::Everywhere,
        })
}

fn effective_bar_edge(cfg: &Config, _mon: &MonitorDescriptor) -> DockEdge {
    cfg.layout.edge
}

fn bar_window_rect_for(
    cfg: &Config,
    mon: &MonitorDescriptor,
    all_monitors: &[MonitorDescriptor],
    slide_progress: f32,
) -> (i32, i32, u32, u32) {
    let edge = effective_bar_edge(cfg, mon);
    let dpi = mon.dpi_scale.clamp(0.75, 3.0);
    let ui = cfg.layout.ui_scale.clamp(70, 150) as f32 / 100.0;
    let (base_h, _, _) = cfg.layout.size_preset.metrics();
    let float_pad = if cfg.layout.floating_dock {
        (cfg.layout.dock_distance.min(24) as f32 * ui * dpi).round()
    } else {
        0.0
    };
    let needed_h = ((base_h * ui * dpi).round() + float_pad + 32.0).clamp(72.0, 168.0);
    let needed_w = ((base_h * ui * dpi).round() + 24.0 * dpi + float_pad + 20.0).clamp(92.0, 168.0);
    let mw = mon.bounds.width.max(320.0);
    let mh = mon.bounds.height.max(240.0);
    let bx = mon.bounds.left();
    let by = mon.bounds.top();
    let t = 1.0 - slide_progress.clamp(0.0, 1.0);

    let raw = match edge {
        DockEdge::Bottom => Rect::new(bx, by + mh - needed_h + t * needed_h, mw, needed_h),
        DockEdge::Top => Rect::new(bx, by - t * needed_h, mw, needed_h),
        DockEdge::Left => Rect::new(bx - t * needed_w, by, needed_w, mh),
        DockEdge::Right => Rect::new(bx + mw - needed_w + t * needed_w, by, needed_w, mh),
    };
    // Only clamp when fully shown (during slide-off, let the bar gracefully slide past edge).
    let rect = if slide_progress >= 0.99 {
        clamp_rect_to_monitors(raw, all_monitors)
    } else {
        raw
    };
    (
        rect.x.round() as i32,
        rect.y.round() as i32,
        rect.width.round().max(32.0) as u32,
        rect.height.round().max(32.0) as u32,
    )
}

fn edge_strip_frame(
    cfg: &Config,
    mon: &MonitorDescriptor,
    show_line: bool,
    amber: bool,
    accent: Color,
    amber_color: Color,
) -> OverlayFrame {
    let edge = effective_bar_edge(cfg, mon);
    let strip_thick = 4u32;
    let bx = mon.bounds.left().round() as i32;
    let by = mon.bounds.top().round() as i32;
    let mw = mon.bounds.width.round().max(120.0) as u32;
    let mh = mon.bounds.height.round().max(120.0) as u32;
    let (x, y, w, h) = match edge {
        DockEdge::Bottom => (bx, by + mh as i32 - strip_thick as i32, mw, strip_thick),
        DockEdge::Top => (bx, by, mw, strip_thick),
        DockEdge::Left => (bx, by, strip_thick, mh),
        DockEdge::Right => (bx + mw as i32 - strip_thick as i32, by, strip_thick, mh),
    };
    // Minimum alpha=1 so Windows routes WM_MOUSEMOVE/WM_POINTERDOWN strictly to the strip.
    let mut canvas = Canvas::new(w, h, Color::rgba(0, 0, 0, 1));
    if show_line || amber {
        let col = if amber {
            amber_color.with_alpha(230)
        } else {
            accent.with_alpha(150)
        };
        let r = match edge {
            DockEdge::Bottom | DockEdge::Top => {
                let lw = (w as f32 * 0.16).clamp(72.0, 220.0);
                Rect::new((w as f32 - lw) * 0.5, 1.0, lw, 2.0)
            }
            DockEdge::Left | DockEdge::Right => {
                let lh = (h as f32 * 0.16).clamp(72.0, 220.0);
                Rect::new(1.0, (h as f32 - lh) * 0.5, 2.0, lh)
            }
        };
        canvas.fill_rounded_rect(r, CornerRadii::uniform(1.0), col);
    }
    OverlayFrame {
        x,
        y,
        width: w,
        height: h,
        rgba: canvas.rgba,
    }
}

impl LiveShell {
    fn is_rtl(&self) -> bool {
        match self.cfg.accessibility.rtl_override {
            automata_core::RtlOverride::Auto => self.loc.is_rtl(),
            automata_core::RtlOverride::Ltr => false,
            automata_core::RtlOverride::Rtl => true,
        }
    }

    fn refresh_theme_and_locale(&mut self) {
        self.loc = load_localizer(&self.cfg.language);
        let light = match self.cfg.appearance.theme {
            automata_core::ConfigTheme::Light => true,
            automata_core::ConfigTheme::Dark => false,
            automata_core::ConfigTheme::System => system_uses_light_theme(),
        };
        let hc = active_high_contrast_palette();
        self.palette = build_palette(&self.cfg, Some(light), hc);
        let policy = MotionPolicy::from_flags(
            self.cfg.accessibility.animations_enabled,
            self.cfg.accessibility.reduced_motion || prefers_reduced_motion(),
        );
        self.motion = policy;
        self.animator.set_policy(policy);
        for b in &mut self.bars {
            b.auto_hide.set_policy(policy);
        }
    }

    fn sync_monitors(&mut self) -> Vec<String> {
        let mut fresh = enumerate_monitors();
        if fresh.is_empty() {
            fresh.push(MonitorDescriptor {
                id: "primary".into(),
                is_primary: true,
                bounds: Rect::new(0.0, 0.0, 1280.0, 720.0),
                work_area: Rect::new(0.0, 0.0, 1280.0, 672.0),
                dpi_scale: 1.0,
            });
        }
        // Deduplicate by monitor ID so no display ever receives duplicate overlays.
        let mut unique: Vec<MonitorDescriptor> = Vec::new();
        for m in fresh {
            if !unique.iter().any(|u| u.id == m.id) {
                unique.push(m);
            }
        }
        self.monitors = unique;

        let mut removed = Vec::new();
        let mut next_bars: Vec<MonitorBarState> = Vec::new();
        let enabled_ids: Vec<String> = self
            .monitors
            .iter()
            .filter(|m| resolve_monitor_config(&self.cfg, m).enabled)
            .map(|m| m.id.clone())
            .collect();

        for old in self.bars.drain(..) {
            if !enabled_ids.contains(&old.monitor.id) {
                removed.push(old.monitor.id);
            } else if let Some(mon) = self.monitors.iter().find(|m| m.id == old.monitor.id) {
                let mon_cfg = resolve_monitor_config(&self.cfg, mon);
                next_bars.push(MonitorBarState {
                    monitor: mon.clone(),
                    mon_cfg,
                    windows: old.windows,
                    merged_entries: old.merged_entries,
                    scene: old.scene,
                    auto_hide: old.auto_hide,
                    edge_strip_active: old.edge_strip_active,
                });
            }
        }

        for mon in &self.monitors {
            let mon_cfg = resolve_monitor_config(&self.cfg, mon);
            if !mon_cfg.enabled || next_bars.iter().any(|b| b.monitor.id == mon.id) {
                continue;
            }
            let start_hidden = mon_cfg.auto_hide == AutoHideMode::Always;
            next_bars.push(MonitorBarState {
                monitor: mon.clone(),
                mon_cfg,
                windows: Vec::new(),
                merged_entries: Vec::new(),
                scene: ViewScene {
                    view_name: "bar".into(),
                    width: mon.bounds.width.max(320.0) as u32,
                    height: 84,
                    edge: effective_bar_edge(&self.cfg, mon),
                    is_rtl: false,
                    bar_rect: Rect::ZERO,
                    nodes: Vec::new(),
                    truncations: Vec::new(),
                },
                auto_hide: AutoHideController::new(self.motion, start_hidden),
                edge_strip_active: false,
            });
        }

        self.bars = next_bars;
        if !self
            .bars
            .iter()
            .any(|b| b.monitor.id == self.popup_monitor_id)
            && let Some(first) = self
                .bars
                .iter()
                .find(|b| b.monitor.is_primary)
                .or_else(|| self.bars.first())
        {
            self.popup_monitor_id = first.monitor.id.clone();
        }
        removed
    }

    fn sync_entries_and_icons(&mut self) {
        for bar in &mut self.bars {
            let (vis, _) = split_windows(
                &self.all_windows,
                &bar.monitor.id,
                bar.monitor.is_primary,
                bar.mon_cfg.filter_mode,
            );
            let pins = resolve_monitor_pinned_apps(&self.cfg.pinned_apps, &bar.mon_cfg.pinned_apps);
            bar.merged_entries = merged_taskbar_entries_ordered(
                &pins,
                &vis,
                self.cfg.taskbar.combine_mode,
                false,
                Some(&self.window_order),
            );
            bar.windows = vis;
            for entry in &bar.merged_entries {
                if let Some(first_win) = entry.windows.first()
                    && !self.icon_cache.contains_key(&entry.app_id)
                    && self.icon_cache.len() < 128
                {
                    let exe_path = query_process_exe_path_for_hwnd(first_win.hwnd);
                    if let Some(icon) =
                        extract_window_icon_rgba(first_win.hwnd, exe_path.as_deref(), 48)
                    {
                        self.icon_cache.insert(entry.app_id.clone(), icon);
                    }
                }
            }
        }
    }

    fn refresh_installed_apps(&mut self) {
        let scanned: Vec<StartAppItem> = enumerate_installed_apps()
            .into_iter()
            .map(|a| StartAppItem {
                name: a.name,
                target: a.target,
                keywords: a.keywords,
            })
            .collect();
        let default_browser = detect_default_browser();
        self.start_favorites = build_quick_launch_favorites(
            default_browser
                .as_ref()
                .map(|(n, e)| (n.as_str(), e.as_str())),
            &scanned,
        );
        self.installed_apps = scanned;
        self.start_scroll = 0;
    }

    fn ensure_start_card_icons(&mut self, scene: &ViewScene) {
        for node in &scene.nodes {
            if let Some(target) = node.id.strip_prefix("launch:")
                && !self.start_icon_cache.contains_key(target)
                && self.start_icon_cache.len() < 128
                && !target.starts_with("ms-settings:")
                && !target.starts_with("shell:")
                && let Some(icon) = extract_window_icon_rgba(0, Some(target), 32)
            {
                self.start_icon_cache.insert(target.to_string(), icon);
            }
        }
    }

    fn appbar_spec_for(&self, bar: &MonitorBarState) -> Option<AppBarSpec> {
        if !self.replace_explorer || bar.mon_cfg.auto_hide != AutoHideMode::Never {
            return None;
        }
        let edge: Edge = effective_bar_edge(&self.cfg, &bar.monitor).into();
        let dpi = bar.monitor.dpi_scale.clamp(0.75, 3.0);
        let ui = self.cfg.layout.ui_scale.clamp(70, 150) as f32 / 100.0;
        let (base_h, _, _) = self.cfg.layout.size_preset.metrics();
        let float_pad = if self.cfg.layout.floating_dock {
            (self.cfg.layout.dock_distance.min(24) as f32 * ui * dpi).round()
        } else {
            0.0
        };
        let thickness = (base_h * ui * dpi).round().clamp(28.0, 140.0);
        let reserved = match edge {
            Edge::Bottom | Edge::Top => (thickness + float_pad + 2.0).round() as i32,
            Edge::Left | Edge::Right => {
                ((thickness + 24.0 * dpi).clamp(58.0 * dpi, 136.0) + float_pad + 2.0).round() as i32
            }
        };
        Some(AppBarSpec {
            edge,
            monitor_bounds: bar.monitor.bounds,
            thickness_px: reserved,
        })
    }

    fn bar_obstructed(bar: &MonitorBarState) -> bool {
        bar.windows
            .iter()
            .any(|w| !w.minimized && (w.fullscreen || w.maximized))
    }

    fn bar_attention(bar: &MonitorBarState, enabled: bool) -> bool {
        enabled && bar.windows.iter().any(|w| w.flashing)
    }

    fn evaluate_bar_autohide(
        &mut self,
        mon_id: &str,
        force_instant: bool,
    ) -> Option<BarFrameUpdate> {
        let smart = self.cfg.layout.smart_reveal;
        let delay = self.cfg.layout.reveal_delay_ms;
        let amber_enabled = self.cfg.layout.amber_attention;
        let line_enabled = self.cfg.layout.hidden_indicator_line;
        let popup_here = self.active_panel.is_some() && self.popup_monitor_id == mon_id;
        let dragging_here = self
            .drag_state
            .as_ref()
            .is_some_and(|d| d.monitor_id == mon_id && d.dragging);
        let dragging_win = self.window_dragging;
        let dragging_ext = !self.window_dragging && is_left_mouse_down();
        let accent = self.palette.accent;
        let amber_col = self.palette.amber;
        let cfg_clone = self.cfg.clone();

        let bar = self.bars.iter_mut().find(|b| b.monitor.id == mon_id)?;
        bar.auto_hide.popup_open = popup_here;
        bar.auto_hide.dragging_app = dragging_here;
        let obstructed = Self::bar_obstructed(bar);
        let attention = Self::bar_attention(bar, amber_enabled);
        let mode = bar.mon_cfg.auto_hide;
        let timer_act = bar.auto_hide.evaluate(HideInputs {
            mode,
            obstructed_or_fullscreen: obstructed,
            dragging_window: dragging_win,
            dragging_external_payload: dragging_ext,
            has_amber_attention: attention,
            smart_reveal_enabled: smart,
            reveal_delay_ms: delay,
            force_instant_reveal: force_instant,
        });

        let want_strip = mode != AutoHideMode::Never || obstructed;
        let is_hidden =
            bar.auto_hide.phase() == HidePhase::Hidden && bar.auto_hide.progress() < 0.05;
        let edge_strip = if want_strip && (is_hidden || !bar.edge_strip_active) {
            bar.edge_strip_active = true;
            Some(Some(edge_strip_frame(
                &cfg_clone,
                &bar.monitor,
                line_enabled && is_hidden,
                attention,
                accent,
                amber_col,
            )))
        } else if !want_strip && bar.edge_strip_active {
            bar.edge_strip_active = false;
            Some(None)
        } else {
            None
        };

        Some(BarFrameUpdate {
            monitor_id: mon_id.to_string(),
            frame: None,
            visible: if is_hidden && !bar.auto_hide.is_animating() {
                Some(false)
            } else {
                Some(true)
            },
            appbar: None,
            edge_strip,
            reveal_timer_ms: timer_act.reveal_delay_ms,
            hide_timer_ms: timer_act.hide_delay_ms,
        })
    }

    fn render_bar_update(&mut self, mon_id: &str, include_appbar: bool) -> Option<BarFrameUpdate> {
        let idx = self.bars.iter().position(|b| b.monitor.id == mon_id)?;
        let time_txt = self.clock.time_hh_mm();
        let date_txt = self.clock.short_date_label();
        let timer_str = self
            .active_timer
            .as_ref()
            .filter(|t| t.remaining_secs() > 0)
            .map(ActiveTimer::format_pill);
        let has_timer = timer_str.is_some();
        if !has_timer {
            self.active_timer = None;
        }
        let is_rtl = self.is_rtl();
        let fx = self.animator.snapshot();
        let drag_insert = self
            .drag_state
            .as_ref()
            .filter(|d| d.monitor_id == mon_id && d.dragging)
            .and_then(|d| d.insert_rect);

        let bar = &self.bars[idx];
        let progress = bar.auto_hide.progress();
        let (wx, wy, ww, wh) =
            bar_window_rect_for(&self.cfg, &bar.monitor, &self.monitors, progress);
        let pins = resolve_monitor_pinned_apps(&self.cfg.pinned_apps, &bar.mon_cfg.pinned_apps);
        let scene = compute_bar_scene(
            "bar",
            ww,
            wh,
            &self.cfg,
            &self.loc,
            &bar.windows,
            BarDynamic {
                active_desktop: 0,
                is_rtl,
                dpi_scale: bar.monitor.dpi_scale,
                window_order: Some(&self.window_order),
                pinned_override: if bar.mon_cfg.pinned_apps.is_empty() {
                    None
                } else {
                    Some(&pins)
                },
                hidden_islands: &bar.mon_cfg.hidden_islands,
                time_text: &time_txt,
                date_text: &date_txt,
                pill_override: timer_str.as_deref(),
                greeting_key: self.clock.greeting_key(),
                has_active_timer: has_timer,
            },
        );
        let mut canvas = render_scene_ex(
            &scene,
            &self.cfg,
            &self.palette,
            false,
            Some(&fx),
            1.0,
            Some(&self.icon_cache),
        );
        if let Some(ir) = drag_insert {
            canvas.fill_rounded_rect(ir, CornerRadii::uniform(1.5), self.palette.accent);
        }
        let appbar = if include_appbar {
            Some(self.appbar_spec_for(bar))
        } else {
            None
        };
        let is_hidden = bar.auto_hide.phase() == HidePhase::Hidden
            && !bar.auto_hide.is_animating()
            && progress < 0.05;
        let show_line = self.cfg.layout.hidden_indicator_line && is_hidden;
        let attention = Self::bar_attention(bar, self.cfg.layout.amber_attention);
        let want_strip = bar.mon_cfg.auto_hide != AutoHideMode::Never || Self::bar_obstructed(bar);
        let edge_strip = if want_strip {
            Some(Some(edge_strip_frame(
                &self.cfg,
                &bar.monitor,
                show_line,
                attention,
                self.palette.accent,
                self.palette.amber,
            )))
        } else if bar.edge_strip_active {
            Some(None)
        } else {
            None
        };

        let bar_mut = &mut self.bars[idx];
        bar_mut.scene = scene;
        bar_mut.edge_strip_active = want_strip;

        Some(BarFrameUpdate {
            monitor_id: mon_id.to_string(),
            frame: Some(OverlayFrame {
                x: wx,
                y: wy,
                width: ww,
                height: wh,
                rgba: canvas.rgba,
            }),
            visible: Some(!is_hidden),
            appbar,
            edge_strip,
            reveal_timer_ms: None,
            hide_timer_ms: None,
        })
    }

    fn render_all_bars(&mut self, include_appbar: bool) -> Vec<BarFrameUpdate> {
        let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
        ids.into_iter()
            .filter_map(|id| self.render_bar_update(&id, include_appbar))
            .collect()
    }

    fn context_menu_items(&self) -> Vec<(String, String, bool)> {
        let Some(ref target) = self.context_target else {
            return Vec::new();
        };
        let mut items = Vec::new();
        if !target.entry.executable.is_empty() {
            items.push(("ctx:new".into(), "New window".into(), false));
        }
        items.push((
            "ctx:pin".into(),
            if target.entry.pinned {
                "Unpin from taskbar".into()
            } else {
                "Pin to taskbar".into()
            },
            false,
        ));
        if !target.entry.windows.is_empty() {
            if target.entry.windows.len() >= 2 {
                for w in target.entry.windows.iter().take(6) {
                    let t = if w.title.trim().is_empty() {
                        target.entry.display_name.clone()
                    } else {
                        w.title.clone()
                    };
                    items.push((format!("ctx:win:{}", w.hwnd), t, w.active));
                }
            }
            items.push((
                "ctx:toggle-min".into(),
                if target.entry.all_minimized {
                    "Restore".into()
                } else {
                    "Minimize".into()
                },
                false,
            ));
            items.push(("ctx:refresh-icon".into(), "Refresh icon".into(), false));
            items.push((
                "ctx:close".into(),
                if target.entry.windows.len() >= 2 {
                    format!("Close all ({})", target.entry.windows.len())
                } else {
                    "Close".into()
                },
                false,
            ));
        }
        items
    }

    fn popup_dimensions(&self, panel: ActivePanel) -> (u32, u32) {
        match panel {
            ActivePanel::Settings(_) => (880, 540),
            ActivePanel::Start => (720, 490),
            ActivePanel::Widgets => (720, 460),
            ActivePanel::QuickSettings => (560, 420),
            ActivePanel::Clock => (620, 440),
            ActivePanel::Clipboard => (620, 460),
            ActivePanel::AppContextMenu => {
                let n = self.context_menu_items().len().max(2) as u32;
                (236, 32 + n * 34)
            }
        }
    }

    fn render_popup(&mut self) -> PopupUpdate {
        let Some(panel) = self.active_panel else {
            self.popup_scene = None;
            return PopupUpdate::Hide;
        };
        let mon = self
            .bars
            .iter()
            .find(|b| b.monitor.id == self.popup_monitor_id)
            .or_else(|| self.bars.iter().find(|b| b.monitor.is_primary))
            .or_else(|| self.bars.first());
        let Some(bar_state) = mon else {
            return PopupUpdate::Hide;
        };
        let mon_desc = bar_state.monitor.clone();
        let (bx, by, bw, bh) = bar_window_rect_for(&self.cfg, &mon_desc, &self.monitors, 1.0);
        let ml = mon_desc.bounds.left() as i32;
        let mt = mon_desc.bounds.top() as i32;
        let mw = mon_desc.bounds.width.max(320.0) as u32;
        let mh = mon_desc.bounds.height.max(240.0) as u32;

        let fx = self.animator.snapshot();
        let alpha = fx.panel_progress.clamp(0.45, 1.0);
        let slide_px = ((1.0 - fx.panel_progress) * 14.0).round() as i32;
        let (raw_pw, raw_ph) = self.popup_dimensions(panel);
        let edge = effective_bar_edge(&self.cfg, &mon_desc);

        let (pw, ph, px, py) = if panel == ActivePanel::AppContextMenu
            && let Some(ref ctx_t) = self.context_target
        {
            let pw = raw_pw.min(mw.saturating_sub(16));
            let ph = raw_ph.min(mh.saturating_sub(16));
            let (ax, ay) = match edge {
                DockEdge::Bottom => (ctx_t.anchor_x - (pw as i32) / 2, by - ph as i32 + 4),
                DockEdge::Top => (ctx_t.anchor_x - (pw as i32) / 2, by + bh as i32 - 4),
                DockEdge::Left => (bx + bw as i32 - 4, ctx_t.anchor_y - (ph as i32) / 2),
                DockEdge::Right => (bx - pw as i32 + 4, ctx_t.anchor_y - (ph as i32) / 2),
            };
            let cx = ax.clamp(ml + 8, (ml + mw as i32 - pw as i32 - 8).max(ml + 8));
            let cy = ay.clamp(mt + 8, (mt + mh as i32 - ph as i32 - 8).max(mt + 8));
            (pw, ph, cx, cy)
        } else {
            match edge {
                DockEdge::Bottom => {
                    let pw = raw_pw.min(mw.saturating_sub(24)).max(320);
                    let ph = raw_ph.min(mh.saturating_sub(bh + 20)).max(240);
                    let px = ml + ((mw as i32 - pw as i32) / 2).max(8);
                    let py = (by - ph as i32 + 4 + slide_px).max(mt + 8);
                    (pw, ph, px, py)
                }
                DockEdge::Top => {
                    let pw = raw_pw.min(mw.saturating_sub(24)).max(320);
                    let ph = raw_ph.min(mh.saturating_sub(bh + 20)).max(240);
                    let px = ml + ((mw as i32 - pw as i32) / 2).max(8);
                    let py = (by + bh as i32 - 4 - slide_px).max(mt + 8);
                    (pw, ph, px, py)
                }
                DockEdge::Left => {
                    let pw = raw_pw.min(mw.saturating_sub(bw + 24)).max(320);
                    let ph = raw_ph.min(mh.saturating_sub(24)).max(240);
                    let px = (bx + bw as i32 - 4 - slide_px).max(ml + 8);
                    let py = mt + ((mh as i32 - ph as i32) / 2).max(8);
                    (pw, ph, px, py)
                }
                DockEdge::Right => {
                    let pw = raw_pw.min(mw.saturating_sub(bw + 24)).max(320);
                    let ph = raw_ph.min(mh.saturating_sub(24)).max(240);
                    let px = (bx - pw as i32 + 4 + slide_px).max(ml + 8);
                    let py = mt + ((mh as i32 - ph as i32) / 2).max(8);
                    (pw, ph, px, py)
                }
            }
        };

        let clip_items: Vec<(u64, String, bool)> = self
            .clip
            .entries
            .iter()
            .take(6)
            .map(|e| {
                let preview: String = e.text.replace('\n', " ").chars().take(54).collect();
                (e.id, preview, e.pinned)
            })
            .collect();
        let ctx_items = self.context_menu_items();
        let time_now = self.clock.time_hh_mm();
        let ctx = PanelContext {
            today: self.clock.date(),
            cal_year: self.cal_year,
            cal_month: self.cal_month,
            start_query: &self.start_query,
            start_favorites: &self.start_favorites,
            installed_apps: &self.installed_apps,
            start_scroll: self.start_scroll,
            todos: &self.todos,
            volume_pct: self.volume_pct,
            muted: self.muted,
            net_connected: self.net_connected,
            net_label: &self.net_label,
            clipboard_items: &clip_items,
            clipboard_qr_text: self.clip_qr_text.as_deref(),
            active_timer: self.active_timer.as_ref(),
            context_items: &ctx_items,
            status_note: &self.status_note,
            time_text: &time_now,
        };
        let scene = compute_panel_scene_with_ctx(
            &panel.view_slug(),
            pw,
            ph,
            &self.cfg,
            &self.loc,
            self.is_rtl(),
            &ctx,
        );
        if panel == ActivePanel::Start {
            self.ensure_start_card_icons(&scene);
        }
        let popup_icons = if panel == ActivePanel::Start {
            Some(&self.start_icon_cache)
        } else {
            None
        };
        let canvas = render_scene_ex(
            &scene,
            &self.cfg,
            &self.palette,
            false,
            Some(&fx),
            alpha,
            popup_icons,
        );
        self.popup_scene = Some(scene);
        PopupUpdate::Show {
            frame: OverlayFrame {
                x: px,
                y: py,
                width: pw,
                height: ph,
                rgba: canvas.rgba,
            },
            focus: matches!(panel, ActivePanel::Start | ActivePanel::Settings(_)),
        }
    }

    fn toggle_panel_on(&mut self, panel: ActivePanel, monitor_id: &str) {
        if self.active_panel == Some(panel) && self.popup_monitor_id == monitor_id {
            self.active_panel = None;
            self.context_target = None;
            self.animator.set_panel_open(false);
            self.status_note.clear();
            return;
        }
        self.popup_monitor_id = monitor_id.to_string();
        self.status_note.clear();
        self.clip_qr_text = None;
        if panel != ActivePanel::AppContextMenu {
            self.context_target = None;
        }
        match panel {
            ActivePanel::QuickSettings => {
                if let Ok((v, m)) = get_master_volume() {
                    self.volume_pct = (v * 100.0).round().clamp(0.0, 100.0) as u8;
                    self.muted = m;
                }
                let net = query_network_status();
                self.net_connected = net.connected;
                self.net_label = if net.internet_access {
                    "Internet".into()
                } else if net.connected {
                    "Connected".into()
                } else {
                    "Offline".into()
                };
            }
            ActivePanel::Clipboard => {
                if self.cfg.clipboard.enabled
                    && let Some(txt) = read_clipboard_text()
                    && self.clip.push_text(&txt, "text", unix_now_s())
                {
                    let _ = self.clip.save(&self.paths.clipboard_file);
                }
            }
            ActivePanel::Clock => {
                let d = self.clock.date();
                self.cal_year = d.year;
                self.cal_month = d.month;
            }
            _ => {}
        }
        self.active_panel = Some(panel);
        self.animator.set_panel_open(true);
    }

    fn persist_cfg(&mut self) {
        match save_config(&self.paths.config_file, &self.cfg) {
            Ok(()) => self.status_note = "Saved".into(),
            Err(e) => self.status_note = format!("Save err: {e}"),
        }
    }

    fn compute_drag_target(
        &self,
        monitor_id: &str,
        x: i32,
        y: i32,
    ) -> (Option<usize>, Option<Rect>) {
        let Some(bar) = self.bars.iter().find(|b| b.monitor.id == monitor_id) else {
            return (None, None);
        };
        let is_vert = matches!(
            effective_bar_edge(&self.cfg, &bar.monitor),
            DockEdge::Left | DockEdge::Right
        );
        let mut best: Option<(usize, Rect, f32)> = None;
        for node in &bar.scene.nodes {
            if node.kind != NodeKind::AppButton {
                continue;
            }
            let Some(eid) = node.id.strip_prefix("app:") else {
                continue;
            };
            let Some(pidx) = self.cfg.pinned_apps.iter().position(|p| p.id == eid) else {
                continue;
            };
            let c = node.rect.center();
            let dist = if is_vert {
                (y as f32 - c.y).abs()
            } else {
                (x as f32 - c.x).abs()
            };
            if best.is_none_or(|b| dist < b.2) {
                let insert_r = if is_vert {
                    let iy = if (y as f32) < c.y {
                        node.rect.top() - 2.0
                    } else {
                        node.rect.bottom() - 1.0
                    };
                    Rect::new(
                        node.rect.left() + 4.0,
                        iy,
                        (node.rect.width - 8.0).max(16.0),
                        3.0,
                    )
                } else {
                    let ix = if (x as f32) < c.x {
                        node.rect.left() - 2.0
                    } else {
                        node.rect.right() - 1.0
                    };
                    Rect::new(
                        ix,
                        node.rect.top() + 4.0,
                        3.0,
                        (node.rect.height - 8.0).max(16.0),
                    )
                };
                best = Some((pidx, insert_r, dist));
            }
        }
        best.map(|(i, r, _)| (Some(i), Some(r)))
            .unwrap_or((None, None))
    }

    fn merge_bar_update(list: &mut Vec<BarFrameUpdate>, upd: BarFrameUpdate) {
        if let Some(existing) = list.iter_mut().find(|u| u.monitor_id == upd.monitor_id) {
            if upd.frame.is_some() {
                existing.frame = upd.frame;
            }
            if upd.visible.is_some() {
                existing.visible = upd.visible;
            }
            if upd.appbar.is_some() {
                existing.appbar = upd.appbar;
            }
            if upd.edge_strip.is_some() {
                existing.edge_strip = upd.edge_strip;
            }
            if upd.reveal_timer_ms.is_some() {
                existing.reveal_timer_ms = upd.reveal_timer_ms;
            }
            if upd.hide_timer_ms.is_some() {
                existing.hide_timer_ms = upd.hide_timer_ms;
            }
        } else {
            list.push(upd);
        }
    }

    fn activate_bar_item(&mut self, monitor_id: &str, id: &str) -> bool {
        match id {
            "start" | "search" => {
                self.toggle_panel_on(ActivePanel::Start, monitor_id);
                true
            }
            "widgets" => {
                self.toggle_panel_on(ActivePanel::Widgets, monitor_id);
                true
            }
            "quick-settings" => {
                self.toggle_panel_on(ActivePanel::QuickSettings, monitor_id);
                true
            }
            "clipboard" => {
                self.toggle_panel_on(ActivePanel::Clipboard, monitor_id);
                true
            }
            "clock" | "pill" => {
                self.toggle_panel_on(ActivePanel::Clock, monitor_id);
                true
            }
            "show-desktop" => {
                let _ = restore_native_taskbars();
                false
            }
            other if other.starts_with("app:") => {
                let entry_id = &other[4..];
                let entry = self
                    .bars
                    .iter()
                    .find(|b| b.monitor.id == monitor_id)
                    .and_then(|b| b.merged_entries.iter().find(|e| e.id == entry_id))
                    .cloned();
                if let Some(e) = entry {
                    if let Some(active_win) = e.windows.iter().find(|w| w.active) {
                        minimize_window(active_win.hwnd);
                    } else if let Some(first_win) = e.windows.first() {
                        activate_window(first_win.hwnd);
                    } else if !e.executable.is_empty() {
                        let _ = launch_app(&e.executable);
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn any_autohide_animating(&self) -> bool {
        self.bars.iter().any(|b| b.auto_hide.is_animating())
    }

    fn hide_preview(&mut self, out: &mut MultiOverlayOutput) {
        self.thumbnails.clear();
        self.preview_target = None;
        self.preview_scene = None;
        self.preview_slots.clear();
        self.preview_hover_id = None;
        self.pointer_on_preview = false;
        self.pending_preview = None;
        out.preview = Some(PreviewUpdate::Hide);
        out.preview_show_timer_ms = Some(None);
        out.preview_hide_timer_ms = Some(None);
    }

    fn show_or_refresh_preview(&mut self, out: &mut MultiOverlayOutput) {
        let Some(ref tgt) = self.preview_target else {
            self.hide_preview(out);
            return;
        };
        if tgt.windows.is_empty() {
            self.hide_preview(out);
            return;
        }
        let mon_opt = self
            .bars
            .iter()
            .find(|b| b.monitor.id == tgt.monitor_id)
            .map(|b| b.monitor.clone());
        let Some(mon_desc) = mon_opt else {
            self.hide_preview(out);
            return;
        };
        let (bx, by, bw, bh) = bar_window_rect_for(&self.cfg, &mon_desc, &self.monitors, 1.0);
        let ml = mon_desc.bounds.left() as i32;
        let mt = mon_desc.bounds.top() as i32;
        let mw = mon_desc.bounds.width.max(320.0) as u32;
        let mh = mon_desc.bounds.height.max(240.0) as u32;
        let edge = effective_bar_edge(&self.cfg, &mon_desc);

        let (scene, slots) = compute_preview_scene(&self.cfg, self.is_rtl(), &tgt.windows, mw);
        let pw = scene.width;
        let ph = scene.height;
        let (ax, ay) = match edge {
            DockEdge::Bottom => (tgt.anchor_x - (pw as i32) / 2, by - ph as i32 + 4),
            DockEdge::Top => (tgt.anchor_x - (pw as i32) / 2, by + bh as i32 - 4),
            DockEdge::Left => (bx + bw as i32 - 4, tgt.anchor_y - (ph as i32) / 2),
            DockEdge::Right => (bx - pw as i32 + 4, tgt.anchor_y - (ph as i32) / 2),
        };
        let px = ax.clamp(ml + 8, (ml + mw as i32 - pw as i32 - 8).max(ml + 8));
        let py = ay.clamp(mt + 8, (mt + mh as i32 - ph as i32 - 8).max(mt + 8));

        let mut fx = self.animator.snapshot();
        if let Some(ref hid) = self.preview_hover_id {
            fx.hover_id = Some(hid.clone());
            fx.hover_amount = 1.0;
        }
        let mut canvas = render_scene_ex(
            &scene,
            &self.cfg,
            &self.palette,
            false,
            Some(&fx),
            1.0,
            None,
        );
        // Non-layered WM_PAINT BitBlt needs opaque backing pixels (no transparent black corners).
        let bg = if self.palette.mode == ThemeMode::Light {
            self.palette.surface_elevated
        } else {
            self.palette.surface
        };
        for px4 in canvas.rgba.as_chunks_mut::<4>().0 {
            let src = Color::rgba(px4[0], px4[1], px4[2], px4[3]).over(bg);
            px4[0] = src.r;
            px4[1] = src.g;
            px4[2] = src.b;
            px4[3] = 255;
        }

        // Bind live DWM thumbnails directly to the non-layered preview HWND.
        if let Some(prev_hwnd) = active_preview_hwnd() {
            let is_dark = self.palette.mode != ThemeMode::Light;
            if self.preview_styled_dark != Some(is_dark) {
                let _ =
                    apply_dwm_window_style(prev_hwnd, self.cfg.appearance.backdrop, is_dark, true);
                self.preview_styled_dark = Some(is_dark);
            }
            let keep: Vec<u64> = slots.iter().map(|(h, _)| *h).collect();
            for win in tgt.windows.iter().take(4) {
                if win.minimized {
                    self.thumbnails.remove(win.hwnd);
                    continue;
                }
                if let Some((_, slot_rect)) = slots.iter().find(|(h, _)| *h == win.hwnd) {
                    let _ = self.thumbnails.show(prev_hwnd, win.hwnd, *slot_rect, 255);
                    if let Some((sw, sh)) = self.thumbnails.source_size(win.hwnd) {
                        let fitted = fit_aspect_rect(sw, sh, *slot_rect);
                        let _ = self.thumbnails.show(prev_hwnd, win.hwnd, fitted, 255);
                    }
                }
            }
            // Drop any stale thumbnails belonging to closed/removed windows.
            let stale: Vec<u64> = self
                .preview_slots
                .iter()
                .map(|(h, _)| *h)
                .filter(|h| !keep.contains(h))
                .collect();
            for h in stale {
                self.thumbnails.remove(h);
            }
        }

        self.preview_scene = Some(scene);
        self.preview_slots = slots;
        out.preview = Some(PreviewUpdate::Show {
            frame: OverlayFrame {
                x: px,
                y: py,
                width: pw,
                height: ph,
                rgba: canvas.rgba,
            },
        });
    }

    fn handle_event(&mut self, ev: MultiOverlayEvent) -> MultiOverlayOutput {
        let mut out = MultiOverlayOutput::default();
        let mut dirty_bars: Vec<String> = Vec::new();
        let mut include_appbar = false;
        let mut dirty_popup = false;

        let mark_bar = |list: &mut Vec<String>, id: &str| {
            if !list.iter().any(|s| s == id) {
                list.push(id.to_string());
            }
        };

        match ev {
            MultiOverlayEvent::MouseMove { monitor_id, x, y } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.pointer_on_bar = true;
                }
                let active_drag = self
                    .drag_state
                    .as_ref()
                    .filter(|d| d.monitor_id == monitor_id)
                    .map(|d| (d.start_x, d.start_y, d.dragging));
                if let Some((sx, sy, already_dragging)) = active_drag {
                    let dx = (x - sx).abs();
                    let dy = (y - sy).abs();
                    let now_dragging = already_dragging || dx.max(dy) >= 6;
                    if now_dragging && !already_dragging {
                        out.capture_bar = Some(Some(monitor_id.clone()));
                    }
                    let target = if now_dragging {
                        Some(self.compute_drag_target(&monitor_id, x, y))
                    } else {
                        None
                    };
                    if let Some(ref mut drag) = self.drag_state {
                        drag.dragging = now_dragging;
                        if let Some((tidx, irect)) = target
                            && (drag.target_idx != tidx || drag.insert_rect != irect)
                        {
                            drag.target_idx = tidx;
                            drag.insert_rect = irect;
                            mark_bar(&mut dirty_bars, &monitor_id);
                        }
                    }
                } else if let Some(bar) = self.bars.iter().find(|b| b.monitor.id == monitor_id) {
                    let hit = bar.scene.hit_test(x as f32, y as f32);
                    let next = hit.map(|n| n.id.clone());
                    if self.animator.set_hover(next.clone(), false) {
                        mark_bar(&mut dirty_bars, &monitor_id);
                    }
                    // Arm hover thumbnail preview only for running app buttons when no popup is open.
                    if self.active_panel.is_none()
                        && let Some(node) = hit
                        && let Some(eid) = node.id.strip_prefix("app:")
                        && let Some(entry) = bar.merged_entries.iter().find(|e| e.id == eid)
                        && !entry.windows.is_empty()
                    {
                        let bar_pos =
                            bar_window_rect_for(&self.cfg, &bar.monitor, &self.monitors, 1.0);
                        let c = node.rect.center();
                        let ax = bar_pos.0 + c.x.round() as i32;
                        let ay = bar_pos.1 + c.y.round() as i32;
                        let same_pending = self
                            .pending_preview
                            .as_ref()
                            .is_some_and(|(m, e, _, _)| m == &monitor_id && e == eid);
                        let same_open = self
                            .preview_target
                            .as_ref()
                            .is_some_and(|t| t.monitor_id == monitor_id && t.entry_id == eid);
                        if same_open {
                            out.preview_hide_timer_ms = Some(None);
                        } else if !same_pending {
                            self.pending_preview =
                                Some((monitor_id.clone(), eid.to_string(), ax, ay));
                            out.preview_show_timer_ms = Some(Some(280));
                            out.preview_hide_timer_ms = Some(None);
                        }
                    } else {
                        self.pending_preview = None;
                        out.preview_show_timer_ms = Some(None);
                        if self.preview_target.is_some() && !self.pointer_on_preview {
                            out.preview_hide_timer_ms = Some(Some(220));
                        }
                    }
                }
                if let Some(u) = self.evaluate_bar_autohide(&monitor_id, false) {
                    Self::merge_bar_update(&mut out.bars, u);
                }
            }
            MultiOverlayEvent::MouseLeave { monitor_id } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.pointer_on_bar = false;
                }
                if self.drag_state.is_none() && self.animator.set_hover(None, false) {
                    mark_bar(&mut dirty_bars, &monitor_id);
                }
                self.pending_preview = None;
                out.preview_show_timer_ms = Some(None);
                if self.preview_target.is_some() && !self.pointer_on_preview {
                    out.preview_hide_timer_ms = Some(Some(220));
                }
                if let Some(u) = self.evaluate_bar_autohide(&monitor_id, false) {
                    Self::merge_bar_update(&mut out.bars, u);
                }
            }
            MultiOverlayEvent::PreviewShowTimer => {
                if self.active_panel.is_none()
                    && self.drag_state.is_none()
                    && let Some((mon_id, entry_id, ax, ay)) = self.pending_preview.take()
                    && let Some(entry) = self
                        .bars
                        .iter()
                        .find(|b| b.monitor.id == mon_id)
                        .and_then(|b| b.merged_entries.iter().find(|e| e.id == entry_id))
                        .cloned()
                    && !entry.windows.is_empty()
                {
                    self.preview_target = Some(PreviewTarget {
                        monitor_id: mon_id,
                        entry_id,
                        anchor_x: ax,
                        anchor_y: ay,
                        windows: entry.windows,
                    });
                    self.show_or_refresh_preview(&mut out);
                }
            }
            MultiOverlayEvent::PreviewHideTimer => {
                if !self.pointer_on_preview {
                    self.hide_preview(&mut out);
                }
            }
            MultiOverlayEvent::PreviewMouseMove { x, y } => {
                self.pointer_on_preview = true;
                out.preview_hide_timer_ms = Some(None);
                let next_hover = self
                    .preview_scene
                    .as_ref()
                    .and_then(|sc| sc.hit_test(x as f32, y as f32))
                    .map(|n| n.id.clone());
                if next_hover != self.preview_hover_id {
                    self.preview_hover_id = next_hover;
                    self.show_or_refresh_preview(&mut out);
                }
            }
            MultiOverlayEvent::PreviewMouseLeave => {
                self.pointer_on_preview = false;
                if self.preview_hover_id.take().is_some() {
                    self.show_or_refresh_preview(&mut out);
                }
                out.preview_hide_timer_ms = Some(Some(220));
            }
            MultiOverlayEvent::PreviewLeftClick { x, y } => {
                let hit_id = self
                    .preview_scene
                    .as_ref()
                    .and_then(|sc| sc.hit_test(x as f32, y as f32))
                    .map(|n| n.id.clone());
                if let Some(id) = hit_id {
                    if let Some(hwnd_str) = id.strip_prefix("prev:close:") {
                        if let Ok(hwnd) = hwnd_str.parse::<u64>() {
                            close_window(hwnd);
                            self.thumbnails.remove(hwnd);
                            if let Some(ref mut tgt) = self.preview_target {
                                tgt.windows.retain(|w| w.hwnd != hwnd);
                            }
                            if self
                                .preview_target
                                .as_ref()
                                .is_none_or(|t| t.windows.is_empty())
                            {
                                self.hide_preview(&mut out);
                            } else {
                                self.show_or_refresh_preview(&mut out);
                            }
                        }
                    } else if let Some(hwnd_str) = id.strip_prefix("prev:win:") {
                        if let Ok(hwnd) = hwnd_str.parse::<u64>() {
                            activate_window(hwnd);
                        }
                        self.hide_preview(&mut out);
                    }
                }
            }
            MultiOverlayEvent::EdgeHover { monitor_id, touch } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.pointer_at_edge = true;
                }
                if let Some(u) = self.evaluate_bar_autohide(&monitor_id, touch) {
                    Self::merge_bar_update(&mut out.bars, u);
                }
                if self
                    .bars
                    .iter()
                    .find(|b| b.monitor.id == monitor_id)
                    .is_some_and(|b| b.auto_hide.is_animating())
                {
                    mark_bar(&mut dirty_bars, &monitor_id);
                }
            }
            MultiOverlayEvent::EdgeLeave { monitor_id } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.pointer_at_edge = false;
                }
                if let Some(u) = self.evaluate_bar_autohide(&monitor_id, false) {
                    Self::merge_bar_update(&mut out.bars, u);
                }
            }
            MultiOverlayEvent::RevealTimer { monitor_id } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.on_reveal_timer();
                }
                mark_bar(&mut dirty_bars, &monitor_id);
            }
            MultiOverlayEvent::HideTimer { monitor_id } => {
                if let Some(bar) = self.bars.iter_mut().find(|b| b.monitor.id == monitor_id) {
                    bar.auto_hide.on_hide_timer();
                }
                mark_bar(&mut dirty_bars, &monitor_id);
            }
            MultiOverlayEvent::LeftDown { monitor_id, x, y } => {
                if self.preview_target.is_some() || self.pending_preview.is_some() {
                    self.hide_preview(&mut out);
                }
                let hit = self
                    .bars
                    .iter()
                    .find(|b| b.monitor.id == monitor_id)
                    .and_then(|b| b.scene.hit_test(x as f32, y as f32))
                    .map(|n| n.id.clone());
                if let Some(ref id) = hit {
                    self.animator.trigger_press(id.clone(), false);
                    mark_bar(&mut dirty_bars, &monitor_id);
                    if !self.cfg.layout.locked
                        && let Some(eid) = id.strip_prefix("app:")
                        && let Some(from_idx) =
                            self.cfg.pinned_apps.iter().position(|p| p.id == eid)
                    {
                        self.drag_state = Some(AppDragState {
                            monitor_id,
                            entry_id: eid.to_string(),
                            from_idx,
                            start_x: x,
                            start_y: y,
                            dragging: false,
                            target_idx: None,
                            insert_rect: None,
                        });
                    } else {
                        self.drag_state = None;
                    }
                }
            }
            MultiOverlayEvent::LeftUp { monitor_id, x, y } => {
                if let Some(drag) = self.drag_state.take() {
                    if drag.dragging {
                        out.capture_bar = Some(None);
                        if let Some(to_idx) = drag.target_idx
                            && reorder_pinned_app(&mut self.cfg.pinned_apps, drag.from_idx, to_idx)
                        {
                            self.sync_entries_and_icons();
                            self.persist_cfg();
                            for b in &self.bars {
                                mark_bar(&mut dirty_bars, &b.monitor.id);
                            }
                        } else {
                            mark_bar(&mut dirty_bars, &monitor_id);
                        }
                        out.want_animation_timer =
                            self.animator.is_animating() || self.any_autohide_animating();
                        if !dirty_bars.is_empty() {
                            for id in dirty_bars {
                                if let Some(u) = self.render_bar_update(&id, false) {
                                    Self::merge_bar_update(&mut out.bars, u);
                                }
                            }
                        }
                        return out;
                    }
                    // Click without exceeding drag threshold -> activate/minimize/launch.
                    let _ = drag.entry_id;
                }
                let hit = self
                    .bars
                    .iter()
                    .find(|b| b.monitor.id == monitor_id)
                    .and_then(|b| b.scene.hit_test(x as f32, y as f32))
                    .map(|n| n.id.clone());
                if let Some(id) = hit
                    && self.activate_bar_item(&monitor_id, &id)
                {
                    dirty_popup = true;
                }
            }
            MultiOverlayEvent::CaptureLost { monitor_id } => {
                if self.drag_state.take().is_some() {
                    mark_bar(&mut dirty_bars, &monitor_id);
                }
            }
            MultiOverlayEvent::RightClick { monitor_id, x, y } => {
                if self.preview_target.is_some() || self.pending_preview.is_some() {
                    self.hide_preview(&mut out);
                }
                let hit = self
                    .bars
                    .iter()
                    .find(|b| b.monitor.id == monitor_id)
                    .and_then(|b| {
                        let n = b.scene.hit_test(x as f32, y as f32)?;
                        Some((n.id.clone(), n.rect.center()))
                    });
                if let Some((id, center)) = hit
                    && let Some(entry_id) = id.strip_prefix("app:")
                    && let Some(entry) = self
                        .bars
                        .iter()
                        .find(|b| b.monitor.id == monitor_id)
                        .and_then(|b| b.merged_entries.iter().find(|e| e.id == entry_id))
                        .cloned()
                {
                    let mon_bounds = self
                        .bars
                        .iter()
                        .find(|b| b.monitor.id == monitor_id)
                        .map(|b| bar_window_rect_for(&self.cfg, &b.monitor, &self.monitors, 1.0))
                        .unwrap_or((0, 0, 1280, 84));
                    let full_exe_path = entry
                        .windows
                        .first()
                        .and_then(|w| query_process_exe_path_for_hwnd(w.hwnd));
                    self.context_target = Some(AppContextTarget {
                        monitor_id: monitor_id.clone(),
                        entry,
                        full_exe_path,
                        anchor_x: mon_bounds.0 + center.x.round() as i32,
                        anchor_y: mon_bounds.1 + center.y.round() as i32,
                    });
                    self.toggle_panel_on(ActivePanel::AppContextMenu, &monitor_id);
                    dirty_popup = true;
                } else {
                    self.toggle_panel_on(
                        ActivePanel::Settings(SettingsPage::Appearance),
                        &monitor_id,
                    );
                    dirty_popup = true;
                }
            }
            MultiOverlayEvent::PopupMouseMove { x, y } => {
                if let Some(ref sc) = self.popup_scene {
                    let next = sc.hit_test(x as f32, y as f32).map(|n| n.id.clone());
                    if self.animator.set_hover(next, true) {
                        dirty_popup = true;
                    }
                }
            }
            MultiOverlayEvent::PopupLeftClick { x, y } => {
                let hit = self
                    .popup_scene
                    .as_ref()
                    .and_then(|sc| sc.hit_test(x as f32, y as f32).cloned());
                if let Some(node) = hit {
                    self.animator.trigger_press(node.id.clone(), true);
                    let ratio = if node.rect.width > 1.0 {
                        ((x as f32 - (node.rect.x + 14.0)) / (node.rect.width - 28.0).max(1.0))
                            .clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    match node.id.as_str() {
                        "panel:close" => {
                            self.active_panel = None;
                            self.context_target = None;
                            self.animator.set_panel_open(false);
                            dirty_popup = true;
                        }
                        "ctx:new" => {
                            if let Some(tgt) = self.context_target.take() {
                                let launch_t = tgt
                                    .full_exe_path
                                    .as_deref()
                                    .unwrap_or(&tgt.entry.executable);
                                let _ = launch_app(launch_t);
                            }
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "ctx:pin" => {
                            if let Some(tgt) = self.context_target.take() {
                                let _ = pin_or_unpin_app_with_path(
                                    &mut self.cfg.pinned_apps,
                                    &tgt.entry,
                                    tgt.full_exe_path.as_deref(),
                                );
                                self.sync_entries_and_icons();
                                self.persist_cfg();
                                for b in &self.bars {
                                    mark_bar(&mut dirty_bars, &b.monitor.id);
                                }
                            }
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "ctx:toggle-min" => {
                            if let Some(tgt) = self.context_target.take() {
                                if tgt.entry.all_minimized {
                                    if let Some(w) = tgt.entry.windows.first() {
                                        activate_window(w.hwnd);
                                    }
                                } else {
                                    for w in &tgt.entry.windows {
                                        minimize_window(w.hwnd);
                                    }
                                }
                            }
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "ctx:refresh-icon" => {
                            if let Some(tgt) = self.context_target.take() {
                                self.icon_cache.remove(&tgt.entry.app_id);
                                self.sync_entries_and_icons();
                                mark_bar(&mut dirty_bars, &tgt.monitor_id);
                            }
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "ctx:close" => {
                            if let Some(tgt) = self.context_target.take() {
                                for w in &tgt.entry.windows {
                                    close_window(w.hwnd);
                                }
                            }
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        s if s.starts_with("ctx:win:") => {
                            if let Ok(hwnd) = s[8..].parse::<u64>() {
                                activate_window(hwnd);
                            }
                            self.context_target = None;
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "settings:reset" => {
                            if let Some(ActivePanel::Settings(p)) = self.active_panel {
                                reset_page(&mut self.cfg, p);
                                self.refresh_theme_and_locale();
                                let _ = self.sync_monitors();
                                self.sync_entries_and_icons();
                                self.persist_cfg();
                                include_appbar = self.replace_explorer;
                                for b in &self.bars {
                                    mark_bar(&mut dirty_bars, &b.monitor.id);
                                }
                                dirty_popup = true;
                            }
                        }
                        s if s.starts_with("sidebar:") => {
                            let page = page_from_slug(&s[8..]);
                            self.active_panel = Some(ActivePanel::Settings(page));
                            dirty_popup = true;
                        }
                        s if s.starts_with("setting:") => {
                            let key = &s[8..];
                            if apply_setting_interaction(&mut self.cfg, key, ratio) {
                                self.refresh_theme_and_locale();
                                let removed = self.sync_monitors();
                                out.remove_bars.extend(removed);
                                self.sync_entries_and_icons();
                                self.persist_cfg();
                                include_appbar = self.replace_explorer
                                    && (key.starts_with("layout.") || key.starts_with("taskbar."));
                                for b in &self.bars {
                                    mark_bar(&mut dirty_bars, &b.monitor.id);
                                }
                                dirty_popup = true;
                            }
                        }
                        "start:open-settings" | "qs:open-settings" => {
                            self.active_panel =
                                Some(ActivePanel::Settings(SettingsPage::Appearance));
                            dirty_popup = true;
                        }
                        "start:refresh" => {
                            self.refresh_installed_apps();
                            self.status_note = format!("{} apps", self.installed_apps.len());
                            dirty_popup = true;
                        }
                        "start:prev" => {
                            self.start_scroll = self.start_scroll.saturating_sub(3);
                            dirty_popup = true;
                        }
                        "start:next" => {
                            self.start_scroll = self.start_scroll.saturating_add(3);
                            dirty_popup = true;
                        }
                        "start:calc" => {
                            let eval = eval_start_search_all(
                                &self.start_query,
                                self.clock.date(),
                                &self.start_favorites,
                                &self.installed_apps,
                            );
                            if let Some(txt) = eval.calc_text {
                                let clean = txt.trim_start_matches("= ").to_string();
                                let _ = write_clipboard_text(&clean);
                                self.status_note = "Copied!".into();
                                dirty_popup = true;
                            }
                        }
                        "start:timer" => {
                            let eval = eval_start_search_all(
                                &self.start_query,
                                self.clock.date(),
                                &self.start_favorites,
                                &self.installed_apps,
                            );
                            if let Some((secs, label)) = eval.timer_secs {
                                self.active_timer = Some(ActiveTimer {
                                    label,
                                    end_unix_s: unix_now_s() + secs,
                                });
                                self.start_query.clear();
                                self.start_scroll = 0;
                                self.active_panel = Some(ActivePanel::Clock);
                                for b in &self.bars {
                                    mark_bar(&mut dirty_bars, &b.monitor.id);
                                }
                                dirty_popup = true;
                            }
                        }
                        s if s.starts_with("launch:") => {
                            let _ = launch_app(&s[7..]);
                            self.active_panel = None;
                            dirty_popup = true;
                        }
                        "qs:wifi" => {
                            let _ = open_network_settings("wifi");
                        }
                        "qs:bluetooth" => {
                            let _ = open_network_settings("bluetooth");
                        }
                        "qs:vpn" => {
                            let _ = open_network_settings("vpn");
                        }
                        "qs:hotspot" => {
                            let _ = open_network_settings("hotspot");
                        }
                        "qs:airplane" => {
                            let _ = open_network_settings("airplane");
                        }
                        "qs:nightlight" => {
                            let _ = open_network_settings("nightlight");
                        }
                        "qs:sound-settings" => {
                            let _ = open_sound_settings();
                        }
                        "qs:dark_mode" => {
                            self.cfg.appearance.theme =
                                if self.cfg.appearance.theme == automata_core::ConfigTheme::Dark {
                                    automata_core::ConfigTheme::Light
                                } else {
                                    automata_core::ConfigTheme::Dark
                                };
                            self.refresh_theme_and_locale();
                            self.persist_cfg();
                            for b in &self.bars {
                                mark_bar(&mut dirty_bars, &b.monitor.id);
                            }
                            dirty_popup = true;
                        }
                        "qs:calm_mode" => {
                            self.cfg.calm_mode = !self.cfg.calm_mode;
                            self.persist_cfg();
                            dirty_popup = true;
                        }
                        "qs:mute" => {
                            let next = !self.muted;
                            if set_master_mute(next).is_ok() {
                                self.muted = next;
                            }
                            dirty_popup = true;
                        }
                        "qs:volume" => {
                            let vol = ratio.clamp(0.0, 1.0);
                            if set_master_volume(vol).is_ok() {
                                self.volume_pct = (vol * 100.0).round() as u8;
                                self.muted = false;
                            }
                            dirty_popup = true;
                        }
                        "widget:todo-cycle" => {
                            if let Some(first_open) = self.todos.iter_mut().find(|t| !t.done) {
                                first_open.done = true;
                            } else {
                                for t in &mut self.todos {
                                    t.done = false;
                                }
                            }
                            save_todos(&self.paths.notes_file, &self.todos);
                            dirty_popup = true;
                        }
                        "cal:prev" => {
                            let prev = SimpleDate::new(self.cal_year, self.cal_month, 1)
                                .unwrap_or(self.clock.date())
                                .add_months(-1);
                            self.cal_year = prev.year;
                            self.cal_month = prev.month;
                            dirty_popup = true;
                        }
                        "cal:next" => {
                            let next = SimpleDate::new(self.cal_year, self.cal_month, 1)
                                .unwrap_or(self.clock.date())
                                .add_months(1);
                            self.cal_year = next.year;
                            self.cal_month = next.month;
                            dirty_popup = true;
                        }
                        "cal:clear-timer" => {
                            self.active_timer = None;
                            for b in &self.bars {
                                mark_bar(&mut dirty_bars, &b.monitor.id);
                            }
                            dirty_popup = true;
                        }
                        "clip:qr" => {
                            if self.clip_qr_text.is_some() {
                                self.clip_qr_text = None;
                            } else if let Some(first) = self.clip.entries.first()
                                && build_clipboard_qr(&first.text).is_some()
                            {
                                self.clip_qr_text = Some(first.text.clone());
                            }
                            dirty_popup = true;
                        }
                        "clip:clear" => {
                            self.clip.entries.clear();
                            self.clip_qr_text = None;
                            let _ = self.clip.save(&self.paths.clipboard_file);
                            dirty_popup = true;
                        }
                        s if s.starts_with("clip:copy:") => {
                            if let Ok(cid) = s[10..].parse::<u64>()
                                && let Some(entry) = self.clip.entries.iter().find(|e| e.id == cid)
                            {
                                let _ = write_clipboard_text(&entry.text);
                                self.status_note = "Copied!".into();
                                dirty_popup = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            MultiOverlayEvent::Wheel { delta, .. } | MultiOverlayEvent::PopupWheel { delta } => {
                if self.active_panel == Some(ActivePanel::Start) {
                    if delta < 0 {
                        self.start_scroll = self.start_scroll.saturating_add(3);
                    } else if delta > 0 {
                        self.start_scroll = self.start_scroll.saturating_sub(3);
                    }
                    dirty_popup = true;
                } else if self.active_panel == Some(ActivePanel::QuickSettings)
                    || self.cfg.taskbar.scroll_on_volume
                {
                    let step = if delta > 0 { 4i32 } else { -4i32 };
                    let next = (self.volume_pct as i32 + step).clamp(0, 100) as u8;
                    if set_master_volume(next as f32 / 100.0).is_ok() {
                        self.volume_pct = next;
                        dirty_popup = self.active_panel == Some(ActivePanel::QuickSettings);
                    }
                }
            }
            MultiOverlayEvent::KeyDown { vk } => match vk {
                0x1B => {
                    if self.preview_target.is_some() || self.pending_preview.is_some() {
                        self.hide_preview(&mut out);
                    } else if self.active_panel.is_some() {
                        self.active_panel = None;
                        self.context_target = None;
                        self.animator.set_panel_open(false);
                        dirty_popup = true;
                    } else {
                        out.quit = true;
                    }
                }
                0x5B | 0x5C => {
                    // Keyboard reveal when Win key is pressed while bar has focus.
                    let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
                    for id in ids {
                        if let Some(u) = self.evaluate_bar_autohide(&id, true) {
                            Self::merge_bar_update(&mut out.bars, u);
                        }
                    }
                }
                0x08 if self.active_panel == Some(ActivePanel::Start) => {
                    self.start_query.pop();
                    self.start_scroll = 0;
                    dirty_popup = true;
                }
                0x0D if self.active_panel == Some(ActivePanel::Start) => {
                    let eval = eval_start_search_all(
                        &self.start_query,
                        self.clock.date(),
                        &self.start_favorites,
                        &self.installed_apps,
                    );
                    if let Some((secs, label)) = eval.timer_secs {
                        self.active_timer = Some(ActiveTimer {
                            label,
                            end_unix_s: unix_now_s() + secs,
                        });
                        self.start_query.clear();
                        self.start_scroll = 0;
                        self.active_panel = Some(ActivePanel::Clock);
                        for b in &self.bars {
                            mark_bar(&mut dirty_bars, &b.monitor.id);
                        }
                        dirty_popup = true;
                    } else if let Some(txt) = eval.calc_text {
                        let clean = txt.trim_start_matches("= ").to_string();
                        let _ = write_clipboard_text(&clean);
                        self.status_note = "Copied!".into();
                        dirty_popup = true;
                    } else if let Some(first_app) = eval.matched_apps.first() {
                        let _ = launch_app(&first_app.target);
                        self.start_query.clear();
                        self.start_scroll = 0;
                        self.active_panel = None;
                        dirty_popup = true;
                    }
                }
                _ => {}
            },
            MultiOverlayEvent::CharInput { ch } => {
                if self.active_panel == Some(ActivePanel::Start)
                    && !ch.is_control()
                    && self.start_query.len() < 64
                {
                    self.start_query.push(ch);
                    self.start_scroll = 0;
                    dirty_popup = true;
                }
            }
            MultiOverlayEvent::ClockTick => {
                self.clock = LocalClockSnapshot::now();
                out.next_clock_tick_ms = Some(self.clock.ms_until_next_minute());
                for b in &self.bars {
                    mark_bar(&mut dirty_bars, &b.monitor.id);
                }
                if self.active_panel == Some(ActivePanel::Clock) {
                    dirty_popup = true;
                }
            }
            MultiOverlayEvent::AnimationTick => {
                let changed = self.animator.step(None);
                if changed.bar {
                    for b in &self.bars {
                        mark_bar(&mut dirty_bars, &b.monitor.id);
                    }
                }
                if changed.popup && self.active_panel.is_some() {
                    dirty_popup = true;
                }
                for b in &mut self.bars {
                    if b.auto_hide.step(None) {
                        mark_bar(&mut dirty_bars, &b.monitor.id);
                    }
                }
            }
            MultiOverlayEvent::WindowsChanged => {
                self.all_windows = enumerate_windows();
                self.window_order.sync(&self.all_windows);
                self.sync_entries_and_icons();
                if let Some(ref mut tgt) = self.preview_target {
                    let live_opt = self
                        .bars
                        .iter()
                        .find(|b| b.monitor.id == tgt.monitor_id)
                        .and_then(|b| b.merged_entries.iter().find(|e| e.id == tgt.entry_id))
                        .map(|e| e.windows.clone());
                    if let Some(live_wins) = live_opt
                        && !live_wins.is_empty()
                    {
                        tgt.windows = live_wins;
                        self.show_or_refresh_preview(&mut out);
                    } else {
                        self.hide_preview(&mut out);
                    }
                }
                let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
                for id in ids {
                    if let Some(u) = self.evaluate_bar_autohide(&id, false) {
                        Self::merge_bar_update(&mut out.bars, u);
                    }
                    mark_bar(&mut dirty_bars, &id);
                }
            }
            MultiOverlayEvent::MoveSizeStart => {
                self.window_dragging = true;
            }
            MultiOverlayEvent::MoveSizeEnd => {
                self.window_dragging = false;
                let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
                for id in ids {
                    if let Some(u) = self.evaluate_bar_autohide(&id, false) {
                        Self::merge_bar_update(&mut out.bars, u);
                    }
                }
            }
            MultiOverlayEvent::DisplayChanged => {
                let removed = self.sync_monitors();
                out.remove_bars.extend(removed);
                self.sync_entries_and_icons();
                if self.preview_target.is_some() {
                    self.thumbnails.recreate_all();
                    self.show_or_refresh_preview(&mut out);
                }
                include_appbar = self.replace_explorer;
                for b in &self.bars {
                    mark_bar(&mut dirty_bars, &b.monitor.id);
                }
                if self.active_panel.is_some() {
                    dirty_popup = true;
                }
            }
            MultiOverlayEvent::ExplorerRestarted => {
                if self.replace_explorer {
                    let _ = hide_native_taskbars();
                    include_appbar = true;
                    for b in &self.bars {
                        mark_bar(&mut dirty_bars, &b.monitor.id);
                    }
                }
            }
            MultiOverlayEvent::CloseRequested => {
                out.quit = true;
            }
            MultiOverlayEvent::PopupRightClick { .. } => {
                let _ = open_safe_uri("ms-settings:");
            }
        }

        // Sync auto-hide when popup opens or closes on any monitor.
        if dirty_popup {
            let ids: Vec<String> = self.bars.iter().map(|b| b.monitor.id.clone()).collect();
            for id in ids {
                if let Some(u) = self.evaluate_bar_autohide(&id, false) {
                    Self::merge_bar_update(&mut out.bars, u);
                }
            }
            out.popup = Some(self.render_popup());
        }

        for id in dirty_bars {
            if let Some(u) = self.render_bar_update(&id, include_appbar) {
                Self::merge_bar_update(&mut out.bars, u);
            }
        }

        out.want_animation_timer = self.animator.is_animating() || self.any_autohide_animating();
        out
    }
}

pub(crate) fn run_shell(safe_mode: bool) -> Result<(), String> {
    let paths = AppPaths::discover();
    let _ = paths.ensure_dirs();

    let cfg = std::fs::read_to_string(&paths.config_file)
        .map(|s| Config::from_toml_lenient(&s).config)
        .unwrap_or_default();
    let mut recovery = RecoveryState::load(&paths.recovery_file);
    let guard_triggered = recovery.record_startup(
        cfg.privacy.crash_guard_threshold,
        cfg.privacy.crash_guard_window_s,
    );
    let _ = recovery.save(&paths.recovery_file);

    let loc = load_localizer(&cfg.language);
    let light = match cfg.appearance.theme {
        automata_core::ConfigTheme::Light => true,
        automata_core::ConfigTheme::Dark => false,
        automata_core::ConfigTheme::System => system_uses_light_theme(),
    };
    let hc = active_high_contrast_palette();
    let palette = build_palette(&cfg, Some(light), hc);
    let motion = MotionPolicy::from_flags(
        cfg.accessibility.animations_enabled,
        cfg.accessibility.reduced_motion || prefers_reduced_motion(),
    );
    let _active_jobs = crate::jobs::active_jobs(
        &cfg,
        crate::jobs::VisibilityFlags {
            bar_visible: true,
            ..Default::default()
        },
    );
    let _posture = query_tablet_posture();

    let mut clip = ClipboardStore::new(
        cfg.clipboard.encrypt_at_rest,
        cfg.clipboard.skip_secrets,
        cfg.clipboard.max_items as usize,
    );
    let _ = clip.load(&paths.clipboard_file);

    let replace_explorer = !safe_mode && !guard_triggered;
    if safe_mode {
        println!("{}", loc.t("mode.safe_banner"));
    } else if guard_triggered {
        println!(
            "Crash guard active: VOLATILE will not hide Explorer's taskbar automatically. Run --restore to reset."
        );
        let _ = restore_native_taskbars();
    } else {
        // Persist recovery flags BEFORE hiding the native taskbar so forced termination
        // can always be recovered independently of shutdown handlers.
        recovery.native_taskbar_hidden = true;
        recovery.appbar_registered = true;
        let _ = recovery.save(&paths.recovery_file);
        let _ = hide_native_taskbars();
    }

    let clock = LocalClockSnapshot::now();
    let initial_clock_delay = clock.ms_until_next_minute();
    let all_windows = enumerate_windows();
    let creation_times: Vec<(u64, u64)> = all_windows
        .iter()
        .map(|w| (w.hwnd, query_process_creation_time(w.hwnd)))
        .collect();
    let mut window_order = StableWindowOrder::new();
    window_order.sync_with_creation_times(&all_windows, &creation_times);
    let (vol, muted) = get_master_volume().unwrap_or((0.5, false));
    let net = query_network_status();
    let todos = load_todos(&paths.notes_file);

    let mut shell = LiveShell {
        paths: paths.clone(),
        cfg,
        loc,
        palette,
        motion,
        animator: ShellAnimator::new(motion),
        clock,
        all_windows,
        window_order,
        icon_cache: HashMap::new(),
        start_icon_cache: HashMap::new(),
        start_favorites: Vec::new(),
        installed_apps: Vec::new(),
        start_scroll: 0,
        monitors: Vec::new(),
        bars: Vec::new(),
        replace_explorer,
        window_dragging: false,
        drag_state: None,
        active_panel: None,
        popup_monitor_id: String::new(),
        popup_scene: None,
        context_target: None,
        thumbnails: ThumbnailManager::new(),
        pending_preview: None,
        preview_target: None,
        preview_scene: None,
        preview_slots: Vec::new(),
        preview_hover_id: None,
        pointer_on_preview: false,
        preview_styled_dark: None,
        start_query: String::new(),
        todos,
        clip,
        clip_qr_text: None,
        active_timer: None,
        cal_year: clock.year,
        cal_month: clock.month,
        status_note: String::new(),
        volume_pct: (vol * 100.0).round() as u8,
        muted,
        net_connected: net.connected,
        net_label: if net.internet_access {
            "Internet".into()
        } else if net.connected {
            "Connected".into()
        } else {
            "Offline".into()
        },
    };
    let _ = shell.sync_monitors();
    shell.refresh_installed_apps();
    shell.sync_entries_and_icons();
    let initial_bars = shell.render_all_bars(replace_explorer);

    let res = run_multi_layered_overlay(initial_bars, initial_clock_delay, move |ev| {
        shell.handle_event(ev)
    });

    if replace_explorer {
        let _ = restore_native_taskbars();
    }
    recovery.record_clean_shutdown();
    let _ = recovery.save(&paths.recovery_file);
    res
}

fn sample_render_windows() -> Vec<WindowInfo> {
    vec![
        WindowInfo {
            hwnd: 1,
            app_id: "explorer.exe".into(),
            title: "Project Files".into(),
            exe_name: "explorer.exe".into(),
            monitor_id: "primary".into(),
            desktop_index: 0,
            minimized: false,
            maximized: false,
            fullscreen: false,
            active: false,
            flashing: false,
        },
        WindowInfo {
            hwnd: 2,
            app_id: "wt.exe".into(),
            title: "Windows Terminal".into(),
            exe_name: "wt.exe".into(),
            monitor_id: "primary".into(),
            desktop_index: 0,
            minimized: false,
            maximized: false,
            fullscreen: false,
            active: true,
            flashing: false,
        },
    ]
}
