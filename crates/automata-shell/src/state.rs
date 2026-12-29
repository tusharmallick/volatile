//! Application state, catalog loading, config loading/saving, and offline
//! render entry point for VOLATILE.

use std::path::PathBuf;

use automata_core::{Catalog, Config, Localizer, ProfileManager, WindowInfo, catalog_filename};
use automata_motion::MotionPolicy;
use automata_platform::{
    AppPaths, ClipboardStore, OverlayCommand, OverlayEvent, OverlayFrame, RecoveryState,
    active_high_contrast_palette, enumerate_monitors, enumerate_windows, is_left_mouse_down,
    open_safe_uri, prefers_reduced_motion, query_tablet_posture, restore_native_taskbars,
    run_layered_overlay, system_uses_light_theme, windows_accent_color,
};
use automata_shapes::{Color, Palette, ThemeMode, generate_palette};

use crate::canvas::render_scene;
use crate::cli::RenderArgs;
use crate::layout::{ViewScene, compute_bar_scene, compute_panel_scene};
use crate::png::write_rgba_png;

/// Loads a translation catalog from `src/lang/<code>.txt`, with English fallback.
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

/// Runs deterministic offline rendering (`--render <view> <out.png> [light] [rtl] [lang]`)
/// without requiring an active Explorer taskbar or interactive shell.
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
            0,
            is_rtl,
            "20:40",
            "29 Dec",
        );
        (1280, 88, sc)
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

/// Restores native Windows taskbars and clears persisted recovery state.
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

/// Runs the live interactive shell overlay.
///
/// In `--try` safe mode: never hides Explorer's taskbar, never registers a
/// conflicting AppBar, and never captures global hotkeys.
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
    let is_rtl = match cfg.accessibility.rtl_override {
        automata_core::RtlOverride::Auto => loc.is_rtl(),
        automata_core::RtlOverride::Ltr => false,
        automata_core::RtlOverride::Rtl => true,
    };
    let light = match cfg.appearance.theme {
        automata_core::ConfigTheme::Light => true,
        automata_core::ConfigTheme::Dark => false,
        automata_core::ConfigTheme::System => system_uses_light_theme(),
    };
    let hc = active_high_contrast_palette();
    let palette = build_palette(&cfg, Some(light), hc);
    let _motion = MotionPolicy::from_flags(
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
    let _profile_mgr = ProfileManager::new();
    let _clip = ClipboardStore::new(
        cfg.clipboard.encrypt_at_rest,
        cfg.clipboard.skip_secrets,
        cfg.clipboard.max_items as usize,
    );

    if safe_mode {
        println!("{}", loc.t("mode.safe_banner"));
    } else if guard_triggered {
        println!(
            "Crash guard active: VOLATILE will not hide Explorer's taskbar automatically. Run --restore to reset."
        );
        let _ = restore_native_taskbars();
    }

    let monitors = enumerate_monitors();
    let primary = monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first());
    let screen_w = primary
        .map(|m| m.bounds.width.max(640.0) as u32)
        .unwrap_or(1280);
    let screen_h = primary
        .map(|m| m.bounds.height.max(480.0) as u32)
        .unwrap_or(720);
    let overlay_h = 84u32;
    let overlay_y = (screen_h as i32) - (overlay_h as i32) - 4;

    let windows = enumerate_windows();
    let scene = compute_bar_scene(
        "bar", screen_w, overlay_h, &cfg, &loc, &windows, 0, is_rtl, "20:40", "29 Dec",
    );
    let canvas = render_scene(&scene, &cfg, &palette, false);
    let initial = OverlayFrame {
        x: 0,
        y: overlay_y,
        width: screen_w,
        height: overlay_h,
        rgba: canvas.rgba,
    };

    let mut cur_scene: ViewScene = scene;
    let res = run_layered_overlay(initial, move |ev, frame| match ev {
        OverlayEvent::KeyDown { vk: 0x1B } | OverlayEvent::CloseRequested => OverlayCommand::Quit,
        OverlayEvent::LeftClick { x, y } => {
            if let Some(hit) = cur_scene.hit_test(x as f32, y as f32) {
                match hit.id.as_str() {
                    "settings" => {
                        let _ = open_safe_uri("ms-settings:");
                    }
                    "quick-settings" => {
                        let _ = open_safe_uri("ms-settings:network");
                    }
                    _ => {}
                }
            }
            let _ = is_left_mouse_down();
            OverlayCommand::Continue
        }
        OverlayEvent::ExplorerRestarted => {
            let _ = restore_native_taskbars();
            OverlayCommand::Continue
        }
        OverlayEvent::DisplayChanged => {
            let mons = enumerate_monitors();
            if let Some(m) = mons.iter().find(|m| m.is_primary).or_else(|| mons.first()) {
                let nw = m.bounds.width.max(640.0) as u32;
                let wins = enumerate_windows();
                cur_scene = compute_bar_scene(
                    "bar", nw, overlay_h, &cfg, &loc, &wins, 0, is_rtl, "20:40", "29 Dec",
                );
                let c = render_scene(&cur_scene, &cfg, &palette, false);
                frame.width = nw;
                frame.height = overlay_h;
                frame.y = (m.bounds.height as i32) - (overlay_h as i32) - 4;
                frame.rgba = c.rgba;
                return OverlayCommand::Redraw;
            }
            OverlayCommand::Continue
        }
        _ => OverlayCommand::Continue,
    });

    // Clean shutdown always restores recovery flags & native taskbars.
    if !safe_mode {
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
