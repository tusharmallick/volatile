//! Native Win32 window enumeration, monitor enumeration, activation,
//! minimize/close, fullscreen/game detection, call-app focus, and safe URI launch.

use automata_core::{WindowInfo, detect_call_app, is_valid_http_url, resolve_app_identity};
use automata_shapes::Rect;
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, PROPERTYKEY, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HDC, HMONITOR,
    MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, EnumWindows, GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE,
    GWL_STYLE, GetClassLongPtrW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG,
    ICON_SMALL, IsIconic, IsWindowVisible, IsZoomed, PostMessageW, SMTO_ABORTIFHUNG, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, WM_CLOSE,
    WM_GETICON, WS_EX_TOOLWINDOW, WS_VISIBLE,
};
use windows::core::{BOOL, GUID, HSTRING, PWSTR, w};

const MONITORINFOF_PRIMARY: u32 = 1;

// PKEY_AppUserModel_ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C_2855_9F79_4B39_A8D0_E1D4_2DE1_D5F3),
    pid: 5,
};

/// Physical monitor descriptor returned by [`enumerate_monitors`].
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorDescriptor {
    pub id: String,
    pub is_primary: bool,
    pub bounds: Rect,
    pub work_area: Rect,
    /// Per-monitor DPI scale factor (`1.0` at 96 DPI, `1.25` at 120 DPI, `1.5` at 144 DPI, etc.).
    pub dpi_scale: f32,
}

/// Keeps a taskbar rectangle safely inside the nearest available monitor so
/// disconnect, resolution changes, or sleep/wake can never strand VOLATILE off-screen.
pub fn clamp_rect_to_monitors(rect: Rect, monitors: &[MonitorDescriptor]) -> Rect {
    let Some(target) = monitors
        .iter()
        .find(|m| m.bounds.intersection(rect).is_some())
        .or_else(|| monitors.iter().find(|m| m.is_primary))
        .or_else(|| monitors.first())
    else {
        return rect;
    };
    let b = target.bounds;
    let w = rect.width.min(b.width).max(1.0);
    let h = rect.height.min(b.height).max(1.0);
    let x = rect.x.clamp(b.left(), (b.right() - w).max(b.left()));
    let y = rect.y.clamp(b.top(), (b.bottom() - h).max(b.top()));
    Rect::new(x, y, w, h)
}

/// Enumerates connected displays.
pub fn enumerate_monitors() -> Vec<MonitorDescriptor> {
    let mut monitors: Vec<MonitorDescriptor> = Vec::new();
    unsafe extern "system" fn cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let out = unsafe { &mut *(data.0 as *mut Vec<MonitorDescriptor>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, (&mut info as *mut MONITORINFOEXW).cast()) }.as_bool() {
            let len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let id = String::from_utf16_lossy(&info.szDevice[..len]);
            let r = info.monitorInfo.rcMonitor;
            let w = info.monitorInfo.rcWork;
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            let dpi_scale =
                if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
                    .is_ok()
                    && dpi_x >= 72
                {
                    (dpi_x as f32 / 96.0).clamp(0.75, 4.0)
                } else {
                    1.0
                };
            out.push(MonitorDescriptor {
                id,
                is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
                bounds: Rect::from_ltrb(
                    r.left as f32,
                    r.top as f32,
                    r.right as f32,
                    r.bottom as f32,
                ),
                work_area: Rect::from_ltrb(
                    w.left as f32,
                    w.top as f32,
                    w.right as f32,
                    w.bottom as f32,
                ),
                dpi_scale,
            });
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM((&mut monitors as *mut Vec<MonitorDescriptor>) as isize),
        );
    }
    monitors
}

/// Enumerates visible, non-cloaked top-level application windows.
pub fn enumerate_windows() -> Vec<WindowInfo> {
    let monitors = enumerate_monitors();
    let fg = unsafe { GetForegroundWindow() };
    let mut ctx = EnumCtx {
        monitors: &monitors,
        fg,
        list: Vec::new(),
    };

    unsafe extern "system" fn enum_cb(hwnd: HWND, data: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(data.0 as *mut EnumCtx<'_>) };
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (style & WS_VISIBLE.0) == 0 || (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
                return BOOL(1);
            }
            if GetWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::GW_OWNER)
                .is_ok_and(|o| !o.is_invalid())
            {
                return BOOL(1);
            }
            // Skip DWM-cloaked UWP/other-desktop windows.
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            if cloaked != 0 {
                return BOOL(1);
            }

            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; title_len as usize + 1];
            let read = GetWindowTextW(hwnd, &mut buf);
            let title = String::from_utf16_lossy(&buf[..read.max(0) as usize]);

            let (exe_path, exe_name) = query_process_exe_path_and_name(hwnd);
            // Exclude VOLATILE's own overlay windows from the taskbar app list.
            if exe_name.eq_ignore_ascii_case("volatile.exe") {
                return BOOL(1);
            }
            let window_class = query_window_class(hwnd);
            // Skip Explorer's desktop shell surface and native taskbar strips.
            if matches!(
                window_class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return BOOL(1);
            }
            let aumid = query_window_aumid(hwnd);
            let app_id = resolve_app_identity(
                aumid.as_deref(),
                exe_path.as_deref(),
                &exe_name,
                &window_class,
                hwnd.0 as u64,
            );

            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut minfo = MONITORINFOEXW::default();
            minfo.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            let (mon_id, is_fullscreen) =
                if GetMonitorInfoW(hmon, (&mut minfo as *mut MONITORINFOEXW).cast()).as_bool() {
                    let len = minfo
                        .szDevice
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(minfo.szDevice.len());
                    let mid = String::from_utf16_lossy(&minfo.szDevice[..len]);
                    let mr = minfo.monitorInfo.rcMonitor;
                    let fs = rc.left <= mr.left
                        && rc.top <= mr.top
                        && rc.right >= mr.right
                        && rc.bottom >= mr.bottom;
                    (mid, fs)
                } else {
                    let fallback = ctx
                        .monitors
                        .first()
                        .map(|m| m.id.clone())
                        .unwrap_or_else(|| "primary".to_string());
                    (fallback, false)
                };

            ctx.list.push(WindowInfo {
                hwnd: hwnd.0 as u64,
                app_id,
                title,
                exe_name,
                monitor_id: mon_id,
                desktop_index: 0,
                minimized: IsIconic(hwnd).as_bool(),
                maximized: IsZoomed(hwnd).as_bool(),
                fullscreen: is_fullscreen,
                active: hwnd == ctx.fg,
                flashing: false,
            });
        }
        BOOL(1)
    }

    struct EnumCtx<'a> {
        monitors: &'a [MonitorDescriptor],
        fg: HWND,
        list: Vec<WindowInfo>,
    }

    unsafe {
        let _ = EnumWindows(
            Some(enum_cb),
            LPARAM((&mut ctx as *mut EnumCtx<'_>) as isize),
        );
    }
    ctx.list
}

/// Detects whether a fullscreen non-shell window is currently in the foreground
/// (practical fullscreen/game heuristic).
pub fn is_foreground_fullscreen() -> bool {
    let windows = enumerate_windows();
    windows.iter().any(|w| {
        w.active
            && w.fullscreen
            && !w.exe_name.eq_ignore_ascii_case("explorer.exe")
            && !w.exe_name.eq_ignore_ascii_case("volatile.exe")
    })
}

/// Activates and restores a target window by raw HWND value.
pub fn activate_window(hwnd_raw: u64) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn minimize_window(hwnd_raw: u64) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
}

pub fn close_window(hwnd_raw: u64) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    unsafe {
        let _ = PostMessageW(
            Some(hwnd),
            WM_CLOSE,
            windows::Win32::Foundation::WPARAM(0),
            LPARAM(0),
        );
    }
}

/// Finds the first running supported call application and activates it.
/// Returns the matched window title if one was brought forward.
pub fn bring_call_app_forward(windows: &[WindowInfo]) -> Option<String> {
    for w in windows {
        if detect_call_app(&w.exe_name, &w.title).is_some() {
            activate_window(w.hwnd);
            return Some(w.title.clone());
        }
    }
    None
}

/// Opens an approved `https://`, `http://`, or `ms-settings:` URI via ShellExecuteW.
pub fn open_safe_uri(uri: &str) -> Result<(), String> {
    let trimmed = uri.trim();
    let allowed =
        is_valid_http_url(trimmed) || trimmed.to_ascii_lowercase().starts_with("ms-settings:");
    if !allowed {
        return Err(format!("Blocked unsupported URI scheme: {trimmed}"));
    }
    let wide = HSTRING::from(trimmed);
    let res = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOW) };
    if (res.0 as isize) <= 32 {
        Err(format!("ShellExecuteW failed with code {}", res.0 as isize))
    } else {
        Ok(())
    }
}

pub fn open_cast_settings() -> Result<(), String> {
    open_safe_uri("ms-settings:connecteddevices")
}

pub fn open_sound_settings() -> Result<(), String> {
    open_safe_uri("ms-settings:sound")
}

pub fn open_network_settings(page: &str) -> Result<(), String> {
    match page {
        "wifi" => open_safe_uri("ms-settings:network-wifi"),
        "bluetooth" => open_safe_uri("ms-settings:bluetooth"),
        "vpn" => open_safe_uri("ms-settings:network-vpn"),
        "hotspot" => open_safe_uri("ms-settings:network-mobilehotspot"),
        "airplane" => open_safe_uri("ms-settings:network-airplanemode"),
        "nightlight" => open_safe_uri("ms-settings:nightlight"),
        "power" => open_safe_uri("ms-settings:powersleep"),
        _ => open_safe_uri("ms-settings:network"),
    }
}

/// Safely launches an allowlisted shell app name, trusted Start Menu `.lnk`
/// shortcut, `shell:AppsFolder\<id>` UWP target, `ms-settings:` URI, or an
/// existing local `.exe` path. Rejects arbitrary scripts or unsafe URI schemes.
pub fn launch_app(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Empty launch target".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("ms-settings:") || is_valid_http_url(trimmed) {
        return open_safe_uri(trimmed);
    }
    let allowlisted_exe = matches!(
        lower.as_str(),
        "explorer.exe"
            | "wt.exe"
            | "msedge.exe"
            | "brave.exe"
            | "chrome.exe"
            | "firefox.exe"
            | "calc.exe"
            | "notepad.exe"
            | "taskmgr.exe"
    );
    let path = std::path::Path::new(trimmed);
    let existing_exe = lower.ends_with(".exe") && path.exists();
    let trusted_lnk = crate::start_apps::is_trusted_start_shortcut(path);
    let safe_uwp = crate::start_apps::is_safe_apps_folder_uri(trimmed);
    if !allowlisted_exe && !existing_exe && !trusted_lnk && !safe_uwp {
        return Err(format!("Blocked non-allowlisted launch target: {trimmed}"));
    }
    let wide = HSTRING::from(trimmed);
    let res = unsafe { ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOW) };
    if (res.0 as isize) <= 32 {
        Err(format!("ShellExecuteW failed with code {}", res.0 as isize))
    } else {
        Ok(())
    }
}

/// Returns the owning process creation time (`FILETIME` 100ns ticks) for `hwnd`,
/// or `0` if unavailable. Used at startup to sort running windows by launch order
/// rather than Z-order.
pub fn query_process_creation_time(hwnd_raw: u64) -> u64 {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return 0;
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok {
            ((created.dwHighDateTime as u64) << 32) | (created.dwLowDateTime as u64)
        } else {
            0
        }
    }
}

/// Queries the executable full path and base name for `hwnd`'s process.
pub fn query_process_exe_path_for_hwnd(hwnd_raw: u64) -> Option<String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    query_process_exe_path_and_name(hwnd).0
}

fn query_process_exe_path_and_name(hwnd: HWND) -> (Option<String>, String) {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return (None, String::new());
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, String::new());
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if res.is_ok() && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            let name = full.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            return (Some(full), name);
        }
    }
    (None, String::new())
}

fn query_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

fn query_window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let mut prop = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let raw_s = prop.to_string();
        let _ = PropVariantClear(&mut prop);
        let trimmed = raw_s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

/// Extracts an application's native Win32 icon as straight RGBA8 pixels
/// (`width * height * 4`). Tries `WM_GETICON` (`ICON_BIG`/`ICON_SMALL`),
/// `GetClassLongPtrW`, and finally `SHGetFileInfoW` on the executable path.
pub fn extract_window_icon_rgba(
    hwnd_raw: u64,
    exe_path: Option<&str>,
    size_px: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    let dim = size_px.clamp(16, 64) as i32;
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut owned_icon = false;
    let mut hicon = HICON::default();

    if hwnd_raw != 0 {
        unsafe {
            let mut result: usize = 0;
            let _ = SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                windows::Win32::Foundation::WPARAM(ICON_BIG as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut result),
            );
            if result != 0 {
                hicon = HICON(result as *mut core::ffi::c_void);
            }
            if hicon.is_invalid() {
                result = 0;
                let _ = SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    windows::Win32::Foundation::WPARAM(ICON_SMALL as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    50,
                    Some(&mut result),
                );
                if result != 0 {
                    hicon = HICON(result as *mut core::ffi::c_void);
                }
            }
            if hicon.is_invalid() {
                let cls_big = GetClassLongPtrW(hwnd, GCLP_HICON);
                if cls_big != 0 {
                    hicon = HICON(cls_big as *mut core::ffi::c_void);
                } else {
                    let cls_sm = GetClassLongPtrW(hwnd, GCLP_HICONSM);
                    if cls_sm != 0 {
                        hicon = HICON(cls_sm as *mut core::ffi::c_void);
                    }
                }
            }
        }
    }

    if hicon.is_invalid()
        && let Some(path) = exe_path
        && !path.is_empty()
    {
        let mut sfi = SHFILEINFOW::default();
        let wide = HSTRING::from(path);
        let ok = unsafe {
            SHGetFileInfoW(
                &wide,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ok != 0 && !sfi.hIcon.is_invalid() {
            hicon = sfi.hIcon;
            owned_icon = true;
        }
    }

    if hicon.is_invalid() {
        return None;
    }

    let rendered = unsafe { rasterize_hicon_rgba(hicon, dim) };
    if owned_icon {
        unsafe {
            let _ = DestroyIcon(hicon);
        }
    }
    rendered
}

unsafe fn rasterize_hicon_rgba(hicon: HICON, dim: i32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: dim,
                biHeight: -dim, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        };
        let old = SelectObject(mem_dc, dib.into());
        let byte_len = (dim as usize) * (dim as usize) * 4;
        std::ptr::write_bytes(bits as *mut u8, 0, byte_len);

        let drawn = DrawIconEx(mem_dc, 0, 0, hicon, dim, dim, 0, None, DI_NORMAL).is_ok();
        let out = if drawn {
            let raw = std::slice::from_raw_parts(bits as *const u8, byte_len);
            let mut rgba = Vec::with_capacity(byte_len);
            let mut any_nonzero_alpha = false;
            for px in raw.as_chunks::<4>().0 {
                if px[3] != 0 {
                    any_nonzero_alpha = true;
                }
                rgba.push(px[2]); // R
                rgba.push(px[1]); // G
                rgba.push(px[0]); // B
                rgba.push(px[3]); // A
            }
            // Legacy 1-bit masked icons draw RGB with alpha=0; recover opaque pixels safely.
            if !any_nonzero_alpha {
                for px in rgba.as_chunks_mut::<4>().0 {
                    if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                        px[3] = 255;
                    }
                }
            }
            let has_pixels = rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0);
            if has_pixels {
                Some((dim as u32, dim as u32, rgba))
            } else {
                None
            }
        } else {
            None
        };

        SelectObject(mem_dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        out
    }
}
