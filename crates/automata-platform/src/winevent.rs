//! Out-of-context `SetWinEventHook` listener for event-driven taskbar window
//! tracking (foreground changes, window create/destroy, minimize/restore, title
//! changes, and window move/size drag start & end for smart auto-hide).
//!
//! Safety note: strictly uses `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`
//! — zero DLL or code injection into any foreign process. Events are delivered
//! through this thread's own message pump and cleaned up via `UnhookWinEvent`.

use std::cell::RefCell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND,
    EVENT_SYSTEM_MOVESIZESTART, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

/// Event category delivered by [`WinEventWatcher`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEventKind {
    /// Window list, foreground focus, minimize/restore, or title changed.
    WindowsChanged,
    /// User began dragging or resizing a top-level window.
    MoveSizeStart,
    /// User finished dragging or resizing a top-level window.
    MoveSizeEnd,
}

type WinEventCallback = Box<dyn Fn(WinEventKind)>;

thread_local! {
    static WIN_EVENT_CALLBACK: RefCell<Option<WinEventCallback>> = const { RefCell::new(None) };
}

/// RAII handle holding active out-of-context WinEvent hooks on the UI thread.
#[derive(Debug)]
pub struct WinEventWatcher {
    hooks: Vec<HWINEVENTHOOK>,
}

impl WinEventWatcher {
    /// Registers event-driven hooks invoking `on_change` whenever a relevant
    /// top-level window event fires on the desktop.
    pub fn start(on_change: impl Fn() + 'static) -> Self {
        Self::start_ex(move |kind| {
            if kind == WinEventKind::WindowsChanged {
                on_change();
            }
        })
    }

    /// Registers event-driven hooks delivering [`WinEventKind`] notifications
    /// including `MoveSizeStart` / `MoveSizeEnd` for smart reveal suppression.
    pub fn start_ex(on_event: impl Fn(WinEventKind) + 'static) -> Self {
        WIN_EVENT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(on_event));
        });

        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ];
        let mut hooks = Vec::with_capacity(ranges.len());
        for (min_ev, max_ev) in ranges {
            let h =
                unsafe { SetWinEventHook(min_ev, max_ev, None, Some(winevent_proc), 0, 0, flags) };
            if !h.is_invalid() {
                hooks.push(h);
            }
        }
        Self { hooks }
    }
}

impl Drop for WinEventWatcher {
    fn drop(&mut self) {
        for h in self.hooks.drain(..) {
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
        WIN_EVENT_CALLBACK.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
}

unsafe extern "system" fn winevent_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_invalid() {
        return;
    }
    let kind = match event {
        EVENT_SYSTEM_MOVESIZESTART => WinEventKind::MoveSizeStart,
        EVENT_SYSTEM_MOVESIZEEND => WinEventKind::MoveSizeEnd,
        EVENT_OBJECT_CREATE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_NAMECHANGE => {
            // Filter object events down to top-level windows only (avoids text/caret floods).
            if id_object != OBJID_WINDOW.0 || id_child != 0 {
                return;
            }
            WinEventKind::WindowsChanged
        }
        _ => WinEventKind::WindowsChanged,
    };
    WIN_EVENT_CALLBACK.with(|slot| {
        if let Ok(guard) = slot.try_borrow()
            && let Some(cb) = guard.as_ref()
        {
            cb(kind);
        }
    });
}
