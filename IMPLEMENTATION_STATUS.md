# VOLATILE Implementation Status

Last updated: 2026-12-29

## Workspace Path Note

Active workspace root: `C:\Users\tusha\Downloads\Project_Automata\volatile` (sibling project `youtube_automata` under `Project_Automata` was left untouched).

## Compilation & Verification Status

- Toolchain: `rustc 1.101.0` / `cargo 1.101.0` (`x86_64-pc-windows-msvc`), Windows SDK `10.0.26100.0`, VS 18 BuildTools (`14.52.37025`).
- `cargo test --workspace`: **38 passed, 0 failed** (`automata-motion` 9, `automata-shapes` 6, `automata-core` 8, `automata-platform` 4, `automata-compose` 4, `automata-shell` 7).
- `cargo build -p automata-shell --profile fast`: **OK** (`target\fast\volatile.exe`, ~1.98 MB, static CRT — verified via `dumpbin /dependents`: zero `vcruntime140.dll` dependency).
- ARM64 target (`aarch64-pc-windows-msvc`): **CI build & strict `clippy -D warnings` verified** in GitHub Actions run `#1` (commit `4a9132f`, 3m 42s total; artifact `volatile-aarch64-pc-windows-msvc` 621 KB alongside `volatile-x86_64-pc-windows-msvc` 679 KB and `volatile-renders-x64` 115 KB). ARM64 *runtime tests* remain unrun because the CI runner is x64 and the local ARM64 target stdlib is not installed.
- Offline visual renders verified by visual inspection: `out.png`, `out-light.png`, `out-ar.png` (real shaped Arabic RTL via GDI/Uniscribe), `look.png` (Settings -> Appearance), `widgets.png`, `quick-settings.png`, `clock.png`.

## Completed Features

- Six-crate Cargo workspace (`automata-motion`, `automata-shapes`, `automata-core`, `automata-platform`, `automata-compose`, `automata-shell`) with `volatile.exe` binary output, PE metadata, and Per-Monitor V2 manifest.
- **automata-motion**: spring physics (snappy/gentle/bouncy/stiff/reduced), 30+ easings + Newton-Raphson/bisection cubic Bezier, lerp/damp/angle helpers, waves/edge glow/stagger, cancellable tracks with delay/repeat/ping-pong, hover/press/emerge/sink/reveal/conceal transitions, reduced-motion & instant modes.
- **automata-shapes**: `Point`, `Size`, `Rect`, `Insets`, `Edge`, `CornerRadii`, `BorderSpec`, `ShadowSpec` (strength, roundness, spread 25–220%, offset -100–250%, Black/Accent/Custom, glow) + 9-grid metrics, RGB/RGBA/HSL/HSV, hex parsing, premultiplied BGRA, WCAG contrast, readable accent extraction, Dark/Light/High Contrast palettes.
- **automata-core**: TOML/JSON config with scalar-before-table ordering, lenient per-key recovery, `repair()`, `reset(keys)`, schema migration, unknown-key preservation; 15-page settings catalog with automated completeness test; zero-dep RSS 2.0/Atom parser with HTTP(S) validation, CDATA, entity decoding, date shortening; zero-dep QR code encoder (Byte mode, Level M, Versions 1..=10); natural-language timer & event parsers; math & date-math calculator; fuzzy search & ranking; app grouping, `split_windows`, `next_audio_device`, `should_smart_reveal`, call-app detection, desktop color tags, secret detector; 6 style presets preserving pins & zone order; `ProfileManager` with previous-profile restore; 16 built-in stickers + CRUD/repair; Gregorian & tabular Hijri calendars; localization engine with CLDR-style plural rules, `@meta` date/time/RTL rules, English fallback, and 40 complete `src/lang/*.txt` catalogs verified by automated tests.
- **automata-platform**: AppPaths, `RecoveryState` crash guard, native taskbar restore/hide, `EnumWindows`/`EnumDisplayMonitors`/activate/minimize/close/fullscreen detection/call-app focus/safe URI & allowlisted app launch (`launch_app`), `AppBarRegistration` (all 4 edges), GDI `BitBlt` window snapshot + clipboard `CF_DIB` copy + on-demand Unicode clipboard read/write (`read_clipboard_text`, `write_clipboard_text`), DPAPI `CryptProtectData`/`CryptUnprotectData` + encrypted `ClipboardStore` with secret skipping, minute-aligned `LocalClockSnapshot` (`GetLocalTime`), out-of-context `WinEventWatcher` (`SetWinEventHook`), tablet posture (`SM_DIGITIZER`/`SM_CONVERTIBLESLATEMODE`), lock keys, system theme, Windows accent, High Contrast palette, reduced-motion query, Core Audio output enumeration + master volume/mute + per-app session mixer, `NetworkInformation` connectivity snapshot, documented `IVirtualDesktopManager` queries, HTTPS-only WinHTTP client, `Windows.Media.Ocr` wrapper, global hotkey RAII wrapper, and dual-window `UpdateLayeredWindow` overlay host (dock bar + interactive popup, minute-aligned clock timer, coalesced WinEvent debounce timer, idle-off 16ms animation timer).
- **automata-compose**: `GlassPropertySet` expression-coupled opacity model, honest `resolve_backdrop_mode` fallbacks, premultiplied BGRA 9-grid shadow texture builder, DWM thumbnail RAII manager with device-loss detection & auto-recreation, Direct2D/DirectWrite factory wrapper with device-loss recreation, DWM window backdrop attributes, and GDI/Uniscribe UTF-8/RTL text alpha mask rasterization.
- **automata-shell**: `--try`, `--restore`, `--render <view> <out.png> [light] [rtl] [lang]`, `--help`, `--version`; pure layout engine tested across all 4 screen edges & 4 resolutions (1280×720 to 3840×2160) + RTL mirroring; visibility-gated `jobs::active_jobs` (zero idle polling + calm mode); zero-dep deterministic PNG encoder; `ShellAnimator` (`automata-motion` hover/press springs + popup reveal/conceal transitions, idle-off when settled, reduced/instant motion support); live interactive dual-window overlay (`--try`) with minute-aligned clock, coalesced `SetWinEventHook` window refresh, and interactive popups for **Start** (live keyboard search, calculator, date math, natural-language timers, fuzzy app launch), **Widgets** (live Hijri option + interactive persisted to-dos), **Quick Settings** (live Core Audio volume slider/mute, scroll-wheel volume, real network status, live Dark/Light & calm-mode toggles, `ms-settings:` launchers), **Clock** (live month calendar, prev/next month, active timer clear), **Clipboard** (on-demand read, secret skipping, DPAPI persistence, click-to-copy, clear, inline QR code rendering), and **Settings** (all 15 pages editable live: toggles, sliders, enum cycles, `Reset` button, atomic `%APPDATA%\VOLATILE\config.toml` persistence).

## Partially Completed Features

- **40 language catalogs**: All 40 catalogs pass completeness, `@meta`, RTL, and plural-rule validation. Major languages (`en`, `ar`, `fa`, `he`, `ur`, `es`, `fr`, `de`, `it`, `pt`, `pt-br`, `nl`, `pl`, `ru`, `uk`, `tr`, `ja`, `ko`, `zh-cn`, `zh-tw`, `hi`, etc.) include localized core UI keys, while secondary keys still fall back to English strings inside those draft catalogs and need native-speaker translation review.
- **System tray & WinRT Toast notifications**: Platform foundation exists; live `Shell_NotifyIconW` tray icon hosting, tray pinning/ordering/overflow UI, and Toast listener integration remain to be wired.
- **Inline text editing inside Settings**: Booleans, sliders, enum cycles, language cycling, and page Reset are interactive and persisted live; arbitrary free-form string/hex editing boxes inside Settings and Start folder creation remain planned.

## Unimplemented Features

- Interactive drag-and-drop (reordering pinned apps, zones, stickers, file drop onto apps, Recycle Bin drop, shelf stash UI, dragging live preview to another monitor).
- Expandable 2×2 app folder stack popovers and inline rename UI.
- Live DWM preview hover popup window and media session (SMTC) binding.
- Live settings editor controls wired to hot-reload and persist `%APPDATA%\VOLATILE\config.toml`.
- Live auto-hide animation loop driven by `automata-motion` springs and `automata-core::should_smart_reveal`.
- Full Windows UI Automation provider (`IRawElementProviderSimple` / `UIA` tree export).
- Live RSS feed fetch UI, weather provider integration, screen-time tracker, and focus/timer/stopwatch active counters.
- Live `Win+V` clipboard popup, OCR action UI, and QR display popup.
- Full `aarch64-pc-windows-msvc` ARM64 cross-compile and verification.
- Multi-monitor independent overlay instances (one overlay per enabled monitor).

## Known Limitations

- Windows does not expose a documented public API for changing the default audio output device (`ms-settings:sound` is opened instead).
- Windows only documents `IVirtualDesktopManager` for current-desktop check and GUID lookup (no undocumented `IVirtualDesktopManagerInternal` calls are made).
- `automata-platform::audio::enumerate_output_devices` currently uses fallback labels (`Output Device N`); reading friendly endpoint names requires `IPropertyStore` + `PKEY_Device_FriendlyName`.
- Local builds permanently enforce `advanced.updater_disabled = true`.

## Next Recommended Implementation Step

1. Add live drag-and-drop (pinned app reorder, zone reorder, file drop onto apps, Recycle Bin drop), expandable 2×2 app folder stacks, and live DWM hover thumbnail previews.
2. Add inline text/hex editing fields in Settings + live OCR action button on Clipboard image/snapshot items.
3. Add multi-monitor independent overlay windows (one overlay per enabled display) and full Windows UI Automation provider.
4. Expand native translations in `src/lang/*.txt` beyond core keys.
