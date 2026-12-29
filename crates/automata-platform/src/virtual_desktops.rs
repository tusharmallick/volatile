//! Documented Windows virtual desktop integration (`IVirtualDesktopManager`).
//!
//! Honest limitation: Windows only documents `IVirtualDesktopManager` for
//! querying whether a window is on the current virtual desktop, retrieving its
//! desktop GUID, and moving a window to another known desktop GUID. Creating,
//! closing, renaming, or enumerating desktops uses undocumented COM interfaces
//! that break across Windows 11 builds, so VOLATILE uses documented APIs and
//! triggers Windows Task View / shortcuts instead of calling undocumented GUIDs.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};

/// Checks whether a window belongs to the currently active virtual desktop.
pub fn is_window_on_current_desktop(hwnd_raw: u64) -> Option<bool> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mgr: IVirtualDesktopManager =
            CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok()?;
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        mgr.IsWindowOnCurrentVirtualDesktop(hwnd)
            .ok()
            .map(|b| b.as_bool())
    }
}

/// Returns the desktop GUID string associated with a window, if available.
pub fn window_desktop_id(hwnd_raw: u64) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mgr: IVirtualDesktopManager =
            CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok()?;
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let guid = mgr.GetWindowDesktopId(hwnd).ok()?;
        Some(format!("{guid:?}"))
    }
}
