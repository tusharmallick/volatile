//! Isolated Win32 and WinRT operating system integration for VOLATILE.
//!
//! All OS-related `unsafe` code in the workspace is contained in this crate
//! (and the Direct2D/Composition COM boundary in `automata-compose`).

pub mod appbar;
pub mod audio;
pub mod capture;
pub mod clock;
pub mod connectivity;
pub mod dpapi;
pub mod hardware;
pub mod hotkeys;
pub mod http;
pub mod ocr;
pub mod overlay;
pub mod paths;
pub mod recovery;
pub mod start_apps;
pub mod virtual_desktops;
pub mod windows_mgr;
pub mod winevent;

pub use appbar::AppBarRegistration;
pub use audio::{
    AudioSessionInfo, enumerate_audio_sessions, enumerate_output_devices, get_master_volume,
    set_master_mute, set_master_volume,
};
pub use capture::{
    Snapshot, capture_window_bitblt, copy_snapshot_to_clipboard, read_clipboard_text,
    write_clipboard_text,
};
pub use clock::LocalClockSnapshot;
pub use connectivity::{NetworkStatus, query_network_status};
pub use dpapi::{ClipboardEntry, ClipboardStore, DpapiError, protect_bytes, unprotect_bytes};
pub use hardware::{
    TabletPosture, active_high_contrast_palette, is_caps_lock_on, is_left_mouse_down,
    is_num_lock_on, prefers_reduced_motion, query_tablet_posture, system_uses_light_theme,
    windows_accent_color,
};
pub use hotkeys::GlobalHotkey;
pub use http::{HttpError, https_get};
pub use ocr::{OcrError, is_ocr_available, recognize_bgra8};
pub use overlay::{
    AppBarSpec, BarFrameUpdate, MultiOverlayEvent, MultiOverlayOutput, OverlayEvent, OverlayFrame,
    OverlayOutput, PopupUpdate, PreviewUpdate, active_overlay_hwnd, active_preview_hwnd,
    run_layered_overlay, run_layered_overlay_with_appbar, run_multi_layered_overlay,
};
pub use paths::AppPaths;
pub use recovery::{
    RecoveryState, hide_native_taskbars, is_explorer_taskbar_missing, is_native_taskbar_visible,
    restore_native_taskbars,
};
pub use start_apps::{
    InstalledApp, detect_default_browser, enumerate_installed_apps, is_safe_apps_folder_uri,
    is_trusted_start_shortcut,
};
pub use virtual_desktops::{is_window_on_current_desktop, window_desktop_id};
pub use windows_mgr::{
    MonitorDescriptor, activate_window, bring_call_app_forward, clamp_rect_to_monitors,
    close_window, enumerate_monitors, enumerate_windows, extract_window_icon_rgba,
    is_foreground_fullscreen, launch_app, minimize_window, open_cast_settings,
    open_network_settings, open_safe_uri, open_sound_settings, query_process_creation_time,
    query_process_exe_path_for_hwnd,
};
pub use winevent::{WinEventKind, WinEventWatcher};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_and_secret_skipping() {
        let secret = b"volatile-test-payload-123";
        let entropy = b"test-entropy";
        let enc = protect_bytes(secret, entropy).expect("DPAPI protect should work on Windows");
        assert_ne!(enc.as_slice(), secret);
        let dec = unprotect_bytes(&enc, entropy).expect("DPAPI unprotect should succeed");
        assert_eq!(dec, secret);

        let mut store = ClipboardStore::new(true, true, 10);
        assert!(!store.push_text("sk-1234567890abcdefghijklmnop", "secret", 1));
        assert!(store.push_text("Hello VOLATILE", "text", 2));
        assert_eq!(store.entries.len(), 1);

        let tmp = std::env::temp_dir().join("volatile_test_clip.enc");
        store.save(&tmp).expect("encrypted save should succeed");
        let raw = std::fs::read(&tmp).unwrap();
        assert!(raw.starts_with(b"VCLIP1"));
        assert!(!String::from_utf8_lossy(&raw).contains("Hello VOLATILE"));

        let mut loaded = ClipboardStore::new(true, true, 10);
        loaded.load(&tmp).expect("encrypted load should succeed");
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].text, "Hello VOLATILE");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn recovery_state_detects_rapid_crashes() {
        let mut st = RecoveryState::default();
        assert!(!st.record_startup(3, 30));
        assert!(!st.record_startup(3, 30));
        assert!(st.record_startup(3, 30));
        assert!(st.auto_hide_blocked);
        st.clear_guard_block();
        assert!(!st.auto_hide_blocked);
        st.record_clean_shutdown();
        assert!(st.last_clean_exit);
    }

    #[test]
    fn http_client_rejects_non_https() {
        assert_eq!(
            https_get("http://example.com", 2000),
            Err(HttpError::NonHttpsRejected)
        );
        assert_eq!(
            https_get("ftp://example.com", 2000),
            Err(HttpError::NonHttpsRejected)
        );
    }

    #[test]
    fn monitor_and_posture_queries_do_not_panic() {
        let _ = query_tablet_posture();
        let _ = system_uses_light_theme();
        let _ = prefers_reduced_motion();
        let _ = active_high_contrast_palette();
        let _ = enumerate_monitors();
        let _ = query_network_status();
    }

    #[test]
    fn clamp_rect_keeps_taskbar_on_screen_after_disconnect() {
        let mons = [MonitorDescriptor {
            id: "DISPLAY1".into(),
            is_primary: true,
            bounds: automata_shapes::Rect::new(0.0, 0.0, 1920.0, 1080.0),
            work_area: automata_shapes::Rect::new(0.0, 0.0, 1920.0, 1032.0),
            dpi_scale: 1.0,
        }];
        let stranded = automata_shapes::Rect::new(2600.0, 400.0, 104.0, 1080.0);
        let safe = clamp_rect_to_monitors(stranded, &mons);
        assert!(safe.left() >= 0.0 && safe.right() <= 1920.0);
        assert!(safe.top() >= 0.0 && safe.bottom() <= 1080.0);
    }
}
