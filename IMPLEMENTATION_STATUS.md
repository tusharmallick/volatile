# VOLATILE Implementation Status

Last updated: 2026-12-30

## Core-First Strategy & Dependency Audit

- **Paid / cloud API audit**: **Zero** paid third-party APIs, LLM SDKs, paid weather/news APIs, API-key integrations, telemetry, ads, or browser engines exist anywhere in the workspace.
- **Fake placeholder removal**: Removed hardcoded `"21°"` / `"21° Clear"` weather placeholders from the search box, Dynamic Pill, and Widgets panel. Online weather/news/cloud widgets remain deferred until Priority 0 passes live verification.
- **Cargo dependency audit**: Strictly 6 crates (`automata-motion`, `automata-shapes`, `automata-core`, `automata-platform`, `automata-compose`, `automata-shell`) with only `serde = "=1.0.230"`, `serde_json = "=1.0.157"`, `toml = "=1.2.3"`, `windows = "=0.62.2"`, and build-dep `winresource = "=0.1.34"`.
  - Trimmed unused `UI_Composition` and `UI_Composition_Desktop` features from `crates/automata-compose/Cargo.toml`.
  - Added `Win32_Storage_FileSystem` (`SHGetFileInfoW`) and `Win32_UI_Shell_PropertiesSystem` (`SHGetPropertyStoreForWindow` / `PKEY_AppUserModel_ID`) to `crates/automata-platform/Cargo.toml`.
  - Added `actions/cache@v5` Cargo registry and build-artifact caching to `.github/workflows/ci.yml`.

## Compilation & Verification Status

- Toolchain: `rustc 1.101.0` / `cargo 1.101.0` (`x86_64-pc-windows-msvc`), Windows SDK `10.0.26100.0`, VS 18 BuildTools (`14.52.37025`).
- `cargo fmt --all -- --check`: **clean**.
- `cargo clippy --offline --workspace --all-targets -- -D warnings`: **clean (0 warnings)**.
- `cargo test --offline --workspace`: **47 passed, 0 failed** (`automata-motion` 9, `automata-shapes` 6, `automata-core` 9, `automata-platform` 5, `automata-compose` 4, `automata-shell` 14).
- `cargo build --offline -p automata-shell --profile fast`: **OK** (verified in clean scratch `--target-dir`, `2,820,608` bytes / ~2.69 MB; in-place overwrite of `target\fast\volatile.exe` returned OS error 5 while a prior `volatile.exe` instance was running).
- ARM64 target (`aarch64-pc-windows-msvc`): CI run `#9` passed build & strict `clippy -D warnings` (~3m 23s); updated commit awaits next GitHub Actions run. **ARM64 compilation does not prove ARM64 runtime compatibility** — ARM64 runtime tests remain unrun.
- Offline visual renders verified by inspection: `out.png`, `out-light.png`, `out-ar.png`, `start.png` (decoupled Quick Launch + All Apps), `app-context.png` (right-click context menu), `preview.png` (hover thumbnail preview popover), `widgets.png`, `clock.png`.
- Automated live `--try` smoke launch check: `ALIVE_AFTER_3S=True` with empty `stderr` (creates hidden timer host, non-layered `preview_hwnd`, popup window, per-monitor bar window(s), `WinEventWatcher`, Start Menu scanner, and initial frame). Interactive desktop tests (physical hover thumbnails, multi-monitor unplug, Explorer restart, maximized AppBar, drag reorder) still require manual verification on Windows 11.

## Priority Status Matrix

| Area | Status | Verification Tier | Known Limitations |
| --- | --- | --- | --- |
| Workspace, zero-cost policy, pinned deps, static CRT | Implemented | Unit-tested + build + `dumpbin` | ARM64 runtime unrun |
| P0.A Event-driven window enumeration, activate/minimize/close (`SetWinEventHook` + `MoveSizeStart`/`MoveSizeEnd`) | Implemented | Unit-tested | Live Windows soak test pending |
| P0.B Pinned + live running apps, multi-signal AUMID identity, stable non-Z-order sorting (`StableWindowOrder`), pinned/running divider, native HICON extraction & 128-entry cache, window count badge | Implemented | Unit-tested (`alt_tab_z_order_changes_never_swap_brave_edge_or_chrome`) | Live Alt-Tab & icon extraction verification pending |
| P0.C Independent per-monitor overlay windows (`run_multi_layered_overlay`), hidden timer host HWND, per-monitor `MonitorConfig` (`enabled`, `auto_hide`, `hidden_islands`, `pinned_apps`, `filter_mode`), per-monitor `AppBarSpec`, `WM_DPICHANGED` & `WM_POWERBROADCAST` wake handling | Implemented | Unit-tested (`mixed_dpi_per_monitor_pins_hidden_islands_and_context_menu`, `clamp_rect_keeps_taskbar_on_screen_after_disconnect`) | **Not yet manually verified on a physical multi-monitor setup** (connect/disconnect/mixed-DPI/orientation/sleep-wake) |
| P0.D Live auto-hide & smart reveal (`AutoHideController`, per-bar `edge_hwnd` trigger strip with `alpha=1`, optional indicator line & amber attention, `TrackMouseEvent(TME_LEAVE)`, `MoveSizeStart`/`MoveSizeEnd` drag suppression, `WM_POINTERDOWN` touch reveal, Win-key reveal, per-bar one-shot reveal/hide timers, idle-off spring slide) | Implemented | Unit-tested (`autohide_smart_reveal_suppresses_window_drag_and_allows_drops_and_attention`) | External payload drop uses `!window_dragging && is_left_mouse_down()` heuristic rather than full COM `IDropTarget::DragEnter`; **not yet manually verified on Windows** |
| P0.E Drag-to-reorder pinned apps (6px threshold, `SetCapture`/`ReleaseCapture`, accent insertion bar, `cfg.layout.locked` guard, atomic `config.toml` persist) | Implemented | Core `reorder_pinned_app` unit-tested | **Not yet manually verified on Windows**; per-monitor `pinned_apps` override reordering saves to global `cfg.pinned_apps` |
| P0.F Real right-click app context menu (`New window`, `Pin`/`Unpin` w/ full path, multi-window switcher rows, `Minimize`/`Restore`, `Refresh icon`, `Close`/`Close all`) | Implemented | Layout unit-tested + `--render app-context` inspected | **Not yet manually verified on Windows** |
| P0.G Start Menu dynamic app index (`.lnk` Start Menu folders + `shell:AppsFolder` UWP apps + default browser detection + junk filter + scrollable/searchable grid) | Implemented | Unit-tested (`start_search_decouples_favorites_and_filters_junk_shortcuts`) + `--render start` inspected | Live `.lnk` / UWP launch verification pending |
| P0.H Explorer coexistence (`--try`), `--restore`, persistent `RecoveryState` before hide, `ExplorerRestarted` recovery | Implemented | Unit-tested (`recovery_state_detects_rapid_crashes`) | Live `taskkill /F`, Explorer restart, and maximized-window `AppBar` check pending |
| P0.I Live DWM window hover thumbnail previews (`preview_hwnd` non-layered `WS_POPUP` + `WM_PAINT` `BitBlt`, `ThumbnailManager` RAII handles, aspect-ratio `fit_aspect_rect`, up to 4 cards, window titles, close buttons, click-to-activate, monitor clamping, `clear()` on hide, `recreate_all()` on `DisplayChanged` / device loss) | Implemented | Unit-tested (`preview_scene_preserves_aspect_ratio_and_exposes_close_buttons`) + `--render preview` inspected + 3s `--try` live startup smoke passed | Live visual DWM thumbnail hover test on Windows 11 desktop pending manual check |
| P1 Multitasking (combine modes, Jump Lists, Task View, virtual desktop indicators, scroll-to-switch, drag across monitors) | Partially implemented | `CombineMode` grouping & `WhenFull` unit-tested | Live Jump Lists & desktop switching pending |
| P2 Visual engine (glass SDF renderer, 9-grid shadow cache, GDI/Uniscribe RTL text mask cache, High Contrast, spring animator) | Partially implemented | Offline renders & animator unit-tested | Direct2D/Composition hardware swapchain path not yet driving live overlay |
| P2/P3 Settings UI & Audio | Partially implemented | 15 editable pages persist `config.toml` | Simplified 11-page settings, inline hex/text inputs, and `PKEY_Device_FriendlyName` audio labels pending |
| Deferred optional features (weather, news RSS UI, cloud AI, OCR UI, clipboard history UI, Dynamic Pill extras, lyrics) | Deferred (offline foundations retained) | Existing offline parsers/QR/calc/Hijri/DPAPI/40 catalogs remain unit-tested | Fake weather output removed; do not block core taskbar |

## Known Limitations

- Windows does not expose a documented public API for changing the default audio output device (`ms-settings:sound` is opened instead).
- Windows only documents `IVirtualDesktopManager` for current-desktop check and GUID lookup (no undocumented `IVirtualDesktopManagerInternal` calls are made).
- `automata-platform::audio::enumerate_output_devices` currently uses fallback labels (`Output Device N`); reading friendly endpoint names requires `IPropertyStore` + `PKEY_Device_FriendlyName`.
- Local builds permanently enforce `advanced.updater_disabled = true`.
- 40 language catalogs pass completeness/`@meta`/RTL/plural tests, though secondary keys in non-English catalogs still contain English fallback strings awaiting native translation review.

## Next Recommended Implementation Step

1. Live interactive verification on Windows 11: verify `--try` (real app icons, unpinned running apps, right-click pin/unpin), normal mode (`volatile.exe`) AppBar reservation with maximized windows, `taskkill /F` + `--restore`, and mixed-DPI / `Left`/`Right`/`Top` transitions.
2. Complete remaining Priority 0 items: live drag-to-reorder pinned apps (wiring `reorder_pinned_app`), app right-click context menu popup (Pin/Unpin, Minimize/Restore, Close, New Instance), live auto-hide + smart reveal animation loop, and independent per-monitor overlay windows.
3. Advance to Priority 1: live DWM hover thumbnail preview popover, multi-window switcher, Jump Lists, and Task View / virtual desktop switching.
4. Advance to Priority 2/3: hardware Direct2D rendering path, device-loss tests, and streamlined 11-page core Settings UI.
