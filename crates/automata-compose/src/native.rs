//! Native Direct2D / DirectWrite graphics device wrapper and DWM backdrop
//! attribute integration.

use automata_core::BackdropMode;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_AUTO, DWMSBT_MAINWINDOW,
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmIsCompositionEnabled,
    DwmSetWindowAttribute,
};

use crate::thumbnails::is_device_lost_hresult;

/// Checks whether DWM desktop composition is active.
pub fn is_dwm_composition_enabled() -> bool {
    unsafe {
        DwmIsCompositionEnabled()
            .map(|b| b.as_bool())
            .unwrap_or(false)
    }
}

/// Applies native Windows 11 DWM backdrop, dark mode, and corner preference to
/// a top-level HWND. Returns an error if the OS refuses an attribute (e.g. older build).
pub fn apply_dwm_window_style(
    hwnd_raw: u64,
    backdrop: BackdropMode,
    dark_mode: bool,
    rounded: bool,
) -> Result<(), String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let dark_val: i32 = if dark_mode { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let corner: DWM_WINDOW_CORNER_PREFERENCE = if rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let sbt: DWM_SYSTEMBACKDROP_TYPE = match backdrop {
            BackdropMode::Mica => DWMSBT_MAINWINDOW,
            BackdropMode::Acrylic => DWMSBT_TRANSIENTWINDOW,
            BackdropMode::Live => DWMSBT_AUTO,
            BackdropMode::Wallpaper | BackdropMode::Solid => DWMSBT_NONE,
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&sbt as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
        .map_err(|e| format!("DWMWA_SYSTEMBACKDROP_TYPE refused: {e}"))
    }
}

/// Shared Direct2D and DirectWrite factory pair supporting device-loss recreation.
#[derive(Debug)]
pub struct GraphicsDevice {
    pub d2d_factory: ID2D1Factory,
    pub dwrite_factory: IDWriteFactory,
    pub generation: u64,
}

impl GraphicsDevice {
    pub fn create() -> Result<Self, String> {
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;
        Ok(Self {
            d2d_factory,
            dwrite_factory,
            generation: 1,
        })
    }

    /// Recreates Direct2D and DirectWrite factories if `hr` indicates device loss.
    pub fn handle_present_result(&mut self, hr: i32) -> Result<bool, String> {
        if !is_device_lost_hresult(hr) {
            return Ok(false);
        }
        let next_gen = self.generation + 1;
        let mut rebuilt = Self::create()?;
        rebuilt.generation = next_gen;
        *self = rebuilt;
        Ok(true)
    }
}

/// Rasterizes UTF-8 text (including Arabic/Persian/Hebrew/Urdu RTL shaping,
/// Devanagari, CJK, and Segoe UI Latin) into an 8-bit alpha coverage mask
/// using Windows GDI (`DrawTextW` + Uniscribe fallback), cached in a bounded
/// thread-local map so repeated frames avoid GDI allocations.
pub fn rasterize_text_alpha_mask(
    text: &str,
    px_height: i32,
    bold: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    use std::cell::RefCell;
    use std::collections::HashMap;

    if text.is_empty() {
        return None;
    }

    type MaskEntry = (u32, u32, Vec<u8>);
    type MaskCache = HashMap<(String, i32, bool), MaskEntry>;
    thread_local! {
        static CACHE: RefCell<MaskCache> = RefCell::new(HashMap::new());
    }

    let key = (text.to_string(), px_height.max(10), bold);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(hit);
    }

    let rendered = rasterize_text_alpha_mask_uncached(text, px_height, bold)?;
    CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(key, rendered.clone());
    });
    Some(rendered)
}

/// Returns `(width_px, height_px)` for cached Segoe UI / Uniscribe text.
pub fn measure_text_cached(text: &str, px_height: i32, bold: bool) -> (u32, u32) {
    rasterize_text_alpha_mask(text, px_height, bold)
        .map(|(w, h, _)| (w, h))
        .unwrap_or((text.chars().count() as u32 * 6, px_height.max(10) as u32))
}

fn rasterize_text_alpha_mask_uncached(
    text: &str,
    px_height: i32,
    bold: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC,
        CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE,
        DeleteDC, DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, SelectObject, SetBkColor,
        SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::core::w;

    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return None;
    }
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let weight = if bold {
            FW_SEMIBOLD.0 as i32
        } else {
            FW_NORMAL.0 as i32
        };
        let font = CreateFontW(
            -px_height.max(10),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            windows::Win32::Graphics::Gdi::FONT_CHARSET(1), // DEFAULT_CHARSET
            windows::Win32::Graphics::Gdi::FONT_OUTPUT_PRECISION(0),
            windows::Win32::Graphics::Gdi::FONT_CLIP_PRECISION(0),
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old_font = if !font.is_invalid() {
            Some(SelectObject(hdc, font.into()))
        } else {
            None
        };

        let mut measure = RECT::default();
        let has_rtl = text.chars().any(|c| {
            matches!(
                c as u32,
                0x0590..=0x05FF | 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
            )
        });
        let dt_flags = if has_rtl {
            DT_SINGLELINE | DT_NOPREFIX | windows::Win32::Graphics::Gdi::DT_RTLREADING
        } else {
            DT_SINGLELINE | DT_NOPREFIX
        };
        let _ = DrawTextW(hdc, &mut wide, &mut measure, DT_CALCRECT | dt_flags);
        let w = (measure.right - measure.left + 4).clamp(1, 2048);
        let h = (measure.bottom - measure.top + 4).clamp(1, 256);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            if let Some(of) = old_font {
                SelectObject(hdc, of);
            }
            if !font.is_invalid() {
                let _ = DeleteObject(font.into());
            }
            let _ = DeleteDC(hdc);
            return None;
        };
        let old_bmp = SelectObject(hdc, dib.into());
        SetBkColor(hdc, COLORREF(0x0000_0000));
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(0x00FF_FFFF));

        let mut rc = RECT {
            left: 1,
            top: 1,
            right: w,
            bottom: h,
        };
        let _ = DrawTextW(hdc, &mut wide, &mut rc, dt_flags);

        let raw = std::slice::from_raw_parts(bits as *const u8, (w as usize) * (h as usize) * 4);
        let mut mask = Vec::with_capacity((w as usize) * (h as usize));
        for px in raw.as_chunks::<4>().0 {
            // Maximum RGB channel captures smooth anti-aliased luminance cleanly.
            mask.push(px[0].max(px[1]).max(px[2]));
        }

        SelectObject(hdc, old_bmp);
        let _ = DeleteObject(dib.into());
        if let Some(of) = old_font {
            SelectObject(hdc, of);
        }
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
        let _ = DeleteDC(hdc);
        Some((w as u32, h as u32, mask))
    }
}
