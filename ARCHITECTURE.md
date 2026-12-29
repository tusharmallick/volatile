# VOLATILE Architecture

## Crate Dependency Graph

```text
automata-motion   (pure Rust, #![forbid(unsafe_code)])
automata-shapes   (pure Rust, #![forbid(unsafe_code)])
automata-core     -> automata-shapes (pure Rust, #![forbid(unsafe_code)])
automata-platform -> automata-core, automata-shapes (Win32/WinRT unsafe boundary)
automata-compose  -> automata-core, automata-shapes (Direct2D/DirectWrite/DWM/GDI boundary)
automata-shell    -> all 5 crates (#![forbid(unsafe_code)], produces volatile.exe)
```

## Zero-Cost & Dependency Policy

- **Zero paid APIs / cloud services**: No OpenAI/Gemini/Claude/weather/news APIs, no API keys, no telemetry, no Electron/WebView2. Only native Win32/WinRT APIs, offline Rust libraries, and optional explicit HTTPS-only user feeds (`WINHTTP_FLAG_SECURE`).
- **Trimmed workspace dependencies**: Strictly 6 crates with `serde = "=1.0.230"`, `serde_json = "=1.0.157"`, `toml = "=1.2.3"`, `windows = "=0.62.2"`, and build-dep `winresource = "=0.1.34"`. Unused `UI_Composition` and `UI_Composition_Desktop` features were removed from `automata-compose`. `automata-platform` enables only required features including `Win32_Storage_FileSystem` (`SHGetFileInfoW`) and `Win32_UI_Shell_PropertiesSystem` (`PKEY_AppUserModel_ID`).

## Safety & Isolation Model

- **Zero code injection**: Never injects DLLs, patches Explorer, or hooks foreign processes.
- **Unsafe isolation**: OS API `unsafe` code is confined to `automata-platform` and graphics/COM `unsafe` code to `automata-compose`. `automata-motion`, `automata-shapes`, `automata-core`, and `automata-shell` enforce `#![forbid(unsafe_code)]`.
- **Crash protection**: `RecoveryState` (`%LOCALAPPDATA%\VOLATILE\recovery.json`) records `native_taskbar_hidden = true` and `appbar_registered = true` *before* hiding Explorer's taskbar in normal mode. After repeated rapid crashes inside the configured window, `auto_hide_blocked` stops VOLATILE from hiding Explorer's taskbar automatically. `--restore` always shows `Shell_TrayWnd` and `Shell_SecondaryTrayWnd` and resets the guard.
- **Safe mode (`--try`)**: Runs a translucent layered overlay without hiding Explorer's taskbar, registering an AppBar work-area reservation, or registering global hotkeys.
- **Normal mode**: Hides Explorer's native taskbars and registers an `AppBarRegistration` work-area edge reservation via `run_layered_overlay_with_appbar`, re-applying cleanly on `ExplorerRestarted` and `DisplayChanged`, and restoring Explorer on exit.
- **Application identity & icon extraction**: Uses multi-signal `resolve_app_identity` (`AppUserModelID` → normalized full exe path + class for generic hosts → `exe+class` → `class` → `hwnd`) and extracts native Win32 icons strictly on demand (startup + debounced `WinEventWatcher` notifications) into a bounded 128-entry RGBA8 cache.
- **Monitor safety**: Scales bar geometry with `GetDpiForMonitor` (`MDT_EFFECTIVE_DPI`) and clamps overlay coordinates with `clamp_rect_to_monitors` so disconnects or sleep/wake cannot strand VOLATILE off-screen.
- **Clipboard encryption**: When `clipboard.encrypt_at_rest = true`, `ClipboardStore` encrypts via Windows DPAPI (`CryptProtectData`) before disk writes and refuses plaintext persistence. Secret/API-key patterns are skipped before storage.
- **Network safety**: `automata-platform::https_get` strictly enforces HTTPS via WinHTTP (`WINHTTP_FLAG_SECURE`), explicit timeouts, and a 2 MiB cap. `automata-core::feed` rejects non-HTTP(S) schemes in feeds and search/sticker URLs.

## Glass Rendering Pipeline

1. `Shadow` — premultiplied BGRA 9-grid rounded-box shadow/glow brush (`build_shadow_nine_grid_bgra`).
2. `Backdrop` — resolved honestly (`Live`, `Acrylic`, `Mica`, `Wallpaper`, `Solid`) with documented fallback reason when unsupported.
3. `Tint` — `surface_color` modulated by `props.tint_alpha = master_opacity * tint_strength`.
4. `Veil` — smooth vertical SDF-clipped top specular highlight fading cleanly to transparent.
5. `Rim` — border stroke (`Off`, `Normal`, `Clear`, `0.5..=3.0 px`).
6. `ClippedContent` & `UnclippedAbove` — icons, indicators, badges, text masks (GDI `DrawTextW`/Uniscribe with `DT_RTLREADING` for Arabic/Persian/Hebrew/Urdu, Segoe UI for Latin, and 5×7 fallback).

## Documented Windows API Limitations

- **Default audio output switching**: Windows offers no documented public Win32 API (`IPolicyConfig` is undocumented). Quick Settings exposes `ms-settings:sound` cleanly.
- **Virtual desktop enumeration/creation/renaming**: Only `IVirtualDesktopManager` is documented (desktop affinity check and desktop GUID lookup). VOLATILE avoids undocumented `IVirtualDesktopManagerInternal` GUIDs that break across Windows 11 builds.
- **Direct toggles for VPN / Hotspot / Airplane / Night Light / DDC brightness**: Exposes live `NetworkInformation` connectivity status and launches corresponding `ms-settings:` pages honestly where Windows restricts direct third-party toggling.
- **Hijri calendar**: Uses the standard tabular civil Islamic calendar approximation (may differ from observational moon sighting by ±1 day).
