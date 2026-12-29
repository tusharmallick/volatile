# Changelog

All notable changes to VOLATILE are documented in this file.

## [0.5.0] - 2026-12-30

### Added
- **Task D — Live DWM window hover thumbnail previews**:
  - Added dedicated **non-layered** `preview_hwnd` (`WS_POPUP` without `WS_EX_LAYERED`, painted via `WM_PAINT` + `BitBlt`, `TrackMouseEvent(TME_LEAVE)`) and one-shot `TIMER_PREVIEW_SHOW` (`280 ms`) / `TIMER_PREVIEW_HIDE` (`220 ms`) timers in `automata-platform::overlay` (`PreviewUpdate`, `active_preview_hwnd`).
  - Added `ThumbnailManager::source_size` and `contains` in `automata-compose::thumbnails`.
  - Added `fit_aspect_rect`, `compute_preview_scene`, and `--render preview` in `automata-shell::layout` / `state` (up to 4 cards side-by-side, truncated window titles, `X` close buttons, `Minimized` label, click-to-activate, monitor clamping).
  - Wired `ThumbnailManager` + `apply_dwm_window_style` into `LiveShell`: registers live DWM thumbnails strictly while the preview popover is visible, clears every thumbnail immediately on hide/click/close/Esc, refreshes live on `WindowsChanged`, and calls `recreate_all()` on `DisplayChanged` / device loss.
  - Added unit test `preview_scene_preserves_aspect_ratio_and_exposes_close_buttons` (47 total passing tests).

## [0.4.0] - 2026-12-30

### Added
- **Independent per-monitor taskbar overlay windows**: Upgraded `automata-platform::overlay` with `run_multi_layered_overlay` (hidden timer host HWND, independent per-monitor `bar_hwnd` + `AppBarRegistration` + `edge_hwnd`, `WM_DPICHANGED`, `WM_POWERBROADCAST` wake handling, `TrackMouseEvent(TME_LEAVE)`, `SetCapture`/`ReleaseCapture`, `WM_POINTERDOWN` touch reveal). Wired `LiveShell` to manage `Vec<MonitorBarState>` deduplicated by monitor ID, using `split_windows`, `resolve_monitor_pinned_apps`, per-monitor `hidden_islands`, per-monitor `dpi_scale`, and monitor-local popup anchoring.
- **Live auto-hide & smart reveal**: Added `automata-shell::autohide::AutoHideController` (`HideInputs`, spring slide animation, idle-off once settled) and hooked `EVENT_SYSTEM_MOVESIZESTART`/`EVENT_SYSTEM_MOVESIZEEND` in `WinEventWatcher::start_ex` for zero-polling window-drag suppression, plus event-driven 4px `alpha=1` edge trigger strips with optional indicator line and amber attention highlight, touch instant reveal, Win-key reveal, and per-bar one-shot reveal/hide timers.
- **Drag-to-reorder pinned apps & real app context menu**: Added pointer-captured pinned app drag-to-reorder (6px threshold, `cfg.layout.locked` guard, crisp 3px accent insertion bar, atomic `config.toml` persistence) and real right-click `ActivePanel::AppContextMenu` (`New window`, `Pin`/`Unpin` with full exe path, individual window switcher rows for grouped apps, `Minimize`/`Restore`, `Refresh icon`, `Close`/`Close all`).
- Added unit tests `autohide_smart_reveal_suppresses_window_drag_and_allows_drops_and_attention` and `mixed_dpi_per_monitor_pins_hidden_islands_and_context_menu` (46 total passing tests).

## [0.3.1] - 2026-12-30

### Fixed
- **Stable taskbar icon ordering (no Alt-Tab swapping)**: Added `automata_core::StableWindowOrder` and `merged_taskbar_entries_ordered` so `pinned_apps` stay in fixed config order and unpinned `running_apps` stay in stable creation/first-seen order (`GetProcessTimes` + `HWND` tie-break) instead of `EnumWindows` Z-order. Separated pinned and running groups with a subtle vertical divider (`div-pinned-running`). Tightened `window_matches_pin` to remove substring `.contains()` matching and support exact AUMID / normalized full-path / basename matching; right-click pinning now persists the full executable path via `pin_or_unpin_app_with_path`.
- **Dynamic Start Menu app discovery**: Added `automata_platform::start_apps` scanning `%APPDATA%\Microsoft\Windows\Start Menu\Programs` and `%PROGRAMDATA%\Microsoft\Windows\Start Menu\Programs` `.lnk` shortcuts plus `shell:AppsFolder` UWP/Store apps (filtering junk entries like `Uninstall`, `Readme`, `Website`, etc.), detecting the user's default HTTPS browser from `HKCU\...\UrlAssociations\https\UserChoice\ProgId`, and safely allowing trusted Start Menu `.lnk` and `shell:AppsFolder\` launches in `launch_app`. Decoupled Start's **Quick launch** row from the scrollable/searchable **All apps (N)** grid with lazy per-card icon extraction and a **Refresh** button.

## [0.3.0] - 2026-12-30

### Added
- **Priority 0 core taskbar rebuild**:
  - Multi-signal application identity resolution (`automata_core::resolve_app_identity`: AUMID via `PKEY_AppUserModel_ID` → normalized exe path + host class → exe+class → class → hwnd).
  - Live merged taskbar buttons (`merged_taskbar_entries`) showing pinned apps plus live unpinned running windows grouped by `CombineMode` (including `WhenFull` pressure folding).
  - Core pin/unpin and reorder helpers (`pin_or_unpin_app`, `reorder_pinned_app`), wired to right-click pin/unpin on taskbar app buttons with live `config.toml` persistence.
  - On-demand native Win32 HICON extraction (`extract_window_icon_rgba`) with `WM_GETICON` → `GetClassLongPtrW` → `SHGetFileInfoW` fallback, top-down 32-bit DIB rendering, legacy 1-bit mask alpha recovery, premultiplied bilinear downsampling (`Canvas::draw_rgba_icon`), and a bounded 128-entry `icon_cache`.
  - Window count badge pills (`2`..`9+`) on grouped taskbar app buttons.
  - Per-monitor DPI scaling (`MonitorDescriptor.dpi_scale` via `GetDpiForMonitor` / `MDT_EFFECTIVE_DPI`) and monitor-disconnect clamping (`clamp_rect_to_monitors`).
  - Normal-mode (`volatile.exe` without `--try`) `AppBarRegistration` work-area reservation + Explorer taskbar hiding via `run_layered_overlay_with_appbar`, persisting `recovery.json` *before* hiding, re-applying on `ExplorerRestarted`/`DisplayChanged`, and leaving `--try` 100% untouched.
- Added `actions/cache@v5` Cargo registry and build-artifact caching to `.github/workflows/ci.yml`.
- Added unit tests for multi-signal identity/merging/pin-reorder, monitor clamping, live unpinned app layout, and fake weather removal (42 total passing tests).

### Changed
- Removed hardcoded `"21°"` / `"21° Clear"` weather placeholders from the search box, Dynamic Pill, and Widgets panel under the zero-cost offline core-first directive.
- Trimmed unused `UI_Composition` and `UI_Composition_Desktop` features from `crates/automata-compose/Cargo.toml`.

### Fixed
- Earlier live-testing fixes preserved and built upon: `RefCell` Win32 re-entrancy panic fix (`06751ec`) and 4-edge layout positioning, text/shadow caching, procedural vector icons, weekday headers, and vertical stacked clock (`d97ec0c`).

## [0.2.0] - 2026-12-29

### Added
- Phase 6 live interactive shell:
  - `automata-platform::clock::LocalClockSnapshot` (`GetLocalTime`, minute-aligned timer delay).
  - `automata-platform::winevent::WinEventWatcher` (out-of-context `SetWinEventHook` with 120ms debounce, zero injection).
  - Dual-window `UpdateLayeredWindow` overlay host supporting dock bar + interactive popup overlay, `WM_CHAR`/`WM_KEYDOWN`, wheel routing, and idle-off 16ms animation timer.
  - On-demand Unicode clipboard read/write helpers (`read_clipboard_text`, `write_clipboard_text`) and safe allowlisted `launch_app`.
  - `automata-shell::animator::ShellAnimator` driven by `automata-motion` springs and transitions (respects reduced/instant motion, stops timer immediately once settled).
  - Interactive popups for **Start** (live keyboard search, calculator, date math, natural-language timers, fuzzy app launch), **Widgets** (optional Hijri display, interactive persisted to-dos), **Quick Settings** (live Core Audio volume/mute slider, wheel volume, live network status, live Dark/Light & calm mode toggles), **Clock** (live calendar with prev/next month & timer clear), **Clipboard** (on-demand read, secret skipping, DPAPI storage, click-to-copy, clear, inline QR code rendering), and **Settings** (all 15 pages editable live with atomic `config.toml` persistence and page Reset).
- Verified GitHub Actions CI run `#1` passed on both `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`.

### Changed
- Updated `.github/workflows/ci.yml` to `actions/checkout@v6` and `actions/upload-artifact@v6` (Node.js 24 native runtime) to eliminate Node.js 20 deprecation warnings.

## [0.1.0] - 2026-12-29

### Added
- Six-crate Cargo workspace (`automata-motion`, `automata-shapes`, `automata-core`, `automata-platform`, `automata-compose`, `automata-shell`) producing `volatile.exe` with static MSVC CRT linking and Per-Monitor V2 DPI manifest.
- Complete Phase 1 math/graphics foundations (`automata-motion`, `automata-shapes`).
- Complete Phase 2 Windows-independent core (`automata-core`): TOML/JSON config with lenient parsing, repair, reset, migration, unknown-key preservation; 15-page settings completeness; zero-dep RSS 2.0/Atom parser; zero-dep QR encoder; natural-language timer/event parsers; calculator & date math; fuzzy search; app grouping & multi-monitor filtering; secret detection; 6 style presets; profile manager; 16 stickers + CRUD/repair; Gregorian & Hijri calendars; 40 language catalogs in `src/lang/*.txt`.
- Phase 3 isolated Win32/WinRT platform layer (`automata-platform`): recovery/crash guard, AppBar, GDI `BitBlt` snapshot/clipboard copy, DPAPI encrypted clipboard store, tablet posture/theme/High Contrast/accent, Core Audio volume & sessions, WinRT network status, documented `IVirtualDesktopManager`, HTTPS-only WinHTTP, `Windows.Media.Ocr`, hotkeys, and `UpdateLayeredWindow` overlay host.
- Phase 4 composition layer (`automata-compose`): single-property-set glass styling, documented backdrop fallbacks, premultiplied BGRA 9-grid shadow brushes, DWM thumbnail RAII manager with device-loss recreation, Direct2D/DirectWrite device management, and Uniscribe/GDI text mask rasterization for Latin and RTL Arabic scripts.
- Phase 5 shell executable (`automata-shell`): `--try`, `--restore`, `--render`, shared multi-edge layout engine with RTL mirroring and truncation reporting, visibility-gated job scheduler, zero-dep PNG encoder, and live layered overlay entry point.
- GitHub Actions CI matrix workflow for `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`.
