//! Live DWM window thumbnail wrappers with device-loss detection, automatic
//! recreation, and safe RAII cleanup.

use std::collections::BTreeMap;

use automata_shapes::Rect;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize,
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};

/// Well-known HRESULT values indicating GPU/DWM device loss or target recreation.
pub const DXGI_ERROR_DEVICE_REMOVED: i32 = 0x887A_0005_u32 as i32;
pub const DXGI_ERROR_DEVICE_RESET: i32 = 0x887A_0007_u32 as i32;
pub const D2DERR_RECREATE_TARGET: i32 = 0x8899_000C_u32 as i32;

#[inline]
pub fn is_device_lost_hresult(code: i32) -> bool {
    matches!(
        code,
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | D2DERR_RECREATE_TARGET
    )
}

/// Safe RAII wrapper around a live DWM thumbnail handle.
#[derive(Debug)]
pub struct DwmThumbnail {
    handle: isize,
    pub dest_hwnd: u64,
    pub source_hwnd: u64,
    pub last_dest: Rect,
    pub opacity: u8,
    pub visible: bool,
}

impl DwmThumbnail {
    pub fn register(dest_hwnd_raw: u64, source_hwnd_raw: u64) -> Result<Self, String> {
        let dest = HWND(dest_hwnd_raw as *mut core::ffi::c_void);
        let src = HWND(source_hwnd_raw as *mut core::ffi::c_void);
        let handle = unsafe { DwmRegisterThumbnail(dest, src) }
            .map_err(|e| format!("DwmRegisterThumbnail failed: {e}"))?;
        Ok(Self {
            handle,
            dest_hwnd: dest_hwnd_raw,
            source_hwnd: source_hwnd_raw,
            last_dest: Rect::ZERO,
            opacity: 255,
            visible: true,
        })
    }

    pub fn query_source_size(&self) -> Result<(i32, i32), i32> {
        unsafe { DwmQueryThumbnailSourceSize(self.handle) }
            .map(|sz| (sz.cx, sz.cy))
            .map_err(|e| e.code().0)
    }

    pub fn update(&mut self, dest: Rect, opacity: u8, visible: bool) -> Result<(), i32> {
        self.last_dest = dest;
        self.opacity = opacity;
        self.visible = visible;
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: dest.left() as i32,
                top: dest.top() as i32,
                right: dest.right() as i32,
                bottom: dest.bottom() as i32,
            },
            rcSource: RECT::default(),
            opacity,
            fVisible: visible.into(),
            fSourceClientAreaOnly: true.into(),
        };
        unsafe { DwmUpdateThumbnailProperties(self.handle, &props) }.map_err(|e| e.code().0)
    }
}

impl Drop for DwmThumbnail {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.handle);
            }
            self.handle = 0;
        }
    }
}

/// Manages active live preview thumbnails with automatic device-loss recreation.
#[derive(Debug, Default)]
pub struct ThumbnailManager {
    thumbs: BTreeMap<u64, DwmThumbnail>,
    pub recreated_count: u64,
}

impl ThumbnailManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.thumbs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.thumbs.is_empty()
    }

    /// Queries the live client-area source dimensions `(width, height)` for a
    /// registered window thumbnail so callers can preserve aspect ratio.
    pub fn source_size(&self, source_hwnd: u64) -> Option<(i32, i32)> {
        self.thumbs.get(&source_hwnd)?.query_source_size().ok()
    }

    /// Returns `true` if `source_hwnd` currently has an active DWM thumbnail.
    pub fn contains(&self, source_hwnd: u64) -> bool {
        self.thumbs.contains_key(&source_hwnd)
    }

    pub fn show(
        &mut self,
        dest_hwnd: u64,
        source_hwnd: u64,
        rect: Rect,
        opacity: u8,
    ) -> Result<(), String> {
        let needs_new = self
            .thumbs
            .get(&source_hwnd)
            .is_none_or(|t| t.dest_hwnd != dest_hwnd);
        if needs_new {
            let thumb = DwmThumbnail::register(dest_hwnd, source_hwnd)?;
            self.thumbs.insert(source_hwnd, thumb);
        }
        if let Some(thumb) = self.thumbs.get_mut(&source_hwnd)
            && let Err(hr) = thumb.update(rect, opacity, true)
        {
            if is_device_lost_hresult(hr) {
                self.recreate_all();
            } else {
                return Err(format!("DwmUpdateThumbnailProperties hr=0x{hr:08X}"));
            }
        }
        Ok(())
    }

    pub fn remove(&mut self, source_hwnd: u64) {
        self.thumbs.remove(&source_hwnd);
    }

    pub fn clear(&mut self) {
        self.thumbs.clear();
    }

    /// Drops and re-registers every thumbnail after GPU/DWM device loss.
    pub fn recreate_all(&mut self) {
        let specs: Vec<(u64, u64, Rect, u8, bool)> = self
            .thumbs
            .values()
            .map(|t| {
                (
                    t.dest_hwnd,
                    t.source_hwnd,
                    t.last_dest,
                    t.opacity,
                    t.visible,
                )
            })
            .collect();
        self.thumbs.clear();
        for (dest, src, rect, op, vis) in specs {
            if let Ok(mut thumb) = DwmThumbnail::register(dest, src) {
                let _ = thumb.update(rect, op, vis);
                self.thumbs.insert(src, thumb);
            }
        }
        self.recreated_count += 1;
    }
}
