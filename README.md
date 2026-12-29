# VOLATILE

Native Windows 11 taskbar and shell customization application built in Rust with zero browser engines, zero telemetry, zero code injection, and static MSVC CRT linking.

## Overview

VOLATILE is a lightweight, standalone Windows 11 taskbar and shell customization workspace (`project_automata`). It compiles to a single native executable (`volatile.exe`) using Win32/WinRT APIs, Direct2D/DirectWrite, DWM, and static MSVC CRT linking (no `vcruntime140.dll` required).

- Safe testing alongside Explorer's native taskbar (`--try`), or normal mode with `AppBar` work-area reservation and crash-guarded native taskbar hiding.
- Immediate native taskbar restoration (`--restore`) and persistent rapid-crash protection (`recovery.json` saved *before* hiding Explorer).
- Live dual-window per-pixel-alpha glass overlay on all four screen edges (`Bottom`, `Top`, `Left`, `Right`) with per-monitor DPI scaling (`GetDpiForMonitor`), monitor-disconnect clamping, minute-aligned clock, out-of-context `SetWinEventHook` window tracking, and idle-off spring animations.
- Real running applications with multi-signal identity (`AppUserModelID` → normalized exe path + host class → `exe+class` → `class` → `hwnd`), on-demand native Win32 icon extraction & caching, window count badges, and right-click pin/unpin.
- Zero paid APIs, zero cloud services, zero telemetry: optional online weather/news features are deferred in core-first offline mode (no fake weather placeholders).
- Interactive popups for **Start**, **Widgets**, **Quick Settings**, **Clock**, **Clipboard** (with DPAPI encryption & inline QR), and **Settings** (all 15 pages editable live and persisted to `%APPDATA%\VOLATILE\config.toml`).
- Offline deterministic PNG renderer (`--render`) supporting dark/light themes, RTL mirroring, and 40 localization catalogs (`src/lang/*.txt`).

---

## Download & Install (Pre-built)

1. Open the **[Actions](https://github.com/tusharmallick/volatile/actions)** tab on GitHub and click the latest green **CI** run on `main`.
2. Under **Artifacts**, download the zip that matches your Windows 11 PC:
   - **`volatile-x86_64-pc-windows-msvc`** — standard Intel / AMD (64-bit) PCs
   - **`volatile-aarch64-pc-windows-msvc`** — ARM64 PCs (e.g., Snapdragon laptops) *(CI cross-compiled; ARM64 runtime tests are pending)*
   - *(Optional)* **`volatile-renders-x64`** — sample dark, light, Arabic RTL, and Settings preview PNGs
3. Unzip `volatile.exe` into a folder you want to keep, for example:
   ```powershell
   %LOCALAPPDATA%\VOLATILE\bin\volatile.exe
   ```
   *(Optional for all 40 languages: download or copy this repo's `src\lang\` folder next to `volatile.exe` as `%LOCALAPPDATA%\VOLATILE\bin\lang\`. Without it, VOLATILE still runs cleanly in English.)*

No installer, no administrator rights, and no external runtime DLLs are needed.

*(If Windows SmartScreen warns about an unsigned community build, click **More info → Run anyway** only if you trust the build, or build from source below.)*

---

## How to Run

### Try it safely (temporary)
Open PowerShell in the folder containing `volatile.exe` and run:

```powershell
.\volatile.exe --try
```

- Runs safely alongside your native Windows 11 taskbar without hiding it, reserving conflicting work-area space, or capturing global hotkeys.
- To run **normal mode** (hides Explorer's native taskbar and registers an `AppBar` work-area reservation on the selected edge, guarded by persistent crash recovery), run `.\volatile.exe` without `--try`. Run `.\volatile.exe --restore` at any time to immediately show Explorer's taskbar and clear any crash-guard block.

### Basic controls
- **Left-click** taskbar icons (activates, restores, minimizes, or launches), **Start**, **Search**, **Widgets**, **Quick Settings**, **Clipboard**, **Clock**, or the **Dynamic Pill**.
- **Right-click** an app button to **pin / unpin** it (persisted to `%APPDATA%\VOLATILE\config.toml`).
- **Right-click** anywhere else on the bar to open **Settings** (all 15 pages save live to `%APPDATA%\VOLATILE\config.toml`, including switching between `Bottom`, `Top`, `Left`, and `Right` under **Layout**).
- **Scroll wheel** over the bar or Quick Settings adjusts master Windows volume.
- **Press `Esc`** once to close an open popup; **press `Esc`** again to exit VOLATILE.

### Auto-start at Windows sign-in (optional)
To launch VOLATILE automatically whenever you sign in (no admin rights required):

```powershell
$wsh = New-Object -ComObject WScript.Shell
$sc = $wsh.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Startup\VOLATILE.lnk")
$sc.TargetPath = "$env:LOCALAPPDATA\VOLATILE\bin\volatile.exe"
$sc.WorkingDirectory = "$env:LOCALAPPDATA\VOLATILE\bin"
$sc.Arguments = "--try"
$sc.Save()
```

### Restore & Uninstall (revert to Windows 11 taskbar)
VOLATILE never patches Explorer, injects DLLs, or edits taskbar registry keys.

1. Exit normally by pressing **`Esc`** on the bar (or run `taskkill /F /IM volatile.exe`).
2. Run restore to ensure the native taskbar is shown and clear the crash guard:
   ```powershell
   .\volatile.exe --restore
   ```
   *(Emergency fallback: press **`Ctrl+Shift+Esc`** → **Task Manager** → end `volatile.exe` → right-click **Windows Explorer** → **Restart**.)*
3. To uninstall completely (removing auto-start and saved data):
   ```powershell
   Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Startup\VOLATILE.lnk" -ErrorAction SilentlyContinue
   Remove-Item "$env:APPDATA\VOLATILE" -Recurse -Force -ErrorAction SilentlyContinue
   Remove-Item "$env:LOCALAPPDATA\VOLATILE" -Recurse -Force -ErrorAction SilentlyContinue
   ```

### Data & config locations
- Configuration: `%APPDATA%\VOLATILE\config.toml`
- Logs: `%LOCALAPPDATA%\VOLATILE\logs`
- Recovery state: `%LOCALAPPDATA%\VOLATILE\recovery.json`
- Encrypted clipboard history (DPAPI): `%LOCALAPPDATA%\VOLATILE\clipboard.enc`
- To-dos / stash: `%LOCALAPPDATA%\VOLATILE\stash.json`

---

## Build from Source

Requirements: Windows 11, [Rust stable](https://rustup.rs/) (`x86_64-pc-windows-msvc`), and Visual Studio Build Tools (C++ workload + Windows SDK).

```powershell
git clone https://github.com/tusharmallick/volatile.git
cd volatile

cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p automata-shell --profile fast   # outputs target\fast\volatile.exe
cargo build -p automata-shell --release        # outputs target\release\volatile.exe
```

### Offline visual preview renders
```powershell
target\fast\volatile.exe --render bar out.png
target\fast\volatile.exe --render bar out-light.png light
target\fast\volatile.exe --render bar out-ar.png ar
target\fast\volatile.exe --render start start.png
target\fast\volatile.exe --render widgets widgets.png
target\fast\volatile.exe --render quick-settings quick-settings.png
target\fast\volatile.exe --render clock clock.png
target\fast\volatile.exe --render clipboard clipboard.png
target\fast\volatile.exe --render settings-look look.png
```

---

## Six-crate architecture

- `crates/automata-motion` — Windows-independent spring physics, easing curves, cubic Bezier solver, wave generators, transitions, and reduced-motion / instant-mode policy (`#![forbid(unsafe_code)]`).
- `crates/automata-shapes` — Windows-independent geometry, edge orientation, corner radii, `BorderSpec`, `ShadowSpec`, 9-grid metrics, RGB/RGBA/HSL/HSV conversions, WCAG contrast, readable accent extraction, premultiplied BGRA, and High Contrast palettes (`#![forbid(unsafe_code)]`).
- `crates/automata-core` — Windows-independent TOML/JSON configuration (with lenient parsing, migration, `repair()`, `reset()`, unknown-key preservation), settings catalog completeness, zero-dependency RSS 2.0 / Atom parser, zero-dependency QR code encoder, natural-language event/timer parsers, calculator & date math, fuzzy search, app grouping, `split_windows`, `next_audio_device`, `smart_reveal`, call-app detection, secret detection, 6 style presets, profile manager, 16 built-in stickers + CRUD/repair, Gregorian & tabular Hijri calendar, and 40-language localization (`#![forbid(unsafe_code)]`).
- `crates/automata-platform` — Isolated Win32/WinRT integration: paths, crash guard & recovery, native taskbar restore/hide, AppBar work-area reservation, GDI `BitBlt` snapshots + clipboard copy/read/write, DPAPI clipboard store, minute-aligned `GetLocalTime` clock, out-of-context `SetWinEventHook` watcher, tablet posture / theme / High Contrast / accent / lock keys, Core Audio volume & per-app sessions, network status, documented `IVirtualDesktopManager`, HTTPS-only WinHTTP client, `Windows.Media.Ocr`, global hotkeys, and dual-window per-pixel-alpha `UpdateLayeredWindow` overlay host.
- `crates/automata-compose` — Single-property-set glass styling, documented backdrop fallbacks, premultiplied BGRA 9-grid shadow brush rasterizer, DWM window thumbnails with device-loss recovery, Direct2D/DirectWrite device management, and cached Uniscribe/GDI UTF-8 text mask rasterization (supporting Arabic/RTL, CJK, and Segoe UI).
- `crates/automata-shell` — `volatile.exe` (`#![forbid(unsafe_code)]`): CLI (`--try`, `--restore`, `--render`), shared multi-edge layout engine with RTL mirroring and truncation reporting, visibility-gated job scheduler, `automata-motion` animator, interactive popups, zero-dependency PNG encoder, offline renderer, and live layered overlay runner.

## Dependencies

Strictly pinned:
- `serde = "=1.0.230"`
- `serde_json = "=1.0.157"`
- `toml = "=1.2.3"`
- `windows = "=0.62.2"`
- `winresource = "=0.1.34"` (build-dependency of `automata-shell` for PE metadata and Per-Monitor V2 DPI manifest)

Static CRT (`+crt-static`) is enabled in `.cargo/config.toml`; `volatile.exe` links only native Windows system DLLs (no `vcruntime140.dll`).

## License

MIT — see [LICENSE](LICENSE).
