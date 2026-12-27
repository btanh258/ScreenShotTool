use crate::editor::PaintBuffer;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use serde_json::Value;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::{
    SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX, SS_OWNERDRAW,
};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::caption;
const ROWS: [i32; 5] = [134, 228, 275, 322, 369];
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
const PROMPT_WEIGHT: i32 = FW_BOLD as i32;
const STYLE: u32 = WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN;
const EXT_STYLE: u32 = WS_EX_CONTROLPARENT;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Shortcuts,
    About,
    Appearance,
    License,
    Prompt(Prompt),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Prompt {
    Message,
    Clear,
    Update,
    Tip,
}

impl Prompt {
    fn action(self) -> Option<&'static str> {
        match self {
            Self::Clear => Some("Xóa lịch sử"),
            Self::Update => Some("Cập nhật"),
            Self::Message | Self::Tip => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Message,
    Text,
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
    prompt_title: String,
    accepted: Cell<bool>,
    restore_owner: Cell<HWND>,
    buffer: RefCell<Option<PaintBuffer>>,
    page: Page,
    dpi: Cell<u32>,
    body: Cell<HFONT>,
    heading: Cell<HFONT>,
    title: Cell<HFONT>,
    window: HBRUSH,
    input: HBRUSH,
    panel: HBRUSH,
    theme: Theme,
    preview: Cell<Theme>,
    season: Cell<usize>,
    mode: Cell<usize>,
    width: i32,
    height: i32,
    controls: Vec<Control>,
}

impl Dialog {
    fn new(page: Page, config: &Value) -> Self {
        let theme = Theme::from_config(config);
        let (width, height) = match page {
            Page::Shortcuts => (560, 510),
            Page::About => (612, 597),
            Page::Appearance => (584, 564),
            Page::License => (592, 402),
            Page::Prompt(_) => (460, 218),
        };
        let mut dialog = Self {
            prompt_title: String::new(),
            accepted: Cell::new(false),
            restore_owner: Cell::new(null_mut()),
            buffer: RefCell::new(None),
            page,
            dpi: Cell::new(96),
            theme,
            preview: Cell::new(theme),
            season: Cell::new(
                crate::seasons::KEYS
                    .iter()
                    .position(|s| Some(*s) == config["season"].as_str())
                    .unwrap_or(6),
            ),
            mode: Cell::new(
                crate::seasons::MODES
                    .iter()
                    .position(|s| Some(*s) == config["theme"].as_str())
                    .unwrap_or(0),
            ),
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
            Page::Appearance => dialog.appearance(),
            Page::License => dialog.license(),
            Page::Prompt(_) => {}
        }
        dialog.control(
            caption::CLOSE_ID,
            "Đóng",
            Kind::Button,
            [width - 49, 7, 42, 40],
        );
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

    fn button(&mut self, id: i32, text: &str, x: i32, width: i32, primary: bool) {
        let kind = if primary { Kind::Primary } else { Kind::Button };
        self.control(id, text, kind, [x, self.height - 54, width, 33]);
    }

    fn shortcuts(&mut self, config: &Value) {
        let values = shortcut::configured(config);
        for (index, y) in ROWS.into_iter().enumerate() {
            self.control(
                FIRST_INPUT + index as i32,
                &values[index],
                Kind::Edit,
                [291, y + 9, 238, 20],
            );
        }
        self.control(FEEDBACK, "", Kind::Feedback, [24, 418, 512, 26]);
        self.button(RESET, "Khôi phục mặc định", 22, 185, false);
        self.button(CLOSE, "Hủy", 324, 96, false);
        self.button(SAVE, "Lưu", 430, 108, true);
    }

    fn about_keys(config: &Value) -> [String; 4] {
        let [capture, undo, redo, delete, edit] = shortcut::configured(config);
        [
            capture,
            format!("{undo} / {redo}"),
            format!("Ctrl+A / {delete}"),
            edit,
        ]
    }

    fn about(&mut self, config: &Value) {
        let [capture, history, selection, edit] = Self::about_keys(config);
        self.control(0, "Chụp màn hình", Kind::Heading, [52, 116, 300, 24]);
        let capture_rows = [
            ("Mở lớp phủ chụp màn hình", capture.as_str()),
            ("Chụp toàn bộ desktop", "Enter"),
            ("Chụp cửa sổ hoặc desktop", "Space"),
            ("Hủy chụp", "Esc"),
        ];
        for (index, (caption, key)) in capture_rows.into_iter().enumerate() {
            self.about_row(caption, key, 144 + 29 * index as i32);
        }
        self.control(0, "Trình chỉnh sửa", Kind::Heading, [52, 269, 300, 24]);
        let editor_rows = [
            ("Hoàn tác / Làm lại", history),
            ("Chọn tất cả / Xóa vùng chọn", selection),
            ("Sửa văn bản", edit),
            ("Mở / Lưu / Sao chép", "Ctrl+O / Ctrl+S / Ctrl+C".into()),
            ("Dán ảnh vào trang trống", "Ctrl+V".into()),
            ("Thu phóng vừa khung", "Ctrl+0".into()),
            ("Di chuyển 1 / 10 pixel", "Mũi tên / Shift+Mũi tên".into()),
            ("Xác nhận / Hủy cắt", "Enter / Esc".into()),
        ];
        for (index, (caption, key)) in editor_rows.into_iter().enumerate() {
            self.about_row(caption, &key, 299 + 29 * index as i32);
        }
        self.button(LICENSE, "Giấy phép WebP", 22, 166, false);
        self.button(GITHUB, "GitHub", 198, 102, false);
        self.button(EDIT, "Gán phím tắt…", 310, 166, false);
        self.button(CLOSE, "Đóng", 486, 104, true);
    }

    fn about_row(&mut self, caption: &str, key: &str, y: i32) {
        self.control(0, caption, Kind::Text, [26, y, 284, 25]);
        self.control(0, key, Kind::Keycap, [316, y, 274, 25]);
    }

    fn values(&self) -> (&'static str, &'static str) {
        (
            crate::seasons::KEYS
                .get(self.season.get())
                .copied()
                .unwrap_or("auto"),
            crate::seasons::MODES[self.mode.get()],
        )
    }
    fn close(&self, hwnd: HWND) {
        unsafe {
            // Reactivate the owner before destruction so Windows never activates a
            // third window between two nested dialogs.
            let owner = self.restore_owner.replace(null_mut());
            if !owner.is_null() && IsWindow(owner) != 0 {
                EnableWindow(owner, 1);
                if GetActiveWindow() == hwnd {
                    SetActiveWindow(owner);
                }
            }
            DestroyWindow(hwnd);
        }
    }

    fn appearance(&mut self) {
        self.control(106, "Tự đổi theo mùa", Kind::Button, [377, 109, 185, 36]);
        for (n, name) in crate::seasons::NAMES.iter().enumerate() {
            let i = n as i32;
            self.control(
                100 + i,
                name,
                Kind::Button,
                [22 + i % 3 * 184, 158 + i / 3 * 116, 172, 104],
            );
        }
        for (i, name) in ["Theo Windows", "Sáng", "Tối"].iter().enumerate() {
            self.control(
                110 + i as i32,
                name,
                Kind::Button,
                [22 + i as i32 * 184, 434, 172, 40],
            );
        }
        self.button(CLOSE, "Hủy", 318, 108, false);
        self.button(SAVE, "Áp dụng", 436, 126, true);
    }

    fn prompt(&mut self, kind: Prompt, title: &str, body: &str) {
        self.prompt_title = title.into();
        let width = self.width - 48;
        let text = wide(body);
        let mut rect = RECT {
            right: width - 16,
            ..Default::default()
        };
        unsafe {
            let dc = GetDC(null_mut());
            let font = theme::font(14, PROMPT_WEIGHT, 96);
            let old = SelectObject(dc, font);
            DrawTextW(
                dc,
                text.as_ptr(),
                -1,
                &mut rect,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            DeleteObject(font);
            ReleaseDC(null_mut(), dc);
        }
        let overflow = rect.bottom > 145 || rect.right > width;
        let height = if overflow {
            160
        } else {
            (rect.bottom + 10).max(30)
        };
        let body_kind = if overflow { Kind::Note } else { Kind::Message };
        self.control(10, body, body_kind, [24, 92, width, height]);
        self.height = 92 + height + if kind == Prompt::Tip { 12 } else { 72 };
        let y = self.height - 56;
        if let Some(label) = kind.action() {
            self.control(CLOSE, "Hủy", Kind::Button, [182, y, 102, 36]);
            self.control(SAVE, label, Kind::Primary, [294, y, 142, 36]);
        } else if kind != Prompt::Tip {
            self.control(CLOSE, "Đóng", Kind::Primary, [322, y, 114, 36]);
        }
    }

    // Children have independent paint buffers. Draw the same cached image
    // with its origin translated into each child's coordinate system.
    fn prompt_background(&self, dc: HDC, x: i32, y: i32) {
        let t = self.preview.get();
        let p = |n| scale(n, self.dpi.get());
        let bounds = RECT {
            left: -p(x),
            top: -p(y),
            right: p(self.width) - p(x),
            bottom: p(self.height) - p(y),
        };
        if t.high_contrast {
            theme::fill(dc, &bounds, t.window);
        } else {
            crate::seasons::panel(
                dc,
                bounds,
                t.scene,
                crate::seasons::Panel::Prompt,
                crate::icons::rgb(t.window),
            );
        }
    }

    fn decorate(&self, dc: HDC) {
        let t = self.preview.get();
        let p = |v| scale(v, self.dpi.get());
        let rect = |x, y, w, h| RECT {
            left: p(x),
            top: p(y),
            right: p(x + w),
            bottom: p(y + h),
        };
        let label = |r, text: &str, font, ink| unsafe {
            let prev = SelectObject(dc, font);
            theme::draw_text(
                dc,
                r,
                text,
                ink,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(dc, prev);
        };
        if matches!(self.page, Page::Prompt(_)) {
            self.prompt_background(dc, 0, 0);
            let ink = crate::icons::rgb(t.accent);
            let glyph = Icon::Season(t.scene / 2);
            crate::icons::draw(dc, glyph, rect(23, 10, 19, 21), p(17), ink, ink);
            label(
                rect(48, 10, 240, 21),
                "ScreenShotTool",
                self.heading.get(),
                t.accent,
            );
            let font = if self.prompt_title.chars().count() > 26 {
                self.heading.get()
            } else {
                self.title.get()
            };
            let old = unsafe { SelectObject(dc, font) };
            theme::draw_text(
                dc,
                rect(23, 32, self.width - 58, 35),
                &self.prompt_title,
                t.text,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            unsafe {
                SelectObject(dc, old);
            }
            return;
        }
        let (heading, height) = match self.page {
            Page::Prompt(_) => unreachable!(),
            Page::Appearance => ("Giao diện", 92),
            Page::Shortcuts => ("Gán phím tắt", 84),
            Page::License => ("Giấy phép WebP", 80),
            Page::About => ("ScreenShotTool", 90),
        };
        if !t.high_contrast {
            crate::seasons::art(
                dc,
                rect(0, 0, self.width - 50, height),
                t.scene,
                0,
                p(if self.page == Page::Shortcuts {
                    405
                } else {
                    286
                }),
                crate::icons::rgb(t.window),
            );
        }
        label(
            rect(23, if height > 60 { 13 } else { 10 }, 300, 34),
            heading,
            self.title.get(),
            t.text,
        );
        theme::fill(dc, &rect(0, height, self.width, 1), t.line);
        match self.page {
            Page::Appearance => {
                let i = t.scene / 2;
                let name = crate::seasons::NAMES[i];
                let sub = if self.season.get() == 6 {
                    format!("{name}  ·  Tháng {} – {}", 2 * i + 1, 2 * i + 2)
                } else {
                    format!("{name}  ·  Dùng quanh năm")
                };
                label(rect(24, 48, 320, 24), &sub, self.body.get(), t.muted);
                label(rect(23, 109, 265, 36), "Chủ đề", self.heading.get(), t.text);
                label(
                    rect(23, 393, 320, 31),
                    "Chế độ màu",
                    self.heading.get(),
                    t.text,
                );
                theme::fill(dc, &rect(22, 493, 540, 1), t.line);
            }
            Page::About => {
                label(
                    rect(24, 48, 270, 23),
                    concat!("Phiên bản ", env!("CARGO_PKG_VERSION")),
                    self.body.get(),
                    t.muted,
                );
                for (y, glyph) in [(116, Icon::Capture), (269, Icon::Edit)] {
                    let accent = crate::icons::rgb(t.accent);
                    crate::icons::draw(dc, glyph, rect(24, y, 22, 24), p(20), accent, accent);
                }
                theme::fill(dc, &rect(22, 263, 568, 1), t.line);
            }
            Page::Shortcuts => {
                label(
                    rect(24, 47, 401, 23),
                    "Chọn ô rồi nhấn tổ hợp phím bạn muốn.",
                    self.body.get(),
                    t.muted,
                );
                for (y, title) in [(99, "Toàn hệ thống"), (193, "Trình chỉnh sửa")] {
                    label(rect(24, y, 200, 24), title, self.heading.get(), t.accent);
                }
                let icons = [
                    Icon::Capture,
                    Icon::Undo,
                    Icon::Redo,
                    Icon::Delete,
                    Icon::Text,
                ];
                for (i, y) in ROWS.into_iter().enumerate() {
                    let focus = unsafe { GetFocus() } == self.get(FIRST_INPUT + i as i32);
                    let pen = crate::icons::rgb(if focus { t.accent } else { t.muted });
                    crate::icons::draw(dc, icons[i], rect(25, y, 22, 38), p(20), pen, pen);
                    label(rect(59, y, 210, 38), CAPTIONS[i], self.body.get(), t.text);
                    theme::round_rect(
                        dc,
                        rect(280, y, 258, 38),
                        p(10),
                        t.input,
                        Some(if focus { t.accent } else { t.line }),
                    );
                }
                theme::fill(dc, &rect(22, 182, 516, 1), t.line);
                theme::fill(dc, &rect(22, 444, 516, 1), t.line);
            }
            Page::Prompt(_) => unreachable!(),
            Page::License => label(
                rect(24, 46, 260, 22),
                "image-webp · MIT",
                self.body.get(),
                t.muted,
            ),
        }
    }

    fn license(&mut self) {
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
        if matches!(self.page, Page::Shortcuts | Page::Appearance) {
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
        let weight = if matches!(self.page, Page::Prompt(_)) {
            PROMPT_WEIGHT
        } else {
            FW_NORMAL as i32
        };
        let old = [
            self.body.replace(theme::font(14, weight, dpi)),
            self.heading
                .replace(theme::font(15, FW_SEMIBOLD as i32, dpi)),
            self.title.replace(theme::font(23, FW_SEMIBOLD as i32, dpi)),
        ];
        for control in &self.controls {
            let selected = match control.kind {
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
                Kind::Edit => ("EDIT", TABBABLE | ES_AUTOHSCROLL as u32),
                Kind::Note => (
                    "EDIT",
                    TABBABLE
                        | WS_BORDER
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
                ),
                Kind::Message | Kind::Keycap => ("STATIC", SS_OWNERDRAW),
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
                if control.id == caption::CLOSE_ID {
                    caption::attach(child);
                } else if matches!(control.kind, Kind::Button | Kind::Primary) {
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

    // Reuse one compatible surface for every button. Hover never exposes a blank frame.
    fn draw_button(&self, item: &DRAWITEMSTRUCT) -> LRESULT {
        PaintBuffer::control(&self.buffer, item, |draw| self.paint_control(draw))
    }

    fn paint_control(&self, item: &DRAWITEMSTRUCT) -> LRESULT {
        let dc = item.hDC;
        let rect = item.rcItem;
        let px = |value| scale(value, self.dpi.get());
        let theme = self.preview.get();
        let Some(control) = self
            .controls
            .iter()
            .find(|control| control.hwnd.get() == item.hwndItem)
        else {
            return 0;
        };
        let prompt = matches!(self.page, Page::Prompt(_));
        if prompt {
            self.prompt_background(dc, control.rect[0], control.rect[1]);
        }
        if control.kind == Kind::Message {
            let old = unsafe { SelectObject(dc, self.body.get()) };
            theme::draw_text(
                dc,
                rect,
                &control.text,
                theme.text,
                DT_WORDBREAK | DT_NOPREFIX,
            );
            unsafe { SelectObject(dc, old) };
            return 1;
        }
        if control.id == caption::CLOSE_ID {
            let close = if prompt {
                caption::close_glyph
            } else {
                caption::close
            };
            close(
                item,
                self.dpi.get() as f32 / 96.,
                theme.window,
                theme.text,
                theme.high_contrast,
            );
            return 1;
        }
        if control.kind == Kind::Keycap {
            let label = window_text(item.hwndItem);
            theme::fill(dc, &rect, theme.window);
            let old = unsafe { SelectObject(dc, self.body.get()) };
            let width = (theme::text_width(dc, &label) + px(24))
                .max(px(72))
                .min(rect.right - px(2));
            let key = RECT {
                left: rect.right - width,
                top: px(1),
                bottom: rect.bottom - px(1),
                ..rect
            };
            theme::round_rect(dc, key, px(6), theme.panel, Some(theme.line));
            theme::draw_text(
                dc,
                key,
                &label,
                theme.text,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            unsafe {
                SelectObject(dc, old);
            }
            return 1;
        }
        let disabled = item.itemState & ODS_DISABLED != 0;
        let selected = self.page == Page::Appearance
            && (control.id == 100 + self.season.get() as i32
                || control.id == 110 + self.mode.get() as i32);
        let primary = control.kind == Kind::Primary || selected;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = !disabled && item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        let colors = theme.button(primary, control.hovered.get(), pressed, disabled);
        if self.page == Page::Appearance && !theme.high_contrast {
            let hot = control.hovered.get();
            if (100..=105).contains(&control.id) {
                let idx = (control.id - 100) as usize;
                let current = idx == theme.scene / 2;
                let edge = if current || focused {
                    theme.accent
                } else if hot {
                    theme.muted
                } else {
                    theme.line
                };
                let fill = if pressed || current {
                    theme.selection
                } else if hot {
                    theme.hover
                } else {
                    theme.input
                };
                theme::fill(dc, &rect, theme.window);
                theme::round_rect(dc, rect, px(12), fill, Some(edge));
                if current {
                    let mut inner = rect;
                    unsafe {
                        InflateRect(&mut inner, -px(1), -px(1));
                    }
                    theme::round_rect(dc, inner, px(11), fill, Some(edge));
                }
                let scene = idx * 2 + usize::from(theme.dark);
                let photo = RECT {
                    left: px(6),
                    top: px(6),
                    right: rect.right - px(6),
                    bottom: px(66),
                };
                crate::seasons::art(dc, photo, scene, px(8), 0, crate::icons::rgb(fill));
                let ink = if current {
                    theme.selection_text
                } else {
                    theme.text
                };
                let glyph = crate::icons::rgb(if current {
                    ink
                } else {
                    crate::icons::rgb(crate::seasons::COLORS[scene][5])
                });
                let band = RECT {
                    left: px(12),
                    top: px(66),
                    right: px(32),
                    bottom: rect.bottom - px(2),
                };
                crate::icons::draw(dc, Icon::Season(idx), band, px(18), glyph, glyph);
                let previous = unsafe { SelectObject(dc, self.body.get()) };
                theme::draw_text(
                    dc,
                    RECT {
                        left: px(38),
                        right: rect.right - px(5),
                        ..band
                    },
                    &control.text,
                    ink,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                unsafe {
                    SelectObject(dc, previous);
                }
                return 1;
            }
            if control.id == 106 {
                let on = selected;
                theme::fill(dc, &rect, theme.window);
                if hot || focused || pressed {
                    theme::round_rect(
                        dc,
                        rect,
                        px(8),
                        if pressed {
                            theme.selection
                        } else {
                            theme.hover
                        },
                        focused.then_some(theme.accent),
                    );
                }
                let band = RECT {
                    left: px(4),
                    right: px(48),
                    ..rect
                };
                let track = crate::icons::rgb(if on { theme.accent } else { theme.muted });
                crate::icons::draw_switch(
                    dc,
                    band,
                    px(17),
                    on,
                    track,
                    if on {
                        crate::icons::rgb(theme.button(true, false, false, false).ink)
                    } else {
                        track
                    },
                );
                let previous = unsafe { SelectObject(dc, self.body.get()) };
                theme::draw_text(
                    dc,
                    RECT {
                        left: px(52),
                        ..rect
                    },
                    &control.text,
                    theme.text,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT,
                );
                unsafe {
                    SelectObject(dc, previous);
                }
                return 1;
            }
        }
        let icon = match control.id {
            100..=105 => Icon::Season((control.id - 100) as usize),
            106 => Icon::Refresh,
            110 => Icon::Inspector,
            111 => Icon::Sun,
            112 => Icon::Moon,
            SAVE if self.page == Page::Prompt(Prompt::Clear) => Icon::Delete,
            SAVE if self.page == Page::Prompt(Prompt::Update) => Icon::Refresh,
            SAVE if self.page == Page::Appearance => Icon::Season(theme.scene / 2),
            SAVE => Icon::Save,
            RESET => Icon::Refresh,
            EDIT => Icon::Shortcuts,
            GITHUB => Icon::Code,
            LICENSE => Icon::Document,
            _ => Icon::Close,
        };
        if !prompt {
            theme::fill(dc, &rect, theme.window);
        }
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
            WM_ERASEBKGND => return 1,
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
            WM_MOUSELEAVE if control.hovered.replace(false) => {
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
                crate::editor::sync_preferences();
                dialog.close(hwnd);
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
    present(page, owner, "", "");
}

pub(super) fn prompt(kind: Prompt, owner: HWND, title: &str, body: &str) -> bool {
    present(Page::Prompt(kind), owner, title, body)
}

fn present(page: Page, owner: HWND, prompt_title: &str, body: &str) -> bool {
    let tip = page == Page::Prompt(Prompt::Tip);
    let prompt = matches!(page, Page::Prompt(_));
    let class_name = wide(if tip {
        "ScreenShotTool.Rust.Tip"
    } else if prompt {
        "ScreenShotTool.Rust.Prompt"
    } else {
        "ScreenShotTool.Rust.Settings"
    });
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
        Page::Appearance => ("Giao diện · ScreenShotTool", SAVE),
        Page::License => ("Giấy phép WebP", CLOSE),
        Page::Prompt(_) => (prompt_title, CLOSE),
    };
    let mut dialog = Dialog::new(page, &settings::load());
    if let Page::Prompt(kind) = page {
        dialog.prompt(kind, title, body);
    }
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
        let (x, y) = if tip {
            (
                (area.right - width - scale(16, dpi)).max(area.left),
                (area.bottom - height - scale(16, dpi)).max(area.top),
            )
        } else {
            (x, y)
        };
        let hwnd = CreateWindowExW(
            EXT_STYLE
                | if prompt || matches!(page, Page::About | Page::Shortcuts) {
                    WS_EX_COMPOSITED
                } else {
                    0
                }
                | if tip {
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
                } else if prompt || matches!(page, Page::Appearance | Page::About) {
                    WS_EX_TOPMOST | WS_EX_APPWINDOW
                } else {
                    0
                },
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
            // Do not recurse through message() if Windows cannot create our dialog.
            let error = std::io::Error::last_os_error();
            let fallback = if prompt {
                body.to_owned()
            } else {
                error.to_string()
            };
            MessageBoxW(
                owner,
                wide(&fallback).as_ptr(),
                wide(title).as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
            return false;
        }
        if prompt || matches!(page, Page::About | Page::Shortcuts) {
            use windows_sys::Win32::Graphics::Dwm::{
                DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
            };
            let yes = 1i32;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                (&yes as *const i32).cast(),
                4,
            );
        }
        if visible_owner && IsWindowEnabled(owner) != 0 {
            dialog.restore_owner.set(owner);
            EnableWindow(owner, 0);
        }
        if tip {
            if SetTimer(hwnd, 1, 8000, None) == 0 {
                DestroyWindow(hwnd);
                return false;
            }
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        } else {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            if GetForegroundWindow() != hwnd {
                SetForegroundWindow(hwnd);
            }
            SetFocus(dialog.get(initial));
        }
        RedrawWindow(hwnd, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
        let mut msg = MSG::default();
        while IsWindow(hwnd) != 0 {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                dialog.close(hwnd);
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if prompt
                && msg.message == WM_KEYDOWN
                && (msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0)
            {
                if msg.wParam == VK_ESCAPE as usize {
                    dialog.close(hwnd);
                    continue;
                }
                if msg.wParam == VK_RETURN as usize {
                    let id = if GetFocus() == dialog.get(SAVE) && !dialog.get(SAVE).is_null() {
                        SAVE
                    } else {
                        CLOSE
                    };
                    SendMessageW(hwnd, WM_COMMAND, id as usize, 0);
                    continue;
                }
            }
            if record_key(&dialog, &msg) {
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let owner = dialog.restore_owner.get();
        if !owner.is_null() && IsWindow(owner) != 0 {
            EnableWindow(owner, 1);
        }
    }
    dialog.accepted.get()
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
            WM_NCHITTEST => {
                return caption::hit(
                    hwnd,
                    l,
                    scale(
                        if dialog.page == Page::Appearance {
                            92
                        } else {
                            caption::HEIGHT
                        },
                        dialog.dpi.get(),
                    ),
                );
            }
            WM_CREATE => {
                dialog.theme.apply_caption(hwnd);
                dialog.create_controls(hwnd);
            }
            WM_TIMER if dialog.page == Page::Prompt(Prompt::Tip) && w == 1 => {
                dialog.close(hwnd);
            }
            WM_CLOSE => {
                dialog.close(hwnd);
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, command, w, l);
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT | WM_PRINTCLIENT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = if command == WM_PAINT {
                    BeginPaint(hwnd, &mut ps)
                } else {
                    w as HDC
                };
                let mut rect = RECT::default();
                GetClientRect(hwnd, &mut rect);
                theme::fill(dc, &rect, dialog.preview.get().window);
                dialog.decorate(dc);
                if command == WM_PAINT {
                    EndPaint(hwnd, &ps);
                }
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
                    (id, EN_SETFOCUS | EN_KILLFOCUS)
                        if (FIRST_INPUT..FIRST_INPUT + 5).contains(&id) =>
                    {
                        let p = |x| scale(x, dialog.dpi.get());
                        let y = ROWS[(id - FIRST_INPUT) as usize];
                        InvalidateRect(
                            hwnd,
                            &RECT {
                                left: p(20),
                                right: p(546),
                                top: p(y - 2),
                                bottom: p(y + 40),
                            },
                            1,
                        );
                    }
                    (id, EN_CHANGE) if (FIRST_INPUT..FIRST_INPUT + 5).contains(&id) => {
                        dialog.validate();
                    }
                    (100..=106 | 110..=112, BN_CLICKED) if dialog.page == Page::Appearance => {
                        if id == 106 && dialog.season.get() == 6 {
                            dialog.season.set(dialog.preview.get().scene / 2);
                        } else if id < 110 {
                            dialog.season.set((id - 100) as usize);
                        } else {
                            dialog.mode.set((id - 110) as usize);
                        }
                        let (s, m) = dialog.values();
                        let t = Theme::from_config(&serde_json::json!({"season":s,"theme":m}));
                        dialog.preview.set(t);
                        t.apply_caption(hwnd);
                        RedrawWindow(
                            hwnd,
                            null(),
                            null_mut(),
                            RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN,
                        );
                    }
                    (SAVE, BN_CLICKED)
                        if matches!(dialog.page, Page::Prompt(Prompt::Clear | Prompt::Update)) =>
                    {
                        dialog.accepted.set(true);
                        dialog.close(hwnd);
                    }
                    (SAVE, BN_CLICKED) if dialog.page == Page::Appearance => {
                        let (s, m) = dialog.values();
                        match settings::set_values(&[("season", s.into()), ("theme", m.into())]) {
                            Ok(()) => {
                                super::refresh_theme();
                                crate::editor::sync_preferences();
                                dialog.close(hwnd);
                            }
                            Err(e) => message(hwnd, "Không lưu được giao diện", &e),
                        }
                    }
                    (SAVE, BN_CLICKED) if dialog.page == Page::Shortcuts => {
                        write_shortcuts(dialog, hwnd)
                    }
                    (CLOSE | caption::CLOSE_ID, BN_CLICKED) => {
                        dialog.close(hwnd);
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
                        // The About window survives its nested shortcut dialog.
                        let labels = Dialog::about_keys(&settings::load());
                        let caps = dialog.controls.iter().filter(|c| c.kind == Kind::Keycap);
                        for (index, cap) in caps.enumerate() {
                            let label = match index {
                                0 => &labels[0],
                                4..=6 => &labels[index - 3],
                                _ => continue,
                            };
                            let child = cap.hwnd.get();
                            if window_text(child) != *label {
                                SetWindowTextW(child, wide(label).as_ptr());
                                InvalidateRect(child, null(), 0);
                            }
                        }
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
