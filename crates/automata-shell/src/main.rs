//! VOLATILE native Windows 11 taskbar and shell customization executable.

#![forbid(unsafe_code)]

mod canvas;
mod cli;
mod font;
mod jobs;
mod layout;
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
                    0,
                    false,
                    "20:40",
                    "29 Dec",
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
            0,
            false,
            "20:40",
            "29 Dec",
        );
        let rtl =
            layout::compute_bar_scene("bar", 1280, 88, &cfg, &loc, &[], 0, true, "20:40", "29 Dec");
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
}
