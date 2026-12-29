//! Global hotkeys wrapper (strictly disabled in `--try` safe mode).

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};

/// Active registered global hotkey with RAII cleanup.
#[derive(Debug)]
pub struct GlobalHotkey {
    hwnd: HWND,
    id: i32,
    active: bool,
}

impl GlobalHotkey {
    pub fn register(hwnd_raw: u64, id: i32, modifiers: u32, vk: u32) -> Result<Self, String> {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let mods = HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT;
        unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) }
            .map_err(|e| format!("RegisterHotKey({id}) failed: {e}"))?;
        Ok(Self {
            hwnd,
            id,
            active: true,
        })
    }

    pub fn unregister(&mut self) {
        if self.active {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), self.id);
            }
            self.active = false;
        }
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        self.unregister();
    }
}
