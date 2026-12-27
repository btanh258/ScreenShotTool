use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_LIMITTEXT, EM_SETSEL, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use super::chrome::{self, Fonts, Theme, box_rect, colorref, fill, outline, rounded, text, wide};
use super::color_model::{Hsv, parse_hex};
use super::color_spectrum::{Drag, Spectrum};
use super::document::{Area, point};
use super::{PaintBuffer, graphics::contrasting_ink, read_text, screen_picker};
use crate::tray::caption;
use crate::{
    icons::{self, Icon},
    settings,
};

const CLASS: *const u16 = w!("ScreenShotTool.ColorDialog");
const STYLE: u32 = WS_POPUP | WS_SYSMENU | WS_CLIPCHILDREN;
const EXTENDED: u32 = WS_EX_CONTROLPARENT;
const WIDTH: i32 = 566;
const HEIGHT: i32 = 534;
const APPLY: i32 = 1;
const CANCEL: i32 = 2;
const PICK: i32 = 3;
const SAVE: i32 = 4;
const HEX: i32 = 110;
const LABELS: [&str; 7] = ["HEX", "R", "G", "B", "H", "S", "L"];
const BUTTONS: [(i32, &str, [i32; 4]); 4] = [
    (PICK, "Lấy màu màn hình", [22, 478, 192, 38]),
    (SAVE, "Lưu màu", [444, 382, 100, 32]),
    (CANCEL, "Hủy", [322, 478, 96, 38]),
    (APPLY, "Áp dụng", [428, 478, 116, 38]),
];
const SAVED: &str = "custom_colors";
const BASIC: [u32; 48] = [
    0xffbabb, 0xffc4a0, 0xffdf93, 0xfff199, 0xd9ed91, 0xacf0ad, 0x8de9c1, 0x8ce6e6, 0x9cdeff,
    0xabcaff, 0xc0bcff, 0xe1b1ff, 0xfba9d9, 0xffffff, 0xe1e5eb, 0xb3bcc8, 0xff2525, 0xff692d,
    0xffa600, 0xffed00, 0x91cc18, 0x00aa00, 0x08b981, 0x06bcc5, 0x0088ff, 0x315afa, 0x6549ed,
    0xaa00ff, 0xe92793, 0x979fa9, 0x6b7280, 0x4b5563, 0xb41827, 0xbf4211, 0xbe7000, 0x947600,
    0x517800, 0x087536, 0x036550, 0x006679, 0x0055aa, 0x19399e, 0x4420a8, 0x7600a4, 0x991957,
    0x344054, 0x1c2330, 0x000000,
];

fn field_box(i: usize) -> [i32; 4] {
    if i == 0 {
        return [332, 101, 212, 38];
    }
    [
        332 + ((i - 1) % 3) as i32 * 74,
        150 + ((i - 1) / 3) as i32 * 48,
        64,
        38,
    ]
}

fn swatch(i: usize) -> [i32; 4] {
    [
        22 + (i % 16) as i32 * 33,
        if i < 48 {
            279 + (i / 16) as i32 * 33
        } else {
            420
        },
        27,
        27,
    ]
}

fn fields(hsv: Hsv) -> [String; 7] {
    let rgb = hsv.rgb();
    let [h, s, l] = hsv.hsl();
    [
        format!("#{rgb:06X}"),
        (rgb >> 16).to_string(),
        (rgb >> 8 & 255).to_string(),
        (rgb & 255).to_string(),
        format!("{h:.0}"),
        format!("{:.0}", s * 100.),
        format!("{:.0}", l * 100.),
    ]
}

fn edited(prev: Hsv, i: usize, input: &str, saturation: Option<f32>) -> Option<Hsv> {
    if i == 0 {
        return parse_hex(input.trim()).map(|rgb| Hsv::from_rgb(rgb, prev.h));
    }
    let n = input.parse::<u32>().ok()?;
    if i <= 3 && n <= 255 {
        let shift = 8 * (3 - i);
        return Some(Hsv::from_rgb(
            (prev.rgb() & !(255 << shift)) | (n << shift),
            prev.h,
        ));
    }
    let [h, s, l] = prev.hsl();
    let s = saturation.unwrap_or(s);
    match i {
        4 if n <= 360 => Some(Hsv::from_hsl(n as f32, s, l)),
        5 if n <= 100 => Some(Hsv::from_hsl(h, n as f32 / 100., l)),
        6 if n <= 100 => Some(Hsv::from_hsl(h, s, n as f32 / 100.)),
        _ => None,
    }
}

struct Dialog {
    hwnd: Cell<HWND>,
    theme: Theme,
    original: u32,
    current: Cell<Hsv>,
    // At lightness 0% and 100%, RGB cannot retain the user's HSL saturation.
    endpoint_saturation: Cell<Option<f32>>,
    saved: RefCell<Vec<u32>>,
    dirty: Cell<bool>,
    syncing: Cell<bool>,
    invalid: Cell<Option<usize>>,
    drag: Cell<Option<Drag>>,
    accepted: Cell<bool>,
    scale: Cell<f32>,
    fonts: RefCell<Fonts>,
    brush: HBRUSH,
    spectrum: RefCell<Spectrum>,
    back: RefCell<Option<PaintBuffer>>,
}

impl Drop for Dialog {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.brush);
        }
    }
}

impl Dialog {
    fn new(rgb: u32, theme: Theme) -> Self {
        let saved = settings::load()[SAVED]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_u64().filter(|v| *v <= 0xffffff).map(|v| v as u32))
            .take(16)
            .collect();
        Self {
            hwnd: Cell::new(null_mut()),
            theme,
            original: rgb,
            current: Cell::new(Hsv::from_rgb(rgb, 0.)),
            endpoint_saturation: Cell::new(None),
            saved: RefCell::new(saved),
            dirty: Cell::new(false),
            syncing: Cell::new(false),
            invalid: Cell::new(None),
            drag: Cell::new(None),
            accepted: Cell::new(false),
            scale: Cell::new(1.),
            fonts: RefCell::new(Fonts::new(1.)),
            brush: unsafe { CreateSolidBrush(colorref(theme.input)) },
            spectrum: RefCell::default(),
            back: RefCell::default(),
        }
    }

    fn area(&self, [x, y, w, h]: [i32; 4]) -> Area {
        let s = self.scale.get();
        Area::new(x as f32 * s, y as f32 * s, w as f32 * s, h as f32 * s)
    }

    fn get(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.hwnd.get(), id) }
    }

    fn create_controls(&self) -> bool {
        let hwnd = self.hwnd.get();
        let create = |id: i32, class: *const u16, label: &str, style: u32| unsafe {
            CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                hwnd,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        for i in 0..LABELS.len() {
            let style = if i == 0 {
                ES_AUTOHSCROLL
            } else {
                ES_NUMBER | ES_CENTER
            };
            let edit = create(HEX + i as i32, w!("EDIT"), "", style as u32);
            if edit.is_null() {
                return false;
            }
            unsafe {
                SendMessageW(edit, EM_LIMITTEXT, if i == 0 { 16 } else { 3 }, 0);
            }
        }
        for (id, label, _) in BUTTONS {
            if create(
                id,
                w!("BUTTON"),
                label,
                BS_OWNERDRAW as u32 | BS_NOTIFY as u32,
            )
            .is_null()
            {
                return false;
            }
        }
        let close = create(caption::CLOSE_ID, w!("BUTTON"), "Đóng", BS_OWNERDRAW as u32);
        if close.is_null() {
            return false;
        }
        caption::attach(close);
        true
    }

    fn layout(&self, dpi: u32) {
        let scale = dpi as f32 / 96.;
        self.scale.set(scale);
        self.back.replace(None);
        let fonts = Fonts::new(scale);
        for i in 0..LABELS.len() {
            let [x, y, w, _] = field_box(i);
            let pad = if i == 0 { 54 } else { 22 };
            let control = self.get(HEX + i as i32);
            unsafe {
                SendMessageW(control, WM_SETFONT, fonts.heading as usize, 1);
            }
            chrome::place(
                control,
                Some(self.area([x + pad, y + 10 + caption::HEIGHT, w - pad - 5, 19])),
            );
        }
        for (id, _, rect) in BUTTONS {
            let [x, y, w, h] = rect;
            chrome::place(
                self.get(id),
                Some(self.area([x, y + caption::HEIGHT, w, h])),
            );
        }
        chrome::place(
            self.get(caption::CLOSE_ID),
            Some(self.area([WIDTH - 49, 7, 42, 40])),
        );
        self.fonts.replace(fonts);
        self.invalidate();
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd.get(), null(), 0);
        }
    }

    fn validate(&self, invalid: Option<usize>) {
        if self.invalid.replace(invalid) != invalid {
            for id in [APPLY, SAVE] {
                unsafe {
                    EnableWindow(self.get(id), i32::from(invalid.is_none()));
                }
            }
        }
        self.invalidate();
    }

    fn sync(&self, hsv: Hsv, skip: Option<usize>) {
        self.current.set(hsv);
        if !matches!(skip, Some(4..=6)) {
            self.endpoint_saturation.set(None);
        }
        self.syncing.set(true);
        let mut values = fields(hsv);
        if let Some(s) = self.endpoint_saturation.get() {
            values[5] = format!("{:.0}", s * 100.);
        }
        for (i, value) in values.iter().enumerate() {
            if Some(i) != skip {
                let field = self.get(HEX + i as i32);
                if read_text(field) != *value {
                    unsafe {
                        SetWindowTextW(field, wide(value).as_ptr());
                    }
                }
            }
        }
        self.syncing.set(false);
        self.validate(None);
    }

    fn change_field(&self, id: i32) {
        if self.syncing.get() {
            return;
        }
        let i = (id - HEX) as usize;
        let input = read_text(self.get(id));
        let previous = self.current.get();
        let saturation = self.endpoint_saturation.get();
        if let Some(next) = edited(previous, i, &input, saturation) {
            if i >= 4 {
                let l = next.hsl()[2];
                let retained = if i == 5 {
                    input.parse::<f32>().ok().map(|v| v / 100.)
                } else {
                    saturation.or_else(|| Some(previous.hsl()[1]))
                };
                self.endpoint_saturation
                    .set(if l == 0. || l == 1. { retained } else { None });
            }
            self.sync(next, Some(i));
        } else {
            self.validate(Some(i));
        }
    }

    fn pick(&self) {
        let hwnd = self.hwnd.get();
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
        let result = screen_picker::pick(hwnd, self.theme);
        if unsafe { IsWindow(hwnd) } == 0 {
            return;
        }
        if let Ok(Some(rgb)) = result {
            self.sync(Hsv::from_rgb(rgb, self.current.get().h), None);
        }
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            SetFocus(self.get(PICK));
        }
        if let Err(e) = result {
            crate::tray::message(hwnd, "Không thể lấy màu", &e);
        }
    }

    fn command(&self, id: i32) {
        let hwnd = self.hwnd.get();
        match id {
            CANCEL | caption::CLOSE_ID => unsafe {
                DestroyWindow(hwnd);
            },
            APPLY if self.invalid.get().is_none() => {
                if self.dirty.get()
                    && let Err(err) = settings::set(SAVED, serde_json::json!(&*self.saved.borrow()))
                {
                    crate::tray::message(hwnd, "Không lưu được bảng màu", &err);
                    return;
                }
                self.accepted.set(true);
                unsafe {
                    DestroyWindow(hwnd);
                }
            }
            SAVE if self.invalid.get().is_none() => {
                let rgb = self.current.get().rgb();
                let mut saved = self.saved.borrow_mut();
                saved.retain(|v| *v != rgb);
                saved.insert(0, rgb);
                saved.truncate(16);
                self.dirty.set(true);
                self.invalidate();
            }
            PICK => self.pick(),
            _ => {}
        }
    }

    fn swatch_color(&self, i: usize) -> Option<u32> {
        if i < BASIC.len() {
            Some(BASIC[i])
        } else {
            self.saved.borrow().get(i - BASIC.len()).copied()
        }
    }

    fn color_at(&self, x: f32, y: f32) -> Option<u32> {
        if Area::new(332., 39., 100., 48.).contains(point(x, y)) {
            return Some(self.original);
        }
        let col = ((x - 22.) / 33.).floor() as i32;
        if !(0..16).contains(&col) {
            return None;
        }
        let row = if y >= 420. {
            3
        } else if (279.0..378.).contains(&y) {
            ((y - 279.) / 33.) as i32
        } else {
            return None;
        };
        let i = (row * 16 + col) as usize;
        let [left, top, width, height] = swatch(i);
        Area::new(left as f32, top as f32, width as f32, height as f32)
            .contains(point(x, y))
            .then(|| self.swatch_color(i))
            .flatten()
    }

    fn mouse(&self, x: f32, y: f32, down: bool) {
        if down {
            if let Some(drag) = Drag::hit(x, y) {
                self.drag.set(Some(drag));
                unsafe {
                    SetCapture(self.hwnd.get());
                }
            } else {
                let inside = |[left, top, w, h]: [i32; 4]| {
                    Area::new(left as f32, top as f32, w as f32, h as f32).contains(point(x, y))
                };
                if let Some(rgb) = self.color_at(x, y) {
                    self.sync(Hsv::from_rgb(rgb, self.current.get().h), None);
                }
                for i in 0..LABELS.len() {
                    if inside(field_box(i)) {
                        unsafe {
                            SetFocus(self.get(HEX + i as i32));
                        }
                        break;
                    }
                }
                return;
            }
        }
        if let Some(drag) = self.drag.get() {
            let prev = self.current.get();
            let next = drag.update(x, y, prev);
            if (prev.h, prev.s, prev.v) != (next.h, next.s, next.v) || self.invalid.get().is_some()
            {
                self.sync(next, None);
            }
        }
    }

    fn paint(&self, dc: HDC) {
        let t = self.theme;
        let h = caption::HEIGHT;
        fill(dc, self.area([0, 0, WIDTH, h]), t.window);
        if !t.high_contrast {
            crate::seasons::art(
                dc,
                box_rect(self.area([0, 0, WIDTH - 50, h])),
                t.scene,
                0,
                (260. * self.scale.get()) as i32,
                t.window,
            );
        }
        text(
            dc,
            self.area([22, 0, 230, h]),
            "Chọn màu",
            self.fonts.borrow().title,
            t.text,
            DT_LEFT,
        );
        let offset = (h as f32 * self.scale.get()).round() as i32;
        unsafe {
            let saved = SaveDC(dc);
            SetViewportOrgEx(dc, 0, offset, null_mut());
            self.paint_body(dc);
            RestoreDC(dc, saved);
        }
        fill(dc, self.area([0, h - 1, WIDTH, 1]), t.line);
    }

    fn paint_body(&self, dc: HDC) {
        let t = self.theme;
        let hsv = self.current.get();
        let rgb = hsv.rgb();
        let fonts = self.fonts.borrow();
        let s = self.scale.get();
        let px = |n: f32| (n * s).round() as i32;
        let label =
            |r, caption: &str, font, color| text(dc, self.area(r), caption, font, color, DT_LEFT);
        fill(dc, self.area([0, 0, WIDTH, HEIGHT]), t.window);
        self.spectrum.borrow_mut().paint(dc, t, hsv, s);
        for (x, title, c) in [(332, "Ban đầu", self.original), (444, "Đang chọn", rgb)] {
            label([x, 12, 100, 22], title, fonts.heading, t.muted);
            rounded(dc, self.area([x, 39, 100, 48]), c, t.line, px(14.));
        }
        for (i, title) in LABELS.iter().enumerate() {
            let r = field_box(i);
            let focused = unsafe { GetFocus() } == self.get(HEX + i as i32);
            let bad = self.invalid.get() == Some(i);
            let edge = if bad && !t.high_contrast {
                if t.dark { 0xff9988 } else { 0xc42b1c }
            } else if focused {
                t.accent
            } else {
                t.line
            };
            rounded(dc, self.area(r), t.input, edge, px(13.));
            let [x, y, _, h] = r;
            label(
                [
                    x + if i == 0 { 12 } else { 9 },
                    y,
                    if i == 0 { 40 } else { 14 },
                    h,
                ],
                title,
                fonts.heading,
                if bad { edge } else { t.muted },
            );
            if focused {
                fill(dc, self.area([x + 6, y + h - 2, r[2] - 12, 2]), edge);
            }
        }
        label([22, 250, 140, 22], "Màu cơ bản", fonts.heading, t.text);
        if let Some(i) = self.invalid.get() {
            let hint = match i {
                0 => "Nhập mã HEX gồm 3 hoặc 6 chữ số, ví dụ #FF8020",
                1..=3 => "Giá trị RGB từ 0 đến 255",
                4 => "Sắc độ H từ 0 đến 360°",
                _ => "Độ bão hòa S và độ sáng L từ 0 đến 100%",
            };
            text(
                dc,
                self.area([160, 250, 384, 22]),
                hint,
                fonts.small,
                t.accent,
                DT_RIGHT,
            );
        }
        label([22, 382, 240, 32], "Màu đã lưu", fonts.heading, t.text);
        for i in 0..64 {
            let rect = self.area(swatch(i));
            if let Some(c) = self.swatch_color(i) {
                rounded(
                    dc,
                    rect,
                    c,
                    if c == 0xffffff || c == 0 { t.line } else { c },
                    px(10.),
                );
                if c == rgb {
                    outline(dc, rect.inflate(2. * s), t.accent, px(13.));
                    let ink = contrasting_ink(c);
                    icons::draw(
                        dc,
                        Icon::Season(t.scene / 2),
                        box_rect(rect),
                        px(17.),
                        ink,
                        ink,
                    );
                }
            } else {
                rounded(dc, rect, t.panel, t.line, px(10.));
            }
        }
        fill(dc, self.area([0, 462, WIDTH, HEIGHT - 462]), t.panel);
        fill(dc, self.area([0, 462, WIDTH, 1]), t.line);
    }

    fn paint_button(&self, item: &DRAWITEMSTRUCT) {
        let t = self.theme;
        let dc = item.hDC;
        let area = chrome::rect_area(item.rcItem);
        let id = item.CtlID as i32;
        if id == caption::CLOSE_ID {
            caption::close(
                item,
                self.scale.get(),
                colorref(t.window),
                colorref(t.text),
                t.high_contrast,
            );
            return;
        }
        let Some((_, label, _)) = BUTTONS.iter().find(|(n, _, _)| *n == id) else {
            return;
        };
        let primary = id == APPLY;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let s = self.scale.get();
        let (bg, edge, ink) = if disabled {
            (t.panel, t.line, t.muted)
        } else if pressed {
            (t.selected, t.accent, t.selected_text)
        } else if primary {
            (t.primary, t.primary, t.primary_text)
        } else if id == SAVE {
            (t.window, t.window, t.accent)
        } else {
            (t.input, t.line, t.text)
        };
        fill(dc, area, if id == SAVE { t.window } else { t.panel });
        rounded(dc, area, bg, edge, (15. * s) as i32);
        if item.itemState & ODS_FOCUS != 0 {
            outline(dc, area.inflate(-3. * s), ink, (10. * s) as i32);
        }
        let mut caption = area;
        if id == PICK || id == SAVE {
            let icon = if id == SAVE {
                Icon::Plus
            } else {
                Icon::Eyedropper
            };
            let mut slot = area;
            slot.width = if id == SAVE { 30. * s } else { 48. * s };
            icons::draw(dc, icon, box_rect(slot), (18. * s).round() as i32, ink, ink);
            caption.x += if id == SAVE { 20. * s } else { 26. * s };
            caption.width -= caption.x;
        }
        text(
            dc,
            caption,
            label,
            self.fonts.borrow().heading,
            ink,
            DT_CENTER,
        );
    }

    fn paint_buffered(&self) {
        let hwnd = self.hwnd.get();
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            let size = (rect.right, rect.bottom);
            let mut back = self.back.borrow_mut();
            if back.as_ref().is_none_or(|v| v.size != size) {
                *back = PaintBuffer::new(dc, size);
            }
            if let Some(buffer) = back.as_ref() {
                self.paint(buffer.dc);
                BitBlt(dc, 0, 0, size.0, size.1, buffer.dc, 0, 0, SRCCOPY);
            } else {
                self.paint(dc);
            }
            EndPaint(hwnd, &ps);
        }
    }
}

fn geometry(monitor: HMONITOR, requested: u32, anchor: RECT, center: bool) -> (u32, RECT) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetMonitorInfoW(monitor, &mut info);
    }
    let work = info.rcWork;
    let size = |dpi: u32| {
        let mut r = RECT {
            right: WIDTH * dpi as i32 / 96,
            bottom: (HEIGHT + caption::HEIGHT) * dpi as i32 / 96,
            ..Default::default()
        };
        unsafe {
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, EXTENDED, dpi);
        }
        (r.right - r.left, r.bottom - r.top)
    };
    let (w, h) = size(requested);
    let fit = (requested as i32)
        .min(requested as i32 * (work.right - work.left) / w.max(1))
        .min(requested as i32 * (work.bottom - work.top) / h.max(1))
        .max(64) as u32;
    let (w, h) = size(fit);
    let x = anchor.left
        + if center {
            (anchor.right - anchor.left - w) / 2
        } else {
            0
        };
    let y = anchor.top
        + if center {
            (anchor.bottom - anchor.top - h) / 2
        } else {
            0
        };
    let left = x.clamp(work.left, (work.right - w).max(work.left));
    let top = y.clamp(work.top, (work.bottom - h).max(work.top));
    (
        fit,
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        },
    )
}

pub(super) fn choose(owner: HWND, rgb: u32, theme: Theme) -> Result<Option<u32>, String> {
    let dialog = Dialog::new(rgb, theme);
    unsafe {
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let mut anchor = RECT::default();
        GetWindowRect(owner, &mut anchor);
        let (dpi, r) = geometry(
            MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
            GetDpiForWindow(owner).max(96),
            anchor,
            true,
        );
        let hwnd = CreateWindowExW(
            EXTENDED,
            CLASS,
            w!("Chọn màu"),
            STYLE,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            owner,
            null_mut(),
            instance,
            (&raw const dialog).cast(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        theme.apply(hwnd);
        if !dialog.create_controls() {
            let error = std::io::Error::last_os_error();
            DestroyWindow(hwnd);
            return Err(error.to_string());
        }
        dialog.layout(dpi);
        dialog.sync(dialog.current.get(), None);
        let enabled = IsWindowEnabled(owner) != 0;
        if enabled {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(dialog.get(HEX));
        SendMessageW(dialog.get(HEX), EM_SETSEL, 0, -1);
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
            if msg.message == WM_KEYDOWN && (msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0) {
                match msg.wParam as u16 {
                    0x41 if GetKeyState(VK_CONTROL as i32) < 0
                        && (HEX..HEX + LABELS.len() as i32).contains(&GetDlgCtrlID(msg.hwnd)) =>
                    {
                        SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                        continue;
                    }
                    VK_ESCAPE => {
                        dialog.command(CANCEL);
                        continue;
                    }
                    VK_RETURN => {
                        let id = GetDlgCtrlID(msg.hwnd);
                        dialog.command(if (APPLY..=SAVE).contains(&id) {
                            id
                        } else {
                            APPLY
                        });
                        continue;
                    }
                    _ => {}
                }
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if enabled && IsWindow(owner) != 0 {
            EnableWindow(owner, 1);
            SetActiveWindow(owner);
        }
    }
    Ok(dialog.accepted.get().then(|| dialog.current.get().rgb()))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let data = (*(l as *const CREATESTRUCTW))
                .lpCreateParams
                .cast::<Dialog>();
            (*data).hwnd.set(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, data as isize);
        }
        let Some(dialog) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog).as_ref()
        else {
            return DefWindowProcW(hwnd, msg, w, l);
        };
        match msg {
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, w, l);
            }
            WM_NCHITTEST => {
                return caption::hit(
                    hwnd,
                    l,
                    (caption::HEIGHT as f32 * dialog.scale.get()).round() as i32,
                );
            }
            WM_CLOSE => dialog.command(CANCEL),
            WM_ERASEBKGND => return 1,
            WM_PAINT => dialog.paint_buffered(),
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                let child = w as HWND;
                if child == hwnd {
                    let mut pos = POINT::default();
                    GetCursorPos(&mut pos);
                    ScreenToClient(hwnd, &mut pos);
                    let x = pos.x as f32 / dialog.scale.get();
                    let y = pos.y as f32 / dialog.scale.get() - caption::HEIGHT as f32;
                    let cursor = if Drag::hit(x, y).is_some() {
                        IDC_CROSS
                    } else if dialog.color_at(x, y).is_some() {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    };
                    SetCursor(LoadCursorW(null_mut(), cursor));
                    return 1;
                }
                if (APPLY..=SAVE).contains(&GetDlgCtrlID(child)) && IsWindowEnabled(child) != 0 {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
                return DefWindowProcW(hwnd, msg, w, l);
            }
            WM_DRAWITEM if l != 0 => {
                dialog.paint_button(&*(l as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLOREDIT => {
                SetTextColor(w as HDC, colorref(dialog.theme.text));
                SetBkColor(w as HDC, colorref(dialog.theme.input));
                return dialog.brush as isize;
            }
            WM_DPICHANGED if l != 0 => {
                let bounds = *(l as *const RECT);
                let (dpi, r) = geometry(
                    MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST),
                    w as u16 as u32,
                    bounds,
                    false,
                );
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                dialog.layout(dpi);
            }
            WM_COMMAND => {
                let id = (w & 0xffff) as i32;
                let event = (w >> 16) as u32;
                if (HEX..HEX + LABELS.len() as i32).contains(&id) {
                    match event {
                        EN_CHANGE => dialog.change_field(id),
                        EN_SETFOCUS | EN_KILLFOCUS => dialog.invalidate(),
                        _ => {}
                    }
                } else if event == BN_CLICKED {
                    dialog.command(id);
                }
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
                let s = dialog.scale.get();
                let x = l as i16 as f32 / s;
                let y = (l >> 16) as i16 as f32 / s - caption::HEIGHT as f32;
                if msg == WM_LBUTTONDOWN || dialog.drag.get().is_some() {
                    dialog.mouse(x, y, msg == WM_LBUTTONDOWN);
                }
                if msg == WM_LBUTTONUP && dialog.drag.take().is_some() && GetCapture() == hwnd {
                    ReleaseCapture();
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                dialog.drag.set(None);
                if msg == WM_CANCELMODE && GetCapture() == hwnd {
                    ReleaseCapture();
                }
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_numeric_fields_and_changes_only_one_rgb_channel() {
        let original = Hsv::from_rgb(0x2e547f, 0.);
        for (i, val) in [
            (0, "#12"),
            (1, "-1"),
            (2, "256"),
            (3, ""),
            (4, "361"),
            (5, "101"),
            (6, "200"),
        ] {
            assert!(edited(original, i, val, None).is_none());
        }
        assert_eq!(edited(original, 2, "128", None).unwrap().rgb(), 0x2e807f);
        assert_eq!(edited(original, 0, "abc", None).unwrap().rgb(), 0xaabbcc);
        assert_eq!(edited(original, 6, "100", None).unwrap().rgb(), 0xffffff);
        assert_eq!(
            edited(Hsv::from_rgb(0, 120.), 6, "50", Some(1.))
                .unwrap()
                .rgb(),
            0x00ff00
        );
    }
}
