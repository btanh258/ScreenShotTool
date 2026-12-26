mod dialogs;
mod menu;
mod menu_capture;
mod shortcut;
mod startup;
pub(crate) mod theme;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_ALT, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::capture::placement;
use crate::{capture, editor, settings, updates};

pub(crate) use shortcut::Shortcut;

const TRAY_MESSAGE: u32 = WM_APP + 1;
const FIRST_MESSAGE: u32 = WM_APP + 2;
const ALT_RELEASED: u32 = WM_APP + 3;
const TRAY_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const CAPTURE_KEY: i32 = 1;
const CANCEL_KEY: i32 = 2;
const CAPTURE_TIMER: usize = 1;
const NOTIFICATION_TIMER: usize = 2;
const MENU_FRAME_TIMER: usize = 3;
const POPUP_TIMER: usize = 4;

struct Delay {
    deadline: Instant,
    escape_registered: bool,
    escape_down: bool,
}

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static OPEN_ON_START: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static WARNED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static IN_MENU: Cell<bool> = const { Cell::new(false) };
    static MENU_SHOT: Cell<Option<capture::Frame>> = const { Cell::new(None) };
    static DELAY: RefCell<Option<Delay>> = const { RefCell::new(None) };
    static ICON_ADDED: Cell<bool> = const { Cell::new(false) };
    static ICON_ATTEMPTS: Cell<u8> = const { Cell::new(0) };
    static READY: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn module() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}

fn icon(small: bool) -> HICON {
    let (width, height) = if small {
        unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON)) }
    } else {
        unsafe { (GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON)) }
    };
    let loaded = unsafe {
        LoadImageW(
            module(),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            width,
            height,
            LR_SHARED,
        )
    };
    if loaded.is_null() {
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    } else {
        loaded
    }
}

pub(crate) fn message(owner: HWND, title: &str, text: &str) {
    let flags = MB_OK | MB_ICONWARNING | if owner.is_null() { MB_SETFOREGROUND } else { 0 };
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), wide(title).as_ptr(), flags) };
}

pub(crate) fn run(open: Option<PathBuf>) -> Result<(), String> {
    let name = wide("ScreenShotTool.Rust.Tray");
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(window_proc),
        hInstance: module(),
        hIcon: icon(false),
        hIconSm: icon(true),
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    unsafe {
        if RegisterClassExW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name.as_ptr(),
            wide("ScreenShotTool").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module(),
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        WINDOW.set(hwnd);
        TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        OPEN_ON_START.replace(open);
        ICON_ADDED.set(add_icon(hwnd));
        if !ICON_ADDED.get() {
            SetTimer(hwnd, NOTIFICATION_TIMER, 500, None);
        }
        register_hotkey(hwnd);
        PostMessageW(hwnd, FIRST_MESSAGE, 0, 0);
        let mut message = MSG::default();
        let status = loop {
            let result = GetMessageW(&mut message, null_mut(), 0, 0);
            if result <= 0 {
                break result;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        };
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        if status < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if message.wParam != 0 {
            return Err("Không thể xác nhận cập nhật ScreenShotTool.".into());
        }
    }
    Ok(())
}

fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    }
}

fn copy_notification<const N: usize>(buffer: &mut [u16; N], value: &str) {
    for (slot, value) in buffer.iter_mut().take(N - 1).zip(value.encode_utf16()) {
        *slot = value;
    }
}

fn add_icon(hwnd: HWND) -> bool {
    let mut data = notification(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = TRAY_MESSAGE;
    data.hIcon = icon(true);
    copy_notification(&mut data.szTip, "Công cụ Chụp màn hình");
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    true
}

fn signal_ready() {
    if ICON_ADDED.get() && !READY.replace(true) {
        if updates::python::ready().is_err() {
            // Give the legacy installer control while its original files are still backed up.
            unsafe { PostQuitMessage(1) };
            return;
        }
        updates::ready();
    }
}

fn retry_icon(hwnd: HWND) {
    ICON_ADDED.set(add_icon(hwnd));
    let attempts = ICON_ATTEMPTS.get().saturating_add(1);
    ICON_ATTEMPTS.set(attempts);
    if ICON_ADDED.get() || attempts >= 12 {
        unsafe { KillTimer(hwnd, NOTIFICATION_TIMER) };
    }
    if !ICON_ADDED.get() && attempts >= 12 && updates::python::pending() {
        unsafe { PostQuitMessage(1) };
        return;
    }
    signal_ready();
}

fn balloon(hwnd: HWND, text: &str, flags: u32) {
    let mut data = notification(hwnd);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = flags;
    copy_notification(&mut data.szInfoTitle, "ScreenShotTool");
    copy_notification(&mut data.szInfo, text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

fn register_hotkey(hwnd: HWND) {
    let config = settings::load();
    let [value, ..] = shortcut::configured(&config);
    let key = Shortcut::parse(&value, true, false).expect("configured capture shortcut is valid");
    let registered = unsafe {
        UnregisterHotKey(hwnd, CAPTURE_KEY);
        RegisterHotKey(hwnd, CAPTURE_KEY, key.modifiers | MOD_NOREPEAT, key.key) != 0
    };
    menu_capture::configure(registered && key.modifiers & MOD_ALT != 0);
    if !registered && WARNED.with_borrow_mut(|warned| warned.insert(key.text.clone())) {
        balloon(
            hwnd,
            &format!(
                "{} đang được ứng dụng khác sử dụng. Bạn vẫn có thể chụp từ menu khay hoặc đổi phím tắt.",
                key.text
            ),
            NIIF_WARNING,
        );
    }
}

pub(crate) fn edit_shortcuts(owner: HWND) {
    let hwnd = WINDOW.get();
    if !hwnd.is_null() {
        menu_capture::configure(false);
        unsafe { UnregisterHotKey(hwnd, CAPTURE_KEY) };
    }
    dialogs::show(dialogs::Page::Shortcuts, owner);
    if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
        register_hotkey(hwnd);
    }
}

pub(crate) fn show_about(owner: HWND) {
    dialogs::show(dialogs::Page::About, owner);
}

pub(crate) fn choose_image(owner: HWND) -> Option<PathBuf> {
    let filter = wide(
        "Tất cả ảnh\0*.png;*.webp;*.jpg;*.jpeg;*.bmp;*.gif;*.tif;*.tiff;*.ico\0Tất cả tệp\0*.*\0",
    );
    let title = wide("Mở ảnh");
    let mut filename = vec![0u16; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let length = filename.iter().position(|&ch| ch == 0)?;
    Some(PathBuf::from(OsString::from_wide(&filename[..length])))
}

pub(crate) fn load_image(path: &Path) -> Result<image::RgbaImage, String> {
    image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|error| error.to_string())?
        .decode()
        .map(|image| image.into_rgba8())
        .map_err(|error| error.to_string())
}

fn open_image(owner: HWND, path: &Path) {
    if let Err(error) =
        load_image(path).and_then(|image| editor::open_named(image, Some(path.to_owned())))
    {
        message(
            owner,
            "Không mở được ảnh",
            &format!("{}\n\n{error}", path.display()),
        );
    }
}

fn start_capture(hwnd: HWND, frame: Option<capture::Frame>) {
    if let Err(error) = capture::start(frame) {
        message(hwnd, "Không thể chụp màn hình", &error);
    }
}

fn capture_hotkey(hwnd: HWND) {
    if DELAY.with_borrow(Option::is_some) {
        return;
    }
    let frame = menu_capture::hotkey_frame();
    if IN_MENU.get() {
        // TrackPopupMenu runs a nested message loop. Freeze before ending it,
        // then let the loop unwind before the overlay takes mouse capture.
        let frame = frame.map_or_else(capture::Frame::freeze, Ok);
        match frame {
            Ok(frame) => {
                MENU_SHOT.set(Some(frame));
                unsafe { EndMenu() };
            }
            Err(error) => message(hwnd, "Không thể chụp màn hình", &error),
        }
    } else {
        start_capture(hwnd, frame);
    }
}

fn queue_capture(hwnd: HWND, seconds: u64) {
    if DELAY.with_borrow(Option::is_some) {
        return;
    }
    if IN_MENU.get() {
        unsafe { EndMenu() };
    }
    let delay = if seconds == 0 { 90 } else { seconds * 1_000 };
    let escape_registered =
        unsafe { RegisterHotKey(hwnd, CANCEL_KEY, MOD_NOREPEAT, u32::from(VK_ESCAPE)) != 0 };
    DELAY.replace(Some(Delay {
        deadline: Instant::now() + Duration::from_millis(delay),
        escape_registered,
        escape_down: unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) < 0 },
    }));
    let tick = if escape_registered { delay as u32 } else { 20 };
    if unsafe { SetTimer(hwnd, CAPTURE_TIMER, tick, None) } == 0 {
        finish_delay(hwnd);
        message(
            hwnd,
            "Không thể chụp màn hình",
            &std::io::Error::last_os_error().to_string(),
        );
    }
}

fn finish_delay(hwnd: HWND) {
    if let Some(delay) = DELAY.take() {
        unsafe {
            KillTimer(hwnd, CAPTURE_TIMER);
            if delay.escape_registered {
                UnregisterHotKey(hwnd, CANCEL_KEY);
            }
        }
    }
}

fn capture_tick(hwnd: HWND) {
    let action = DELAY.with_borrow_mut(|pending| {
        let delay = pending.as_mut()?;
        if !delay.escape_registered {
            let down = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) < 0 };
            if down && !delay.escape_down {
                return Some(false);
            }
            delay.escape_down = down;
        }
        (Instant::now() >= delay.deadline).then_some(true)
    });
    if let Some(capture_now) = action {
        finish_delay(hwnd);
        if capture_now {
            start_capture(hwnd, None);
        }
    }
}

fn show_menu(hwnd: HWND, point: POINT) {
    if IN_MENU.replace(true) {
        return;
    }
    let config = settings::load();
    let [hotkey, ..] = shortcut::configured(&config);
    let startup = startup::read().unwrap_or(startup::State::Unregistered);
    let recent: Vec<_> = settings::recent().into_iter().take(8).collect();
    let command = menu::select(hwnd, point, &config, &hotkey, startup, &recent);
    IN_MENU.set(false);
    if let Some(frame) = MENU_SHOT.take() {
        return start_capture(hwnd, Some(frame));
    }
    match command {
        menu::CAPTURE => queue_capture(hwnd, 0),
        menu::DELAY_3 => queue_capture(hwnd, 3),
        menu::DELAY_5 => queue_capture(hwnd, 5),
        menu::DELAY_10 => queue_capture(hwnd, 10),
        menu::TOGGLE_TOAST => {
            if let Err(error) = capture::set_toast_enabled(!capture::toast_enabled(&config)) {
                message(hwnd, "Không lưu được cài đặt thông báo", &error);
            }
        }
        id @ menu::TOAST_POSITION..=menu::TOAST_CUSTOM => {
            let key = placement::CORNERS
                .get((id - menu::TOAST_POSITION) as usize)
                .map_or("custom", |&(key, _)| key);
            match placement::select(key) {
                Ok(()) => capture::reposition(),
                Err(error) => message(hwnd, "Không lưu được vị trí thông báo", &error),
            }
        }
        menu::STARTUP => match startup::toggle() {
            Ok(startup::State::DisabledByWindows) => balloon(
                hwnd,
                "Mục khởi động đã được đăng ký. Bật ScreenShotTool trong Cài đặt → Ứng dụng → Khởi động.",
                NIIF_INFO,
            ),
            Err(error) => balloon(
                hwnd,
                &format!("Không đổi được thiết lập khởi động cùng Windows. {error}"),
                NIIF_WARNING,
            ),
            _ => {}
        },
        menu::OPEN => {
            if let Some(path) = choose_image(hwnd) {
                open_image(hwnd, &path);
            }
        }
        menu::CLEAR => {
            if let Err(error) = settings::clear_history() {
                message(hwnd, "Không xóa được lịch sử ảnh", &error);
            }
        }
        menu::UPDATE => {
            updates::check(hwnd);
        }
        menu::ABOUT => show_about(hwnd),
        menu::EXIT => {
            unsafe { DestroyWindow(hwnd) };
        }
        id if id >= menu::RECENT => {
            if let Some(path) = recent.get((id - menu::RECENT) as usize) {
                open_image(hwnd, path);
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, command: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match command {
        FIRST_MESSAGE => {
            signal_ready();
            let open = OPEN_ON_START.take();
            if let Some(path) = open {
                open_image(hwnd, &path);
            }
        }
        TRAY_MESSAGE => match (l as u32) & 0xffff {
            WM_LBUTTONDBLCLK | NIN_KEYSELECT => queue_capture(hwnd, 0),
            WM_CONTEXTMENU | WM_RBUTTONUP => {
                let mut point = POINT::default();
                unsafe { GetCursorPos(&mut point) };
                show_menu(hwnd, point);
            }
            _ => {}
        },
        WM_MEASUREITEM
            if l != 0 && unsafe { menu::measure(&mut *(l as *mut MEASUREITEMSTRUCT)) } =>
        {
            return 1;
        }
        WM_DRAWITEM if l != 0 && unsafe { menu::draw(&*(l as *const DRAWITEMSTRUCT)) } => return 1,
        WM_TIMER if w == CAPTURE_TIMER => capture_tick(hwnd),
        WM_TIMER if w == NOTIFICATION_TIMER => retry_icon(hwnd),
        WM_TIMER if w == MENU_FRAME_TIMER => menu_capture::expire(),
        WM_TIMER if w == POPUP_TIMER => menu_capture::popup_tick(),
        WM_DISPLAYCHANGE => menu_capture::clear_popup(),
        ALT_RELEASED => drop(menu_capture::take()),
        WM_HOTKEY if w == CAPTURE_KEY as usize => capture_hotkey(hwnd),
        WM_HOTKEY if w == CANCEL_KEY as usize => finish_delay(hwnd),
        WM_DESTROY => {
            menu_capture::configure(false);
            finish_delay(hwnd);
            WINDOW.set(null_mut());
            unsafe {
                UnregisterHotKey(hwnd, CAPTURE_KEY);
                KillTimer(hwnd, NOTIFICATION_TIMER);
                Shell_NotifyIconW(NIM_DELETE, &notification(hwnd));
                PostQuitMessage(0);
            }
        }
        other if other != 0 && other == TASKBAR_CREATED.get() => {
            retry_icon(hwnd);
        }
        _ => return unsafe { DefWindowProcW(hwnd, command, w, l) },
    }
    0
}
