//! VOLATILE native Windows 11 taskbar and shell customization executable.

#![forbid(unsafe_code)]

mod animator;
mod autohide;
mod canvas;
mod cli;
mod font;
mod jobs;
mod layout;
mod panels;
mod png;
mod state;

use cli::{CliMode, HELP_TEXT, parse_args};

fn main() {
    let mode = match parse_args(std::env::args().skip(1)) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    };

    let result = match mode {
        CliMode::Help => {
            println!("{HELP_TEXT}");
            Ok(())
        }
        CliMode::Version => {
            println!("VOLATILE {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        CliMode::Restore => state::run_restore(),
        CliMode::Render(args) => state::run_offline_render(&args),
        CliMode::SafeTry => state::run_shell(true),
        CliMode::Normal => state::run_shell(false),
    };

    if let Err(err) = result {
        eprintln!("VOLATILE error: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use automata_core::{Config, DockEdge};
    use automata_shapes::Rect;

    #[test]
    fn cli_parses_all_modes() {
        assert_eq!(parse_args::<_, &str>([]).unwrap(), CliMode::Normal);
        assert_eq!(parse_args(["--try"]).unwrap(), CliMode::SafeTry);
        assert_eq!(parse_args(["--restore"]).unwrap(), CliMode::Restore);
        let r = parse_args(["--render", "bar", "out-ar.png", "light", "rtl", "ar"]).unwrap();
        assert_eq!(
            r,
            CliMode::Render(cli::RenderArgs {
                view: "bar".into(),
                output_path: "out-ar.png".into(),
                light_theme: true,
                rtl: true,
                lang: Some("ar".into()),
            })
        );
    }

    #[test]
    fn layout_never_overflows_on_all_four_edges_and_resolutions() {
        let edges = [
            DockEdge::Bottom,
            DockEdge::Top,
            DockEdge::Left,
            DockEdge::Right,
        ];
        let resolutions = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];
        let loc = state::load_localizer("en");

        for &edge in &edges {
            for &(w, h) in &resolutions {
                let mut cfg = Config::default();
                cfg.layout.edge = edge;
                let (sw, sh) = if matches!(edge, DockEdge::Bottom | DockEdge::Top) {
                    (w, 96)
                } else {
                    (96, h)
                };
                let scene = layout::compute_bar_scene(
                    "bar",
                    sw,
                    sh,
                    &cfg,
                    &loc,
                    &[],
                    layout::BarDynamic {
                        active_desktop: 0,
                        is_rtl: false,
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
                let screen = Rect::new(0.0, 0.0, sw as f32, sh as f32);
                assert!(scene.bar_rect.left() >= screen.left() - 0.5);
                assert!(scene.bar_rect.top() >= screen.top() - 0.5);
                assert!(scene.bar_rect.right() <= screen.right() + 0.5);
                assert!(scene.bar_rect.bottom() <= screen.bottom() + 0.5);
                for n in &scene.nodes {
                    assert!(
                        n.rect.left() >= scene.bar_rect.left() - 0.5,
                        "{edge:?} {w}x{h} node {}",
                        n.id
                    );
                    assert!(
                        n.rect.right() <= scene.bar_rect.right() + 0.5,
                        "{edge:?} {w}x{h} node {}",
                        n.id
                    );
                    assert!(
                        n.rect.top() >= scene.bar_rect.top() - 0.5,
                        "{edge:?} {w}x{h} node {}",
                        n.id
                    );
                    assert!(
                        n.rect.bottom() <= scene.bar_rect.bottom() + 0.5,
                        "{edge:?} {w}x{h} node {}",
                        n.id
                    );
                }
            }
        }
    }

    #[test]
    fn rtl_mirrors_layout_cleanly_without_overflow() {
        let cfg = Config::default();
        let loc = state::load_localizer("ar");
        assert!(loc.is_rtl());
        let ltr = layout::compute_bar_scene(
            "bar",
            1280,
            88,
            &cfg,
            &loc,
            &[],
            layout::BarDynamic {
                active_desktop: 0,
                is_rtl: false,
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
        let rtl = layout::compute_bar_scene(
            "bar",
            1280,
            88,
            &cfg,
            &loc,
            &[],
            layout::BarDynamic {
                active_desktop: 0,
                is_rtl: true,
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
        let s_ltr = ltr.nodes.iter().find(|n| n.id == "start").unwrap();
        let s_rtl = rtl.nodes.iter().find(|n| n.id == "start").unwrap();
        assert!(s_ltr.rect.left() < ltr.bar_rect.center().x);
        assert!(s_rtl.rect.right() > rtl.bar_rect.center().x);
    }

    #[test]
    fn jobs_strictly_gated_by_visibility_and_calm_mode() {
        let mut cfg = Config::default();
        assert!(jobs::active_jobs(&cfg, jobs::VisibilityFlags::default()).is_empty());

        cfg.system.cpu_monitor = true;
        cfg.widgets
            .rss_feeds
            .push("https://example.com/feed.xml".into());
        let open = jobs::active_jobs(
            &cfg,
            jobs::VisibilityFlags {
                bar_visible: true,
                widgets_open: true,
                quick_settings_open: false,
                preview_open: false,
                clipboard_open: false,
            },
        );
        assert!(open.contains(&jobs::JobKind::CpuMonitor));
        assert!(open.contains(&jobs::JobKind::RssFeeds));
        assert!(!open.contains(&jobs::JobKind::AudioSessions));

        cfg.calm_mode = true;
        assert!(
            jobs::active_jobs(
                &cfg,
                jobs::VisibilityFlags {
                    bar_visible: true,
                    widgets_open: true,
                    quick_settings_open: true,
                    preview_open: true,
                    clipboard_open: true,
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn png_encoder_emits_valid_signature_and_chunks() {
        let rgba = vec![255u8; 4 * 4 * 4];
        let bytes = png::encode_rgba_png(4, 4, &rgba).unwrap();
        assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&bytes[12..16], b"IHDR");
        assert!(bytes.windows(4).any(|w| w == b"IDAT"));
        assert!(bytes.windows(4).any(|w| w == b"IEND"));
    }

    #[test]
    fn animator_settles_and_respects_instant_mode() {
        let mut anim = animator::ShellAnimator::new(automata_motion::MotionPolicy::full());
        assert!(anim.set_hover(Some("start".into()), false));
        assert!(!anim.set_hover(Some("start".into()), false));
        assert!(anim.is_animating());
        for _ in 0..180 {
            anim.step(Some(1.0 / 60.0));
        }
        assert!(!anim.is_animating());

        let mut instant = animator::ShellAnimator::new(automata_motion::MotionPolicy::instant());
        instant.set_panel_open(true);
        instant.step(Some(0.016));
        assert!(!instant.is_animating());
        assert!((instant.snapshot().panel_progress - 1.0).abs() < 1e-4);
    }

    #[test]
    fn vertical_and_top_edges_fit_full_edge_windows() {
        let loc = state::load_localizer("en");
        let mut cfg = Config::default();

        cfg.layout.edge = DockEdge::Top;
        let top = layout::compute_bar_scene(
            "bar",
            1280,
            84,
            &cfg,
            &loc,
            &[],
            layout::BarDynamic {
                active_desktop: 0,
                is_rtl: false,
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
        assert!(top.bar_rect.top() <= 24.0);

        for edge in [DockEdge::Left, DockEdge::Right] {
            cfg.layout.edge = edge;
            let sc = layout::compute_bar_scene(
                "bar",
                104,
                720,
                &cfg,
                &loc,
                &[],
                layout::BarDynamic {
                    active_desktop: 0,
                    is_rtl: false,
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
            assert!(sc.bar_rect.height > 200.0);
            assert!(sc.bar_rect.width >= 58.0);
        }
    }

    #[test]
    fn interactive_settings_and_start_search_work() {
        let mut cfg = Config::default();
        assert!(panels::apply_setting_interaction(
            &mut cfg,
            "appearance.bar_opacity",
            0.5
        ));
        assert_eq!(cfg.appearance.bar_opacity, 50);
        assert!(panels::apply_setting_interaction(
            &mut cfg,
            "shadow.glow",
            0.0
        ));
        assert!(cfg.shadow.glow);
        panels::reset_page(&mut cfg, automata_core::SettingsPage::Appearance);
        assert_eq!(cfg.appearance.bar_opacity, 84);
        assert!(!cfg.shadow.glow);

        let today = automata_core::SimpleDate::new(2026, 12, 29).unwrap();
        let calc = panels::eval_start_search("12 * 12", today);
        assert_eq!(calc.calc_text.as_deref(), Some("= 144"));
        let timer = panels::eval_start_search("15m tea", today);
        assert_eq!(timer.timer_secs, Some((900, "tea".into())));
    }

    #[test]
    fn live_unpinned_apps_appear_and_fake_weather_is_removed() {
        let mut cfg = Config::default();
        cfg.pill.resting_state = automata_core::PillRestingState::Weather;
        let loc = state::load_localizer("en");
        let wins = [automata_core::WindowInfo {
            hwnd: 99,
            app_id: "aumid:corp.notes.app".into(),
            title: "Notes".into(),
            exe_name: "notes.exe".into(),
            monitor_id: "DISPLAY1".into(),
            desktop_index: 0,
            minimized: false,
            maximized: false,
            fullscreen: false,
            active: true,
            flashing: false,
        }];
        let sc = layout::compute_bar_scene(
            "bar",
            1280,
            88,
            &cfg,
            &loc,
            &wins,
            layout::BarDynamic {
                active_desktop: 0,
                is_rtl: false,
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
        assert!(
            sc.nodes
                .iter()
                .any(|n| n.kind == layout::NodeKind::AppButton && n.label == "notes"),
            "live unpinned running app should appear in the bar"
        );
        assert!(
            !sc.nodes
                .iter()
                .any(|n| n.label.contains("21°") || n.secondary.contains("21°")),
            "fake hardcoded weather text must not appear"
        );
    }

    #[test]
    fn alt_tab_z_order_changes_never_swap_brave_edge_or_chrome() {
        let cfg = Config::default();
        let make_win = |hwnd, exe: &str, app_id: &str, active| automata_core::WindowInfo {
            hwnd,
            app_id: app_id.into(),
            title: exe.into(),
            exe_name: exe.into(),
            monitor_id: "DISPLAY1".into(),
            desktop_index: 0,
            minimized: false,
            maximized: false,
            fullscreen: false,
            active,
            flashing: false,
        };
        let initial = [
            make_win(100, "msedge.exe", "path:c:\\edge\\msedge.exe", false),
            make_win(200, "brave.exe", "path:c:\\brave\\brave.exe", true),
            make_win(300, "chrome.exe", "path:c:\\chrome\\chrome.exe", false),
        ];
        let mut order = automata_core::StableWindowOrder::new();
        order.sync_with_creation_times(&initial, &[(100, 10), (200, 20), (300, 30)]);

        // Simulate Alt-Tab reversing Z-order from EnumWindows.
        let z_flipped = [
            make_win(300, "chrome.exe", "path:c:\\chrome\\chrome.exe", true),
            make_win(200, "brave.exe", "path:c:\\brave\\brave.exe", false),
            make_win(100, "msedge.exe", "path:c:\\edge\\msedge.exe", false),
        ];
        order.sync(&z_flipped);

        let before = automata_core::merged_taskbar_entries_ordered(
            &cfg.pinned_apps,
            &initial,
            cfg.taskbar.combine_mode,
            false,
            Some(&order),
        );
        let after = automata_core::merged_taskbar_entries_ordered(
            &cfg.pinned_apps,
            &z_flipped,
            cfg.taskbar.combine_mode,
            false,
            Some(&order),
        );
        let ids_before: Vec<_> = before.iter().map(|e| e.id.as_str()).collect();
        let ids_after: Vec<_> = after.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids_before, ids_after);
        // Active dot moves to Chrome while Brave/Edge/Chrome slots never swap.
        assert!(
            after
                .iter()
                .find(|e| e.executable == "chrome.exe")
                .unwrap()
                .active
        );
        assert!(
            !after
                .iter()
                .find(|e| e.executable == "brave.exe")
                .unwrap()
                .active
        );
    }

    #[test]
    fn start_search_decouples_favorites_and_filters_junk_shortcuts() {
        assert!(automata_core::is_junk_start_shortcut("Uninstall Brave"));
        assert!(automata_core::is_junk_start_shortcut("Readme"));
        assert!(automata_core::is_junk_start_shortcut("Project Website"));
        assert!(!automata_core::is_junk_start_shortcut("Brave"));
        assert!(!automata_core::is_junk_start_shortcut("Command Prompt"));

        let installed = vec![
            panels::StartAppItem {
                name: "Brave".into(),
                target: "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Brave.lnk"
                    .into(),
                keywords: String::new(),
            },
            panels::StartAppItem {
                name: "Spotify".into(),
                target: "shell:AppsFolder\\SpotifyAB.SpotifyMusic".into(),
                keywords: "App Store UWP".into(),
            },
        ];
        let favs = panels::build_quick_launch_favorites(Some(("Brave", "brave.exe")), &installed);
        assert!(favs.iter().any(|f| f.name == "Brave"));
        assert!(!favs.iter().any(|f| f.name == "Edge"));

        let today = automata_core::SimpleDate::new(2026, 12, 29).unwrap();
        let res = panels::eval_start_search_all("spot", today, &favs, &installed);
        assert_eq!(res.matched_apps[0].name, "Spotify");
    }

    #[test]
    fn autohide_smart_reveal_suppresses_window_drag_and_allows_drops_and_attention() {
        let mut ah =
            autohide::AutoHideController::new(automata_motion::MotionPolicy::instant(), true);
        assert_eq!(ah.phase(), autohide::HidePhase::Hidden);
        assert_eq!(ah.progress(), 0.0);

        // Window drag near edge must suppress auto-hide reveal.
        ah.pointer_at_edge = true;
        let t = ah.evaluate(autohide::HideInputs {
            mode: automata_core::AutoHideMode::Always,
            obstructed_or_fullscreen: false,
            dragging_window: true,
            dragging_external_payload: false,
            has_amber_attention: false,
            smart_reveal_enabled: true,
            reveal_delay_ms: 250,
            force_instant_reveal: false,
        });
        assert_eq!(ah.phase(), autohide::HidePhase::Hidden);
        assert_eq!(t.reveal_delay_ms, Some(None));

        // External file/text drop near edge must reveal immediately.
        ah.evaluate(autohide::HideInputs {
            mode: automata_core::AutoHideMode::Always,
            obstructed_or_fullscreen: false,
            dragging_window: false,
            dragging_external_payload: true,
            has_amber_attention: false,
            smart_reveal_enabled: true,
            reveal_delay_ms: 250,
            force_instant_reveal: false,
        });
        assert_eq!(ah.phase(), autohide::HidePhase::Shown);
        ah.step(Some(0.016));
        assert!((ah.progress() - 1.0).abs() < 1e-4);

        // Leaving edge transitions to WaitingHide then Hidden on hide timer.
        ah.pointer_at_edge = false;
        let t2 = ah.evaluate(autohide::HideInputs {
            mode: automata_core::AutoHideMode::Always,
            obstructed_or_fullscreen: false,
            dragging_window: false,
            dragging_external_payload: false,
            has_amber_attention: false,
            smart_reveal_enabled: true,
            reveal_delay_ms: 250,
            force_instant_reveal: false,
        });
        assert_eq!(ah.phase(), autohide::HidePhase::WaitingHide);
        assert_eq!(
            t2.hide_delay_ms,
            Some(Some(autohide::DEFAULT_HIDE_DELAY_MS))
        );
        ah.on_hide_timer();
        assert_eq!(ah.phase(), autohide::HidePhase::Hidden);

        // Amber attention overrides hidden state immediately.
        ah.evaluate(autohide::HideInputs {
            mode: automata_core::AutoHideMode::Always,
            obstructed_or_fullscreen: false,
            dragging_window: false,
            dragging_external_payload: false,
            has_amber_attention: true,
            smart_reveal_enabled: true,
            reveal_delay_ms: 500,
            force_instant_reveal: false,
        });
        assert_eq!(ah.phase(), autohide::HidePhase::Shown);
    }

    #[test]
    fn mixed_dpi_per_monitor_pins_hidden_islands_and_context_menu() {
        let cfg = Config::default();
        let loc = state::load_localizer("en");
        let mon_pins = automata_core::resolve_monitor_pinned_apps(
            &cfg.pinned_apps,
            &["settings".into(), "explorer".into()],
        );
        assert_eq!(mon_pins.len(), 2);
        assert_eq!(mon_pins[0].id, "settings");
        assert_eq!(mon_pins[1].id, "explorer");

        let hidden = ["pill".to_string(), "widgets".to_string()];
        let sc = layout::compute_bar_scene(
            "bar",
            2560,
            140,
            &cfg,
            &loc,
            &[],
            layout::BarDynamic {
                active_desktop: 0,
                is_rtl: false,
                dpi_scale: 1.5,
                window_order: None,
                pinned_override: Some(&mon_pins),
                hidden_islands: &hidden,
                time_text: "20:40",
                date_text: "29 Dec",
                pill_override: None,
                greeting_key: "pill.greeting.afternoon",
                has_active_timer: false,
            },
        );
        assert!(!sc.nodes.iter().any(|n| n.id == "pill"));
        assert!(!sc.nodes.iter().any(|n| n.id == "widgets"));
        assert!(
            sc.bar_rect.height > 48.0,
            "1.5x DPI should scale bar height"
        );
        assert!(sc.bar_rect.right() <= 2560.5);

        let ctx_items = vec![
            ("ctx:new".into(), "New window".into(), false),
            ("ctx:pin".into(), "Unpin from taskbar".into(), false),
            ("ctx:close".into(), "Close".into(), false),
        ];
        let pctx = layout::PanelContext {
            context_items: &ctx_items,
            ..layout::PanelContext::default()
        };
        let menu =
            layout::compute_panel_scene_with_ctx("app-context", 236, 134, &cfg, &loc, false, &pctx);
        assert!(menu.nodes.iter().any(|n| n.id == "ctx:new"));
        assert!(menu.nodes.iter().any(|n| n.id == "ctx:pin"));
        assert!(menu.nodes.iter().any(|n| n.id == "ctx:close"));
    }

    #[test]
    fn preview_scene_preserves_aspect_ratio_and_exposes_close_buttons() {
        let cfg = Config::default();
        let wins = [
            automata_core::WindowInfo {
                hwnd: 11,
                app_id: "path:c:\\a.exe".into(),
                title: "First Window".into(),
                exe_name: "a.exe".into(),
                monitor_id: "DISPLAY1".into(),
                desktop_index: 0,
                minimized: false,
                maximized: false,
                fullscreen: false,
                active: true,
                flashing: false,
            },
            automata_core::WindowInfo {
                hwnd: 22,
                app_id: "path:c:\\a.exe".into(),
                title: "Second Window".into(),
                exe_name: "a.exe".into(),
                monitor_id: "DISPLAY1".into(),
                desktop_index: 0,
                minimized: true,
                maximized: false,
                fullscreen: false,
                active: false,
                flashing: false,
            },
        ];
        let (sc, slots) = layout::compute_preview_scene(&cfg, false, &wins, 1280);
        assert_eq!(slots.len(), 2);
        assert!(sc.nodes.iter().any(|n| n.id == "prev:win:11"));
        assert!(sc.nodes.iter().any(|n| n.id == "prev:close:11"));
        assert!(sc.nodes.iter().any(|n| n.id == "prev:win:22"));
        assert!(sc.nodes.iter().any(|n| n.id == "prev:close:22"));
        assert!(sc.nodes.iter().any(|n| n.id == "prev:min:22"));

        let container = Rect::new(10.0, 10.0, 200.0, 100.0);
        let wide = layout::fit_aspect_rect(1920, 1080, container);
        assert!(wide.width <= 200.5 && wide.height <= 100.5);
        assert!((wide.width / wide.height - (16.0 / 9.0)).abs() < 0.05);
    }
}
