//! A native popup consumes Alt and closes before RegisterHotKey delivers Alt+X.
//! Watch for Alt only while a popup is visible or its chord is still pending.
use super::{ALT_RELEASED, DELAY, MENU_FRAME_TIMER, WINDOW, module};
use crate::capture::Frame;
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_MENU, VK_RMENU};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const LIFETIME: Duration = Duration::from_secs(2);

thread_local! {
    static EVENTS: Cell<HWINEVENTHOOK> = const { Cell::new(null_mut()) };
    static ALT_HOOK: Cell<HHOOK> = const { Cell::new(null_mut()) };
    static POPUP: Cell<HWND> = const { Cell::new(null_mut()) };
    static PENDING: RefCell<Option<(Instant, Frame)>> = const { RefCell::new(None) };
}

pub(super) fn configure(enabled: bool) {
    let events = EVENTS.replace(null_mut());
    if !events.is_null() {
        unsafe { UnhookWinEvent(events) };
    }
    POPUP.set(null_mut());
    drop(take());
    if enabled {
        EVENTS.set(unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_MENUPOPUPSTART,
                EVENT_SYSTEM_MENUPOPUPEND,
                null_mut(),
                Some(popup_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        });
    }
}

unsafe extern "system" fn popup_event(
    hook: HWINEVENTHOOK,
    event: u32,
    popup: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if hook != EVENTS.get() || popup.is_null() {
        return;
    }
    if event == EVENT_SYSTEM_MENUPOPUPSTART {
        // Keep the root popup when a submenu opens and closes.
        if unsafe { IsWindowVisible(POPUP.get()) } == 0 {
            POPUP.set(popup);
        }
        if ALT_HOOK.get().is_null() {
            ALT_HOOK.set(unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(alt), module(), 0) });
        }
    } else if POPUP.get() == popup {
        POPUP.set(null_mut());
        unhook_if_idle();
    }
}

fn unhook_if_idle() {
    if POPUP.get().is_null() && PENDING.with_borrow(Option::is_none) {
        let hook = ALT_HOOK.replace(null_mut());
        if !hook.is_null() {
            unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

unsafe extern "system" fn alt(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(
            unsafe { (*(l as *const KBDLLHOOKSTRUCT)).vkCode } as u16,
            VK_MENU | VK_LMENU | VK_RMENU
        )
    {
        match w as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN
                if unsafe { IsWindowVisible(POPUP.get()) } != 0
                    && PENDING.with_borrow(Option::is_none)
                    && DELAY.with_borrow(Option::is_none) =>
            {
                // Only the pixel copy must precede Alt. Defer all analysis and UI
                // until Windows confirms the registered capture shortcut.
                if let Ok(frame) = Frame::freeze()
                    && unsafe {
                        SetTimer(
                            WINDOW.get(),
                            MENU_FRAME_TIMER,
                            LIFETIME.as_millis() as u32,
                            None,
                        )
                    } != 0
                {
                    PENDING.replace(Some((Instant::now(), frame)));
                }
            }
            // A fast key-up can run here before the tray thread dispatches
            // WM_HOTKEY. Queue cleanup behind the already posted shortcut.
            WM_KEYUP | WM_SYSKEYUP if PENDING.with_borrow(Option::is_some) => unsafe {
                PostMessageW(WINDOW.get(), ALT_RELEASED, 0, 0);
            },
            _ => {}
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

pub(super) fn take() -> Option<Frame> {
    let pending = PENDING.take();
    if pending.is_some() {
        unsafe { KillTimer(WINDOW.get(), MENU_FRAME_TIMER) };
    }
    unhook_if_idle();
    pending
        .filter(|(time, _)| time.elapsed() < LIFETIME)
        .map(|(_, frame)| frame)
}

pub(super) fn expire() {
    if PENDING.with_borrow(|p| p.as_ref().is_some_and(|(t, _)| t.elapsed() >= LIFETIME)) {
        drop(take());
    }
}
