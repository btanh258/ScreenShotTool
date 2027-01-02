pub(crate) mod caption;
mod dialogs;
pub(crate) mod menu;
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
    GetAsyncKeyState, MOD_ALT, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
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
const REPEAT_KEY: i32 = 3;
const PAGE_KEY: i32 = 4;
const CAPTURE_TIMER: usize = 1;
const NOTIFICATION_TIMER: usize = 2;
const MENU_FRAME_TIMER: usize = 3;
const POPUP_TIMER: usize = 4;
const SEASON_TIMER: usize = 5;
const UPDATE_TIMER: usize = 6;
const UPDATE_INTERVAL: u32 = 24 * 60 * 60 * 1000;
const REFRESH_TRAY: u32 = WM_APP + 4;

struct Delay {
    mode: capture::Mode,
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
    static TRAY_STYLE:Cell<Option<(usize,i32)>>=const{Cell::new(None)};
    static ICON_ADDED: Cell<bool> = const { Cell::new(false) };
    static ICON_ATTEMPTS: Cell<u8> = const { Cell::new(0) };
    static READY: Cell<bool> = const { Cell::new(false) };
    static REPEAT_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static PAGE_REGISTERED: Cell<bool> = const { Cell::new(false) };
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
    dialogs::prompt(dialogs::Prompt::Message, owner, title, text);
}

pub(crate) fn confirm_update(body: &str) -> bool {
    dialogs::prompt(
        dialogs::Prompt::Update,
        null_mut(),
        "Có bản cập nhật mới",
        body,
    )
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
        SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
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
    publish_icon(hwnd, true)
}

pub(super) fn refresh_theme() {
    let hwnd = WINDOW.get();
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, REFRESH_TRAY, 0, 0);
        }
    }
}

// Explorer copies HICON on success. Load only the current size and release it
// immediately. The app and taskbar continue to use the main application icon.
fn publish_icon(hwnd: HWND, add: bool) -> bool {
    let config = settings::load();
    let scene = crate::seasons::index(&config, settings::dark_theme(&config));
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    if !add && TRAY_STYLE.get() == Some((scene, size)) {
        return true;
    }
    let mut data = notification(hwnd);
    data.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP | NIF_MESSAGE;
    data.uCallbackMessage = TRAY_MESSAGE;
    copy_notification(
        &mut data.szTip,
        &format!("ScreenShotTool · {}", crate::seasons::NAMES[scene / 2]),
    );
    unsafe {
        let handle = LoadImageW(
            module(),
            std::ptr::without_provenance(100 + scene),
            IMAGE_ICON,
            size,
            size,
            0,
        );
        data.hIcon = if handle.is_null() { icon(true) } else { handle };
        let ok = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &data) != 0;
        if !handle.is_null() {
            DestroyIcon(handle);
        }
        if ok {
            TRAY_STYLE.set(Some((scene, size)));
            if add {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
        ok
    }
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
    let body = text.to_owned();
    let title = if flags == NIIF_INFO {
        "Khởi động cùng Windows"
    } else {
        "Thông báo"
    };
    // A transient tip must not block tray startup or its message loop.
    if std::thread::Builder::new()
        .name("screenshot-tip".into())
        .spawn(move || {
            dialogs::prompt(dialogs::Prompt::Tip, null_mut(), title, &body);
        })
        .is_ok()
    {
        return;
    }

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
        UnregisterHotKey(hwnd, PAGE_KEY);
        UnregisterHotKey(hwnd, REPEAT_KEY);
        UnregisterHotKey(hwnd, CAPTURE_KEY);
        RegisterHotKey(hwnd, CAPTURE_KEY, key.modifiers | MOD_NOREPEAT, key.key) != 0
    };
    // A user-configured primary shortcut always takes priority.
    REPEAT_REGISTERED.set(unsafe {
        RegisterHotKey(
            hwnd,
            REPEAT_KEY,
            MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            u32::from(b'X'),
        ) != 0
    });
    PAGE_REGISTERED.set(unsafe {
        RegisterHotKey(
            hwnd,
            PAGE_KEY,
            MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            u32::from(b'S'),
        ) != 0
    });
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

fn schedule_updates(hwnd: HWND, enabled: bool) {
    unsafe {
        KillTimer(hwnd, UPDATE_TIMER);
        if enabled {
            SetTimer(hwnd, UPDATE_TIMER, 60_000, None);
        }
    }
}

pub(crate) fn edit_shortcuts(owner: HWND) {
    let hwnd = WINDOW.get();
    if !hwnd.is_null() {
        menu_capture::configure(false);
        unsafe {
            UnregisterHotKey(hwnd, CAPTURE_KEY);
            UnregisterHotKey(hwnd, REPEAT_KEY);
            UnregisterHotKey(hwnd, PAGE_KEY);
        };
        REPEAT_REGISTERED.set(false);
        PAGE_REGISTERED.set(false);
    }
    dialogs::show(dialogs::Page::Shortcuts, owner);
    if !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
        register_hotkey(hwnd);
    }
}

pub(crate) fn appearance(owner: HWND) {
    dialogs::show(dialogs::Page::Appearance, owner);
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
    let _frame = theme::FileDialogFrame::install();
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        return None;
    }
    let length = filename.iter().position(|&ch| ch == 0)?;
    Some(PathBuf::from(OsString::from_wide(&filename[..length])))
}

pub(crate) fn load_image(path: &Path) -> Result<image::RgbaImage, String> {
    let decoder = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|error| error.to_string())?
        .into_decoder()
        .map_err(|error| error.to_string())?;
    decode_image(decoder)
}

pub(crate) fn decode_image(
    mut decoder: impl image::ImageDecoder,
) -> Result<image::RgbaImage, String> {
    let (width, height) = decoder.dimensions();
    let mut limits = image::Limits::default();
    limits
        .reserve(
            decoder.total_bytes().max(
                u64::from(width)
                    .saturating_mul(u64::from(height))
                    .saturating_mul(4),
            ),
        )
        .map_err(|error| error.to_string())?;
    decoder
        .set_limits(limits)
        .map_err(|error| error.to_string())?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut decoded =
        image::DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    decoded.apply_orientation(orientation);
    Ok(decoded.into_rgba8())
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
    if let Err(error) = capture::start(frame, capture::Mode::Select) {
        message(hwnd, "Không thể chụp màn hình", &error);
    }
}

fn capture_hotkey(hwnd: HWND) {
    if DELAY.with_borrow(Option::is_some) || capture::busy() {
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
    queue_mode(hwnd, seconds, capture::Mode::Select);
}

fn queue_mode(hwnd: HWND, seconds: u64, mode: capture::Mode) {
    if DELAY.with_borrow(Option::is_some) || capture::busy() {
        return;
    }
    if IN_MENU.get() {
        unsafe { EndMenu() };
    }
    let delay = if seconds == 0 { 90 } else { seconds * 1_000 };
    let escape_registered =
        unsafe { RegisterHotKey(hwnd, CANCEL_KEY, MOD_NOREPEAT, u32::from(VK_ESCAPE)) != 0 };
    DELAY.replace(Some(Delay {
        mode,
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
                return Some(None);
            }
            delay.escape_down = down;
        }
        (Instant::now() >= delay.deadline).then_some(Some(delay.mode))
    });
    if let Some(capture_now) = action {
        finish_delay(hwnd);
        if let Some(mode) = capture_now
            && let Err(error) = capture::start(None, mode)
        {
            message(hwnd, "Không thể chụp màn hình", &error);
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
        menu::REPEAT => queue_mode(hwnd, 0, capture::Mode::Repeat),
        menu::SCROLL | menu::AUTO_SCROLL => queue_mode(
            hwnd,
            0,
            capture::Mode::Scroll {
                auto: command == menu::AUTO_SCROLL,
            },
        ),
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
            if dialogs::prompt(
                dialogs::Prompt::Clear,
                hwnd,
                "Xóa lịch sử ảnh?",
                "Ảnh trong lịch sử chụp sẽ bị xóa vĩnh viễn.\r\nẢnh bạn đã lưu ở thư mục khác vẫn được giữ lại.",
            ) && let Err(error) = settings::clear_history()
            {
                message(hwnd, "Không xóa được lịch sử ảnh", &error);
            }
        }
        menu::UPDATE => {
            updates::check(hwnd, false);
        }
        menu::AUTO_UPDATE => {
            let enabled = !updates::automatic(&config);
            match settings::set(updates::AUTO_KEY, enabled.into()) {
                Ok(()) => schedule_updates(hwnd, enabled),
                Err(error) => message(hwnd, "Không lưu được tùy chọn cập nhật", &error),
            }
        }
        menu::ABOUT => show_about(hwnd),
        menu::EDITOR => {
            if let Err(error) = editor::show_from_tray() {
                message(hwnd, "Không thể mở trình chỉnh sửa", &error);
            }
        }
        menu::EXIT => {
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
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
            schedule_updates(hwnd, updates::automatic(&settings::load()));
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
        WM_TIMER if w == UPDATE_TIMER => {
            if !updates::automatic(&settings::load()) {
                schedule_updates(hwnd, false);
            } else if !IN_MENU.get() && !capture::busy() && DELAY.with_borrow(Option::is_none) {
                unsafe {
                    SetTimer(hwnd, UPDATE_TIMER, UPDATE_INTERVAL, None);
                }
                updates::check(hwnd, true);
            } else {
                schedule_updates(hwnd, true);
            }
        }
        WM_TIMER if w == NOTIFICATION_TIMER => retry_icon(hwnd),
        WM_TIMER if w == MENU_FRAME_TIMER => menu_capture::expire(),
        WM_TIMER if w == POPUP_TIMER => menu_capture::popup_tick(),
        WM_DISPLAYCHANGE => {
            capture::display_changed();
            menu_capture::clear_popup();
            refresh_theme();
        }
        WM_TIMER if w == SEASON_TIMER => {
            unsafe {
                SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
            }
            refresh_theme();
        }
        WM_TIMECHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DPICHANGED => {
            unsafe {
                SetTimer(hwnd, SEASON_TIMER, crate::seasons::until_midnight(), None);
            }
            refresh_theme();
        }
        REFRESH_TRAY if ICON_ADDED.get() => {
            if !publish_icon(hwnd, false) {
                ICON_ADDED.set(false);
                ICON_ATTEMPTS.set(0);
                unsafe {
                    SetTimer(hwnd, NOTIFICATION_TIMER, 500, None);
                }
            }
        }
        ALT_RELEASED => menu_capture::released(),
        WM_HOTKEY if w == CAPTURE_KEY as usize => capture_hotkey(hwnd),
        WM_HOTKEY if w == REPEAT_KEY as usize => queue_mode(hwnd, 0, capture::Mode::Repeat),
        WM_HOTKEY if w == PAGE_KEY as usize => {
            queue_mode(hwnd, 0, capture::Mode::Scroll { auto: true })
        }
        WM_HOTKEY if w == CANCEL_KEY as usize => finish_delay(hwnd),
        WM_DESTROY => {
            capture::display_changed();
            editor::flush_preferences();
            menu_capture::configure(false);
            finish_delay(hwnd);
            WINDOW.set(null_mut());
            unsafe {
                UnregisterHotKey(hwnd, CAPTURE_KEY);
                UnregisterHotKey(hwnd, REPEAT_KEY);
                UnregisterHotKey(hwnd, PAGE_KEY);
                KillTimer(hwnd, NOTIFICATION_TIMER);
                KillTimer(hwnd, SEASON_TIMER);
                KillTimer(hwnd, UPDATE_TIMER);
                Shell_NotifyIconW(NIM_DELETE, &notification(hwnd));
                PostQuitMessage(0);
            }
        }
        other if other != 0 && other == TASKBAR_CREATED.get() => {
            ICON_ATTEMPTS.set(0);
            // Explorer may broadcast TaskbarCreated before it can accept icons.
            unsafe {
                SetTimer(hwnd, NOTIFICATION_TIMER, 500, None);
            }
            retry_icon(hwnd);
        }
        _ => return unsafe { DefWindowProcW(hwnd, command, w, l) },
    }
    0
}

#[cfg(test)]
mod tests {
    use image::ImageEncoder;

    #[test]
    fn phone_photo_is_opened_in_display_orientation() {
        let mut jpeg = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut jpeg);
        // Little-endian TIFF IFD containing Orientation = 6 (90 degrees clockwise).
        encoder
            .set_exif_metadata(vec![
                73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
            ])
            .unwrap();
        encoder
            .encode(&[128; 8 * 16 * 3], 8, 16, image::ExtendedColorType::Rgb8)
            .unwrap();
        let path = std::env::temp_dir().join(format!("sst-exif-{}.jpg", std::process::id()));
        crate::settings::preserve_file(&path, &jpeg).unwrap();
        let result = super::load_image(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(result.unwrap().dimensions(), (16, 8));
    }
}
