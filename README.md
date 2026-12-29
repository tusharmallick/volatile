# VOLATILE

Native Windows 11 taskbar and shell customization application built in Rust with zero browser engines, zero telemetry, zero code injection, and static MSVC CRT linking.

## Overview

VOLATILE is a lightweight, standalone Windows 11 taskbar and shell customization workspace (`project_automata`). It produces `volatile.exe`, using native Win32/WinRT APIs, Direct2D/DirectWrite, DWM, and static MSVC CRT linking.

- Safe testing alongside Explorer's native taskbar (`--try`).
- Immediate native taskbar restoration (`--restore`) and persistent rapid-crash protection.
- Live dual-window per-pixel-alpha glass overlay with minute-aligned clock, out-of-context `SetWinEventHook` window tracking, and idle-off spring animations.
- Interactive popups for **Start** (live keyboard search, calculator, date math, natural-language timers, fuzzy app launch), **Widgets** (optional Hijri calendar, persisted to-dos), **Quick Settings** (live Core Audio volume/mute slider, wheel volume, network status, live theme/calm toggles), **Clock** (live calendar with prev/next month & timer clear), **Clipboard** (on-demand read, secret skipping, DPAPI encryption, click-to-copy, inline QR code), and **Settings** (all 15 pages editable live and persisted to `%APPDATA%\VOLATILE\config.toml`).
- Offline deterministic PNG renderer (`--render`) supporting dark/light themes, RTL mirroring, and 40 localization catalogs (`src/lang/*.txt`).

## Six-crate architecture

- `crates/automata-motion` — Windows-independent spring physics, easing curves, cubic Bezier solver, wave generators, transitions, and reduced-motion / instant-mode policy (`#![forbid(unsafe_code)]`).
- `crates/automata-shapes` — Windows-independent geometry, edge orientation, corner radii, `BorderSpec`, `ShadowSpec`, 9-grid metrics, RGB/RGBA/HSL/HSV conversions, WCAG contrast, readable accent extraction, premultiplied BGRA, and High Contrast palettes (`#![forbid(unsafe_code)]`).
- `crates/automata-core` — Windows-independent TOML/JSON configuration (with lenient parsing, migration, `repair()`, `reset()`, unknown-key preservation), settings catalog completeness, zero-dependency RSS 2.0 / Atom parser, zero-dependency QR code encoder, natural-language event/timer parsers, calculator & date math, fuzzy search, app grouping, `split_windows`, `next_audio_device`, `smart_reveal`, call-app detection, secret detection, 6 style presets, profile manager, 16 built-in stickers + CRUD/repair, Gregorian & tabular Hijri calendar, and 40-language localization (`#![forbid(unsafe_code)]`).
- `crates/automata-platform` — Isolated Win32/WinRT integration: paths, crash guard & recovery, native taskbar restore/hide, AppBar work-area reservation, GDI `BitBlt` snapshots + clipboard copy, DPAPI clipboard store, tablet posture / theme / High Contrast / accent / lock keys, Core Audio volume & per-app sessions, network status, documented `IVirtualDesktopManager`, HTTPS-only WinHTTP client, `Windows.Media.Ocr`, global hotkeys, and per-pixel-alpha `UpdateLayeredWindow` overlay host.
- `crates/automata-compose` — Single-property-set glass styling, documented backdrop fallbacks, premultiplied BGRA 9-grid shadow brush rasterizer, DWM window thumbnails with device-loss recovery, Direct2D/DirectWrite device management, and Uniscribe/GDI UTF-8 text mask rasterization (supporting Arabic/RTL, CJK, and Segoe UI).
- `crates/automata-shell` — `volatile.exe` (`#![forbid(unsafe_code)]`): CLI (`--try`, `--restore`, `--render`), shared multi-edge layout engine with RTL mirroring and truncation reporting, visibility-gated job scheduler, `automata-motion` animator, interactive popups, zero-dependency PNG encoder, offline renderer, and live layered overlay runner.

## Dependencies

Strictly pinned:
- `serde = "=1.0.230"`
- `serde_json = "=1.0.157"`
- `toml = "=1.2.3"`
- `windows = "=0.62.2"`
- `winresource = "=0.1.34"` (build-dependency of `automata-shell` for PE metadata and Per-Monitor V2 DPI manifest)

Static CRT (`+crt-static`) is enabled in `.cargo/config.toml`; `target\fast\volatile.exe` links only native Windows system DLLs (no `vcruntime140.dll`).

## Quick commands

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
cargo build -p automata-shell --profile fast

# Offline deterministic visual previews
target\fast\volatile.exe --render bar out.png
target\fast\volatile.exe --render bar out-light.png light
target\fast\volatile.exe --render bar out-ar.png ar
target\fast\volatile.exe --render start start.png
target\fast\volatile.exe --render widgets widgets.png
target\fast\volatile.exe --render quick-settings quick-settings.png
target\fast\volatile.exe --render clock clock.png
target\fast\volatile.exe --render clipboard clipboard.png
target\fast\volatile.exe --render settings-look look.png

# Safe testing alongside Explorer's native taskbar
target\fast\volatile.exe --try

# Immediate native taskbar restoration
target\fast\volatile.exe --restore
```

## License

MIT — see [LICENSE](LICENSE).
