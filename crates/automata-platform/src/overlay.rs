//! Safe Win32 multi-monitor per-pixel-alpha layered overlay host using
//! `UpdateLayeredWindow`, independent per-monitor bar windows + AppBar slots,
//! event-driven edge trigger strips for live auto-hide, minute-aligned clock
//! timer, coalesced WinEvent hook notifications (including window move/size
//! drag events), and an idle-off 16ms animation frame timer.
//!
//! Keeps all Win32 message-loop `unsafe` code inside `automata-platform` so
//! `automata-shell` remains `#![forbid(unsafe_code)]`.

use std::cell::RefCell;

use automata_shapes::{Color, Edge, Rect};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint,
    BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint,
    GetDC, InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MSG, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
    ULW_ALPHA, UpdateLayeredWindow, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

use crate::appbar::AppBarRegistration;
use crate::winevent::{WinEventKind, WinEventWatcher};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const WM_POINTERDOWN_MSG: u32 = 0x0246;
const PBT_APMRESUMESUSPEND: usize = 0x0007;
const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;

const TIMER_CLOCK: usize = 1;
const TIMER_ANIM: usize = 2;
const TIMER_WINEVENT_DEBOUNCE: usize = 3;
const TIMER_BAR_REVEAL: usize = 10;
const TIMER_BAR_HIDE: usize = 11;
const TIMER_PREVIEW_SHOW: usize = 20;
const TIMER_PREVIEW_HIDE: usize = 21;

/// Optional AppBar reservation rectangle passed to the overlay host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppBarSpec {
    pub edge: Edge,
    pub monitor_bounds: Rect,
    pub thickness_px: i32,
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

/// Update instruction for the secondary interactive popup overlay window.
#[derive(Debug, Clone)]
pub enum PopupUpdate {
    Keep,
    Hide,
    Show { frame: OverlayFrame, focus: bool },
}

/// Update instruction for the dedicated **non-layered** live DWM thumbnail
/// preview window (`WS_POPUP` without `WS_EX_LAYERED` so DWM renders live
/// thumbnails directly onto its surface).
#[derive(Debug, Clone)]
pub enum PreviewUpdate {
    Keep,
    Hide,
    Show { frame: OverlayFrame },
}

/// Per-monitor bar window creation or incremental update.
#[derive(Debug, Clone)]
pub struct BarFrameUpdate {
    pub monitor_id: String,
    pub frame: Option<OverlayFrame>,
    pub visible: Option<bool>,
    pub appbar: Option<Option<AppBarSpec>>,
    pub edge_strip: Option<Option<OverlayFrame>>,
    pub reveal_timer_ms: Option<Option<u32>>,
    pub hide_timer_ms: Option<Option<u32>>,
}

/// Events delivered from the single-bar overlay host to callers.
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
    PreviewMouseMove { x: i32, y: i32 },
    PreviewMouseLeave,
    PreviewLeftClick { x: i32, y: i32 },
    PreviewShowTimer,
    PreviewHideTimer,
    KeyDown { vk: u32 },
    CharInput { ch: char },
    ClockTick,
    AnimationTick,
    WindowsChanged,
    DisplayChanged,
    ExplorerRestarted,
    CloseRequested,
}

/// Declarative output returned by the single-bar event callback.
#[derive(Debug, Clone, Default)]
pub struct OverlayOutput {
    pub bar: Option<OverlayFrame>,
    pub popup: Option<PopupUpdate>,
    pub want_animation_timer: bool,
    pub next_clock_tick_ms: Option<u32>,
    pub appbar: Option<Option<AppBarSpec>>,
    pub quit: bool,
}

/// Events delivered from the multi-monitor overlay host to `automata-shell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiOverlayEvent {
    MouseMove { monitor_id: String, x: i32, y: i32 },
    MouseLeave { monitor_id: String },
    LeftDown { monitor_id: String, x: i32, y: i32 },
    LeftUp { monitor_id: String, x: i32, y: i32 },
    RightClick { monitor_id: String, x: i32, y: i32 },
    Wheel { monitor_id: String, delta: i32 },
    CaptureLost { monitor_id: String },
    EdgeHover { monitor_id: String, touch: bool },
    EdgeLeave { monitor_id: String },
    RevealTimer { monitor_id: String },
    HideTimer { monitor_id: String },
    PopupMouseMove { x: i32, y: i32 },
    PopupLeftClick { x: i32, y: i32 },
    PopupRightClick { x: i32, y: i32 },
    PopupWheel { delta: i32 },
    PreviewMouseMove { x: i32, y: i32 },
    PreviewMouseLeave,
    PreviewLeftClick { x: i32, y: i32 },
    PreviewShowTimer,
    PreviewHideTimer,
    KeyDown { vk: u32 },
    CharInput { ch: char },
    ClockTick,
    AnimationTick,
    WindowsChanged,
    MoveSizeStart,
    MoveSizeEnd,
    DisplayChanged,
    ExplorerRestarted,
    CloseRequested,
}

/// Declarative frame/timer/window updates returned by the multi-monitor callback.
#[derive(Debug, Clone, Default)]
pub struct MultiOverlayOutput {
    pub bars: Vec<BarFrameUpdate>,
    pub remove_bars: Vec<String>,
    pub popup: Option<PopupUpdate>,
    pub preview: Option<PreviewUpdate>,
    pub preview_show_timer_ms: Option<Option<u32>>,
    pub preview_hide_timer_ms: Option<Option<u32>>,
    /// `Some(Some(monitor_id))` calls `SetCapture`; `Some(None)` releases capture.
    pub capture_bar: Option<Option<String>>,
    /// Keeps the 16ms animation timer running only when `true`.
    pub want_animation_timer: bool,
    /// When `Some(ms)`, arms the minute-aligned clock timer.
    pub next_clock_tick_ms: Option<u32>,
    pub quit: bool,
}

type MultiHandler = Box<dyn FnMut(MultiOverlayEvent) -> MultiOverlayOutput>;

struct BarSlot {
    monitor_id: String,
    hwnd: HWND,
    edge_hwnd: Option<HWND>,
    appbar: Option<AppBarRegistration>,
    visible: bool,
    tracking_leave: bool,
    edge_tracking_leave: bool,
}

struct ActiveMulti {
    hinst: HINSTANCE,
    host_hwnd: HWND,
    popup_hwnd: HWND,
    preview_hwnd: HWND,
    preview_frame: Option<OverlayFrame>,
    preview_tracking_leave: bool,
    preview_visible: bool,
    bars: Vec<BarSlot>,
    anim_timer_on: bool,
    popup_visible: bool,
    appbar_cb_msg: u32,
    handler: Option<MultiHandler>,
}

thread_local! {
    static ACTIVE_MULTI: RefCell<Option<ActiveMulti>> = const { RefCell::new(None) };
    static TASKBAR_CREATED_MSG: RefCell<u32> = const { RefCell::new(0) };
}

/// Runs a single-bar layered overlay without AppBar reservation (safe `--try`).
pub fn run_layered_overlay(
    initial_bar: OverlayFrame,
    initial_clock_delay_ms: u32,
    handler: impl FnMut(OverlayEvent) -> OverlayOutput + 'static,
) -> Result<(), String> {
    run_layered_overlay_with_appbar(initial_bar, initial_clock_delay_ms, None, handler)
}

/// Runs a single-bar layered overlay with optional AppBar work-area reservation.
pub fn run_layered_overlay_with_appbar(
    initial_bar: OverlayFrame,
    initial_clock_delay_ms: u32,
    initial_appbar: Option<AppBarSpec>,
    mut handler: impl FnMut(OverlayEvent) -> OverlayOutput + 'static,
) -> Result<(), String> {
    let init = BarFrameUpdate {
        monitor_id: "primary".to_string(),
        frame: Some(initial_bar),
        visible: Some(true),
        appbar: initial_appbar.map(Some),
        edge_strip: None,
        reveal_timer_ms: None,
        hide_timer_ms: None,
    };
    run_multi_layered_overlay(vec![init], initial_clock_delay_ms, move |ev| {
        let mapped = match ev {
            MultiOverlayEvent::MouseMove { x, y, .. } => Some(OverlayEvent::MouseMove { x, y }),
            MultiOverlayEvent::LeftUp { x, y, .. } => Some(OverlayEvent::LeftClick { x, y }),
            MultiOverlayEvent::RightClick { x, y, .. } => Some(OverlayEvent::RightClick { x, y }),
            MultiOverlayEvent::Wheel { delta, .. } => Some(OverlayEvent::Wheel { delta }),
            MultiOverlayEvent::PopupMouseMove { x, y } => {
                Some(OverlayEvent::PopupMouseMove { x, y })
            }
            MultiOverlayEvent::PopupLeftClick { x, y } => {
                Some(OverlayEvent::PopupLeftClick { x, y })
            }
            MultiOverlayEvent::PopupRightClick { x, y } => {
                Some(OverlayEvent::PopupRightClick { x, y })
            }
            MultiOverlayEvent::PopupWheel { delta } => Some(OverlayEvent::PopupWheel { delta }),
            MultiOverlayEvent::KeyDown { vk } => Some(OverlayEvent::KeyDown { vk }),
            MultiOverlayEvent::CharInput { ch } => Some(OverlayEvent::CharInput { ch }),
            MultiOverlayEvent::ClockTick => Some(OverlayEvent::ClockTick),
            MultiOverlayEvent::AnimationTick => Some(OverlayEvent::AnimationTick),
            MultiOverlayEvent::WindowsChanged => Some(OverlayEvent::WindowsChanged),
            MultiOverlayEvent::DisplayChanged => Some(OverlayEvent::DisplayChanged),
            MultiOverlayEvent::ExplorerRestarted => Some(OverlayEvent::ExplorerRestarted),
            MultiOverlayEvent::CloseRequested => Some(OverlayEvent::CloseRequested),
            _ => None,
        };
        let Some(single_ev) = mapped else {
            return MultiOverlayOutput::default();
        };
        let out = handler(single_ev);
        let mut mout = MultiOverlayOutput {
            popup: out.popup,
            want_animation_timer: out.want_animation_timer,
            next_clock_tick_ms: out.next_clock_tick_ms,
            quit: out.quit,
            ..Default::default()
        };
        if out.bar.is_some() || out.appbar.is_some() {
            mout.bars.push(BarFrameUpdate {
                monitor_id: "primary".to_string(),
                frame: out.bar,
                visible: None,
                appbar: out.appbar,
                edge_strip: None,
                reveal_timer_ms: None,
                hide_timer_ms: None,
            });
        }
        mout
    })
}

/// Runs the multi-monitor layered overlay host with independent per-monitor bar
/// windows, optional per-monitor AppBar reservations, event-driven edge trigger
/// strips for auto-hide, shared on-demand popup window, minute-aligned clock
/// timer, coalesced WinEvent hooks, and idle-off animation timer.
pub fn run_multi_layered_overlay(
    initial_bars: Vec<BarFrameUpdate>,
    initial_clock_delay_ms: u32,
    handler: impl FnMut(MultiOverlayEvent) -> MultiOverlayOutput + 'static,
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

        // Hidden top-level host owns global timers (clock, animation, WinEvent debounce)
        // so disconnecting ANY physical monitor can never break the message loop.
        let host_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name,
            w!("VOLATILE Host"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(host) failed: {e}"))?;

        let popup_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE Panel"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(popup) failed: {e}"))?;

        // Non-layered preview window so DwmRegisterThumbnail composites live
        // GPU window previews cleanly on top of our GDI background.
        let preview_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE Preview"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(preview) failed: {e}"))?;

        let mut bars = Vec::with_capacity(initial_bars.len());
        for upd in initial_bars {
            if let Ok(slot) = create_bar_slot(hinst, appbar_cb_msg, &upd) {
                bars.push(slot);
            }
        }
        if bars.is_empty() {
            let _ = DestroyWindow(preview_hwnd);
            let _ = DestroyWindow(popup_hwnd);
            let _ = DestroyWindow(host_hwnd);
            return Err("No monitor overlay windows could be created".to_string());
        }

        let _ = SetTimer(
            Some(host_hwnd),
            TIMER_CLOCK,
            initial_clock_delay_ms.max(250),
            None,
        );

        ACTIVE_MULTI.with(|slot| {
            *slot.borrow_mut() = Some(ActiveMulti {
                hinst,
                host_hwnd,
                popup_hwnd,
                preview_hwnd,
                preview_frame: None,
                preview_tracking_leave: false,
                preview_visible: false,
                bars,
                anim_timer_on: false,
                popup_visible: false,
                appbar_cb_msg,
                handler: Some(Box::new(handler)),
            });
        });

        let watcher_host = host_hwnd;
        let _watcher = WinEventWatcher::start_ex(move |kind| match kind {
            WinEventKind::WindowsChanged => {
                let _ = SetTimer(Some(watcher_host), TIMER_WINEVENT_DEBOUNCE, 120, None);
            }
            WinEventKind::MoveSizeStart => {
                dispatch_synthetic_event(MultiOverlayEvent::MoveSizeStart);
            }
            WinEventKind::MoveSizeEnd => {
                dispatch_synthetic_event(MultiOverlayEvent::MoveSizeEnd);
            }
        });

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = KillTimer(Some(host_hwnd), TIMER_CLOCK);
        let _ = KillTimer(Some(host_hwnd), TIMER_ANIM);
        let _ = KillTimer(Some(host_hwnd), TIMER_WINEVENT_DEBOUNCE);
        let _ = KillTimer(Some(host_hwnd), TIMER_PREVIEW_SHOW);
        let _ = KillTimer(Some(host_hwnd), TIMER_PREVIEW_HIDE);

        ACTIVE_MULTI.with(|slot| {
            if let Some(mut active) = slot.borrow_mut().take() {
                for mut b in active.bars.drain(..) {
                    destroy_bar_slot(&mut b);
                }
                let _ = DestroyWindow(active.preview_hwnd);
                let _ = DestroyWindow(active.popup_hwnd);
                let _ = DestroyWindow(active.host_hwnd);
            }
        });
    }
    Ok(())
}

unsafe fn create_bar_slot(
    hinst: HINSTANCE,
    appbar_cb_msg: u32,
    upd: &BarFrameUpdate,
) -> Result<BarSlot, String> {
    let class_name = w!("VOLATILE_OVERLAY_WINDOW");
    let (ix, iy, iw, ih) = upd
        .frame
        .as_ref()
        .map(|f| (f.x, f.y, f.width as i32, f.height as i32))
        .unwrap_or((0, 0, 10, 10));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("VOLATILE"),
            WS_POPUP,
            ix,
            iy,
            iw,
            ih,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW(bar) failed: {e}"))?
    };

    let mut slot = BarSlot {
        monitor_id: upd.monitor_id.clone(),
        hwnd,
        edge_hwnd: None,
        appbar: None,
        visible: false,
        tracking_leave: false,
        edge_tracking_leave: false,
    };
    unsafe {
        apply_bar_update(hinst, appbar_cb_msg, &mut slot, upd, false);
    }
    Ok(slot)
}

unsafe fn destroy_bar_slot(slot: &mut BarSlot) {
    unsafe {
        let _ = KillTimer(Some(slot.hwnd), TIMER_BAR_REVEAL);
        let _ = KillTimer(Some(slot.hwnd), TIMER_BAR_HIDE);
        if let Some(mut ab) = slot.appbar.take() {
            ab.unregister();
        }
        if let Some(edge) = slot.edge_hwnd.take() {
            let _ = DestroyWindow(edge);
        }
        let _ = DestroyWindow(slot.hwnd);
    }
}

unsafe fn apply_bar_update(
    hinst: HINSTANCE,
    appbar_cb_msg: u32,
    slot: &mut BarSlot,
    upd: &BarFrameUpdate,
    explorer_restarted: bool,
) {
    if let Some(ref frame) = upd.frame {
        let _ = present_rgba_frame(slot.hwnd, frame);
        let want_vis = upd.visible.unwrap_or(true);
        if want_vis {
            unsafe {
                let _ = SetWindowPos(
                    slot.hwnd,
                    Some(HWND_TOPMOST),
                    frame.x,
                    frame.y,
                    frame.width as i32,
                    frame.height as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if !slot.visible {
                    let _ = ShowWindow(slot.hwnd, SW_SHOWNOACTIVATE);
                    slot.visible = true;
                }
            }
        }
    }
    if let Some(vis) = upd.visible {
        if vis && !slot.visible {
            unsafe {
                let _ = ShowWindow(slot.hwnd, SW_SHOWNOACTIVATE);
            }
            slot.visible = true;
        } else if !vis && slot.visible {
            unsafe {
                let _ = ShowWindow(slot.hwnd, SW_HIDE);
            }
            slot.visible = false;
            slot.tracking_leave = false;
        }
    }

    if let Some(ref strip_opt) = upd.edge_strip {
        match strip_opt {
            None => {
                if let Some(eh) = slot.edge_hwnd.take() {
                    unsafe {
                        let _ = DestroyWindow(eh);
                    }
                    slot.edge_tracking_leave = false;
                }
            }
            Some(strip_frame) => {
                if slot.edge_hwnd.is_none()
                    && let Ok(eh) = unsafe {
                        CreateWindowExW(
                            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                            w!("VOLATILE_OVERLAY_WINDOW"),
                            w!("VOLATILE Edge"),
                            WS_POPUP,
                            strip_frame.x,
                            strip_frame.y,
                            strip_frame.width as i32,
                            strip_frame.height as i32,
                            None,
                            None,
                            Some(hinst),
                            None,
                        )
                    }
                {
                    slot.edge_hwnd = Some(eh);
                }
                if let Some(eh) = slot.edge_hwnd {
                    let _ = present_rgba_frame(eh, strip_frame);
                    unsafe {
                        let _ = SetWindowPos(
                            eh,
                            Some(HWND_TOPMOST),
                            strip_frame.x,
                            strip_frame.y,
                            strip_frame.width as i32,
                            strip_frame.height as i32,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        let _ = ShowWindow(eh, SW_SHOWNOACTIVATE);
                    }
                }
            }
        }
    }

    if let Some(ref ab_upd) = upd.appbar {
        match ab_upd {
            None => {
                if let Some(mut reg) = slot.appbar.take() {
                    reg.unregister();
                }
            }
            Some(spec) => {
                if explorer_restarted && let Some(mut reg) = slot.appbar.take() {
                    reg.unregister();
                }
                if slot.appbar.is_none()
                    && let Ok(reg) = AppBarRegistration::register(slot.hwnd.0 as u64, appbar_cb_msg)
                {
                    slot.appbar = Some(reg);
                }
                if let Some(ref mut reg) = slot.appbar {
                    let _ = reg.set_edge_rect(spec.edge, spec.monitor_bounds, spec.thickness_px);
                }
            }
        }
    }

    if let Some(rt) = upd.reveal_timer_ms {
        unsafe {
            match rt {
                None => {
                    let _ = KillTimer(Some(slot.hwnd), TIMER_BAR_REVEAL);
                }
                Some(ms) => {
                    let _ = SetTimer(Some(slot.hwnd), TIMER_BAR_REVEAL, ms.max(16), None);
                }
            }
        }
    }
    if let Some(ht) = upd.hide_timer_ms {
        unsafe {
            match ht {
                None => {
                    let _ = KillTimer(Some(slot.hwnd), TIMER_BAR_HIDE);
                }
                Some(ms) => {
                    let _ = SetTimer(Some(slot.hwnd), TIMER_BAR_HIDE, ms.max(40), None);
                }
            }
        }
    }
}

fn dispatch_synthetic_event(ev: MultiOverlayEvent) {
    let taken = ACTIVE_MULTI.with(|slot| {
        let mut guard = slot.try_borrow_mut().ok()?;
        let active = guard.as_mut()?;
        let handler = active.handler.take()?;
        let bars = std::mem::take(&mut active.bars);
        Some((
            active.hinst,
            active.host_hwnd,
            active.popup_hwnd,
            active.preview_hwnd,
            active.preview_visible,
            active.anim_timer_on,
            active.popup_visible,
            active.appbar_cb_msg,
            bars,
            handler,
        ))
    });
    let Some((
        hinst,
        host_hwnd,
        popup_hwnd,
        preview_hwnd,
        mut preview_visible,
        mut anim_timer_on,
        mut popup_visible,
        appbar_cb_msg,
        mut bars,
        mut handler,
    )) = taken
    else {
        return;
    };

    let out = handler(ev.clone());
    let mut new_preview_frame = None;
    let should_store_preview = matches!(out.preview, Some(PreviewUpdate::Show { .. }));
    if let Some(PreviewUpdate::Show { ref frame }) = out.preview {
        new_preview_frame = Some(frame.clone());
    }
    let clear_preview_frame = matches!(out.preview, Some(PreviewUpdate::Hide));

    unsafe {
        apply_multi_output(
            hinst,
            host_hwnd,
            popup_hwnd,
            preview_hwnd,
            &mut preview_visible,
            appbar_cb_msg,
            &mut bars,
            &mut anim_timer_on,
            &mut popup_visible,
            &ev,
            out,
        );
    }

    ACTIVE_MULTI.with(|slot| {
        if let Ok(mut guard) = slot.try_borrow_mut()
            && let Some(active) = guard.as_mut()
        {
            if should_store_preview {
                active.preview_frame = new_preview_frame;
                unsafe {
                    let _ = InvalidateRect(Some(preview_hwnd), None, false);
                }
            } else if clear_preview_frame {
                active.preview_frame = None;
            }
            active.bars = bars;
            active.preview_visible = preview_visible;
            active.anim_timer_on = anim_timer_on;
            active.popup_visible = popup_visible;
            active.handler = Some(handler);
        }
    });
}

#[allow(clippy::too_many_arguments)]
unsafe fn apply_multi_output(
    hinst: HINSTANCE,
    host_hwnd: HWND,
    popup_hwnd: HWND,
    preview_hwnd: HWND,
    preview_visible: &mut bool,
    appbar_cb_msg: u32,
    bars: &mut Vec<BarSlot>,
    anim_timer_on: &mut bool,
    popup_visible: &mut bool,
    ev: &MultiOverlayEvent,
    out: MultiOverlayOutput,
) {
    let explorer_restarted = matches!(ev, MultiOverlayEvent::ExplorerRestarted);

    for rem_id in out.remove_bars {
        if let Some(idx) = bars.iter().position(|b| b.monitor_id == rem_id) {
            let mut slot = bars.remove(idx);
            unsafe {
                destroy_bar_slot(&mut slot);
            }
        }
    }

    for upd in out.bars {
        if let Some(slot) = bars.iter_mut().find(|b| b.monitor_id == upd.monitor_id) {
            unsafe {
                apply_bar_update(hinst, appbar_cb_msg, slot, &upd, explorer_restarted);
            }
        } else if let Ok(slot) = unsafe { create_bar_slot(hinst, appbar_cb_msg, &upd) } {
            bars.push(slot);
        }
    }

    if let Some(cap) = out.capture_bar {
        unsafe {
            match cap {
                None => {
                    let _ = ReleaseCapture();
                }
                Some(mon_id) => {
                    if let Some(slot) = bars.iter().find(|b| b.monitor_id == mon_id) {
                        SetCapture(slot.hwnd);
                    }
                }
            }
        }
    }

    if let Some(pop_upd) = out.popup {
        match pop_upd {
            PopupUpdate::Keep => {}
            PopupUpdate::Hide => {
                if *popup_visible {
                    unsafe {
                        let _ = ShowWindow(popup_hwnd, SW_HIDE);
                    }
                    *popup_visible = false;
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
                    if focus && !*popup_visible {
                        let _ = ShowWindow(popup_hwnd, SW_SHOW);
                        let _ = SetForegroundWindow(popup_hwnd);
                    } else if !*popup_visible {
                        let _ = ShowWindow(popup_hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                *popup_visible = true;
            }
        }
    }

    if let Some(prev_upd) = out.preview {
        match prev_upd {
            PreviewUpdate::Keep => {}
            PreviewUpdate::Hide => {
                if *preview_visible {
                    unsafe {
                        let _ = ShowWindow(preview_hwnd, SW_HIDE);
                    }
                    *preview_visible = false;
                }
            }
            PreviewUpdate::Show { frame } => {
                unsafe {
                    let _ = SetWindowPos(
                        preview_hwnd,
                        Some(HWND_TOPMOST),
                        frame.x,
                        frame.y,
                        frame.width as i32,
                        frame.height as i32,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    if !*preview_visible {
                        let _ = ShowWindow(preview_hwnd, SW_SHOWNOACTIVATE);
                    }
                }
                *preview_visible = true;
            }
        }
    }

    if let Some(pst) = out.preview_show_timer_ms {
        unsafe {
            match pst {
                None => {
                    let _ = KillTimer(Some(host_hwnd), TIMER_PREVIEW_SHOW);
                }
                Some(ms) => {
                    let _ = SetTimer(Some(host_hwnd), TIMER_PREVIEW_SHOW, ms.max(40), None);
                }
            }
        }
    }
    if let Some(pht) = out.preview_hide_timer_ms {
        unsafe {
            match pht {
                None => {
                    let _ = KillTimer(Some(host_hwnd), TIMER_PREVIEW_HIDE);
                }
                Some(ms) => {
                    let _ = SetTimer(Some(host_hwnd), TIMER_PREVIEW_HIDE, ms.max(40), None);
                }
            }
        }
    }

    if out.want_animation_timer && !*anim_timer_on {
        unsafe {
            let _ = SetTimer(Some(host_hwnd), TIMER_ANIM, 16, None);
        }
        *anim_timer_on = true;
    } else if !out.want_animation_timer && *anim_timer_on {
        unsafe {
            let _ = KillTimer(Some(host_hwnd), TIMER_ANIM);
        }
        *anim_timer_on = false;
    }

    if let Some(ms) = out.next_clock_tick_ms {
        unsafe {
            let _ = SetTimer(Some(host_hwnd), TIMER_CLOCK, ms.max(250), None);
        }
    }

    if out.quit {
        unsafe {
            PostQuitMessage(0);
        }
    }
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
                biHeight: -h,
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

unsafe fn arm_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
}

enum WindowRole {
    Host,
    Popup,
    Preview,
    Bar(String),
    Edge(String),
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.with(|c| c.try_borrow().map(|v| *v).unwrap_or(0));

    let role = ACTIVE_MULTI.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return None;
        };
        let active = guard.as_mut()?;
        if active.host_hwnd == hwnd {
            Some(WindowRole::Host)
        } else if active.popup_hwnd == hwnd {
            Some(WindowRole::Popup)
        } else if active.preview_hwnd == hwnd {
            if msg == WM_MOUSEMOVE && !active.preview_tracking_leave {
                unsafe {
                    arm_mouse_leave(hwnd);
                }
                active.preview_tracking_leave = true;
            } else if msg == WM_MOUSELEAVE_MSG {
                active.preview_tracking_leave = false;
            }
            Some(WindowRole::Preview)
        } else if let Some(b) = active.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            if msg == WM_MOUSEMOVE && !b.tracking_leave {
                unsafe {
                    arm_mouse_leave(hwnd);
                }
                b.tracking_leave = true;
            } else if msg == WM_MOUSELEAVE_MSG {
                b.tracking_leave = false;
            }
            Some(WindowRole::Bar(b.monitor_id.clone()))
        } else if let Some(b) = active.bars.iter_mut().find(|b| b.edge_hwnd == Some(hwnd)) {
            if msg == WM_MOUSEMOVE && !b.edge_tracking_leave {
                unsafe {
                    arm_mouse_leave(hwnd);
                }
                b.edge_tracking_leave = true;
            } else if msg == WM_MOUSELEAVE_MSG {
                b.edge_tracking_leave = false;
            }
            Some(WindowRole::Edge(b.monitor_id.clone()))
        } else {
            None
        }
    });

    let Some(role) = role else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    let event = if tb_msg != 0 && msg == tb_msg {
        Some(MultiOverlayEvent::ExplorerRestarted)
    } else {
        match role {
            WindowRole::Edge(mon_id) => match msg {
                WM_MOUSEMOVE => Some(MultiOverlayEvent::EdgeHover {
                    monitor_id: mon_id,
                    touch: false,
                }),
                WM_POINTERDOWN_MSG | WM_LBUTTONDOWN => Some(MultiOverlayEvent::EdgeHover {
                    monitor_id: mon_id,
                    touch: true,
                }),
                WM_MOUSELEAVE_MSG => Some(MultiOverlayEvent::EdgeLeave { monitor_id: mon_id }),
                _ => None,
            },
            WindowRole::Bar(mon_id) => match msg {
                WM_MOUSEMOVE => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::MouseMove {
                        monitor_id: mon_id,
                        x,
                        y,
                    })
                }
                WM_MOUSELEAVE_MSG => Some(MultiOverlayEvent::MouseLeave { monitor_id: mon_id }),
                WM_LBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::LeftDown {
                        monitor_id: mon_id,
                        x,
                        y,
                    })
                }
                WM_LBUTTONUP => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::LeftUp {
                        monitor_id: mon_id,
                        x,
                        y,
                    })
                }
                WM_RBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::RightClick {
                        monitor_id: mon_id,
                        x,
                        y,
                    })
                }
                WM_MOUSEWHEEL => {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::Wheel {
                        monitor_id: mon_id,
                        delta,
                    })
                }
                WM_CAPTURECHANGED => Some(MultiOverlayEvent::CaptureLost { monitor_id: mon_id }),
                WM_TIMER => match wparam.0 {
                    TIMER_BAR_REVEAL => {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_BAR_REVEAL);
                        }
                        Some(MultiOverlayEvent::RevealTimer { monitor_id: mon_id })
                    }
                    TIMER_BAR_HIDE => {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_BAR_HIDE);
                        }
                        Some(MultiOverlayEvent::HideTimer { monitor_id: mon_id })
                    }
                    _ => None,
                },
                WM_KEYDOWN => Some(MultiOverlayEvent::KeyDown {
                    vk: wparam.0 as u32,
                }),
                WM_DISPLAYCHANGE | WM_DPICHANGED => Some(MultiOverlayEvent::DisplayChanged),
                WM_CLOSE => Some(MultiOverlayEvent::CloseRequested),
                _ => None,
            },
            WindowRole::Preview => match msg {
                WM_PAINT => {
                    unsafe {
                        paint_preview_window(hwnd);
                    }
                    return LRESULT(0);
                }
                WM_MOUSEMOVE => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PreviewMouseMove { x, y })
                }
                WM_MOUSELEAVE_MSG => Some(MultiOverlayEvent::PreviewMouseLeave),
                WM_LBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PreviewLeftClick { x, y })
                }
                WM_CLOSE => Some(MultiOverlayEvent::CloseRequested),
                _ => None,
            },
            WindowRole::Popup => match msg {
                WM_MOUSEMOVE => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PopupMouseMove { x, y })
                }
                WM_LBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PopupLeftClick { x, y })
                }
                WM_RBUTTONDOWN => {
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PopupRightClick { x, y })
                }
                WM_MOUSEWHEEL => {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    Some(MultiOverlayEvent::PopupWheel { delta })
                }
                WM_KEYDOWN => Some(MultiOverlayEvent::KeyDown {
                    vk: wparam.0 as u32,
                }),
                WM_CHAR => {
                    char::from_u32(wparam.0 as u32).map(|ch| MultiOverlayEvent::CharInput { ch })
                }
                WM_CLOSE => Some(MultiOverlayEvent::CloseRequested),
                _ => None,
            },
            WindowRole::Host => match msg {
                WM_TIMER => match wparam.0 {
                    TIMER_CLOCK => Some(MultiOverlayEvent::ClockTick),
                    TIMER_ANIM => Some(MultiOverlayEvent::AnimationTick),
                    TIMER_WINEVENT_DEBOUNCE => {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_WINEVENT_DEBOUNCE);
                        }
                        Some(MultiOverlayEvent::WindowsChanged)
                    }
                    TIMER_PREVIEW_SHOW => {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_SHOW);
                        }
                        Some(MultiOverlayEvent::PreviewShowTimer)
                    }
                    TIMER_PREVIEW_HIDE => {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_HIDE);
                        }
                        Some(MultiOverlayEvent::PreviewHideTimer)
                    }
                    _ => None,
                },
                WM_DISPLAYCHANGE | WM_DPICHANGED => Some(MultiOverlayEvent::DisplayChanged),
                WM_POWERBROADCAST
                    if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND =>
                {
                    Some(MultiOverlayEvent::DisplayChanged)
                }
                WM_CLOSE => Some(MultiOverlayEvent::CloseRequested),
                WM_DESTROY => {
                    unsafe { PostQuitMessage(0) };
                    return LRESULT(0);
                }
                _ => None,
            },
        }
    };

    if let Some(ev) = event {
        let quit_on_close = matches!(ev, MultiOverlayEvent::CloseRequested);
        dispatch_synthetic_event(ev);
        if quit_on_close {
            unsafe { PostQuitMessage(0) };
        }
        return LRESULT(0);
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe fn paint_preview_window(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_invalid() {
        return;
    }
    let frame_opt = ACTIVE_MULTI.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|g| g.as_ref()?.preview_frame.clone())
    });
    if let Some(frame) = frame_opt {
        let w = frame.width as i32;
        let h = frame.height as i32;
        let expected = (frame.width as usize) * (frame.height as usize) * 4;
        if w > 0 && h > 0 && frame.rgba.len() == expected {
            unsafe {
                let mem_dc = CreateCompatibleDC(Some(hdc));
                if !mem_dc.is_invalid() {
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
                    if let Ok(dib) =
                        CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                        && !bits.is_null()
                    {
                        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, expected);
                        for i in (0..expected).step_by(4) {
                            dst[i] = frame.rgba[i + 2]; // B
                            dst[i + 1] = frame.rgba[i + 1]; // G
                            dst[i + 2] = frame.rgba[i]; // R
                            dst[i + 3] = 255;
                        }
                        let old = SelectObject(mem_dc, dib.into());
                        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
                        SelectObject(mem_dc, old);
                        let _ = DeleteObject(dib.into());
                    }
                    let _ = DeleteDC(mem_dc);
                }
            }
        }
    }
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Returns the HWND pointer value of the active primary bar overlay window, if running.
pub fn active_overlay_hwnd() -> Option<u64> {
    ACTIVE_MULTI.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|g| g.as_ref()?.bars.first().map(|b| b.hwnd.0 as u64))
    })
}

/// Returns the HWND pointer value of the non-layered live DWM preview window, if running.
pub fn active_preview_hwnd() -> Option<u64> {
    ACTIVE_MULTI.with(|slot| {
        slot.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|a| a.preview_hwnd.0 as u64))
    })
}
