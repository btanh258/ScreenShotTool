use super::theme;
use crate::icons::{self, Icon};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
    Input::KeyboardAndMouse::*,
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    WindowsAndMessaging::*,
};

pub(crate) const CLOSE_ID: i32 = 401;
pub(crate) const HEIGHT: i32 = 54;

pub(crate) fn hit(hwnd: HWND, l: LPARAM, height: i32) -> isize {
    let mut p = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    unsafe {
        ScreenToClient(hwnd, &mut p);
        if p.y >= 0 && p.y < height && ChildWindowFromPointEx(hwnd, p, CWP_SKIPINVISIBLE) == hwnd {
            HTCAPTION as isize
        } else {
            DefWindowProcW(hwnd, WM_NCHITTEST, 0, l)
        }
    }
}

pub(crate) fn attach(button: HWND) {
    unsafe {
        SetWindowSubclass(button, Some(track), 1, 0);
    }
}
unsafe extern "system" fn track(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    hot: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            WM_MOUSEMOVE if hot == 0 => {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
                SetWindowSubclass(hwnd, Some(track), id, 1);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            WM_MOUSELEAVE => {
                SetWindowSubclass(hwnd, Some(track), id, 0);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(track), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub(crate) fn close(item: &DRAWITEMSTRUCT, scale: f32, paper: u32, ink: u32, contrast: bool) {
    theme::fill(item.hDC, &item.rcItem, paper);
    close_glyph(item, scale, paper, ink, contrast)
}

pub(crate) fn close_glyph(item: &DRAWITEMSTRUCT, scale: f32, paper: u32, ink: u32, contrast: bool) {
    let dc = item.hDC;
    let px = |v: f32| (scale * v).round() as i32;
    let mut p = POINT::default();
    let hover = unsafe { GetCursorPos(&mut p) != 0 && WindowFromPoint(p) == item.hwndItem };
    let down = item.itemState & ODS_SELECTED != 0;
    let active = hover || down || item.itemState & ODS_FOCUS != 0;
    if active {
        let mut r = item.rcItem;
        unsafe {
            InflateRect(&mut r, -px(3.), -px(3.));
        }
        theme::round_rect(
            dc,
            r,
            px(9.),
            if contrast {
                ink
            } else if down {
                0x3220a0
            } else {
                0x4632cd
            },
            None,
        );
    }
    let pen = if !active {
        icons::rgb(ink)
    } else if contrast {
        icons::rgb(paper)
    } else {
        0xffffff
    };
    icons::draw(dc, Icon::Close, item.rcItem, px(18.), pen, pen);
}
