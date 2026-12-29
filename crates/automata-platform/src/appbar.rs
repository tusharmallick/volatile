//! AppBar work-area reservation (`SHAppBarMessage`) supporting all four screen
//! edges and guaranteed cleanup on drop / `--restore`.

use automata_shapes::{Edge, Rect};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    APPBARDATA, SHAppBarMessage,
};

/// Active Win32 AppBar registration for an overlay window.
#[derive(Debug)]
pub struct AppBarRegistration {
    hwnd: HWND,
    callback_msg: u32,
    registered: bool,
}

impl AppBarRegistration {
    pub fn register(hwnd_raw: u64, callback_msg: u32) -> Result<Self, String> {
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: callback_msg,
            ..Default::default()
        };
        let res = unsafe { SHAppBarMessage(ABM_NEW, &mut abd) };
        if res == 0 {
            return Err("SHAppBarMessage(ABM_NEW) returned 0".to_string());
        }
        Ok(Self {
            hwnd,
            callback_msg,
            registered: true,
        })
    }

    /// Reserves work area on `edge` within `monitor_bounds` of thickness `thickness_px`.
    /// Returns the actual granted rectangle.
    pub fn set_edge_rect(&mut self, edge: Edge, monitor_bounds: Rect, thickness_px: i32) -> Rect {
        let thickness = thickness_px.max(1);
        let (u_edge, desired) = match edge {
            Edge::Bottom => (
                ABE_BOTTOM,
                RECT {
                    left: monitor_bounds.left() as i32,
                    top: (monitor_bounds.bottom() as i32) - thickness,
                    right: monitor_bounds.right() as i32,
                    bottom: monitor_bounds.bottom() as i32,
                },
            ),
            Edge::Top => (
                ABE_TOP,
                RECT {
                    left: monitor_bounds.left() as i32,
                    top: monitor_bounds.top() as i32,
                    right: monitor_bounds.right() as i32,
                    bottom: (monitor_bounds.top() as i32) + thickness,
                },
            ),
            Edge::Left => (
                ABE_LEFT,
                RECT {
                    left: monitor_bounds.left() as i32,
                    top: monitor_bounds.top() as i32,
                    right: (monitor_bounds.left() as i32) + thickness,
                    bottom: monitor_bounds.bottom() as i32,
                },
            ),
            Edge::Right => (
                ABE_RIGHT,
                RECT {
                    left: (monitor_bounds.right() as i32) - thickness,
                    top: monitor_bounds.top() as i32,
                    right: monitor_bounds.right() as i32,
                    bottom: monitor_bounds.bottom() as i32,
                },
            ),
        };

        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: self.callback_msg,
            uEdge: u_edge,
            rc: desired,
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_QUERYPOS, &mut abd);
            match edge {
                Edge::Bottom => abd.rc.top = abd.rc.bottom - thickness,
                Edge::Top => abd.rc.bottom = abd.rc.top + thickness,
                Edge::Left => abd.rc.right = abd.rc.left + thickness,
                Edge::Right => abd.rc.left = abd.rc.right - thickness,
            }
            SHAppBarMessage(ABM_SETPOS, &mut abd);
        }
        Rect::from_ltrb(
            abd.rc.left as f32,
            abd.rc.top as f32,
            abd.rc.right as f32,
            abd.rc.bottom as f32,
        )
    }

    pub fn unregister(&mut self) {
        if !self.registered {
            return;
        }
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            ..Default::default()
        };
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
        self.registered = false;
    }
}

impl Drop for AppBarRegistration {
    fn drop(&mut self) {
        self.unregister();
    }
}
