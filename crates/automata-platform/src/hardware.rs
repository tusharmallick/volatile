//! Hardware posture, input state, system theme, Windows accent color,
//! High Contrast palette, and reduced-motion queries.

use automata_shapes::{Color, HighContrastPalette};
use windows::Win32::Graphics::Gdi::GetSysColor;
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_CAPITAL, VK_LBUTTON, VK_NUMLOCK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CONVERTIBLESLATEMODE, SM_DIGITIZER, SPI_GETCLIENTAREAANIMATION,
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::w;

/// Digitizer and tablet-posture telemetry from `GetSystemMetrics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabletPosture {
    pub has_touch: bool,
    pub slate_mode: bool,
    pub digitizer_flags: i32,
}

impl TabletPosture {
    pub fn is_tablet_recommended(self) -> bool {
        self.has_touch && self.slate_mode
    }
}

pub fn query_tablet_posture() -> TabletPosture {
    unsafe {
        let dig = GetSystemMetrics(SM_DIGITIZER);
        let slate = GetSystemMetrics(SM_CONVERTIBLESLATEMODE);
        TabletPosture {
            has_touch: (dig & 0xC0) != 0, // NID_READY | NID_MULTI_INPUT
            slate_mode: slate == 0,
            digitizer_flags: dig,
        }
    }
}

#[inline]
pub fn is_left_mouse_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
}

#[inline]
pub fn is_caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 0x0001) != 0 }
}

#[inline]
pub fn is_num_lock_on() -> bool {
    unsafe { (GetKeyState(VK_NUMLOCK.0 as i32) & 0x0001) != 0 }
}

/// Returns `true` when Windows reports light system theme (`SystemUsesLightTheme == 1`).
pub fn system_uses_light_theme() -> bool {
    read_hkcu_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

/// Returns Windows' configured DWM accent color if available.
pub fn windows_accent_color() -> Option<Color> {
    let abgr = read_hkcu_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))?;
    let r = (abgr & 0xFF) as u8;
    let g = ((abgr >> 8) & 0xFF) as u8;
    let b = ((abgr >> 16) & 0xFF) as u8;
    Some(Color::rgb(r, g, b))
}

/// Returns `true` when Windows client-area animations are disabled.
pub fn prefers_reduced_motion() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut i32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && enabled == 0
}

/// Returns the active Windows High Contrast palette if High Contrast mode is on.
pub fn active_high_contrast_palette() -> Option<HighContrastPalette> {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() || (hc.dwFlags.0 & HCF_HIGHCONTRASTON.0) == 0 {
        return None;
    }
    let sys = |idx| {
        let c = unsafe { GetSysColor(idx) };
        Color::rgb(
            (c & 0xFF) as u8,
            ((c >> 8) & 0xFF) as u8,
            ((c >> 16) & 0xFF) as u8,
        )
    };
    Some(HighContrastPalette {
        window: sys(COLOR_WINDOW),
        window_text: sys(COLOR_WINDOWTEXT),
        highlight: sys(COLOR_HIGHLIGHT),
        highlight_text: sys(COLOR_HIGHLIGHTTEXT),
        button_face: sys(COLOR_BTNFACE),
        button_text: sys(COLOR_BTNTEXT),
        hot_light: sys(COLOR_HOTLIGHT),
        gray_text: sys(COLOR_GRAYTEXT),
    })
}

fn read_hkcu_dword(subkey: windows::core::PCWSTR, value: windows::core::PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() { Some(data) } else { None }
}
