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

## Safety & Isolation Model

- **Zero code injection**: Never injects DLLs, patches Explorer, or hooks foreign processes.
- **Unsafe isolation**: OS API `unsafe` code is confined to `automata-platform` and graphics/COM `unsafe` code to `automata-compose`. `automata-motion`, `automata-shapes`, `automata-core`, and `automata-shell` enforce `#![forbid(unsafe_code)]`.
- **Crash protection**: `RecoveryState` (`%LOCALAPPDATA%\VOLATILE\recovery.json`) tracks unclean exits. After repeated rapid crashes inside the configured window, `auto_hide_blocked` stops VOLATILE from hiding Explorer's taskbar automatically. `--restore` always shows `Shell_TrayWnd` and `Shell_SecondaryTrayWnd` and resets the guard.
- **Safe mode (`--try`)**: Runs a translucent layered overlay without hiding Explorer's taskbar, reserving conflicting AppBar space, or registering global hotkeys.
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
