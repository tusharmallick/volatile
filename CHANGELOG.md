# Changelog

All notable changes to VOLATILE are documented in this file.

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
