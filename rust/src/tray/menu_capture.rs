//! A native popup consumes Alt and closes before RegisterHotKey delivers Alt+X.
//! Watch for Alt only while a popup is visible or its chord is still pending.
use super::{ALT_RELEASED, DELAY, MENU_FRAME_TIMER, POPUP_TIMER, WINDOW, module};
use crate::capture::{Frame, PopupImage};
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_MENU, VK_RMENU};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const LIFETIME: Duration = Duration::from_secs(2);
const MENU_ANIMATION_MS: u32 = 150;
const CHORD_MS: u32 = 500;

thread_local! {
    static EVENTS: Cell<HWINEVENTHOOK> = const { Cell::new(null_mut()) };
    static ALT_HOOK: Cell<HHOOK> = const { Cell::new(null_mut()) };
    static POPUP: Cell<HWND> = const { Cell::new(null_mut()) };
    static PENDING: RefCell<Option<(Instant, Frame)>> = const { RefCell::new(None) };
    static PREVIEW: Cell<Vec<PopupImage>> = const { Cell::new(Vec::new()) };
    static ELEVATED: Cell<bool> = const { Cell::new(false) };
    static CLOSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(super) fn configure(enabled: bool) {
    let events = EVENTS.replace(null_mut());
    if !events.is_null() {
        unsafe { UnhookWinEvent(events) };
    }
    POPUP.set(null_mut());
    ELEVATED.set(false);
    clear_popup();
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
            clear_popup();
            POPUP.set(popup);
            ELEVATED.set(elevated_owner(popup));
        }
        if ELEVATED.get() && DELAY.with_borrow(Option::is_none) {
            unsafe { SetTimer(WINDOW.get(), POPUP_TIMER, MENU_ANIMATION_MS, None) };
        }
        if ALT_HOOK.get().is_null() {
            ALT_HOOK.set(unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(alt), module(), 0) });
        }
    } else if POPUP.get() == popup {
        POPUP.set(null_mut());
        ELEVATED.set(false);
        unsafe { KillTimer(WINDOW.get(), POPUP_TIMER) };
        let images = PREVIEW.take();
        if !images.is_empty()
            && PENDING.with_borrow(Option::is_none)
            && unsafe { SetTimer(WINDOW.get(), POPUP_TIMER, CHORD_MS, None) } != 0
        {
            PREVIEW.set(images);
            CLOSED.set(Some(Instant::now()));
        }
        unhook_if_idle();
    } else if ELEVATED.get() {
        // During Alt dismissal, child menus close just before the parent.
        // Refresh only if the root is still open after the animation.
        unsafe { SetTimer(WINDOW.get(), POPUP_TIMER, MENU_ANIMATION_MS, None) };
    }
}

// A normal process may never receive the Alt hook for an elevated menu.
// Query only elevation, and keep just the visible menu rectangle in memory.
fn elevated_owner(popup: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(popup, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut token = null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        CloseHandle(process);
        if opened == 0 {
            return false;
        }
        let mut info = TOKEN_ELEVATION::default();
        let mut length = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            (&mut info as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        CloseHandle(token);
        read != 0 && info.TokenIsElevated != 0
    }
}

pub(super) fn clear_popup() {
    unsafe { KillTimer(WINDOW.get(), POPUP_TIMER) };
    PREVIEW.set(Vec::new());
    CLOSED.set(None);
    unhook_if_idle();
}

pub(super) fn popup_tick() {
    let popup = POPUP.get();
    if popup.is_null() {
        if CLOSED
            .get()
            .is_none_or(|t| t.elapsed().as_millis() >= u128::from(CHORD_MS))
        {
            clear_popup();
        }
        return;
    }
    clear_popup();
    if unsafe { IsWindowVisible(popup) } != 0 && DELAY.with_borrow(Option::is_none) {
        PREVIEW.set(PopupImage::read_chain(popup));
    }
}

pub(super) fn hotkey_frame() -> Option<Frame> {
    let frame = take();
    let popup = PREVIEW.take();
    let closed = CLOSED.take();
    clear_popup();
    if frame.is_some() {
        return frame;
    }
    if popup.is_empty()
        || closed.is_some_and(|t| t.elapsed().as_millis() >= u128::from(CHORD_MS))
        || unsafe { IsWindowVisible(POPUP.get()) } != 0
    {
        return None;
    }
    let mut current = Frame::freeze().ok()?;
    for image in popup {
        image.restore(&mut current);
    }
    Some(current)
}

fn unhook_if_idle() {
    if POPUP.get().is_null() && CLOSED.get().is_none() && PENDING.with_borrow(Option::is_none) {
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
            // If Alt is pressed *after* dismissal, this is a new shortcut.
            WM_KEYDOWN | WM_SYSKEYDOWN if CLOSED.get().is_some() => clear_popup(),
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
