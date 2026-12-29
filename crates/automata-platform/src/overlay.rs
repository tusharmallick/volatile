//! Safe Win32 dual-window per-pixel-alpha layered overlay host using
//! `UpdateLayeredWindow`, minute-aligned clock timer, coalesced WinEvent hook
//! notifications, and on-demand animation frame timer (stopped when idle!).
//!
//! Keeps all Win32 message-loop `unsafe` code inside `automata-platform` so
//! `automata-shell` remains `#![forbid(unsafe_code)]`.

use std::cell::RefCell;

use automata_shapes::{Color, Edge, Rect};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
    ULW_ALPHA, UpdateLayeredWindow, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

use crate::appbar::AppBarRegistration;
use crate::winevent::WinEventWatcher;

const TIMER_CLOCK: usize = 1;
const TIMER_ANIM: usize = 2;
const TIMER_WINEVENT_DEBOUNCE: usize = 3;

/// Optional AppBar reservation rectangle passed to the overlay host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppBarSpec {
    pub edge: Edge,
    pub monitor_bounds: Rect,
    pub thickness_px: i32,
}

/// Events delivered from the Win32 layered overlay windows to `automata-shell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayEvent {
    MouseMove { x: i32, y: i32 },
    LeftClick { x: i32, y: i32 },
    RightClick { x: i32, y: i32 },
    Wheel { delta: i32 },
    PopupMouseMove { x: i32, y: i32 },
    PopupLeftClick { x: i32, y: i32 },
    PopupRightClick { x: i32, y: i32 },
    PopupWheel { delta: i32 },
    KeyDown { vk: u32 },
    CharInput { ch: char },
    ClockTick,
    AnimationTick,
    WindowsChanged,
    DisplayChanged,
    ExplorerRestarted,
    CloseRequested,
}

/// Update instruction for the secondary interactive popup overlay window.
#[derive(Debug, Clone)]
pub enum PopupUpdate {
    Keep,
    Hide,
    Show { frame: OverlayFrame, focus: bool },
}

/// Declarative frame/timer update returned by the event callback.
#[derive(Debug, Clone, Default)]
pub struct OverlayOutput {
    pub bar: Option<OverlayFrame>,
    pub popup: Option<PopupUpdate>,
    /// When `true`, keeps the 16ms animation timer running; when `false`,
    /// kills it immediately for zero idle CPU.
    pub want_animation_timer: bool,
    /// When `Some(ms)`, arms the single-shot minute-aligned clock timer.
    pub next_clock_tick_ms: Option<u32>,
    /// When `Some(Some(spec))`, registers/updates the AppBar work-area edge.
    /// When `Some(None)`, unregisters any active AppBar reservation.
    pub appbar: Option<Option<AppBarSpec>>,
    pub quit: bool,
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

type EventHandler = Box<dyn FnMut(OverlayEvent) -> OverlayOutput>;

thread_local! {
    static ACTIVE_STATE: RefCell<Option<ActiveOverlay>> = const { RefCell::new(None) };
    static TASKBAR_CREATED_MSG: RefCell<u32> = const { RefCell::new(0) };
}

struct ActiveOverlay {
    bar_hwnd: HWND,
    popup_hwnd: HWND,
    anim_timer_on: bool,
    popup_visible: bool,
    appbar_cb_msg: u32,
    appbar: Option<AppBarRegistration>,
    handler: Option<EventHandler>,
}

/// Runs a live dual-window per-pixel-alpha overlay without AppBar reservation
/// (used by safe `--try` mode).
pub fn run_layered_overlay(
    initial_bar: OverlayFrame,
    initial_clock_delay_ms: u32,
    handler: impl FnMut(OverlayEvent) -> OverlayOutput + 'static,
) -> Result<(), String> {
    run_layered_overlay_with_appbar(initial_bar, initial_clock_delay_ms, None, handler)
}

/// Runs a live dual-window per-pixel-alpha overlay (dock bar + on-demand
/// interactive popup) driven by WinEvent hooks, a minute-aligned clock timer,
/// an idle-off animation timer, and optional AppBar work-area reservation.
pub fn run_layered_overlay_with_appbar(
    initial_bar: OverlayFrame,
    initial_clock_delay_ms: u32,
    initial_appbar: Option<AppBarSpec>,
    handler: impl FnMut(OverlayEvent) -> OverlayOutput + 'static,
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
        let appbar_cb_msg = RegisterWindowMessageW(w!("VOLATILE_APPBAR_CALLBACK"));

        let bar_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE"),
            WS_POPUP,
            initial_bar.x,
            initial_bar.y,
            initial_bar.width as i32,
            initial_bar.height as i32,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(bar) failed: {e}"))?;

        let popup_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE Panel"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            Some(bar_hwnd),
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(popup) failed: {e}"))?;

        present_rgba_frame(bar_hwnd, &initial_bar)?;
        let _ = ShowWindow(bar_hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            bar_hwnd,
            Some(HWND_TOPMOST),
            initial_bar.x,
            initial_bar.y,
            initial_bar.width as i32,
            initial_bar.height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        let _ = SetTimer(
            Some(bar_hwnd),
            TIMER_CLOCK,
            initial_clock_delay_ms.max(250),
            None,
        );

        let mut appbar = None;
        if let Some(spec) = initial_appbar
            && let Ok(mut reg) = AppBarRegistration::register(bar_hwnd.0 as u64, appbar_cb_msg)
        {
            let _ = reg.set_edge_rect(spec.edge, spec.monitor_bounds, spec.thickness_px);
            appbar = Some(reg);
        }

        ACTIVE_STATE.with(|slot| {
            *slot.borrow_mut() = Some(ActiveOverlay {
                bar_hwnd,
                popup_hwnd,
                anim_timer_on: false,
                popup_visible: false,
                appbar_cb_msg,
                appbar,
                handler: Some(Box::new(handler)),
            });
        });

        // Out-of-context WinEvent watcher coalesces bursts via 120ms debounce timer.
        let watcher_hwnd = bar_hwnd;
        let _watcher = WinEventWatcher::start(move || {
            let _ = SetTimer(Some(watcher_hwnd), TIMER_WINEVENT_DEBOUNCE, 120, None);
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = KillTimer(Some(bar_hwnd), TIMER_CLOCK);
        let _ = KillTimer(Some(bar_hwnd), TIMER_ANIM);
        let _ = KillTimer(Some(bar_hwnd), TIMER_WINEVENT_DEBOUNCE);

        ACTIVE_STATE.with(|slot| {
            if let Some(mut active) = slot.borrow_mut().take()
                && let Some(mut reg) = active.appbar.take()
            {
                reg.unregister();
            }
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
    let tb_msg = TASKBAR_CREATED_MSG.with(|c| c.try_borrow().map(|v| *v).unwrap_or(0));
    let is_popup = ACTIVE_STATE.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|a| a.popup_hwnd == hwnd))
            .unwrap_or(false)
    });

    let event = if tb_msg != 0 && msg == tb_msg {
        Some(OverlayEvent::ExplorerRestarted)
    } else {
        match msg {
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                Some(if is_popup {
                    OverlayEvent::PopupMouseMove { x, y }
                } else {
                    OverlayEvent::MouseMove { x, y }
                })
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                Some(if is_popup {
                    OverlayEvent::PopupLeftClick { x, y }
                } else {
                    OverlayEvent::LeftClick { x, y }
                })
            }
            WM_RBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                Some(if is_popup {
                    OverlayEvent::PopupRightClick { x, y }
                } else {
                    OverlayEvent::RightClick { x, y }
                })
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                Some(if is_popup {
                    OverlayEvent::PopupWheel { delta }
                } else {
                    OverlayEvent::Wheel { delta }
                })
            }
            WM_KEYDOWN => Some(OverlayEvent::KeyDown {
                vk: wparam.0 as u32,
            }),
            WM_CHAR => char::from_u32(wparam.0 as u32).map(|ch| OverlayEvent::CharInput { ch }),
            WM_TIMER => match wparam.0 {
                TIMER_CLOCK => Some(OverlayEvent::ClockTick),
                TIMER_ANIM => Some(OverlayEvent::AnimationTick),
                TIMER_WINEVENT_DEBOUNCE => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_WINEVENT_DEBOUNCE);
                    }
                    Some(OverlayEvent::WindowsChanged)
                }
                _ => None,
            },
            WM_DISPLAYCHANGE => Some(OverlayEvent::DisplayChanged),
            WM_CLOSE => Some(OverlayEvent::CloseRequested),
            WM_DESTROY => {
                if !is_popup {
                    unsafe { PostQuitMessage(0) };
                }
                return LRESULT(0);
            }
            _ => None,
        }
    };

    if let Some(ev) = event {
        // Temporarily take the handler out of ACTIVE_STATE so ZERO RefCell borrows
        // remain active while invoking user callbacks or Win32 APIs (ShellExecuteW,
        // SetWindowPos, ShowWindow, SetForegroundWindow) that may re-enter wndproc.
        let taken = ACTIVE_STATE.with(|slot| {
            let mut guard = slot.try_borrow_mut().ok()?;
            let active = guard.as_mut()?;
            let handler = active.handler.take()?;
            Some((
                active.bar_hwnd,
                active.popup_hwnd,
                active.anim_timer_on,
                active.popup_visible,
                active.appbar_cb_msg,
                active.appbar.take(),
                handler,
            ))
        });

        let Some((
            bar_hwnd,
            popup_hwnd,
            mut anim_timer_on,
            mut popup_visible,
            appbar_cb_msg,
            mut appbar,
            mut handler,
        )) = taken
        else {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };

        let out = handler(ev);

        if let Some(bar_frame) = out.bar {
            let _ = present_rgba_frame(bar_hwnd, &bar_frame);
        }
        if let Some(pop_upd) = out.popup {
            match pop_upd {
                PopupUpdate::Keep => {}
                PopupUpdate::Hide => {
                    if popup_visible {
                        unsafe {
                            let _ = ShowWindow(popup_hwnd, SW_HIDE);
                        }
                        popup_visible = false;
                    }
                }
                PopupUpdate::Show { frame, focus } => {
                    let _ = present_rgba_frame(popup_hwnd, &frame);
                    unsafe {
                        let _ = SetWindowPos(
                            popup_hwnd,
                            Some(HWND_TOPMOST),
                            frame.x,
                            frame.y,
                            frame.width as i32,
                            frame.height as i32,
                            if focus {
                                SWP_SHOWWINDOW
                            } else {
                                SWP_NOACTIVATE | SWP_SHOWWINDOW
                            },
                        );
                        if focus && !popup_visible {
                            let _ = ShowWindow(popup_hwnd, SW_SHOW);
                            let _ = SetForegroundWindow(popup_hwnd);
                        } else if !popup_visible {
                            let _ = ShowWindow(popup_hwnd, SW_SHOWNOACTIVATE);
                        }
                    }
                    popup_visible = true;
                }
            }
        }

        if out.want_animation_timer && !anim_timer_on {
            unsafe {
                let _ = SetTimer(Some(bar_hwnd), TIMER_ANIM, 16, None);
            }
            anim_timer_on = true;
        } else if !out.want_animation_timer && anim_timer_on {
            unsafe {
                let _ = KillTimer(Some(bar_hwnd), TIMER_ANIM);
            }
            anim_timer_on = false;
        }

        if let Some(ms) = out.next_clock_tick_ms {
            unsafe {
                let _ = SetTimer(Some(bar_hwnd), TIMER_CLOCK, ms.max(250), None);
            }
        }

        if let Some(ab_upd) = out.appbar {
            match ab_upd {
                None => {
                    if let Some(mut reg) = appbar.take() {
                        reg.unregister();
                    }
                }
                Some(spec) => {
                    if matches!(ev, OverlayEvent::ExplorerRestarted)
                        && let Some(mut reg) = appbar.take()
                    {
                        reg.unregister();
                    }
                    if appbar.is_none()
                        && let Ok(reg) =
                            AppBarRegistration::register(bar_hwnd.0 as u64, appbar_cb_msg)
                    {
                        appbar = Some(reg);
                    }
                    if let Some(ref mut reg) = appbar {
                        let _ =
                            reg.set_edge_rect(spec.edge, spec.monitor_bounds, spec.thickness_px);
                    }
                }
            }
        }

        // Restore handler and updated flags before leaving wndproc.
        ACTIVE_STATE.with(|slot| {
            if let Ok(mut guard) = slot.try_borrow_mut()
                && let Some(active) = guard.as_mut()
            {
                active.anim_timer_on = anim_timer_on;
                active.popup_visible = popup_visible;
                active.appbar = appbar;
                active.handler = Some(handler);
            }
        });

        if out.quit || (matches!(ev, OverlayEvent::CloseRequested) && !is_popup) {
            unsafe {
                let _ = DestroyWindow(bar_hwnd);
            }
        }
        return LRESULT(0);
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Returns the HWND pointer value of the active bar overlay window, if running.
pub fn active_overlay_hwnd() -> Option<u64> {
    ACTIVE_STATE.with(|slot| slot.borrow().as_ref().map(|a| a.bar_hwnd.0 as u64))
}
