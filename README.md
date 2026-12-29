# VOLATILE

Native Windows 11 taskbar and shell customization application built in Rust with zero browser engines, zero telemetry, zero code injection, and static MSVC CRT linking.

## Workspace location

This project lives in `C:\Users\tusha\Downloads\Project_Automata\volatile` (workspace name: `project_automata`). It was placed inside the active `volatile` directory so the sibling `youtube_automata` folder under `Project_Automata` remains untouched.

## Six-crate architecture

- `crates/automata-motion` — Windows-independent spring physics, easing curves, cubic Bezier solver, wave generators, transitions, and reduced-motion / instant-mode policy (`#![forbid(unsafe_code)]`).
- `crates/automata-shapes` — Windows-independent geometry, edge orientation, corner radii, `BorderSpec`, `ShadowSpec`, 9-grid metrics, RGB/RGBA/HSL/HSV conversions, WCAG contrast, readable accent extraction, premultiplied BGRA, and High Contrast palettes (`#![forbid(unsafe_code)]`).
- `crates/automata-core` — Windows-independent TOML/JSON configuration (with lenient parsing, migration, `repair()`, `reset()`, unknown-key preservation), settings catalog completeness, zero-dependency RSS 2.0 / Atom parser, zero-dependency QR code encoder, natural-language event/timer parsers, calculator & date math, fuzzy search, app grouping, `split_windows`, `next_audio_device`, `smart_reveal`, call-app detection, secret detection, 6 style presets, profile manager, 16 built-in stickers + CRUD/repair, Gregorian & tabular Hijri calendar, and 40-language localization (`#![forbid(unsafe_code)]`).
- `crates/automata-platform` — Isolated Win32/WinRT integration: paths, crash guard & recovery, native taskbar restore/hide, AppBar work-area reservation, GDI `BitBlt` snapshots + clipboard copy, DPAPI clipboard store, tablet posture / theme / High Contrast / accent / lock keys, Core Audio volume & per-app sessions, network status, documented `IVirtualDesktopManager`, HTTPS-only WinHTTP client, `Windows.Media.Ocr`, global hotkeys, and per-pixel-alpha `UpdateLayeredWindow` overlay host.
- `crates/automata-compose` — Single-property-set glass styling, documented backdrop fallbacks, premultiplied BGRA 9-grid shadow brush rasterizer, DWM window thumbnails with device-loss recovery, Direct2D/DirectWrite device management, and Uniscribe/GDI UTF-8 text mask rasterization (supporting Arabic/RTL, CJK, and Segoe UI).
- `crates/automata-shell` — `volatile.exe` (`#![forbid(unsafe_code)]`): CLI (`--try`, `--restore`, `--render`), shared multi-edge layout engine with RTL mirroring and truncation reporting, visibility-gated job scheduler, zero-dependency PNG encoder, offline renderer, and live layered overlay runner.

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
<img width="1280" height="88" alt="out" src="https://github.com/user-attachments/assets/e972aa10-3dd4-4d1e-a8d7-8baa977a46de" />

target\fast\volatile.exe --render bar out-light.png light
<img width="1280" height="88" alt="out-light" src="https://github.com/user-attachments/assets/fa55aabe-200a-44bd-897f-d5a58f481ed4" />

target\fast\volatile.exe --render bar out-ar.png ar
<img width="1280" height="88" alt="out-ar" src="https://github.com/user-attachments/assets/33f09402-cca8-43e1-96c7-623bcde5dcec" />

target\fast\volatile.exe --render settings-look look.png
<img width="920" height="560" alt="look" src="https://github.com/user-attachments/assets/28b3afa0-7caa-4d34-a1ff-0ab0fba1984b" />

target\fast\volatile.exe --render widgets widgets.png
target\fast\volatile.exe --render quick-settings quick-settings.png
target\fast\volatile.exe --render clock clock.png

# Safe testing alongside Explorer's native taskbar
target\fast\volatile.exe --try

# Immediate native taskbar restoration
target\fast\volatile.exe --restore
```

## License

MIT — see [LICENSE](LICENSE).
