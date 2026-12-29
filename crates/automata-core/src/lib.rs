//! Windows-independent domain logic, configuration, parsers, calendars,
//! presets, stickers, search, and 40-language localization for VOLATILE.

#![forbid(unsafe_code)]

pub mod apps;
pub mod calc;
pub mod calendar;
pub mod config;
pub mod feed;
pub mod i18n;
pub mod nlp;
pub mod presets;
pub mod qr;
pub mod search;
pub mod settings;

pub use apps::{
    AppGroup, AudioDevice, CallAppKind, RevealContext, StableWindowOrder, TaskbarEntry, WindowInfo,
    desktop_tag_color, detect_call_app, group_windows, is_junk_start_shortcut, looks_like_secret,
    merged_taskbar_entries, merged_taskbar_entries_ordered, next_audio_device, pin_or_unpin_app,
    pin_or_unpin_app_with_path, reorder_pinned_app, resolve_app_identity,
    resolve_monitor_pinned_apps, should_smart_reveal, split_windows,
};
pub use calc::{CalcResult, evaluate, evaluate_date_math, evaluate_query};
pub use calendar::{HijriDate, SimpleDate, days_in_month, is_leap_year};
pub use config::{
    AccentMode, AccessibilityConfig, AdvancedConfig, AppFolderConfig, AppearanceConfig,
    AutoHideMode, BackdropMode, BarAlignment, CURRENT_SCHEMA_VERSION, ClipboardConfig,
    ColorSourceMode, CombineMode, Config, ConfigBorderMode, ConfigShadowColor, ConfigTheme,
    DesktopConfig, DockEdge, IndicatorStyle, LayoutConfig, LogLevel, MiddleClickAction,
    MonitorConfig, MonitorFilterMode, ParseOutcome, PersonalizationConfig, PillConfig,
    PillRestingState, PinnedAppConfig, PrivacyConfig, ProfileConfig, ProfileTrigger, RtlOverride,
    ScrollAction, SearchEngine, SearchMode, ShadowConfig, SizeMode, SizePreset, StartPosition,
    StartSearchConfig, StartSize, StartStyle, StickerAnchor, StickerConfig, StickerKind,
    StickerStyle, SystemConfig, TaskbarConfig, UnitedStripMode, WidgetsConfig,
};
pub use feed::{
    Feed, FeedError, FeedItem, decode_entities, is_valid_http_url, parse_feed, shorten_date,
};
pub use i18n::{
    Catalog, CatalogMeta, Localizer, PluralRule, SUPPORTED_LANGUAGES, catalog_filename,
};
pub use nlp::{ParsedEvent, ParsedTimer, parse_event, parse_timer};
pub use presets::{
    BUILTIN_STICKERS, BuiltinSticker, ProfileManager, StylePreset, add_sticker, builtin_sticker,
    remove_sticker, reorder_sticker, repair_stickers, update_sticker,
};
pub use qr::{QrCode, QrError};
pub use search::{SearchCandidate, fuzzy_score, rank_matches};
pub use settings::{
    SettingHit, SettingsPage, collect_config_keys, default_value_is_non_null, keys_of,
    search_settings, stays,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    #[test]
    fn settings_completeness_covers_every_config_key() {
        let cfg = Config::default();
        let all_keys = collect_config_keys(&cfg);
        assert!(!all_keys.is_empty());

        let mut covered = BTreeSet::new();
        for &page in SettingsPage::ALL {
            for &key in keys_of(page) {
                assert!(
                    default_value_is_non_null(key),
                    "setting key '{key}' on {:?} must have a non-null default",
                    page
                );
                assert!(
                    covered.insert(key.to_string()),
                    "duplicate setting key '{key}' in settings::keys_of"
                );
            }
        }
        for &s in stays() {
            assert!(covered.insert(s.to_string()), "duplicate stay key '{s}'");
        }

        let missing: Vec<_> = all_keys
            .iter()
            .filter(|k| !covered.contains(k.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "Config keys unaccounted for in settings::keys_of / settings::stays: {missing:?}"
        );
    }

    #[test]
    fn config_toml_roundtrip_unknown_keys_and_no_value_after_table() {
        let raw = r#"
schema_version = 1
language = "ar"
future_unknown_flag = true

[appearance]
bar_opacity = 180
tint_strength = 10
border_thickness = 9.0
surface_color = "not-a-color"

[layout]
app_spacing = -99
dock_distance = 50
"#;
        let outcome = Config::from_toml_lenient(raw);
        assert_eq!(outcome.config.language, "ar");
        assert_eq!(outcome.config.appearance.bar_opacity, 100);
        assert_eq!(outcome.config.appearance.tint_strength, 30);
        assert_eq!(outcome.config.appearance.border_thickness, 3.0);
        assert_eq!(outcome.config.appearance.surface_color, "#181A20");
        assert_eq!(outcome.config.layout.app_spacing, -4);
        assert_eq!(outcome.config.layout.dock_distance, 24);
        assert!(
            outcome
                .config
                .unknown_keys
                .contains_key("future_unknown_flag")
        );

        let serialized = outcome
            .config
            .to_toml_string()
            .expect("TOML serialization must succeed");
        assert!(serialized.contains("future_unknown_flag = true"));
        let reparsed = Config::from_toml_lenient(&serialized);
        assert_eq!(reparsed.config.language, "ar");
        assert!(
            reparsed
                .config
                .unknown_keys
                .contains_key("future_unknown_flag")
        );
    }

    #[test]
    fn config_reset_and_json_export() {
        let mut cfg = Config::default();
        cfg.appearance.bar_opacity = 12;
        cfg.layout.ui_scale = 140;
        let reset = cfg.reset(&["appearance.bar_opacity"]);
        assert_eq!(reset, vec!["appearance.bar_opacity"]);
        assert_eq!(cfg.appearance.bar_opacity, 84);
        assert_eq!(cfg.layout.ui_scale, 140);

        let json = cfg.to_json_string().unwrap();
        let parsed = Config::from_json_lenient(&json);
        assert_eq!(parsed.config.layout.ui_scale, 140);
    }

    #[test]
    fn feed_parser_rss_and_atom_and_scheme_rejection() {
        let rss = r#"<?xml version="1.0"?>
        <rss version="2.0"><channel>
          <title>Tech &amp; Rust</title>
          <link>https://example.com</link>
          <item>
            <title><![CDATA[Hello <World> &amp; Friends]]></title>
            <link>javascript:alert(1)</link>
            <description><![CDATA[<p>Summary &mdash; fast!</p>]]></description>
            <pubDate>Tue, 29 Dec 2026 10:00:00 GMT</pubDate>
          </item>
          <item>
            <title>Valid Article</title>
            <link>https://example.com/post</link>
            <description>Clean body</description>
            <pubDate>Wed, 30 Dec 2026 10:00:00 GMT</pubDate>
          </item>
        </channel></rss>"#;
        let feed = parse_feed(rss).unwrap();
        assert_eq!(feed.title, "Tech & Rust");
        assert_eq!(feed.items.len(), 2);
        assert!(
            feed.items[0].link.is_none(),
            "javascript: scheme must be rejected"
        );
        assert_eq!(feed.items[0].published_short.as_deref(), Some("29 Dec"));
        assert_eq!(
            feed.items[1].link.as_deref(),
            Some("https://example.com/post")
        );

        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom">
          <title>VOLATILE Feed</title>
          <entry>
            <title>Release 0.1</title>
            <link rel="alternate" href="http://example.org/r01" />
            <summary>First build &hellip;</summary>
            <updated>2026-12-29T12:30:00Z</updated>
          </entry>
        </feed>"#;
        let afeed = parse_feed(atom).unwrap();
        assert_eq!(afeed.items.len(), 1);
        assert_eq!(
            afeed.items[0].link.as_deref(),
            Some("http://example.org/r01")
        );
        assert_eq!(afeed.items[0].published_short.as_deref(), Some("29 Dec"));
        assert!(!is_valid_http_url("file:///C:/Windows"));
        assert!(!is_valid_http_url("data:text/html,hi"));
    }

    #[test]
    fn qr_code_encodes_with_finder_patterns() {
        let qr = QrCode::encode_text("https://volatile.local/test").unwrap();
        assert!(qr.size >= 21);
        // Top-left finder corners must be dark.
        assert!(qr.get(0, 0));
        assert!(qr.get(6, 0));
        assert!(qr.get(0, 6));
        assert!(qr.get(6, 6));
        assert!(!qr.get(1, 1));
        assert!(qr.get(3, 3));
        // Always-dark module check.
        assert!(qr.get(8, 4 * qr.version as usize + 9));
        let (dim, rgba) = qr.render_rgba(
            2,
            2,
            automata_shapes::Color::BLACK,
            automata_shapes::Color::WHITE,
        );
        assert_eq!(dim, (qr.size + 4) * 2);
        assert_eq!(rgba.len(), dim * dim * 4);
    }

    #[test]
    fn nlp_calc_calendar_and_apps() {
        let today = SimpleDate::new(2026, 12, 29).unwrap();
        let t = parse_timer("timer for 1h 20m focus").unwrap();
        assert_eq!(t.duration_secs, 4800);
        assert_eq!(t.label, "focus");

        let ev = parse_event("Standup tomorrow at 9:30am for 30m", today).unwrap();
        assert_eq!(ev.title, "Standup");
        assert_eq!(ev.date, SimpleDate::new(2026, 12, 30).unwrap());
        assert_eq!(ev.hour, Some(9));
        assert_eq!(ev.minute, Some(30));
        assert_eq!(ev.duration_mins, Some(30));

        assert!((evaluate("2 + 3 * 4").unwrap() - 14.0).abs() < 1e-9);
        assert!((evaluate("15% of 200").unwrap() - 30.0).abs() < 1e-9);
        assert_eq!(
            evaluate_query("2026-12-29 + 14 days", today)
                .unwrap()
                .format_compact(),
            "2027-01-12"
        );
        assert_eq!(
            evaluate_query("2027-01-05 - 2026-12-29", today)
                .unwrap()
                .format_compact(),
            "7 days"
        );
        let hijri = today.to_hijri();
        assert!((1447..=1449).contains(&hijri.year));
        assert!((1..=12).contains(&hijri.month));

        assert_eq!(
            detect_call_app("ms-teams.exe", "Meeting"),
            Some(CallAppKind::Teams)
        );
        assert_eq!(
            detect_call_app("chrome.exe", "Meet - Daily Sync"),
            Some(CallAppKind::GoogleMeet)
        );
        assert!(looks_like_secret("sk-1234567890abcdefghijklmnop"));
        assert!(!looks_like_secret("hello world"));

        assert!(!should_smart_reveal(RevealContext {
            pointer_at_edge: true,
            dragging_window: true,
            dragging_external_payload: false,
            has_amber_attention: false,
            smart_reveal_enabled: true,
        }));
        assert!(should_smart_reveal(RevealContext {
            pointer_at_edge: true,
            dragging_window: true,
            dragging_external_payload: true,
            has_amber_attention: false,
            smart_reveal_enabled: true,
        }));

        let devices = [
            AudioDevice {
                id: "a".into(),
                name: "Speakers".into(),
                available: true,
            },
            AudioDevice {
                id: "b".into(),
                name: "Offline".into(),
                available: false,
            },
            AudioDevice {
                id: "c".into(),
                name: "Headset".into(),
                available: true,
            },
        ];
        assert_eq!(next_audio_device(&devices, "a").unwrap().id, "c");
        assert_eq!(next_audio_device(&devices, "c").unwrap().id, "a");
    }

    #[test]
    fn priority0_app_identity_merging_and_pin_reorder() {
        assert_eq!(
            resolve_app_identity(
                Some("Microsoft.VisualStudioCode"),
                Some("C:\\Apps\\Code.exe"),
                "Code.exe",
                "Chrome_WidgetWin_1",
                1
            ),
            "aumid:microsoft.visualstudiocode"
        );
        assert_eq!(
            resolve_app_identity(
                None,
                Some("C:/Windows/System32/ApplicationFrameHost.exe"),
                "ApplicationFrameHost.exe",
                "SettingsClass",
                2
            ),
            "path:c:\\windows\\system32\\applicationframehost.exe|cls:settingsclass"
        );
        assert_eq!(
            resolve_app_identity(None, None, "", "CustomWnd", 3),
            "cls:customwnd"
        );

        let mut cfg = Config::default();
        let wins = [
            WindowInfo {
                hwnd: 10,
                app_id: "path:c:\\apps\\notepad.exe".into(),
                title: "Notes.txt".into(),
                exe_name: "notepad.exe".into(),
                monitor_id: "mon1".into(),
                desktop_index: 0,
                minimized: false,
                maximized: false,
                fullscreen: false,
                active: true,
                flashing: false,
            },
            WindowInfo {
                hwnd: 11,
                app_id: "path:c:\\apps\\notepad.exe".into(),
                title: "Draft.md".into(),
                exe_name: "notepad.exe".into(),
                monitor_id: "mon1".into(),
                desktop_index: 0,
                minimized: true,
                maximized: false,
                fullscreen: false,
                active: false,
                flashing: false,
            },
        ];
        let combined = merged_taskbar_entries(&cfg.pinned_apps, &wins, CombineMode::Always, false);
        let notepad = combined
            .iter()
            .find(|e| e.executable == "notepad.exe")
            .unwrap();
        assert!(!notepad.pinned);
        assert!(notepad.active);
        assert_eq!(notepad.windows.len(), 2);

        let uncombined = merged_taskbar_entries(&cfg.pinned_apps, &wins, CombineMode::Never, false);
        assert_eq!(
            uncombined
                .iter()
                .filter(|e| e.executable == "notepad.exe")
                .count(),
            2
        );

        // Pin & unpin + reorder
        assert!(pin_or_unpin_app(&mut cfg.pinned_apps, notepad));
        assert!(
            cfg.pinned_apps
                .iter()
                .any(|p| p.executable == "notepad.exe")
        );
        let len_before = cfg.pinned_apps.len();
        assert!(reorder_pinned_app(&mut cfg.pinned_apps, len_before - 1, 0));
        assert_eq!(cfg.pinned_apps[0].executable, "notepad.exe");
        assert!(!pin_or_unpin_app(&mut cfg.pinned_apps, notepad));
    }

    #[test]
    fn presets_preserve_pins_and_zone_order_and_stickers_repair() {
        let mut cfg = Config::default();
        let orig_pins = cfg.pinned_apps.clone();
        let orig_zones = cfg.layout.zone_order.clone();
        for &preset in StylePreset::ALL {
            preset.apply(&mut cfg);
            assert_eq!(cfg.pinned_apps, orig_pins);
            assert_eq!(cfg.layout.zone_order, orig_zones);
        }

        let mut stickers = Vec::new();
        let id1 = add_sticker(
            &mut stickers,
            StickerConfig {
                scale: 5.0,
                kind: StickerKind::Preset,
                value: "does_not_exist".to_string(),
                action_target: "javascript:bad()".to_string(),
                ..StickerConfig::default()
            },
        );
        assert!((stickers[0].scale - 1.6).abs() < 1e-5);
        assert_eq!(stickers[0].value, "sparkles");
        assert!(stickers[0].action_target.is_empty());
        assert!(remove_sticker(&mut stickers, &id1));
        assert!(stickers.is_empty());
    }

    #[test]
    fn all_40_language_catalogs_are_complete_and_valid() {
        let lang_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("src")
            .join("lang");
        assert_eq!(SUPPORTED_LANGUAGES.len(), 40);

        let en_text =
            std::fs::read_to_string(lang_dir.join("en.txt")).expect("src/lang/en.txt must exist");
        let en = Catalog::parse("en", &en_text);
        assert!(!en.entries.is_empty());
        let required_keys: BTreeSet<&str> = en.entries.keys().map(String::as_str).collect();

        for code in SUPPORTED_LANGUAGES {
            let path = lang_dir.join(catalog_filename(code));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("missing catalog file: {}", path.display()));
            let cat = Catalog::parse(code, &text);
            if matches!(code, "ar" | "fa" | "he" | "ur") {
                assert!(cat.meta.is_rtl, "{code} must be marked RTL");
            } else {
                assert!(!cat.meta.is_rtl, "{code} must be marked LTR");
            }
            for &key in &required_keys {
                assert!(
                    cat.entries.contains_key(key),
                    "catalog '{code}' is missing translation key '{key}'"
                );
            }
        }

        let ar_text = std::fs::read_to_string(lang_dir.join("ar.txt")).unwrap();
        let ar = Catalog::parse("ar", &ar_text);
        let loc = Localizer::new(ar, en);
        assert!(loc.is_rtl());
        assert_eq!(loc.meta().plural_rule, PluralRule::Arabic);
        assert_eq!(loc.meta().plural_rule.category(2), "two");
        assert_eq!(loc.meta().plural_rule.category(5), "few");
        assert_eq!(loc.meta().plural_rule.category(15), "many");
        assert_eq!(loc.meta().plural_rule.category(100), "other");
    }
}
