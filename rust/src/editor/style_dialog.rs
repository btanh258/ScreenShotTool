//! One modal styling session. Controls hold the draft, not the document.
use super::chrome::{Fonts, Theme, colorref, fill, text, wide};
use super::color_model::parse_hex;
use super::document::Area;
use super::style::{self, Style};
use super::{beautify, color_dialog, read_text};
use image::RgbaImage;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_NOPREFIX};
use windows_sys::Win32::UI::Controls::{EM_LIMITTEXT, EM_SETSEL};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const CLASS: *const u16 = w!("ScreenShotTool.StyleDialog");
const WINDOW: u32 = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
const EX: u32 = WS_EX_CONTROLPARENT | WS_EX_DLGMODALFRAME;
const WIDTH: i32 = 896;
const HEIGHT: i32 = 556;
const PREVIEW: [i32; 4] = [20, 54, 450, 362];
const TIMER: usize = 21;
const APPLY: i32 = 1;
const CANCEL: i32 = 2;
const REMOVE: i32 = 3;
const SAVE: i32 = 4;
const PICK_A: i32 = 5;
const PICK_B: i32 = 6;
const BROWSE: i32 = 7;
const PRESET: i32 = 10;
const FRAME: i32 = 11;
const RATIO: i32 = 12;
const BACKGROUND: i32 = 13;
const NAME: i32 = 20;
const PADDING: i32 = 21;
const RADIUS: i32 = 22;
const SHADOW: i32 = 23;
const COLOR_A: i32 = 24;
const COLOR_B: i32 = 25;
const WALLPAPER: i32 = 26;
const WATERMARK: i32 = 27;
const STATUS: i32 = 50;

#[derive(Clone, Copy)]
enum Kind {
    Label,
    Combo,
    Input(usize),
    Button,
}

// Layout in logical pixels, in keyboard order. Combo height includes the list.
const CONTROLS: &[(i32, Kind, &str, [i32; 4])] = &[
    (60, Kind::Label, "&Mẫu thiết kế", [500, 12, 376, 24]),
    (PRESET, Kind::Combo, "", [500, 38, 376, 290]),
    (61, Kind::Label, "&Khung thiết bị", [500, 75, 180, 22]),
    (FRAME, Kind::Combo, "", [500, 99, 180, 210]),
    (62, Kind::Label, "&Tỷ lệ xuất", [696, 75, 180, 22]),
    (RATIO, Kind::Combo, "", [696, 99, 180, 210]),
    (63, Kind::Label, "Đệm (px)", [500, 135, 116, 22]),
    (PADDING, Kind::Input(4), "", [500, 160, 116, 28]),
    (64, Kind::Label, "Bo góc (px)", [630, 135, 116, 22]),
    (RADIUS, Kind::Input(4), "", [630, 160, 116, 28]),
    (65, Kind::Label, "Bóng (%)", [760, 135, 116, 22]),
    (SHADOW, Kind::Input(4), "", [760, 160, 116, 28]),
    (66, Kind::Label, "&Nền", [500, 199, 376, 22]),
    (BACKGROUND, Kind::Combo, "", [500, 223, 376, 304]),
    (67, Kind::Label, "Màu đầu · HEX", [500, 261, 180, 22]),
    (COLOR_A, Kind::Input(7), "", [500, 285, 106, 28]),
    (PICK_A, Kind::Button, "Chọn…", [610, 285, 70, 28]),
    (68, Kind::Label, "Màu cuối · HEX", [696, 261, 180, 22]),
    (COLOR_B, Kind::Input(7), "", [696, 285, 106, 28]),
    (PICK_B, Kind::Button, "Chọn…", [806, 285, 70, 28]),
    (69, Kind::Label, "Ảnh nền từ máy", [500, 318, 376, 22]),
    (WALLPAPER, Kind::Input(32767), "", [500, 343, 272, 28]),
    (BROWSE, Kind::Button, "Chọn ảnh…", [778, 343, 98, 28]),
    (
        70,
        Kind::Label,
        "Watermark · để trống để tắt",
        [500, 382, 376, 22],
    ),
    (WATERMARK, Kind::Input(160), "", [500, 407, 376, 28]),
    (71, Kind::Label, "Tên mẫu cá nhân", [500, 446, 376, 22]),
    (NAME, Kind::Input(80), "", [500, 470, 260, 28]),
    (SAVE, Kind::Button, "&Lưu mẫu", [766, 470, 110, 28]),
    (STATUS, Kind::Label, "", [20, 426, 450, 72]),
    (REMOVE, Kind::Button, "&Bỏ hiệu ứng", [20, 510, 142, 32]),
    (CANCEL, Kind::Button, "&Hủy", [646, 510, 100, 32]),
    (APPLY, Kind::Button, "Á&p dụng", [756, 510, 120, 32]),
];

struct Dialog {
    hwnd: Cell<HWND>,
    theme: Theme,
    panel: HBRUSH,
    input: HBRUSH,
    scale: Cell<f32>,
    fonts: RefCell<Fonts>,
    source: RgbaImage,
    preview: RefCell<Option<RgbaImage>>,
    presets: RefCell<Vec<(String, Style)>>,
    ready: Cell<bool>,
    result: Cell<Option<Option<Style>>>,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        unsafe {
            let hwnd = self.hwnd.get();
            if !hwnd.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DestroyWindow(hwnd);
            }
            DeleteObject(self.panel);
            DeleteObject(self.input);
        }
    }
}

fn number(value: &str, label: &str, max: u32) -> Result<u32, String> {
    value
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v <= max)
        .ok_or_else(|| format!("{label}: nhập số nguyên từ 0 đến {max}."))
}

fn geometry(anchor: RECT, work: RECT, dpi: u32, center: bool) -> (f32, RECT) {
    let mut border = RECT::default();
    unsafe {
        AdjustWindowRectExForDpi(&mut border, WINDOW, 0, EX, dpi);
    }
    let bw = border.right - border.left;
    let bh = border.bottom - border.top;
    let scale = (dpi as f32 / 96.)
        .min((work.right - work.left - bw - 12) as f32 / WIDTH as f32)
        .min((work.bottom - work.top - bh - 12) as f32 / HEIGHT as f32)
        .max(0.1);
    let w = (WIDTH as f32 * scale).round() as i32 + bw;
    let h = (HEIGHT as f32 * scale).round() as i32 + bh;
    let mut x = anchor.left;
    let mut y = anchor.top;
    if center {
        x += (anchor.right - anchor.left - w) / 2;
        y += (anchor.bottom - anchor.top - h) / 2;
    }
    let left = x.clamp(work.left, (work.right - w).max(work.left));
    let top = y.clamp(work.top, (work.bottom - h).max(work.top));
    (
        scale,
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
    )
}

fn fit(anchor: RECT, dpi: u32, center: bool) -> (f32, RECT) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = unsafe {
        if GetMonitorInfoW(
            MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST),
            &mut info,
        ) != 0
        {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        }
    };
    geometry(anchor, work, dpi, center)
}

impl Dialog {
    fn get(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.hwnd.get(), id) }
    }
    fn set(&self, id: i32, value: &str) {
        unsafe {
            SetWindowTextW(self.get(id), wide(value).as_ptr());
        }
    }
    fn select(&self, id: i32, index: usize) {
        unsafe {
            SendMessageW(self.get(id), CB_SETCURSEL, index, 0);
        }
    }
    fn index(&self, id: i32) -> usize {
        unsafe { SendMessageW(self.get(id), CB_GETCURSEL, 0, 0).max(0) as usize }
    }
    fn add(&self, id: i32, value: &str) {
        unsafe {
            SendMessageW(
                self.get(id),
                CB_ADDSTRING,
                0,
                wide(value).as_ptr() as LPARAM,
            );
        }
    }
    fn enable(&self, id: i32, on: bool) {
        unsafe {
            EnableWindow(self.get(id), on.into());
        }
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale.get()).round() as i32
    }
    fn area(&self, rect: [i32; 4]) -> Area {
        let [x, y, w, h] = rect.map(|v| self.px(v) as f32);
        Area::new(x, y, w, h)
    }
    fn create(&self, initial: Option<Style>) -> Result<(), String> {
        for &(id, kind, caption, _) in CONTROLS {
            let (class, ex, flags) = match kind {
                Kind::Button => (
                    w!("BUTTON"),
                    0,
                    WS_TABSTOP
                        | if id == APPLY {
                            BS_DEFPUSHBUTTON as u32
                        } else {
                            0
                        },
                ),
                Kind::Combo => (
                    w!("COMBOBOX"),
                    0,
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32 | CBS_HASSTRINGS as u32,
                ),
                Kind::Input(_) => (
                    w!("EDIT"),
                    WS_EX_CLIENTEDGE,
                    WS_TABSTOP
                        | ES_AUTOHSCROLL as u32
                        | if (PADDING..=SHADOW).contains(&id) {
                            ES_NUMBER as u32
                        } else {
                            0
                        },
                ),
                Kind::Label => (
                    w!("STATIC"),
                    0,
                    if id == STATUS {
                        SS_NOPREFIX
                    } else {
                        SS_CENTERIMAGE
                    },
                ),
            };
            let child = unsafe {
                CreateWindowExW(
                    ex,
                    class,
                    wide(caption).as_ptr(),
                    WS_CHILD | WS_VISIBLE | flags,
                    0,
                    0,
                    0,
                    0,
                    self.hwnd.get(),
                    id as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                )
            };
            if child.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if let Kind::Input(limit) = kind {
                unsafe {
                    SendMessageW(child, EM_LIMITTEXT, limit, 0);
                }
            }
        }
        self.layout();
        for label in ["Không khung", "Windows 11", "macOS", "iPhone", "Android"] {
            self.add(FRAME, label);
        }
        for label in ["Tự nhiên", "16:9", "4:3", "1:1", "9:16"] {
            self.add(RATIO, label);
        }
        for label in ["Chuyển màu", "Màu đơn", "Ảnh tùy chỉnh"] {
            self.add(BACKGROUND, label);
        }
        for name in crate::seasons::NAMES {
            for tone in ["Sáng", "Tối"] {
                self.add(BACKGROUND, &format!("{name} · {tone}"));
            }
        }
        self.enable(REMOVE, initial.is_some());
        let draft = initial.unwrap_or_default();
        self.reload_presets(&draft);
        self.sync(&draft);
        self.render();
        Ok(())
    }
    fn layout(&self) {
        let fonts = Fonts::new(self.scale.get());
        for &(id, kind, _, rect) in CONTROLS {
            let [x, y, w, h] = rect.map(|v| self.px(v));
            let font = if matches!(kind, Kind::Label) && id != STATUS || id == APPLY {
                fonts.heading
            } else {
                fonts.body
            };
            let child = self.get(id);
            unsafe {
                SendMessageW(child, WM_SETFONT, font as WPARAM, 0);
                MoveWindow(child, x, y, w, h, 1);
            }
        }
        self.fonts.replace(fonts);
    }
    fn reload_presets(&self, current: &Style) {
        let presets = style::presets();
        unsafe {
            SendMessageW(self.get(PRESET), CB_RESETCONTENT, 0, 0);
        }
        self.add(PRESET, "Tùy chỉnh");
        for (i, (name, _)) in presets.iter().enumerate() {
            if i >= style::BUILTIN_COUNT {
                self.add(PRESET, &format!("Cá nhân · {name}"));
            } else {
                self.add(PRESET, name);
            }
        }
        let index = presets.iter().position(|(_, s)| s == current);
        self.select(PRESET, index.map_or(0, |i| i + 1));
        if let Some(i) = index.filter(|&i| i >= style::BUILTIN_COUNT) {
            self.set(NAME, &presets[i].0);
        }
        self.presets.replace(presets);
    }
    fn sync(&self, style: &Style) {
        self.ready.set(false);
        self.select(FRAME, style.frame);
        self.select(RATIO, style.ratio);
        self.select(BACKGROUND, style.background);
        self.set(COLOR_A, &format!("#{:06X}", style.start));
        self.set(COLOR_B, &format!("#{:06X}", style.end));
        self.set(WALLPAPER, &style.wallpaper.to_string_lossy());
        self.set(WATERMARK, &style.watermark);
        self.set(RADIUS, &style.radius.to_string());
        self.set(PADDING, &style.padding.to_string());
        self.set(SHADOW, &style.shadow.to_string());
        self.background_fields();
        self.ready.set(true);
    }
    fn background_fields(&self) {
        let bg = self.index(BACKGROUND);
        for id in [COLOR_A, PICK_A] {
            self.enable(id, bg <= 1);
        }
        for id in [COLOR_B, PICK_B] {
            self.enable(id, bg == 0);
        }
        self.enable(WALLPAPER, bg == 2);
    }
    fn draft(&self) -> Result<Style, String> {
        let field = |id| read_text(self.get(id));
        let background = self.index(BACKGROUND);
        let color = |id, used: bool| match parse_hex(field(id).trim()) {
            Some(c) => Ok(c),
            None if !used => Ok(0),
            _ => Err("Màu không hợp lệ. Nhập mã HEX, ví dụ #286ACF."),
        };
        let watermark = field(WATERMARK);
        if watermark.chars().count() > 80 {
            return Err("Watermark tối đa 80 ký tự.".into());
        }
        let path = field(WALLPAPER);
        if background == 2 && path.trim().is_empty() {
            return Err("Chọn một ảnh từ máy để dùng làm nền.".into());
        }
        Ok(Style {
            frame: self.index(FRAME),
            ratio: self.index(RATIO),
            background,
            start: color(COLOR_A, background <= 1)?,
            end: color(COLOR_B, background == 0)?,
            padding: number(&field(PADDING), "Đệm", 512)?,
            radius: number(&field(RADIUS), "Bo góc", 256)?,
            shadow: number(&field(SHADOW), "Bóng", 100)?,
            wallpaper: path.trim().into(),
            watermark,
        })
    }
    fn schedule(&self) {
        if unsafe { SetTimer(self.hwnd.get(), TIMER, 180, None) } == 0 {
            self.render();
        }
    }
    fn render(&self) -> Option<Style> {
        unsafe {
            KillTimer(self.hwnd.get(), TIMER);
        }
        let outcome = self.draft().and_then(|s| {
            let mut image = beautify::preview(
                &self.source,
                &s,
                self.px(PREVIEW[2] - 20) as u32,
                self.px(PREVIEW[3] - 20) as u32,
            )?;
            for px in image.pixels_mut() {
                px.0.swap(0, 2);
            }
            Ok((s, image))
        });
        let result = match outcome {
            Ok((s, image)) => {
                self.preview.replace(Some(image));
                self.set(STATUS, if s.background>=style::ART_START {
                    "Tăng Đệm để thấy rõ tranh nền. Chọn bản Sáng hoặc Tối trong mục Nền mà không đổi khung ảnh."
                } else {"Giữ trọn ảnh gốc. Đổi mẫu sẽ thay thế hiệu ứng cũ, không thêm một lớp khung mới."});
                Some(s)
            }
            Err(msg) => {
                self.preview.take();
                self.set(STATUS, &msg);
                None
            }
        };
        unsafe {
            InvalidateRect(self.hwnd.get(), null(), 0);
        }
        result
    }
    fn save(&self, draft: &Style) -> Result<(), String> {
        let name = read_text(self.get(NAME));
        let name = name.trim();
        if name.is_empty() {
            unsafe {
                SetFocus(self.get(NAME));
            }
            return Err("Hãy nhập tên cho mẫu cá nhân.".into());
        }
        let presets = style::presets();
        let key = name.to_lowercase();
        let existing = presets
            .iter()
            .enumerate()
            .find(|(_, (n, _))| n.to_lowercase() == key);
        let name = if let Some((i, (existing_name, _))) = existing {
            if i < style::BUILTIN_COUNT {
                return Err("Đây là tên mẫu có sẵn. Vui lòng chọn tên khác.".into());
            }
            let question = wide(&format!(
                "Thay thế mẫu cá nhân “{existing_name}” bằng thiết lập hiện tại?"
            ));
            if unsafe {
                MessageBoxW(
                    self.hwnd.get(),
                    question.as_ptr(),
                    w!("Cập nhật mẫu"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                )
            } != IDYES
            {
                return Ok(());
            }
            existing_name.as_str()
        } else {
            name
        };
        style::save_preset(name, draft)?;
        self.reload_presets(draft);
        let index = self.presets.borrow().iter().position(|(n, _)| n == name);
        if let Some(i) = index {
            self.select(PRESET, i + 1);
        }
        self.set(NAME, name);
        self.set(
            STATUS,
            &format!("Đã lưu mẫu cá nhân “{name}”. Bạn có thể chọn lại từ danh sách mẫu thiết kế."),
        );
        Ok(())
    }
    fn command(&self, id: i32, code: u32) -> Result<(), String> {
        if !self.ready.get() {
            return Ok(());
        }
        let hwnd = self.hwnd.get();
        if (PRESET..=BACKGROUND).contains(&id) && code == CBN_SELCHANGE {
            if id == PRESET {
                if let Some(index) = self.index(PRESET).checked_sub(1) {
                    let entry = self.presets.borrow().get(index).cloned();
                    if let Some((name, style)) = entry {
                        self.set(
                            NAME,
                            if index >= style::BUILTIN_COUNT {
                                &name
                            } else {
                                ""
                            },
                        );
                        self.sync(&style);
                    }
                }
            } else {
                self.select(PRESET, 0);
                if id == BACKGROUND {
                    self.background_fields();
                }
            }
            self.schedule();
        } else if (PADDING..=WATERMARK).contains(&id) && code == EN_CHANGE {
            self.select(PRESET, 0);
            self.schedule();
        } else if code == BN_CLICKED {
            match id {
                APPLY | REMOVE | CANCEL => {
                    if id == APPLY {
                        let Some(draft) = self.render() else {
                            return Ok(());
                        };
                        self.result.set(Some(Some(draft)));
                    } else if id == REMOVE {
                        self.result.set(Some(None));
                    }
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                }
                SAVE => {
                    if let Some(draft) = self.render() {
                        self.save(&draft)?;
                    }
                }
                BROWSE => {
                    if let Some(path) = crate::tray::choose_image(hwnd) {
                        self.select(BACKGROUND, 2);
                        self.background_fields();
                        self.set(WALLPAPER, &path.to_string_lossy());
                        self.schedule();
                    }
                }
                PICK_A | PICK_B => {
                    let field = if id == PICK_A { COLOR_A } else { COLOR_B };
                    let c = parse_hex(read_text(self.get(field)).trim()).unwrap_or(0);
                    if let Some(rgb) = color_dialog::choose(hwnd, c, self.theme)? {
                        self.set(field, &format!("#{rgb:06X}"));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn paint(&self) {
        let mut ps = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.hwnd.get(), &mut ps) };
        let theme = self.theme;
        fill(dc, self.area([0, 0, WIDTH, HEIGHT]), theme.panel);
        fill(dc, self.area([0, 0, 484, HEIGHT]), theme.window);
        fill(dc, self.area([484, 0, 1, HEIGHT]), theme.line);
        fill(dc, self.area(PREVIEW), theme.stage);
        let (title, body) = {
            let fonts = self.fonts.borrow();
            (fonts.title, fonts.body)
        };
        text(
            dc,
            self.area([20, 10, 215, 36]),
            "Xem trước",
            title,
            theme.text,
            DT_LEFT,
        );
        text(
            dc,
            self.area([238, 10, 232, 36]),
            &format!(
                "Ảnh gốc  {} × {} px",
                self.source.width(),
                self.source.height()
            ),
            body,
            theme.muted,
            DT_RIGHT,
        );
        if let Some(image) = self.preview.borrow().as_ref() {
            let (w, h) = (image.width() as i32, image.height() as i32);
            let [x, y, pw, ph] = PREVIEW.map(|v| self.px(v));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            unsafe {
                SetDIBitsToDevice(
                    dc,
                    x + (pw - w) / 2,
                    y + (ph - h) / 2,
                    w as u32,
                    h as u32,
                    0,
                    0,
                    0,
                    h as u32,
                    image.as_raw().as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                );
            }
        } else {
            text(
                dc,
                self.area(PREVIEW),
                "Kiểm tra thiết lập để xem trước",
                body,
                theme.muted,
                DT_CENTER,
            );
        }
        unsafe {
            EndPaint(self.hwnd.get(), &ps);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let ptr = (*(l as *const CREATESTRUCTW))
                .lpCreateParams
                .cast::<Dialog>();
            (*ptr).hwnd.set(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        }
        let Some(d) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog).as_ref() else {
            return DefWindowProcW(hwnd, msg, w, l);
        };
        match msg {
            WM_NCDESTROY => {
                KillTimer(hwnd, TIMER);
                d.hwnd.set(null_mut());
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, w, l);
            }
            WM_ERASEBKGND => return 1,
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_COMMAND => {
                if let Err(error) = d.command((w & 0xffff) as i32, (w >> 16) as u32) {
                    d.set(STATUS, &error);
                }
            }
            WM_TIMER if w == TIMER => {
                d.render();
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = w as HDC;
                let status = GetDlgCtrlID(l as HWND) == STATUS;
                let entry = msg != WM_CTLCOLORSTATIC;
                let bg = if status {
                    d.theme.window
                } else if entry {
                    d.theme.input
                } else {
                    d.theme.panel
                };
                SetTextColor(dc, colorref(d.theme.text));
                SetBkColor(dc, colorref(bg));
                if status {
                    SetDCBrushColor(dc, colorref(bg));
                    return GetStockObject(DC_BRUSH) as LRESULT;
                }
                return if entry { d.input } else { d.panel } as LRESULT;
            }
            WM_PAINT => d.paint(),
            WM_DPICHANGED if l != 0 && d.ready.get() => {
                let (s, r) = fit(*(l as *const RECT), (w as u16) as u32, false);
                d.scale.set(s);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                d.layout();
                d.schedule();
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

fn create_window(
    owner: HWND,
    image: RgbaImage,
    current: Option<Style>,
) -> Result<Box<Dialog>, String> {
    let theme = Theme::from_config(&crate::settings::load());
    unsafe {
        let module = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let mut anchor = RECT::default();
        GetWindowRect(owner, &mut anchor);
        let (scale, r) = fit(anchor, GetDpiForWindow(owner).max(96), true);
        let dialog = Box::new(Dialog {
            hwnd: Cell::new(null_mut()),
            theme,
            panel: CreateSolidBrush(colorref(theme.panel)),
            input: CreateSolidBrush(colorref(theme.input)),
            scale: Cell::new(scale),
            fonts: RefCell::new(Fonts::new(scale)),
            source: image,
            preview: RefCell::default(),
            presets: RefCell::default(),
            ready: Cell::new(false),
            result: Cell::new(None),
        });
        let hwnd = CreateWindowExW(
            EX,
            CLASS,
            w!("Làm đẹp ảnh"),
            WINDOW,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            owner,
            null_mut(),
            module,
            (&raw const *dialog).cast(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        theme.apply(hwnd);
        if let Err(e) = dialog.create(current) {
            DestroyWindow(hwnd);
            return Err(e);
        }
        Ok(dialog)
    }
}

pub(super) fn show(
    owner: HWND,
    image: RgbaImage,
    current: Option<Style>,
) -> Result<Option<Option<Style>>, String> {
    let dialog = create_window(owner, image, current)?;
    let hwnd = dialog.hwnd.get();
    unsafe {
        let enabled = IsWindowEnabled(owner) != 0;
        if enabled {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(dialog.get(PRESET));
        let mut msg = MSG::default();
        let mut error = None;
        while !dialog.hwnd.get().is_null() {
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status < 0 {
                    error = Some(std::io::Error::last_os_error().to_string());
                }
                DestroyWindow(hwnd);
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if dialog.hwnd.get().is_null() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                break;
            }
            if msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0 {
                if msg.message == WM_KEYDOWN {
                    let id = GetDlgCtrlID(msg.hwnd);
                    let dropdown = (PRESET..=BACKGROUND).contains(&id)
                        && SendMessageW(msg.hwnd, CB_GETDROPPEDSTATE, 0, 0) != 0;
                    match msg.wParam as u16 {
                        VK_ESCAPE | VK_RETURN if dropdown => {
                            DispatchMessageW(&msg);
                            continue;
                        }
                        VK_ESCAPE => {
                            DestroyWindow(hwnd);
                            continue;
                        }
                        VK_RETURN => {
                            let action = if (APPLY..=BROWSE).contains(&id) {
                                id
                            } else {
                                APPLY
                            };
                            SendMessageW(hwnd, WM_COMMAND, action as WPARAM, 0);
                            continue;
                        }
                        0x41 if (NAME..=WATERMARK).contains(&id)
                            && GetKeyState(VK_CONTROL as i32) < 0 =>
                        {
                            SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                            continue;
                        }
                        _ => {}
                    }
                }
                if IsDialogMessageW(hwnd, &msg) != 0 {
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if enabled && IsWindow(owner) != 0 {
            EnableWindow(owner, 1);
            SetActiveWindow(owner);
        }
        if let Some(e) = error {
            return Err(e);
        }
        Ok(dialog.result.take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_dialog_replaces_previews_and_distinguishes_cancel_from_remove() {
        assert!(super::super::graphics::initialize());
        let source = RgbaImage::from_pixel(100, 80, image::Rgba([13, 82, 160, 255]));
        let start = Style::default();
        let d = create_window(null_mut(), source.clone(), Some(start.clone())).unwrap();
        assert_eq!(d.draft().unwrap(), start);
        assert!(d.preview.borrow().is_some());
        d.select(PRESET, 2);
        d.command(PRESET, CBN_SELCHANGE).unwrap();
        assert_eq!(d.draft().unwrap(), d.presets.borrow()[1].1);
        d.select(PRESET, style::BUILTIN_COUNT);
        d.command(PRESET, CBN_SELCHANGE).unwrap();
        assert_eq!(
            d.draft().unwrap(),
            d.presets.borrow()[style::BUILTIN_COUNT - 1].1
        );
        d.select(BACKGROUND, style::ART_START + 1);
        d.command(BACKGROUND, CBN_SELCHANGE).unwrap();
        assert_eq!(d.render().unwrap().background, style::ART_START + 1);
        assert_eq!(unsafe { IsWindowEnabled(d.get(COLOR_A)) }, 0);
        d.set(SHADOW, "101");
        d.command(APPLY, 0).unwrap();
        assert!(!d.hwnd.get().is_null() && d.preview.borrow().is_none());
        d.set(SHADOW, "35");
        d.select(FRAME, 2);
        d.select(RATIO, 3);
        d.set(WATERMARK, "Ảnh mẫu");
        d.command(APPLY, 0).unwrap();
        assert!(d.hwnd.get().is_null());
        let applied = d.result.take().unwrap().unwrap();
        assert_eq!((applied.shadow, applied.frame, applied.ratio), (35, 2, 3));
        assert_eq!(applied.watermark, "Ảnh mẫu");
        for (button, expected) in [(REMOVE, Some(None)), (CANCEL, None)] {
            let d = create_window(null_mut(), source.clone(), Some(applied.clone())).unwrap();
            d.command(button, 0).unwrap();
            assert_eq!(d.result.take(), expected);
            assert!(d.hwnd.get().is_null());
        }
    }
    #[test]
    fn fields_reject_invalid_sizes_and_allow_zero() {
        assert_eq!(number("0", "Đệm", 512), Ok(0));
        assert!(number("513", "Đệm", 512).is_err());
        assert!(number("-1", "Bo góc", 256).is_err());
        assert!(number("", "Bóng", 100).is_err());
    }
    #[test]
    fn scaled_control_sheet_stays_on_offset_monitor() {
        let work = RECT {
            left: -1366,
            top: -100,
            right: 0,
            bottom: 628,
        };
        for dpi in [96, 144, 192] {
            let (scale, r) = geometry(work, work, dpi, true);
            assert!(
                scale > 0.
                    && r.left >= work.left
                    && r.top >= work.top
                    && r.right <= work.right
                    && r.bottom <= work.bottom
            );
        }
        for &(_, _, _, [x, y, w, h]) in CONTROLS {
            assert!(x >= 0 && y >= 0 && x + w <= WIDTH && y + h <= HEIGHT);
        }
    }
}
