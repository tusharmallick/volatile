//! Native Win32 window enumeration, monitor enumeration, activation,
//! minimize/close, fullscreen/game detection, call-app focus, and safe URI launch.

use automata_core::{WindowInfo, detect_call_app, is_valid_http_url};
use automata_shapes::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, IsZoomed, PostMessageW, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SetForegroundWindow,
    ShowWindow, WM_CLOSE, WS_EX_TOOLWINDOW, WS_VISIBLE,
};
use windows::core::{BOOL, HSTRING, PWSTR, w};

const MONITORINFOF_PRIMARY: u32 = 1;

/// Physical monitor descriptor returned by [`enumerate_monitors`].
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorDescriptor {
    pub id: String,
    pub is_primary: bool,
    pub bounds: Rect,
    pub work_area: Rect,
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

            let exe_name = query_process_exe_name(hwnd).unwrap_or_default();
            let app_id = if exe_name.is_empty() {
                format!("hwnd-{}", hwnd.0 as usize)
            } else {
                exe_name.to_ascii_lowercase()
            };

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

/// Safely launches an allowlisted shell app name (`explorer.exe`, `wt.exe`,
/// `msedge.exe`, `calc.exe`, `notepad.exe`), `ms-settings:` URI, or an existing
/// local `.exe` path. Rejects arbitrary scripts or unsafe URI schemes.
pub fn launch_app(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Empty launch target".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("ms-settings:") || is_valid_http_url(trimmed) {
        return open_safe_uri(trimmed);
    }
    let allowlisted = matches!(
        lower.as_str(),
        "explorer.exe" | "wt.exe" | "msedge.exe" | "calc.exe" | "notepad.exe" | "taskmgr.exe"
    );
    let existing_exe = lower.ends_with(".exe") && std::path::Path::new(trimmed).exists();
    if !allowlisted && !existing_exe {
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

fn query_process_exe_name(hwnd: HWND) -> Option<String> {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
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
            return full.rsplit(['\\', '/']).next().map(str::to_string);
        }
    }
    None
}
