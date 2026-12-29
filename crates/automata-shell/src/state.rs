//! Application state, catalog loading, config persistence, live dual-window
//! interactive shell loop (minute clock, WinEvent tracking, spring animations,
//! Start/Widgets/Quick Settings/Clock/Clipboard/editable Settings), and offline
//! renderer for VOLATILE.

use std::collections::HashMap;
use std::path::PathBuf;

use automata_core::{
    Catalog, Config, Localizer, SettingsPage, SimpleDate, StableWindowOrder, TaskbarEntry,
    WindowInfo, catalog_filename, merged_taskbar_entries_ordered, pin_or_unpin_app_with_path,
};
use automata_motion::MotionPolicy;
use automata_platform::{
    AppBarSpec, AppPaths, ClipboardStore, LocalClockSnapshot, MonitorDescriptor, OverlayEvent,
    OverlayFrame, OverlayOutput, PopupUpdate, RecoveryState, activate_window,
    active_high_contrast_palette, clamp_rect_to_monitors, detect_default_browser,
    enumerate_installed_apps, enumerate_monitors, enumerate_windows, extract_window_icon_rgba,
    get_master_volume, hide_native_taskbars, launch_app, minimize_window, open_network_settings,
    open_safe_uri, open_sound_settings, prefers_reduced_motion, query_network_status,
    query_process_creation_time, query_process_exe_path_for_hwnd, query_tablet_posture,
    read_clipboard_text, restore_native_taskbars, run_layered_overlay_with_appbar, set_master_mute,
    set_master_volume, system_uses_light_theme, windows_accent_color, write_clipboard_text,
};
use automata_shapes::{Color, Edge, Palette, Rect, ThemeMode, generate_palette};

use crate::animator::ShellAnimator;
use crate::canvas::{render_scene, render_scene_ex};
use crate::cli::RenderArgs;
use crate::layout::{
    BarDynamic, PanelContext, ViewScene, compute_bar_scene, compute_panel_scene,
    compute_panel_scene_with_ctx,
};
use crate::panels::{
    ActivePanel, ActiveTimer, StartAppItem, TodoItem, apply_setting_interaction,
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

struct LiveShell {
    paths: AppPaths,
    cfg: Config,
    loc: Localizer,
    palette: Palette,
    animator: ShellAnimator,
    clock: LocalClockSnapshot,
    windows: Vec<WindowInfo>,
    window_order: StableWindowOrder,
    merged_entries: Vec<TaskbarEntry>,
    icon_cache: HashMap<String, (u32, u32, Vec<u8>)>,
    start_icon_cache: HashMap<String, (u32, u32, Vec<u8>)>,
    start_favorites: Vec<StartAppItem>,
    installed_apps: Vec<StartAppItem>,
    start_scroll: usize,
    monitors: Vec<MonitorDescriptor>,
    monitor_bounds: Rect,
    dpi_scale: f32,
    replace_explorer: bool,
    screen_w: u32,
    screen_h: u32,
    bar_h: u32,
    active_panel: Option<ActivePanel>,
    bar_scene: ViewScene,
    popup_scene: Option<ViewScene>,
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
        self.animator.set_policy(policy);
    }

    /// Recomputes merged taskbar entries in stable non-Z-order order and extracts
    /// native HICONs strictly on demand (startup + WinEvent notifications, zero polling).
    fn sync_entries_and_icons(&mut self) {
        self.merged_entries = merged_taskbar_entries_ordered(
            &self.cfg.pinned_apps,
            &self.windows,
            self.cfg.taskbar.combine_mode,
            false,
            Some(&self.window_order),
        );
        for entry in &self.merged_entries {
            if let Some(first_win) = entry.windows.first()
                && !self.icon_cache.contains_key(&entry.app_id)
            {
                if self.icon_cache.len() >= 128 {
                    continue;
                }
                let exe_path = query_process_exe_path_for_hwnd(first_win.hwnd);
                if let Some(icon) =
                    extract_window_icon_rgba(first_win.hwnd, exe_path.as_deref(), 48)
                {
                    self.icon_cache.insert(entry.app_id.clone(), icon);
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

    fn current_appbar_spec(&self) -> Option<AppBarSpec> {
        if !self.replace_explorer {
            return None;
        }
        let edge: Edge = self.cfg.layout.edge.into();
        let dpi = self.dpi_scale.clamp(0.75, 3.0);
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
            monitor_bounds: self.monitor_bounds,
            thickness_px: reserved,
        })
    }

    /// Computes the exact Win32 overlay `(x, y, width, height)` for the active
    /// screen edge so Top goes flush to `y = 0`, Left/Right get full height,
    /// DPI scaling fits without clipping, and disconnects clamp onto valid displays.
    fn bar_window_rect(&self) -> (i32, i32, u32, u32) {
        let edge = self.cfg.layout.edge;
        let dpi = self.dpi_scale.clamp(0.75, 3.0);
        let ui = self.cfg.layout.ui_scale.clamp(70, 150) as f32 / 100.0;
        let (base_h, _, _) = self.cfg.layout.size_preset.metrics();
        let float_pad = if self.cfg.layout.floating_dock {
            (self.cfg.layout.dock_distance.min(24) as f32 * ui * dpi).round()
        } else {
            0.0
        };
        let needed_h = ((base_h * ui * dpi).round() + float_pad + 32.0).clamp(72.0, 168.0);
        let needed_w =
            ((base_h * ui * dpi).round() + 24.0 * dpi + float_pad + 20.0).clamp(92.0, 168.0);
        let thick_h = (self.bar_h as f32).max(needed_h);
        let bx = self.monitor_bounds.left();
        let by = self.monitor_bounds.top();
        let raw = match edge {
            automata_core::DockEdge::Bottom => Rect::new(
                bx,
                by + self.screen_h as f32 - thick_h,
                self.screen_w as f32,
                thick_h,
            ),
            automata_core::DockEdge::Top => Rect::new(bx, by, self.screen_w as f32, thick_h),
            automata_core::DockEdge::Left => Rect::new(bx, by, needed_w, self.screen_h as f32),
            automata_core::DockEdge::Right => Rect::new(
                bx + self.screen_w as f32 - needed_w,
                by,
                needed_w,
                self.screen_h as f32,
            ),
        };
        let safe = clamp_rect_to_monitors(raw, &self.monitors);
        (
            safe.x.round() as i32,
            safe.y.round() as i32,
            safe.width.round().max(32.0) as u32,
            safe.height.round().max(32.0) as u32,
        )
    }

    fn render_bar(&mut self) -> OverlayFrame {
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
        let (wx, wy, ww, wh) = self.bar_window_rect();
        let scene = compute_bar_scene(
            "bar",
            ww,
            wh,
            &self.cfg,
            &self.loc,
            &self.windows,
            BarDynamic {
                active_desktop: 0,
                is_rtl: self.is_rtl(),
                dpi_scale: self.dpi_scale,
                window_order: Some(&self.window_order),
                time_text: &time_txt,
                date_text: &date_txt,
                pill_override: timer_str.as_deref(),
                greeting_key: self.clock.greeting_key(),
                has_active_timer: has_timer,
            },
        );
        let fx = self.animator.snapshot();
        let canvas = render_scene_ex(
            &scene,
            &self.cfg,
            &self.palette,
            false,
            Some(&fx),
            1.0,
            Some(&self.icon_cache),
        );
        self.bar_scene = scene;
        OverlayFrame {
            x: wx,
            y: wy,
            width: ww,
            height: wh,
            rgba: canvas.rgba,
        }
    }

    fn popup_dimensions(panel: ActivePanel) -> (u32, u32) {
        match panel {
            ActivePanel::Settings(_) => (880, 540),
            ActivePanel::Start => (720, 490),
            ActivePanel::Widgets => (720, 460),
            ActivePanel::QuickSettings => (560, 420),
            ActivePanel::Clock => (620, 440),
            ActivePanel::Clipboard => (620, 460),
        }
    }

    fn render_popup(&mut self) -> PopupUpdate {
        let Some(panel) = self.active_panel else {
            self.popup_scene = None;
            return PopupUpdate::Hide;
        };
        let fx = self.animator.snapshot();
        // Keep popup readable from the very first frame (no near-invisible ghost flash).
        let alpha = fx.panel_progress.clamp(0.45, 1.0);
        let slide_px = ((1.0 - fx.panel_progress) * 14.0).round() as i32;

        let (bx, by, bw, bh) = self.bar_window_rect();
        let (raw_pw, raw_ph) = Self::popup_dimensions(panel);
        let edge = self.cfg.layout.edge;
        let (pw, ph, px, py) = match edge {
            automata_core::DockEdge::Bottom => {
                let pw = raw_pw.min(self.screen_w.saturating_sub(24)).max(320);
                let ph = raw_ph.min(self.screen_h.saturating_sub(bh + 20)).max(240);
                let px = ((self.screen_w as i32 - pw as i32) / 2).max(8);
                let py = (by - ph as i32 + 4 + slide_px).max(8);
                (pw, ph, px, py)
            }
            automata_core::DockEdge::Top => {
                let pw = raw_pw.min(self.screen_w.saturating_sub(24)).max(320);
                let ph = raw_ph.min(self.screen_h.saturating_sub(bh + 20)).max(240);
                let px = ((self.screen_w as i32 - pw as i32) / 2).max(8);
                let py = (by + bh as i32 - 4 - slide_px).max(8);
                (pw, ph, px, py)
            }
            automata_core::DockEdge::Left => {
                let pw = raw_pw.min(self.screen_w.saturating_sub(bw + 24)).max(320);
                let ph = raw_ph.min(self.screen_h.saturating_sub(24)).max(240);
                let px = (bx + bw as i32 - 4 - slide_px).max(8);
                let py = ((self.screen_h as i32 - ph as i32) / 2).max(8);
                (pw, ph, px, py)
            }
            automata_core::DockEdge::Right => {
                let pw = raw_pw.min(self.screen_w.saturating_sub(bw + 24)).max(320);
                let ph = raw_ph.min(self.screen_h.saturating_sub(24)).max(240);
                let px = (bx - pw as i32 + 4 + slide_px).max(8);
                let py = ((self.screen_h as i32 - ph as i32) / 2).max(8);
                (pw, ph, px, py)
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

    fn toggle_panel(&mut self, panel: ActivePanel) {
        if self.active_panel == Some(panel) {
            self.active_panel = None;
            self.animator.set_panel_open(false);
            self.status_note.clear();
            return;
        }
        self.status_note.clear();
        self.clip_qr_text = None;
        // On-demand platform reads strictly when opening the relevant popup (zero idle polling).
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

    fn handle_event(&mut self, ev: OverlayEvent) -> OverlayOutput {
        let mut out = OverlayOutput::default();
        let mut dirty_bar = false;
        let mut dirty_popup = false;

        match ev {
            OverlayEvent::MouseMove { x, y } => {
                let next = self
                    .bar_scene
                    .hit_test(x as f32, y as f32)
                    .map(|n| n.id.clone());
                if self.animator.set_hover(next, false) {
                    dirty_bar = true;
                }
            }
            OverlayEvent::PopupMouseMove { x, y } => {
                if let Some(ref sc) = self.popup_scene {
                    let next = sc.hit_test(x as f32, y as f32).map(|n| n.id.clone());
                    if self.animator.set_hover(next, true) {
                        dirty_popup = true;
                    }
                }
            }
            OverlayEvent::LeftClick { x, y } => {
                let hit_id = self
                    .bar_scene
                    .hit_test(x as f32, y as f32)
                    .map(|n| n.id.clone());
                if let Some(id) = hit_id {
                    self.animator.trigger_press(id.clone(), false);
                    dirty_bar = true;
                    match id.as_str() {
                        "start" | "search" => {
                            self.toggle_panel(ActivePanel::Start);
                            dirty_popup = true;
                        }
                        "widgets" => {
                            self.toggle_panel(ActivePanel::Widgets);
                            dirty_popup = true;
                        }
                        "quick-settings" => {
                            self.toggle_panel(ActivePanel::QuickSettings);
                            dirty_popup = true;
                        }
                        "clipboard" => {
                            self.toggle_panel(ActivePanel::Clipboard);
                            dirty_popup = true;
                        }
                        "clock" | "pill" => {
                            self.toggle_panel(ActivePanel::Clock);
                            dirty_popup = true;
                        }
                        "show-desktop" => {
                            let _ = restore_native_taskbars();
                        }
                        other if other.starts_with("app:") => {
                            let entry_id = &other[4..];
                            if let Some(entry) = self
                                .merged_entries
                                .iter()
                                .find(|e| e.id == entry_id)
                                .cloned()
                            {
                                if let Some(active_win) = entry.windows.iter().find(|w| w.active) {
                                    minimize_window(active_win.hwnd);
                                } else if let Some(first_win) = entry.windows.first() {
                                    activate_window(first_win.hwnd);
                                } else if !entry.executable.is_empty() {
                                    let _ = launch_app(&entry.executable);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            OverlayEvent::RightClick { x, y } => {
                let hit_id = self
                    .bar_scene
                    .hit_test(x as f32, y as f32)
                    .map(|n| n.id.clone());
                if let Some(id) = hit_id
                    && let Some(entry_id) = id.strip_prefix("app:")
                    && let Some(entry) = self
                        .merged_entries
                        .iter()
                        .find(|e| e.id == entry_id)
                        .cloned()
                {
                    let full_exe_path = entry
                        .windows
                        .first()
                        .and_then(|w| query_process_exe_path_for_hwnd(w.hwnd));
                    let now_pinned = pin_or_unpin_app_with_path(
                        &mut self.cfg.pinned_apps,
                        &entry,
                        full_exe_path.as_deref(),
                    );
                    self.sync_entries_and_icons();
                    self.persist_cfg();
                    self.status_note = if now_pinned {
                        format!("Pinned {}", entry.display_name)
                    } else {
                        format!("Unpinned {}", entry.display_name)
                    };
                    dirty_bar = true;
                } else {
                    self.toggle_panel(ActivePanel::Settings(SettingsPage::Appearance));
                    dirty_popup = true;
                }
            }
            OverlayEvent::PopupLeftClick { x, y } => {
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
                            self.animator.set_panel_open(false);
                            dirty_popup = true;
                        }
                        "settings:reset" => {
                            if let Some(ActivePanel::Settings(p)) = self.active_panel {
                                reset_page(&mut self.cfg, p);
                                self.refresh_theme_and_locale();
                                self.sync_entries_and_icons();
                                self.persist_cfg();
                                if self.replace_explorer {
                                    out.appbar = Some(self.current_appbar_spec());
                                }
                                dirty_bar = true;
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
                                self.sync_entries_and_icons();
                                self.persist_cfg();
                                if self.replace_explorer
                                    && (key.starts_with("layout.") || key.starts_with("taskbar."))
                                {
                                    out.appbar = Some(self.current_appbar_spec());
                                }
                                dirty_bar = true;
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
                                dirty_bar = true;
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
                            dirty_bar = true;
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
                            dirty_bar = true;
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
            OverlayEvent::Wheel { delta } | OverlayEvent::PopupWheel { delta } => {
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
            OverlayEvent::KeyDown { vk } => match vk {
                0x1B => {
                    if self.active_panel.is_some() {
                        self.active_panel = None;
                        self.animator.set_panel_open(false);
                        dirty_popup = true;
                    } else {
                        out.quit = true;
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
                        dirty_bar = true;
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
            OverlayEvent::CharInput { ch } => {
                if self.active_panel == Some(ActivePanel::Start)
                    && !ch.is_control()
                    && self.start_query.len() < 64
                {
                    self.start_query.push(ch);
                    self.start_scroll = 0;
                    dirty_popup = true;
                }
            }
            OverlayEvent::ClockTick => {
                self.clock = LocalClockSnapshot::now();
                out.next_clock_tick_ms = Some(self.clock.ms_until_next_minute());
                dirty_bar = true;
                if self.active_panel == Some(ActivePanel::Clock) {
                    dirty_popup = true;
                }
            }
            OverlayEvent::AnimationTick => {
                let changed = self.animator.step(None);
                if changed.bar {
                    dirty_bar = true;
                }
                if changed.popup && self.active_panel.is_some() {
                    dirty_popup = true;
                }
            }
            OverlayEvent::WindowsChanged => {
                self.windows = enumerate_windows();
                self.window_order.sync(&self.windows);
                self.sync_entries_and_icons();
                dirty_bar = true;
            }
            OverlayEvent::DisplayChanged => {
                let mons = enumerate_monitors();
                if let Some(m) = mons.iter().find(|m| m.is_primary).or_else(|| mons.first()) {
                    self.monitor_bounds = m.bounds;
                    self.dpi_scale = m.dpi_scale;
                    self.screen_w = m.bounds.width.max(640.0) as u32;
                    self.screen_h = m.bounds.height.max(480.0) as u32;
                    self.monitors = mons;
                    if self.replace_explorer {
                        out.appbar = Some(self.current_appbar_spec());
                    }
                    dirty_bar = true;
                    if self.active_panel.is_some() {
                        dirty_popup = true;
                    }
                }
            }
            OverlayEvent::ExplorerRestarted => {
                if self.replace_explorer {
                    let _ = hide_native_taskbars();
                    out.appbar = Some(self.current_appbar_spec());
                }
            }
            OverlayEvent::CloseRequested => {
                out.quit = true;
            }
            OverlayEvent::PopupRightClick { .. } => {
                let _ = open_safe_uri("ms-settings:");
            }
        }

        if dirty_bar {
            out.bar = Some(self.render_bar());
        }
        if dirty_popup {
            out.popup = Some(self.render_popup());
        }
        out.want_animation_timer = self.animator.is_animating();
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

    let monitors = enumerate_monitors();
    let primary = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first());
    let monitor_bounds = primary
        .map(|m| m.bounds)
        .unwrap_or_else(|| Rect::new(0.0, 0.0, 1280.0, 720.0));
    let dpi_scale = primary.map(|m| m.dpi_scale).unwrap_or(1.0);
    let screen_w = monitor_bounds.width.max(640.0) as u32;
    let screen_h = monitor_bounds.height.max(480.0) as u32;
    let bar_h = 84u32;

    let clock = LocalClockSnapshot::now();
    let initial_clock_delay = clock.ms_until_next_minute();
    let windows = enumerate_windows();
    let creation_times: Vec<(u64, u64)> = windows
        .iter()
        .map(|w| (w.hwnd, query_process_creation_time(w.hwnd)))
        .collect();
    let mut window_order = StableWindowOrder::new();
    window_order.sync_with_creation_times(&windows, &creation_times);
    let (vol, muted) = get_master_volume().unwrap_or((0.5, false));
    let net = query_network_status();
    let todos = load_todos(&paths.notes_file);

    let mut shell = LiveShell {
        paths: paths.clone(),
        cfg: cfg.clone(),
        loc,
        palette,
        animator: ShellAnimator::new(motion),
        clock,
        windows,
        window_order,
        merged_entries: Vec::new(),
        icon_cache: HashMap::new(),
        start_icon_cache: HashMap::new(),
        start_favorites: Vec::new(),
        installed_apps: Vec::new(),
        start_scroll: 0,
        monitors,
        monitor_bounds,
        dpi_scale,
        replace_explorer,
        screen_w,
        screen_h,
        bar_h,
        active_panel: None,
        bar_scene: ViewScene {
            view_name: "bar".into(),
            width: screen_w,
            height: bar_h,
            edge: cfg.layout.edge,
            is_rtl: false,
            bar_rect: automata_shapes::Rect::ZERO,
            nodes: Vec::new(),
            truncations: Vec::new(),
        },
        popup_scene: None,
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
    shell.refresh_installed_apps();
    shell.sync_entries_and_icons();
    let initial_appbar = shell.current_appbar_spec();
    let initial_bar = shell.render_bar();

    let res = run_layered_overlay_with_appbar(
        initial_bar,
        initial_clock_delay,
        initial_appbar,
        move |ev| shell.handle_event(ev),
    );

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
