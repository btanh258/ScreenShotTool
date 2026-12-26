// SetCapture routes mouse messages to us, but a shell banner can also process
// the underlying pointer input. Consume just the left-button pair starting
// over a live banner. Nothing is installed outside that capture session.
use super::{ACTIVE, Bounds, GetCapture};
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) const DOWN: u32 = WM_APP + 40;
pub(super) const UP: u32 = WM_APP + 41;

#[derive(Default)]
struct Route {
    regions: Vec<Bounds>,
    pressed: bool,
}

impl Route {
    fn event(&mut self, msg: u32, at: POINT, active: bool) -> Option<u32> {
        match msg {
            WM_LBUTTONDOWN if active && self.regions.iter().any(|b| b.contains(at)) => {
                self.pressed = true;
                Some(DOWN)
            }
            WM_LBUTTONUP if std::mem::take(&mut self.pressed) => Some(UP),
            _ => None,
        }
    }
}

thread_local! {
    static HOOK: Cell<HHOOK> = const { Cell::new(null_mut()) };
    static ROUTE: RefCell<Route> = const { RefCell::new(Route { regions: Vec::new(), pressed: false }) };
}

pub(super) fn install(regions: Vec<Bounds>) -> bool {
    let hook = unsafe {
        SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        return false;
    }
    HOOK.set(hook);
    ROUTE.replace(Route {
        regions,
        pressed: false,
    });
    true
}

pub(super) fn remove() {
    let hook = HOOK.replace(null_mut());
    if !hook.is_null() {
        ROUTE.take();
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w as u32, WM_LBUTTONDOWN | WM_LBUTTONUP) {
        let window = ACTIVE.get();
        if !window.is_null() {
            let pt = unsafe { (*(l as *const MSLLHOOKSTRUCT)).pt };
            let active = unsafe { GetForegroundWindow() == window || GetCapture() == window };
            let msg = ROUTE.with_borrow_mut(|r| r.event(w as u32, pt, active));
            if let Some(message) = msg {
                // Never crop, paint or wait on the input path.
                unsafe { PostMessageW(window, message, pt.x as usize, pt.y as isize) };
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_click_and_drag_never_duplicate_the_release() {
        let mut route = Route {
            regions: vec![Bounds::xywh(-396, 840, 396, 192)],
            pressed: false,
        };
        let inside = POINT { x: -260, y: 942 };
        let outside = POINT { x: 320, y: 110 };
        assert_eq!(route.event(WM_LBUTTONDOWN, inside, false), None);
        assert_eq!(route.event(WM_LBUTTONUP, inside, true), None);
        assert_eq!(route.event(WM_LBUTTONDOWN, outside, true), None);
        assert_eq!(route.event(WM_LBUTTONUP, inside, true), None);
        for end in [inside, outside] {
            assert_eq!(route.event(WM_LBUTTONDOWN, inside, true), Some(DOWN));
            assert_eq!(route.event(WM_MOUSEMOVE, end, true), None);
            assert_eq!(route.event(WM_LBUTTONUP, end, false), Some(UP));
            assert_eq!(route.event(WM_LBUTTONUP, end, true), None);
        }
    }
}
