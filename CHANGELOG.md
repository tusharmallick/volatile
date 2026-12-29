# Changelog

All notable changes to VOLATILE are documented in this file.

## [0.1.0] - 2026-12-29

### Added
- Six-crate Cargo workspace (`automata-motion`, `automata-shapes`, `automata-core`, `automata-platform`, `automata-compose`, `automata-shell`) producing `volatile.exe` with static MSVC CRT linking and Per-Monitor V2 DPI manifest.
- Complete Phase 1 math/graphics foundations (`automata-motion`, `automata-shapes`).
- Complete Phase 2 Windows-independent core (`automata-core`): TOML/JSON config with lenient parsing, repair, reset, migration, unknown-key preservation; 15-page settings completeness; zero-dep RSS 2.0/Atom parser; zero-dep QR encoder; natural-language timer/event parsers; calculator & date math; fuzzy search; app grouping & multi-monitor filtering; secret detection; 6 style presets; profile manager; 16 stickers + CRUD/repair; Gregorian & Hijri calendars; 40 language catalogs in `src/lang/*.txt`.
- Phase 3 isolated Win32/WinRT platform layer (`automata-platform`): recovery/crash guard, AppBar, GDI `BitBlt` snapshot/clipboard copy, DPAPI encrypted clipboard store, tablet posture/theme/High Contrast/accent, Core Audio volume & sessions, WinRT network status, documented `IVirtualDesktopManager`, HTTPS-only WinHTTP, `Windows.Media.Ocr`, hotkeys, and `UpdateLayeredWindow` overlay host.
- Phase 4 composition layer (`automata-compose`): single-property-set glass styling, documented backdrop fallbacks, premultiplied BGRA 9-grid shadow brushes, DWM thumbnail RAII manager with device-loss recreation, Direct2D/DirectWrite device management, and Uniscribe/GDI text mask rasterization for Latin and RTL Arabic scripts.
- Phase 5 shell executable (`automata-shell`): `--try`, `--restore`, `--render`, shared multi-edge layout engine with RTL mirroring and truncation reporting, visibility-gated job scheduler, zero-dep PNG encoder, and live layered overlay entry point.
- GitHub Actions CI matrix workflow for `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`.
