use std::cell::Cell;
use std::ptr::{null, null_mut};

use serde_json::Value;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::shortcut::{self, ACTIONS, CAPTIONS, DEFAULTS};
use super::theme::{self, Theme, scale};
use super::{Shortcut, edit_shortcuts, icon, message, module, settings, wide};
use crate::icons::Icon;

const SAVE: i32 = 1;
const CLOSE: i32 = 2;
const RESET: i32 = 3;
const EDIT: i32 = 4;
const GITHUB: i32 = 5;
const LICENSE: i32 = 6;
const FEEDBACK: i32 = 9;
const FIRST_INPUT: i32 = 20;
const TABBABLE: u32 = WS_TABSTOP;
const TEXT_STYLE: u32 = SS_NOPREFIX | SS_CENTERIMAGE;
const STYLE: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
const EXT_STYLE: u32 = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Shortcuts,
    About,
    License,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Muted,
    Title,
    Heading,
    Keycap,
    Edit,
    Note,
    Feedback,
    Button,
    Primary,
}

struct Control {
    hwnd: Cell<HWND>,
    hovered: Cell<bool>,
    id: i32,
    text: String,
    kind: Kind,
    rect: [i32; 4],
}

struct Dialog {
    page: Page,
    dpi: Cell<u32>,
    body: Cell<HFONT>,
    heading: Cell<HFONT>,
    title: Cell<HFONT>,
    window: HBRUSH,
    input: HBRUSH,
    panel: HBRUSH,
    theme: Theme,
    width: i32,
    height: i32,
    controls: Vec<Control>,
}

impl Dialog {
    fn new(page: Page, config: &Value) -> Self {
        let theme = Theme::from_config(config);
        let (width, height) = match page {
            Page::Shortcuts => (520, 417),
            Page::About => (548, 506),
            Page::License => (592, 402),
        };
        let mut dialog = Self {
            page,
            dpi: Cell::new(96),
            theme,
            body: Cell::new(null_mut()),
            heading: Cell::new(null_mut()),
            title: Cell::new(null_mut()),
            window: unsafe { CreateSolidBrush(theme.window) },
            input: unsafe { CreateSolidBrush(theme.input) },
            panel: unsafe { CreateSolidBrush(theme.panel) },
            width,
            height,
            controls: Vec::new(),
        };
        match page {
            Page::Shortcuts => dialog.shortcuts(config),
            Page::About => dialog.about(config),
            Page::License => dialog.license(),
        }
        dialog
    }

    fn control(&mut self, id: i32, text: &str, kind: Kind, rect: [i32; 4]) {
        self.controls.push(Control {
            hwnd: Cell::new(null_mut()),
            hovered: Cell::new(false),
            id,
            text: text.to_owned(),
            kind,
            rect,
        });
    }

    fn text(&mut self, text: &str, kind: Kind, y: i32, height: i32) {
        self.control(0, text, kind, [22, y, self.width - 44, height]);
    }

    fn button(&mut self, id: i32, text: &str, x: i32, width: i32, primary: bool) {
        let kind = if primary { Kind::Primary } else { Kind::Button };
        self.control(id, text, kind, [x, self.height - 54, width, 33]);
    }

    fn shortcuts(&mut self, config: &Value) {
        self.text("Gán phím tắt", Kind::Title, 18, 31);
        self.text(
            "Bấm tổ hợp phím hoặc nhập trực tiếp vào ô.",
            Kind::Muted,
            53,
            24,
        );
        self.text("Chụp màn hình", Kind::Heading, 92, 22);
        self.text("Trình chỉnh sửa", Kind::Heading, 162, 22);
        let values = shortcut::configured(config);
        for (index, y) in [119, 190, 226, 262, 298].into_iter().enumerate() {
            self.control(0, CAPTIONS[index], Kind::Text, [22, y, 248, 27]);
            self.control(
                FIRST_INPUT + index as i32,
                &values[index],
                Kind::Edit,
                [282, y, 216, 27],
            );
        }
        self.control(FEEDBACK, "", Kind::Feedback, [22, 331, 476, 23]);
        self.button(RESET, "Khôi phục mặc định", 152, 166, false);
        self.button(CLOSE, "Hủy", 326, 80, false);
        self.button(SAVE, "Lưu", 414, 84, true);
    }

    fn about(&mut self, config: &Value) {
        let [capture, undo, redo, delete, edit] = shortcut::configured(config);
        self.text("ScreenShotTool", Kind::Title, 18, 31);
        self.text(
            &format!("Phiên bản {}", env!("CARGO_PKG_VERSION")),
            Kind::Muted,
            53,
            24,
        );
        self.text("Chụp màn hình", Kind::Heading, 91, 24);
        let capture_rows = [
            ("Mở lớp phủ chụp màn hình", capture.as_str()),
            ("Chụp toàn bộ desktop", "Enter"),
            ("Chụp cửa sổ hoặc desktop", "Space"),
            ("Hủy chụp", "Esc"),
        ];
        for (index, (caption, key)) in capture_rows.into_iter().enumerate() {
            self.about_row(caption, key, 120 + 26 * index as i32);
        }
        self.text("Trình chỉnh sửa", Kind::Heading, 232, 24);
        let editor_rows = [
            ("Hoàn tác / Làm lại", format!("{undo} / {redo}")),
            ("Chọn tất cả / Xóa vùng chọn", format!("Ctrl+A / {delete}")),
            ("Sửa văn bản", edit),
            ("Mở / Lưu / Sao chép", "Ctrl+O / Ctrl+S / Ctrl+C".into()),
            ("Thu phóng vừa khung", "Ctrl+0".into()),
            ("Di chuyển 1 / 10 pixel", "Mũi tên / Shift+Mũi tên".into()),
            ("Xác nhận / Hủy cắt", "Enter / Esc".into()),
        ];
        for (index, (caption, key)) in editor_rows.into_iter().enumerate() {
            self.about_row(caption, &key, 261 + 26 * index as i32);
        }
        self.button(LICENSE, "Giấy phép WebP", 37, 158, false);
        self.button(GITHUB, "GitHub", 203, 84, false);
        self.button(EDIT, "Gán phím tắt…", 295, 139, false);
        self.button(CLOSE, "Đóng", 442, 84, true);
    }

    fn about_row(&mut self, caption: &str, key: &str, y: i32) {
        self.control(0, caption, Kind::Text, [22, y, 290, 23]);
        self.control(0, key, Kind::Keycap, [319, y, 207, 23]);
    }

    fn license(&mut self) {
        self.text("Giấy phép WebP", Kind::Title, 18, 31);
        self.text("image-webp · MIT", Kind::Muted, 53, 24);
        let license = include_str!("../../assets/image-webp-LICENSE-MIT")
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        self.control(0, &license, Kind::Note, [22, 89, 548, 243]);
        self.button(CLOSE, "Đóng", 486, 84, true);
    }

    fn get(&self, id: i32) -> HWND {
        self.controls
            .iter()
            .find(|control| control.id == id)
            .map_or(null_mut(), |control| control.hwnd.get())
    }

    fn default_id(&self) -> i32 {
        if self.page == Page::Shortcuts {
            SAVE
        } else {
            CLOSE
        }
    }

    fn inputs(&self) -> Option<[String; 5]> {
        let handles: [HWND; 5] = std::array::from_fn(|index| self.get(FIRST_INPUT + index as i32));
        if handles.iter().any(|handle| handle.is_null()) || self.get(SAVE).is_null() {
            return None;
        }
        Some(handles.map(window_text))
    }

    fn validate(&self) -> Option<[String; 5]> {
        let result = shortcut::validate(&self.inputs()?);
        let feedback = result.as_ref().err().map_or("", String::as_str);
        unsafe {
            SetWindowTextW(self.get(FEEDBACK), wide(feedback).as_ptr());
            EnableWindow(self.get(SAVE), i32::from(result.is_ok()));
        }
        result.ok()
    }

    fn layout(&self, dpi: u32) {
        self.dpi.set(dpi);
        let old = [
            self.body.replace(theme::font(14, FW_NORMAL as i32, dpi)),
            self.heading
                .replace(theme::font(15, FW_SEMIBOLD as i32, dpi)),
            self.title.replace(theme::font(23, FW_SEMIBOLD as i32, dpi)),
        ];
        for control in &self.controls {
            let selected = match control.kind {
                Kind::Title => self.title.get(),
                Kind::Heading => self.heading.get(),
                _ => self.body.get(),
            };
            let [x, y, width, height] = control.rect.map(|n| scale(n, dpi));
            unsafe {
                let child = control.hwnd.get();
                SendMessageW(child, WM_SETFONT, selected as usize, 1);
                SetWindowPos(
                    child,
                    null_mut(),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                if matches!(control.kind, Kind::Edit | Kind::Note) {
                    let margin = scale(7, dpi) as isize;
                    SendMessageW(
                        child,
                        EM_SETMARGINS,
                        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                        margin | (margin << 16),
                    );
                }
            }
        }
        for font in old {
            if !font.is_null() {
                unsafe { DeleteObject(font) };
            }
        }
    }

    fn create_controls(&self, hwnd: HWND) {
        for control in &self.controls {
            let (class, style) = match control.kind {
                Kind::Button | Kind::Primary => ("BUTTON", TABBABLE | BS_OWNERDRAW as u32),
                Kind::Edit => ("EDIT", TABBABLE | WS_BORDER | ES_AUTOHSCROLL as u32),
                Kind::Note => (
                    "EDIT",
                    TABBABLE
                        | WS_BORDER
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
                ),
                Kind::Keycap => ("STATIC", TEXT_STYLE | SS_CENTER),
                _ => ("STATIC", TEXT_STYLE | SS_LEFT),
            };
            unsafe {
                let child = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(&control.text).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    control.id as usize as HMENU,
                    module(),
                    null(),
                );
                control.hwnd.set(child);
                if control.kind == Kind::Edit {
                    SendMessageW(child, EM_SETLIMITTEXT, 48, 0);
                }
                if matches!(control.kind, Kind::Button | Kind::Primary) {
                    SetWindowSubclass(
                        child,
                        Some(button_proc),
                        1,
                        control as *const Control as usize,
                    );
                }
            }
        }
        self.layout(self.dpi.get());
        if self.page == Page::Shortcuts {
            self.validate();
        }
    }

    fn color(&self, dc: HDC, child: HWND) -> LRESULT {
        let kind = self
            .controls
            .iter()
            .find(|control| control.hwnd.get() == child)
            .map_or(Kind::Text, |control| control.kind);
        let (ink, paper, brush) = match kind {
            Kind::Heading | Kind::Feedback => (self.theme.accent, self.theme.window, self.window),
            Kind::Muted => (self.theme.muted, self.theme.window, self.window),
            Kind::Keycap => (self.theme.text, self.theme.panel, self.panel),
            Kind::Edit | Kind::Note => (self.theme.text, self.theme.input, self.input),
            _ => (self.theme.text, self.theme.window, self.window),
        };
        unsafe {
            SetTextColor(dc, ink);
            SetBkColor(dc, paper);
        }
        brush as LRESULT
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) -> LRESULT {
        let dc = item.hDC;
        let rect = item.rcItem;
        let px = |value| scale(value, self.dpi.get());
        let theme = self.theme;
        let Some(control) = self
            .controls
            .iter()
            .find(|control| control.hwnd.get() == item.hwndItem)
        else {
            return 0;
        };
        let disabled = item.itemState & ODS_DISABLED != 0;
        let primary = control.kind == Kind::Primary;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = !disabled && item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        let colors = theme.button(primary, control.hovered.get(), pressed, disabled);
        let icon = match control.id {
            SAVE => Icon::Save,
            RESET => Icon::Refresh,
            EDIT => Icon::Shortcuts,
            GITHUB => Icon::Code,
            LICENSE => Icon::Document,
            _ => Icon::Close,
        };
        theme::fill(dc, &rect, theme.window);
        theme.paint_button_frame(dc, rect, Some(&colors), self.dpi.get(), focused);
        let previous = unsafe { SelectObject(dc, self.body.get()) };
        let mut content = rect;
        unsafe { InflateRect(&mut content, -px(5), 0) };
        theme::draw_button_content(dc, content, icon, &control.text, colors.ink, self.dpi.get());
        unsafe {
            SelectObject(dc, previous);
            if focused && theme.high_contrast {
                let mut focus = rect;
                InflateRect(&mut focus, -px(4), -px(4));
                DrawFocusRect(dc, &focus);
            }
        }
        1
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        for object in [
            self.body.get(),
            self.heading.get(),
            self.title.get(),
            self.window,
            self.input,
            self.panel,
        ] {
            if !object.is_null() {
                unsafe { DeleteObject(object) };
            }
        }
    }
}

unsafe extern "system" fn button_proc(
    hwnd: HWND,
    command: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        let control = &*(data as *const Control);
        match command {
            WM_MOUSEMOVE if !control.hovered.replace(true) => {
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tracking);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE => {
                control.hovered.set(false);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(button_proc), id);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, command, w, l)
    }
}

fn window_text(hwnd: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(hwnd) as usize };
    let mut text = vec![0u16; length + 1];
    let count = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..count.max(0) as usize])
}

fn write_shortcuts(dialog: &Dialog, hwnd: HWND) {
    if let Some(values) = dialog.validate() {
        let config = settings::load();
        let mut editor = config["editor_hotkeys"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for (key, value) in ACTIONS[1..].iter().zip(&values[1..]) {
            editor.insert((*key).to_owned(), Value::String(value.clone()));
        }
        match settings::set_values(&[
            (ACTIONS[0], Value::String(values[0].clone())),
            ("editor_hotkeys", Value::Object(editor)),
        ]) {
            Ok(()) => {
                unsafe { DestroyWindow(hwnd) };
            }
            Err(error) => {
                let text = wide(&format!("Không lưu được phím tắt. {error}"));
                unsafe { SetWindowTextW(dialog.get(FEEDBACK), text.as_ptr()) };
            }
        }
    }
}

fn record_key(dialog: &Dialog, msg: &MSG) -> bool {
    if dialog.page != Page::Shortcuts || !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return false;
    }
    let Some(index) = (0..5).find(|index| dialog.get(FIRST_INPUT + index) == msg.hwnd) else {
        return false;
    };
    let held = |key: u16| unsafe { GetKeyState(i32::from(key)) < 0 };
    let modifiers = (if held(VK_CONTROL) { MOD_CONTROL } else { 0 })
        | (if held(VK_MENU) { MOD_ALT } else { 0 })
        | (if held(VK_SHIFT) { MOD_SHIFT } else { 0 })
        | (if held(VK_LWIN) || held(VK_RWIN) {
            MOD_WIN
        } else {
            0
        });
    let key = msg.wParam as u16;
    if modifiers == 0 && (index < 3 || key != VK_DELETE && !(VK_F1..=VK_F12).contains(&key)) {
        return false;
    }
    if modifiers == MOD_CONTROL && matches!(key, 0x41 | 0x43 | 0x56 | 0x58) {
        let mut start = 0u32;
        let mut end = 0u32;
        unsafe {
            SendMessageW(
                msg.hwnd,
                EM_GETSEL,
                &mut start as *mut u32 as usize,
                &mut end as *mut u32 as isize,
            );
        }
        if start != end {
            return false;
        }
    }
    let Some(key) = Shortcut::from_key(key, modifiers) else {
        return false;
    };
    unsafe {
        SetWindowTextW(msg.hwnd, wide(&key.text).as_ptr());
        let end = key.text.encode_utf16().count();
        SendMessageW(msg.hwnd, EM_SETSEL, end, end as isize);
    }
    true
}

fn outer_size(dialog: &Dialog, dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scale(dialog.width, dpi),
        bottom: scale(dialog.height, dpi),
    };
    unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, 0, EXT_STYLE, dpi) };
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub(super) fn show(page: Page, owner: HWND) {
    let class_name = wide("ScreenShotTool.Rust.Settings");
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(dialog_proc),
        hInstance: module(),
        hIcon: icon(false),
        hIconSm: icon(true),
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        lpszClassName: class_name.as_ptr(),
        ..Default::default()
    };
    let (title, initial) = match page {
        Page::Shortcuts => ("Phím tắt", FIRST_INPUT),
        Page::About => ("Giới thiệu · ScreenShotTool", CLOSE),
        Page::License => ("Giấy phép WebP", CLOSE),
    };
    let dialog = Dialog::new(page, &settings::load());
    unsafe {
        RegisterClassExW(&class);
        let visible_owner = !owner.is_null() && IsWindowVisible(owner) != 0;
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = if visible_owner {
            MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST)
        };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info);
        let mut dpi = 96;
        let mut vertical = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
        let area = info.rcWork;
        let dpi = fit_dpi(&dialog, dpi, area);
        dialog.dpi.set(dpi);
        let (width, height) = outer_size(&dialog, dpi);
        let mut anchor = area;
        if visible_owner {
            GetWindowRect(owner, &mut anchor);
        }
        let x = (anchor.left + (anchor.right - anchor.left - width) / 2)
            .clamp(area.left, (area.right - width).max(area.left));
        let y = (anchor.top + (anchor.bottom - anchor.top - height) / 2)
            .clamp(area.top, (area.bottom - height).max(area.top));
        let hwnd = CreateWindowExW(
            EXT_STYLE,
            class_name.as_ptr(),
            wide(title).as_ptr(),
            STYLE,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            module(),
            (&dialog as *const Dialog).cast(),
        );
        if hwnd.is_null() {
            message(owner, title, &std::io::Error::last_os_error().to_string());
            return;
        }
        let restore_owner = visible_owner && IsWindowEnabled(owner) != 0;
        if restore_owner {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        SetFocus(dialog.get(initial));
        let mut msg = MSG::default();
        while IsWindow(hwnd) != 0 {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                DestroyWindow(hwnd);
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if record_key(&dialog, &msg) {
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if restore_owner && IsWindow(owner) != 0 {
            EnableWindow(owner, 1);
            SetActiveWindow(owner);
        }
    }
}

fn fit_dpi(dialog: &Dialog, dpi: u32, area: RECT) -> u32 {
    let (width, height) = outer_size(dialog, dpi);
    let width_dpi = dpi * (area.right - area.left).max(1) as u32 / width.max(1) as u32;
    let height_dpi = dpi * (area.bottom - area.top).max(1) as u32 / height.max(1) as u32;
    dpi.min(width_dpi).min(height_dpi).max(72)
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, command: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if command == WM_NCCREATE {
            let creation = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, creation.lpCreateParams as isize);
            return DefWindowProcW(hwnd, command, w, l);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog;
        let Some(dialog) = ptr.as_ref() else {
            return DefWindowProcW(hwnd, command, w, l);
        };
        match command {
            WM_CREATE => {
                dialog.theme.apply_caption(hwnd);
                dialog.create_controls(hwnd);
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, command, w, l);
            }
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                FillRect(w as HDC, &rect, dialog.window);
                return 1;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => return dialog.color(w as HDC, l as HWND),
            WM_DRAWITEM if l != 0 => return dialog.draw_button(&*(l as *const DRAWITEMSTRUCT)),
            WM_DPICHANGED if l != 0 => {
                let bounds = *(l as *const RECT);
                let monitor = MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                GetMonitorInfoW(monitor, &mut info);
                let dpi = fit_dpi(dialog, (w as u32) & 0xffff, info.rcWork);
                let (width, height) = outer_size(dialog, dpi);
                let x = bounds.left.clamp(
                    info.rcWork.left,
                    (info.rcWork.right - width).max(info.rcWork.left),
                );
                let y = bounds.top.clamp(
                    info.rcWork.top,
                    (info.rcWork.bottom - height).max(info.rcWork.top),
                );
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                dialog.layout(dpi);
            }
            DM_GETDEFID => {
                return (DC_HASDEFID << 16 | dialog.default_id() as u32) as LRESULT;
            }
            WM_COMMAND => {
                let event = ((w >> 16) & 0xffff) as u32;
                let id = (w & 0xffff) as i32;
                match (id, event) {
                    (id, EN_CHANGE) if (FIRST_INPUT..FIRST_INPUT + 5).contains(&id) => {
                        dialog.validate();
                    }
                    (SAVE, BN_CLICKED) if dialog.page == Page::Shortcuts => {
                        write_shortcuts(dialog, hwnd)
                    }
                    (CLOSE, BN_CLICKED) => {
                        DestroyWindow(hwnd);
                    }
                    (RESET, BN_CLICKED) => {
                        for (index, value) in DEFAULTS.into_iter().enumerate() {
                            SetWindowTextW(
                                dialog.get(FIRST_INPUT + index as i32),
                                wide(value).as_ptr(),
                            );
                        }
                        dialog.validate();
                    }
                    (EDIT, BN_CLICKED) => {
                        edit_shortcuts(hwnd);
                        DestroyWindow(hwnd);
                    }
                    (GITHUB, BN_CLICKED) => {
                        let result = ShellExecuteW(
                            hwnd,
                            wide("open").as_ptr(),
                            wide("https://github.com/btanh258/ScreenShotTool").as_ptr(),
                            null(),
                            null(),
                            SW_SHOWNORMAL,
                        );
                        if result as isize <= 32 {
                            message(
                                hwnd,
                                "Không mở được GitHub",
                                "Không thể mở trang dự án trong trình duyệt.",
                            );
                        }
                    }
                    (LICENSE, BN_CLICKED) => show(Page::License, hwnd),
                    _ => {}
                }
            }
            _ => return DefWindowProcW(hwnd, command, w, l),
        }
    }
    0
}
