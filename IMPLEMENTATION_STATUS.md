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
- `cargo test --offline --workspace`: **44 passed, 0 failed** (`automata-motion` 9, `automata-shapes` 6, `automata-core` 9, `automata-platform` 5, `automata-compose` 4, `automata-shell` 11).
- `cargo build --offline -p automata-shell --profile fast`: **OK** (static MSVC CRT, zero `vcruntime140.dll` import).
- ARM64 target (`aarch64-pc-windows-msvc`): Earlier CI run `#1` (`4a9132f`) passed build & strict `clippy -D warnings` (artifact `621 KB`); updated Priority 0 commit awaits next GitHub Actions run. ARM64 *runtime tests* remain **Not tested** because the CI runner is x64.
- Offline visual renders verified by inspection: `out.png`, `out-light.png`, `out-ar.png`, `start.png` (decoupled Quick Launch + All Apps), `widgets.png`, `clock.png`.

## Priority Status Matrix

| Area | Status | Verification | Known Limitations |
| --- | --- | --- | --- |
| Workspace, zero-cost policy, pinned deps, static CRT | Implemented | Tested (build + unit tests + `dumpbin`) | ARM64 runtime unrun |
| P0.A Event-driven window enumeration, activate/minimize/close (`SetWinEventHook`) | Implemented | Partially tested (unit/build; live desktop soak test pending) | Own/cloaked/shell windows filtered; multi-window picker popover pending |
| P0.B Pinned + live running apps, multi-signal AUMID identity, stable non-Z-order sorting (`StableWindowOrder`), pinned/running divider, native HICON extraction & 128-entry cache, window count badge, right-click pin/unpin (full exe path) | Implemented | Tested in unit/layout tests (`alt_tab_z_order_changes_never_swap_brave_edge_or_chrome`); live icon & Alt-Tab soak pending | Drag-to-reorder UI & context menu popup pending (`reorder_pinned_app` core helper implemented) |
| P0 Start Menu dynamic app index (`.lnk` Start Menu folders + `shell:AppsFolder` UWP apps + default browser detection + junk filter + scrollable/searchable grid) | Implemented | Unit test (`start_search_decouples_favorites_and_filters_junk_shortcuts`) & `--render start` verified; live Windows `.lnk`/UWP scan pending | Trusted Start Menu `.lnk` and `shell:AppsFolder\` targets allowlisted in `launch_app` |
| P0.C Positioning on all 4 edges (`Bottom`/`Top`/`Left`/`Right`) + normal-mode `AppBarRegistration` work-area reservation | Implemented | Layout tested across 4 edges & 4 resolutions; live `AppBar` maximize test pending | Separate horizontal/vertical layouts active; maximized-window edge verification pending |
| P0.D Floating dock (dynamic width, center/left alignment, corner radius, spacing) | Implemented | Tested in unit & render checks | Separate per-island glass mode pending |
| P0.E Sizing presets + `GetDpiForMonitor` (`MDT_EFFECTIVE_DPI`) scaling | Implemented | Partially tested (`dpi_scale` wired; mixed-DPI live move untested) | Per-monitor independent bar windows pending |
| P0.F Auto-hide (Never / Always / Smart reveal) | Partially implemented | Core `should_smart_reveal` logic tested | Live edge-reveal animation loop not wired yet |
| P0.G Multi-monitor enumeration, primary detection, disconnect clamping (`clamp_rect_to_monitors`) | Partially implemented | Unit test `clamp_rect_keeps_taskbar_on_screen_after_disconnect` passes | Single primary overlay window (one overlay per monitor pending) |
| P0.H Explorer coexistence (`--try`), `--restore`, persistent `RecoveryState` before hide, `ExplorerRestarted` recovery | Implemented | `RecoveryState` unit test passes; live `taskkill /F` & Explorer restart test pending | Crash guard verified only in unit test |
| P1 Multitasking (grouping `Always`/`WhenFull`/`ShowAll`/`Never`, live DWM previews, Jump Lists, Task View, scroll-to-switch) | Partially implemented | `CombineMode` grouping & `WhenFull` layout implemented; live DWM hover preview popup not wired | DWM thumbnail RAII manager exists in `automata-compose` |
| P2 Visual engine (glass SDF renderer, 9-grid shadow cache, GDI/Uniscribe RTL text mask cache, High Contrast, spring animator) | Partially implemented | Offline renders & animator tests pass | Direct2D/Composition hardware swapchain path not yet driving live overlay |
| P3 Core Settings UI (15 editable pages persisting `config.toml`) | Implemented | Unit tests & live persistence exist | Refactor to 11 core-focused pages & inline hex/text inputs pending |
| Deferred optional features (weather, news RSS UI, cloud AI, OCR UI, clipboard history UI, Dynamic Pill extras, lyrics) | Deferred (offline foundations retained) | Existing offline parsers/QR/calc/Hijri/DPAPI/40 catalogs remain tested | Do not block Priority 0; fake weather output removed |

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
