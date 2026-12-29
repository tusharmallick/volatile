//! GDI `BitBlt` window snapshot capture and clipboard copy.
//!
//! Strictly uses GDI `BitBlt` (no `PrintWindow`, no XPS, no process injection).

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// Captured window bitmap in top-down 32-bit BGRA pixel layout.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

/// Captures a window's visible screen region using GDI `BitBlt`.
pub fn capture_window_bitblt(hwnd_raw: u64) -> Result<Snapshot, String> {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rc) }.map_err(|e| format!("GetWindowRect failed: {e}"))?;
    let width = (rc.right - rc.left).max(0) as u32;
    let height = (rc.bottom - rc.top).max(0) as u32;
    if width == 0 || height == 0 {
        return Err("Window has zero dimensions".to_string());
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("GetDC(screen) failed".to_string());
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.is_invalid() {
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleDC failed".to_string());
        }
        let bmp = CreateCompatibleBitmap(screen_dc, width as i32, height as i32);
        if bmp.is_invalid() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleBitmap failed".to_string());
        }
        let old = SelectObject(mem_dc, bmp.into());
        let blt_res = BitBlt(
            mem_dc,
            0,
            0,
            width as i32,
            height as i32,
            Some(screen_dc),
            rc.left,
            rc.top,
            SRCCOPY,
        );
        if let Err(e) = blt_res {
            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err(format!("BitBlt failed: {e}"));
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            mem_dc,
            bmp,
            0,
            height,
            Some(buf.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if lines == 0 {
            return Err("GetDIBits returned 0 lines".to_string());
        }
        Ok(Snapshot {
            width,
            height,
            bgra: buf,
        })
    }
}

/// Captures a GDI `BitBlt` snapshot of `hwnd_raw` and places it on the Windows
/// clipboard as `CF_DIB` (bottom-up 32-bit DIB for broad app compatibility).
pub fn copy_snapshot_to_clipboard(hwnd_raw: u64) -> Result<(u32, u32), String> {
    let snap = capture_window_bitblt(hwnd_raw)?;
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let row_bytes = (snap.width as usize) * 4;
    let total_size = header_size + row_bytes * (snap.height as usize);

    unsafe {
        let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, total_size)
            .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            return Err("GlobalLock failed".to_string());
        }

        let header = BITMAPINFOHEADER {
            biSize: header_size as u32,
            biWidth: snap.width as i32,
            biHeight: snap.height as i32, // bottom-up DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (row_bytes * snap.height as usize) as u32,
            ..Default::default()
        };
        std::ptr::copy_nonoverlapping(&header as *const _ as *const u8, ptr, header_size);

        // Flip rows to bottom-up order.
        let dst_pixels = ptr.add(header_size);
        for y in 0..snap.height as usize {
            let src_y = snap.height as usize - 1 - y;
            std::ptr::copy_nonoverlapping(
                snap.bgra.as_ptr().add(src_y * row_bytes),
                dst_pixels.add(y * row_bytes),
                row_bytes,
            );
        }
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(None).is_err() {
            return Err("OpenClipboard failed".to_string());
        }
        let _ = EmptyClipboard();
        let set_res = SetClipboardData(CF_DIB, Some(HANDLE(hmem.0)));
        let _ = CloseClipboard();
        set_res.map_err(|e| format!("SetClipboardData failed: {e}"))?;
    }
    Ok((snap.width, snap.height))
}

/// Reads current Unicode text from the Windows clipboard on demand (no polling).
pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT).ok();
        let text = handle.and_then(|h| {
            let hmem = HGLOBAL(h.0);
            let ptr = GlobalLock(hmem) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while len < 65_536 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hmem);
            Some(s)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Writes Unicode text to the Windows clipboard cleanly.
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        let hmem: HGLOBAL =
            GlobalAlloc(GMEM_MOVEABLE, byte_len).map_err(|e| format!("GlobalAlloc failed: {e}"))?;
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            return Err("GlobalLock failed".to_string());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(None).is_err() {
            return Err("OpenClipboard failed".to_string());
        }
        let _ = EmptyClipboard();
        let set_res = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0)));
        let _ = CloseClipboard();
        set_res.map_err(|e| format!("SetClipboardData failed: {e}"))?;
    }
    Ok(())
}
