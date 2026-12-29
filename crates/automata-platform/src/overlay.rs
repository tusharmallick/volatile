//! Safe Win32 per-pixel-alpha layered overlay window host using
//! `UpdateLayeredWindow`. Keeps all Win32 message-loop `unsafe` code inside
//! `automata-platform` so `automata-shell` stays `#![forbid(unsafe_code)]`.

use std::cell::RefCell;

use automata_shapes::Color;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, HWND_TOPMOST, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos,
    ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_CLOSE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// Events delivered from the Win32 layered overlay window to `automata-shell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayEvent {
    MouseMove { x: i32, y: i32 },
    LeftClick { x: i32, y: i32 },
    RightClick { x: i32, y: i32 },
    Wheel { delta: i32 },
    KeyDown { vk: u32 },
    DisplayChanged,
    ExplorerRestarted,
    CloseRequested,
}

/// Action returned by the event callback after processing an [`OverlayEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayCommand {
    Continue,
    Redraw,
    Quit,
}

/// Framebuffer in straight RGBA8 passed to `UpdateLayeredWindow`.
#[derive(Debug, Clone)]
pub struct OverlayFrame {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

type EventHandler = Box<dyn FnMut(OverlayEvent, &mut OverlayFrame) -> OverlayCommand>;

thread_local! {
    static ACTIVE_STATE: RefCell<Option<ActiveOverlay>> = const { RefCell::new(None) };
    static TASKBAR_CREATED_MSG: RefCell<u32> = const { RefCell::new(0) };
}

struct ActiveOverlay {
    hwnd: HWND,
    frame: OverlayFrame,
    handler: EventHandler,
}

/// Runs a live per-pixel-alpha floating overlay window until `OverlayCommand::Quit`
/// or `WM_CLOSE`.
pub fn run_layered_overlay(
    initial: OverlayFrame,
    handler: impl FnMut(OverlayEvent, &mut OverlayFrame) -> OverlayCommand + 'static,
) -> Result<(), String> {
    let class_name = w!("VOLATILE_OVERLAY_WINDOW");
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None)
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?
            .into();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wndproc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        TASKBAR_CREATED_MSG.with(|c| *c.borrow_mut() = tb_msg);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE"),
            WS_POPUP,
            initial.x,
            initial.y,
            initial.width as i32,
            initial.height as i32,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        present_rgba_frame(hwnd, &initial)?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            initial.x,
            initial.y,
            initial.width as i32,
            initial.height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        ACTIVE_STATE.with(|slot| {
            *slot.borrow_mut() = Some(ActiveOverlay {
                hwnd,
                frame: initial,
                handler: Box::new(handler),
            });
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        ACTIVE_STATE.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
    Ok(())
}

fn present_rgba_frame(hwnd: HWND, frame: &OverlayFrame) -> Result<(), String> {
    if frame.width == 0 || frame.height == 0 {
        return Ok(());
    }
    let w = frame.width as i32;
    let h = frame.height as i32;
    let expected = (frame.width as usize) * (frame.height as usize) * 4;
    if frame.rgba.len() != expected {
        return Err("OverlayFrame buffer length mismatch".to_string());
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
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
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
            return Err("CreateDIBSection failed".to_string());
        };
        if bits.is_null() {
            let _ = DeleteObject(dib.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("CreateDIBSection returned null pixel buffer".to_string());
        }

        // Convert straight RGBA8 -> premultiplied BGRA8 for UpdateLayeredWindow.
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, expected);
        for i in (0..expected).step_by(4) {
            let c = Color::rgba(
                frame.rgba[i],
                frame.rgba[i + 1],
                frame.rgba[i + 2],
                frame.rgba[i + 3],
            );
            let pm = c.to_premul_bgra();
            dst[i] = pm.b;
            dst[i + 1] = pm.g;
            dst[i + 2] = pm.r;
            dst[i + 3] = pm.a;
        }

        let old = SelectObject(mem_dc, dib.into());
        let pt_src = POINT { x: 0, y: 0 };
        let pt_dst = POINT {
            x: frame.x,
            y: frame.y,
        };
        let size = SIZE { cx: w, cy: h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let res = UpdateLayeredWindow(
            hwnd,
            Some(screen_dc),
            Some(&pt_dst),
            Some(&size),
            Some(mem_dc),
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(mem_dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        res.map_err(|e| format!("UpdateLayeredWindow failed: {e}"))
    }
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.with(|c| *c.borrow());
    let event = if tb_msg != 0 && msg == tb_msg {
        Some(OverlayEvent::ExplorerRestarted)
    } else {
        match msg {
            WM_MOUSEMOVE => Some(OverlayEvent::MouseMove {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            }),
            WM_LBUTTONDOWN => Some(OverlayEvent::LeftClick {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            }),
            WM_RBUTTONDOWN => Some(OverlayEvent::RightClick {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            }),
            WM_MOUSEWHEEL => Some(OverlayEvent::Wheel {
                delta: ((wparam.0 >> 16) & 0xFFFF) as i16 as i32,
            }),
            WM_KEYDOWN => Some(OverlayEvent::KeyDown {
                vk: wparam.0 as u32,
            }),
            WM_DISPLAYCHANGE => Some(OverlayEvent::DisplayChanged),
            WM_CLOSE => Some(OverlayEvent::CloseRequested),
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => None,
        }
    };

    if let Some(ev) = event {
        let cmd = ACTIVE_STATE.with(|slot| {
            let mut guard = slot.borrow_mut();
            let Some(active) = guard.as_mut() else {
                return OverlayCommand::Continue;
            };
            let cmd = (active.handler)(ev, &mut active.frame);
            if cmd == OverlayCommand::Redraw {
                let _ = present_rgba_frame(active.hwnd, &active.frame);
            }
            cmd
        });
        if cmd == OverlayCommand::Quit || matches!(ev, OverlayEvent::CloseRequested) {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        return LRESULT(0);
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Returns the HWND pointer value of the active overlay window, if running.
pub fn active_overlay_hwnd() -> Option<u64> {
    ACTIVE_STATE.with(|slot| slot.borrow().as_ref().map(|a| a.hwnd.0 as u64))
}
