use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, IsWindowEnabled, SetFocus,
};
use windows_sys::Win32::UI::Shell::SetWindowSubclass;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::icons::{Icon, draw as draw_symbol};

use super::document::{Area, Tool, Transform};
use super::graphics::contrasting_ink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Tool(Tool),
    Open,
    Save,
    Copy,
    Pin,
    Theme,
    Inspector,
    About,
    Minimize,
    Maximize,
    CloseWindow,
    Beautify,
    Shortcuts,
    ClosePanel,
    Undo,
    Redo,
    Stroke,
    WidthDown,
    WidthUp,
    Color(usize),
    Random,
    Custom,
    TextBackground,
    ZoomOut,
    Actual,
    ZoomIn,
    Fit,
    Transform(Transform),
}

pub const SWATCHES: [u32; 8] = [
    0xff2525, 0xffa600, 0xffed00, 0x00aa00, 0x0088ff, 0xaa00ff, 0, 0xffffff,
];

pub const TOOL_HINTS: [&str; 11] = [
    "Ctrl+bấm để chọn nhiều · kéo để quét chọn",
    "Kéo vùng cần giữ · Enter để cắt · Esc để hủy",
    "Kéo vùng cần xóa pixel nền",
    "Kéo để vẽ · Shift để khóa trục",
    "Kéo để tô sáng",
    "Kéo để vẽ khung",
    "Kéo để vẽ oval · Shift để vẽ hình tròn",
    "Kéo từ gốc tới đỉnh · Shift để khóa trục",
    "Bấm để nhập · Enter để lưu · Esc để hủy",
    "Kéo vùng cần làm mờ",
    "Bấm để đánh số tiếp theo · cuộn để đổi kích thước",
];

const ACTIONS: &[Action] = &[
    Action::Open,
    Action::Save,
    Action::Copy,
    Action::Pin,
    Action::Theme,
    Action::Inspector,
    Action::About,
    Action::Tool(Tool::Select),
    Action::Tool(Tool::Crop),
    Action::Tool(Tool::Erase),
    Action::Tool(Tool::Pen),
    Action::Tool(Tool::Highlight),
    Action::Tool(Tool::Rectangle),
    Action::Tool(Tool::Oval),
    Action::Tool(Tool::Arrow),
    Action::Tool(Tool::Text),
    Action::Tool(Tool::Blur),
    Action::Tool(Tool::Number),
    Action::Beautify,
    Action::Shortcuts,
    Action::ClosePanel,
    Action::Undo,
    Action::Redo,
    Action::Stroke,
    Action::WidthDown,
    Action::WidthUp,
    Action::Color(0),
    Action::Color(1),
    Action::Color(2),
    Action::Color(3),
    Action::Color(4),
    Action::Color(5),
    Action::Color(6),
    Action::Color(7),
    Action::Random,
    Action::Custom,
    Action::TextBackground,
    Action::ZoomOut,
    Action::Actual,
    Action::ZoomIn,
    Action::Fit,
    Action::Transform(Transform::FlipHorizontal),
    Action::Transform(Transform::FlipVertical),
    Action::Transform(Transform::RotateLeft),
    Action::Transform(Transform::RotateRight),
    Action::Minimize,
    Action::Maximize,
    Action::CloseWindow,
];

const FIRST_BUTTON: usize = 1000;
pub const WIDTH_FIELD: usize = 2000;
const SCROLL_DOCK: usize = 2001;
pub const SCROLL_X: usize = 2002;
pub const SCROLL_Y: usize = 2003;
const TOOL_ROW_HEIGHT: f32 = 42.0;
const RAIL_PADDING: f32 = 8.0;
pub const TOOL_ROW_PITCH: f32 = 46.0;
const EDIT_GROUP_END: f32 = RAIL_PADDING + 3.0 * TOOL_ROW_PITCH;
const RAIL_GROUP_GAP: f32 = 8.0;
const BEAUTIFY_ROW: f32 =
    RAIL_PADDING + TOOL_HINTS.len() as f32 * TOOL_ROW_PITCH + 2.0 * RAIL_GROUP_GAP;
const SHORTCUT_ROW: f32 = BEAUTIFY_ROW + TOOL_ROW_PITCH;
const HEADER_BUTTON: f32 = 48.0;
const PANEL_WIDTH: f32 = 350.0;
const PANEL_MARGIN: f32 = 14.0;
const PANEL_CONTENT: f32 = 310.0;
const PANEL_TITLE: f32 = 52.0;
const PANEL_BUTTON: f32 = 44.0;
const PANEL_GAP: f32 = 6.0;
const PANEL_FIELD_WIDTH: f32 = 46.0;
const PANEL_FIELD_INSET: f32 = 4.0;
const PANEL_SWATCH: f32 = 36.0;
const STROKE_INSET: f32 = 17.0;

pub fn stroke_inset(scale: f32) -> f32 {
    STROKE_INSET * scale
}

fn rail_row(action: Action) -> Option<f32> {
    match action {
        Action::Tool(tool) => {
            let row = RAIL_PADDING + tool as u8 as f32 * TOOL_ROW_PITCH;
            Some(
                row + if row >= EDIT_GROUP_END {
                    RAIL_GROUP_GAP
                } else {
                    0.0
                },
            )
        }
        Action::Beautify => Some(BEAUTIFY_ROW),
        Action::Shortcuts => Some(SHORTCUT_ROW),
        _ => None,
    }
}

pub fn action_from_id(id: usize) -> Option<Action> {
    ACTIONS.get(id.checked_sub(FIRST_BUTTON)?).copied()
}

pub fn label(action: Action) -> &'static str {
    match action {
        Action::Tool(tool) => match tool {
            Tool::Select => "Chọn",
            Tool::Crop => "Cắt",
            Tool::Erase => "Xóa",
            Tool::Pen => "Bút",
            Tool::Highlight => "Dạ quang",
            Tool::Rectangle => "Chữ nhật",
            Tool::Oval => "Oval",
            Tool::Arrow => "Mũi tên",
            Tool::Text => "Văn bản",
            Tool::Blur => "Làm mờ",
            Tool::Number => "Đánh số",
        },
        Action::Open => "Mở ảnh",
        Action::Save => "Lưu",
        Action::Copy => "Sao chép",
        Action::Pin => "Ghim",
        Action::Theme => "Giao diện · Chủ đề và chế độ màu",
        Action::Inspector => "Bảng thuộc tính",
        Action::Minimize => "Thu nhỏ",
        Action::Maximize => "Phóng to / Khôi phục",
        Action::CloseWindow => "Đóng cửa sổ",
        Action::About => "Thông tin và phím tắt",
        Action::Beautify => "Làm đẹp ảnh",
        Action::Shortcuts => "Phím tắt",
        Action::ClosePanel => "Đóng bảng thuộc tính",
        Action::Undo => "Hoàn tác",
        Action::Redo => "Làm lại",
        Action::Stroke => "Độ dày nét",
        Action::WidthDown => "Giảm độ dày nét",
        Action::WidthUp => "Tăng độ dày nét",
        Action::Color(index) => [
            "Đỏ",
            "Cam",
            "Vàng",
            "Xanh lá",
            "Xanh dương",
            "Tím",
            "Đen",
            "Trắng",
        ][index],
        Action::Random => "Màu ngẫu nhiên",
        Action::Custom => "Chọn màu hoặc lấy màu màn hình",
        Action::TextBackground => "Tô nền chữ",
        Action::ZoomOut => "Thu nhỏ",
        Action::Actual => "1:1",
        Action::ZoomIn => "Phóng to",
        Action::Fit => "Vừa khung",
        Action::Transform(transform) => match transform {
            Transform::FlipHorizontal => "Lật ngang",
            Transform::FlipVertical => "Lật dọc",
            Transform::RotateLeft => "Xoay trái 90°",
            Transform::RotateRight => "Xoay phải 90°",
        },
    }
}

fn hint(action: Action) -> String {
    match action {
        Action::Tool(Tool::Number) => {
            format!("Đánh số (N) · {}", TOOL_HINTS[Tool::Number as usize])
        }
        Action::Beautify => "Làm đẹp ảnh (Ctrl+B) · mẫu nền, khung, tỷ lệ và chữ ký".into(),
        Action::Tool(tool) => format!(
            "{} ({}) · {}",
            label(action),
            (tool as usize + 1) % 10,
            TOOL_HINTS[tool as usize]
        ),
        Action::Open => "Mở ảnh (Ctrl+O)".into(),
        Action::Save => "Lưu ảnh (Ctrl+S)".into(),
        Action::Copy => "Sao chép ảnh (Ctrl+C)".into(),
        Action::Fit => "Vừa khung (Ctrl+0)".into(),
        Action::Stroke => "Độ dày nét (1–50) · cuộn chuột trên ảnh để đổi".into(),
        Action::Actual => "Về tỉ lệ 1:1".into(),
        Action::Color(index) => format!("{} · #{:06X}", label(action), SWATCHES[index]),
        _ => label(action).to_string(),
    }
}

fn symbol(action: Action, scene: usize) -> Option<Icon> {
    Some(match action {
        Action::Tool(tool) => match tool {
            Tool::Select => Icon::Select,
            Tool::Crop => Icon::Crop,
            Tool::Erase => Icon::Erase,
            Tool::Pen => Icon::Pen,
            Tool::Highlight => Icon::Highlight,
            Tool::Rectangle => Icon::Rectangle,
            Tool::Oval => Icon::Oval,
            Tool::Arrow => Icon::Arrow,
            Tool::Text => Icon::Text,
            Tool::Blur => Icon::Blur,
            Tool::Number => Icon::Number,
        },
        Action::Open => Icon::Open,
        Action::Save => Icon::Save,
        Action::Copy => Icon::Copy,
        Action::Pin => Icon::Pin,
        Action::Theme => Icon::Season(scene / 2),
        Action::Inspector => Icon::Inspector,
        Action::About => Icon::Info,
        Action::Minimize => Icon::Minus,
        Action::Maximize => Icon::Maximize,
        Action::CloseWindow => Icon::Close,
        Action::Beautify => Icon::Beautify,
        Action::Shortcuts => Icon::Shortcuts,
        Action::ClosePanel => Icon::Close,
        Action::Undo => Icon::Undo,
        Action::Redo => Icon::Redo,
        Action::WidthDown => Icon::Minus,
        Action::WidthUp => Icon::Plus,
        Action::Random => Icon::Random,
        Action::TextBackground => Icon::TextBackground,
        Action::ZoomOut => Icon::ZoomOut,
        Action::ZoomIn => Icon::ZoomIn,
        Action::Fit => Icon::Fit,
        Action::Transform(operation) => match operation {
            Transform::FlipHorizontal => Icon::FlipHorizontal,
            Transform::FlipVertical => Icon::FlipVertical,
            Transform::RotateLeft => Icon::RotateLeft,
            Transform::RotateRight => Icon::RotateRight,
        },
        Action::Stroke | Action::Color(_) | Action::Custom | Action::Actual => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub scene: usize,
    pub high_contrast: bool,
    pub window: u32,
    pub panel: u32,
    pub input: u32,
    pub stage: u32,
    pub text: u32,
    pub muted: u32,
    pub line: u32,
    pub accent: u32,
    pub selected: u32,
    pub selected_text: u32,
    pub hover: u32,
    pressed: u32,
    control_edge: u32,
    disabled: u32,
    pub primary: u32,
    pub primary_text: u32,
    primary_hover: u32,
    primary_pressed: u32,
}

impl Theme {
    #[cfg(test)]
    pub fn new(dark: bool) -> Self {
        Self::from_config(&serde_json::json!({"theme":if dark{"dark"}else{"light"}}))
    }
    pub fn from_config(config: &serde_json::Value) -> Self {
        let dark = crate::settings::dark_theme(config);
        let scene = crate::seasons::index(config, dark);
        let c = crate::seasons::COLORS[scene];
        let mut contrast = HIGHCONTRASTW {
            cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                (&mut contrast as *mut HIGHCONTRASTW).cast(),
                0,
            );
        }
        let high_contrast = contrast.dwFlags & HCF_HIGHCONTRASTON != 0;
        let color = |tone, system| {
            if high_contrast {
                rgb(unsafe { GetSysColor(system) })
            } else {
                tone
            }
        };
        Self {
            dark,
            high_contrast,
            scene,
            window: color(c[0], COLOR_WINDOW),
            panel: color(c[1], COLOR_WINDOW),
            input: color(c[1], COLOR_WINDOW),
            stage: color(c[0], COLOR_WINDOW),
            text: color(c[2], COLOR_WINDOWTEXT),
            muted: color(c[3], COLOR_WINDOWTEXT),
            line: color(c[4], COLOR_WINDOWTEXT),
            accent: color(c[5], COLOR_HIGHLIGHT),
            selected: color(c[7], COLOR_HIGHLIGHT),
            selected_text: color(c[5], COLOR_HIGHLIGHTTEXT),
            hover: color(c[8], COLOR_HIGHLIGHT),
            pressed: color(c[7], COLOR_HIGHLIGHT),
            control_edge: color(c[4], COLOR_WINDOWTEXT),
            disabled: color(c[3], COLOR_GRAYTEXT),
            primary: color(c[5], COLOR_HIGHLIGHT),
            primary_text: color(c[6], COLOR_HIGHLIGHTTEXT),
            primary_hover: color(c[9], COLOR_HIGHLIGHT),
            primary_pressed: color(c[9], COLOR_HIGHLIGHT),
        }
    }

    pub fn apply(self, hwnd: HWND) {
        let mut attrs = [
            (20, u32::from(self.dark)),
            (33, 2),
            (34, colorref(self.line)),
            (35, colorref(self.window)),
            (36, colorref(self.text)),
        ];
        if self.high_contrast {
            for (_, value) in &mut attrs[2..] {
                *value = u32::MAX;
            }
        }
        for (attribute, value) in attrs {
            unsafe {
                DwmSetWindowAttribute(hwnd, attribute as u32, (&value as *const u32).cast(), 4);
            }
        }
    }

    fn focus(self) -> u32 {
        if self.high_contrast {
            self.text
        } else {
            self.accent
        }
    }
}

pub fn rgb(value: COLORREF) -> u32 {
    (value & 0xff) << 16 | (value & 0xff00) | (value >> 16 & 0xff)
}

pub fn colorref(rgb: u32) -> COLORREF {
    self::rgb(rgb)
}

fn blend(color: u32, background: u32, opacity: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let fore = (color >> shift) & 255;
        let back = (background >> shift) & 255;
        rgb | (((fore * opacity + back * (255 - opacity)) / 255) << shift)
    })
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn box_rect(area: Area) -> RECT {
    RECT {
        left: area.x.round() as i32,
        top: area.y.round() as i32,
        right: area.right().round() as i32,
        bottom: area.bottom().round() as i32,
    }
}

pub fn rect_area(rect: RECT) -> Area {
    Area::new(
        rect.left as f32,
        rect.top as f32,
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    )
}

pub fn visible(dc: HDC, area: Area) -> bool {
    area.width > 0.0 && area.height > 0.0 && unsafe { RectVisible(dc, &box_rect(area)) != 0 }
}

pub fn fill(dc: HDC, area: Area, color: u32) {
    unsafe {
        let previous = SetDCBrushColor(dc, colorref(color));
        FillRect(dc, &box_rect(area), GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, previous);
    }
}

pub(super) fn rounded(dc: HDC, area: Area, background: u32, edge: u32, radius: i32) {
    if !visible(dc, area) {
        return;
    }
    unsafe {
        if crate::icons::frame(dc, box_rect(area), radius / 2, Some(background), Some(edge)) {
            return;
        }
        let brush = CreateSolidBrush(colorref(background));
        let pen = CreatePen(PS_SOLID, 1, colorref(edge));
        let last_brush = SelectObject(dc, brush);
        let last_pen = SelectObject(dc, pen);
        let r = box_rect(area);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, last_pen);
        SelectObject(dc, last_brush);
        DeleteObject(pen);
        DeleteObject(brush);
    }
}

pub(super) fn outline(dc: HDC, area: Area, edge: u32, radius: i32) {
    if !visible(dc, area) {
        return;
    }
    unsafe {
        if crate::icons::frame(dc, box_rect(area), radius / 2, None, Some(edge)) {
            return;
        }
        let pen = CreatePen(PS_SOLID, 1, colorref(edge));
        let previous_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let previous_pen = SelectObject(dc, pen);
        let r = box_rect(area);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, previous_pen);
        SelectObject(dc, previous_brush);
        DeleteObject(pen);
    }
}

pub fn text(dc: HDC, area: Area, value: &str, font: HFONT, color: u32, flags: u32) {
    if !visible(dc, area) {
        return;
    }
    let buf = wide(value);
    let mut rect = box_rect(area);
    unsafe {
        let original = SelectObject(dc, font);
        SetTextColor(dc, colorref(color));
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            buf.as_ptr(),
            buf.len() as i32 - 1,
            &mut rect,
            flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, original);
    }
}

pub fn font(height: i32, style: u32, face: *const u16) -> HFONT {
    unsafe {
        CreateFontW(
            -height.max(1),
            0,
            0,
            0,
            style as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            0,
            face,
        )
    }
}

pub struct Fonts {
    pub body: HFONT,
    pub small: HFONT,
    pub heading: HFONT,
    pub title: HFONT,
    control: HFONT,
    control_emphasis: HFONT,
}

impl Fonts {
    pub(super) fn new(scale: f32) -> Self {
        let size = |p: f32| (p * scale).round() as i32;
        Self {
            body: font(size(13.0), FW_NORMAL, w!("Segoe UI")),
            small: font(size(12.0), FW_NORMAL, w!("Segoe UI")),
            heading: font(size(13.0), FW_SEMIBOLD, w!("Segoe UI")),
            title: font(size(16.0), FW_SEMIBOLD, w!("Segoe UI")),
            control: font(size(15.0), FW_NORMAL, w!("Segoe UI")),
            control_emphasis: font(size(15.0), FW_SEMIBOLD, w!("Segoe UI")),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [
            self.body,
            self.small,
            self.heading,
            self.title,
            self.control,
            self.control_emphasis,
        ] {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}

#[derive(Default)]
pub struct Layout {
    pub all: Area,
    pub header: Area,
    pub rail: Area,
    pub stage: Area,
    pub dock: Option<Area>,
    pub status: Area,
    pub drawer: bool,
    header_labels: bool,
}

pub struct Button {
    pub hwnd: HWND,
    action: Action,
    hint: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyFeedback {
    Idle,
    Copied,
    Retry,
}

impl CopyFeedback {
    fn caption(self) -> &'static str {
        match self {
            Self::Idle => label(Action::Copy),
            Self::Copied => "Đã chép",
            Self::Retry => "Thử lại",
        }
    }
}

pub struct Chrome {
    copy_feedback: CopyFeedback,
    pub layout: Layout,
    pub fonts: Fonts,
    pub scale: f32,
    pub width_input: HWND,
    pub dock_scroll: HWND,
    pub horizontal: HWND,
    pub vertical: HWND,
    pub panel_scroll: i32,
    pub rail_scroll: i32,
    pub panel_max: i32,
    pub rail_max: i32,
    buttons: Vec<Button>,
    tooltip: HWND,
    panel_labels: Vec<(Area, &'static str)>,
    panel_targets: Vec<(HWND, Area)>,
    panel_note: Area,
    header_title: Area,
    header_divider: Area,
    width_rect: Option<Area>,
    pub history_rect: Area,
    pub zoom_rect: Area,
}

impl Chrome {
    pub fn new(owner: HWND, dpi: u32) -> Self {
        let scale = dpi.max(96) as f32 / 96.0;
        unsafe {
            let instance = GetModuleHandleW(null());
            let controls = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            };
            InitCommonControlsEx(&controls);
            let tooltip = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                null(),
                WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                instance,
                null(),
            );
            SendMessageW(tooltip, TTM_SETMAXTIPWIDTH, 0, (300.0 * scale) as LPARAM);
            let create = |name, caption, flags, id| {
                CreateWindowExW(
                    0,
                    name,
                    caption,
                    WS_CHILD | flags,
                    0,
                    0,
                    0,
                    0,
                    owner,
                    id as HMENU,
                    instance,
                    null(),
                )
            };
            let buttons = ACTIONS
                .iter()
                .enumerate()
                .map(|(index, &action)| {
                    let hwnd = create(
                        w!("BUTTON"),
                        wide(label(action)).as_ptr(),
                        WS_TABSTOP | BS_OWNERDRAW as u32,
                        index + FIRST_BUTTON,
                    );
                    SetWindowSubclass(hwnd, Some(super::child_proc), 1, 0);
                    let mut hint = wide(&hint(action));
                    let tool = TTTOOLINFOW {
                        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                        hwnd: owner,
                        uId: hwnd as usize,
                        uFlags: TTF_IDISHWND | TTF_SUBCLASS,
                        lpszText: hint.as_mut_ptr(),
                        ..Default::default()
                    };
                    SendMessageW(
                        tooltip,
                        TTM_ADDTOOLW,
                        0,
                        (&tool as *const TTTOOLINFOW) as LPARAM,
                    );
                    Button { hwnd, action, hint }
                })
                .collect();
            let width_input = create(
                w!("EDIT"),
                w!("4"),
                WS_TABSTOP | (ES_NUMBER | ES_CENTER | ES_MULTILINE | ES_AUTOHSCROLL) as u32,
                WIDTH_FIELD,
            );
            SendMessageW(width_input, EM_SETLIMITTEXT, 2, 0);
            SetWindowSubclass(width_input, Some(super::child_proc), 1, 0);
            let dock_scroll = create(w!("SCROLLBAR"), null(), SBS_VERT as u32, SCROLL_DOCK);
            let horizontal = create(w!("SCROLLBAR"), null(), SBS_HORZ as u32, SCROLL_X);
            let vertical = create(w!("SCROLLBAR"), null(), SBS_VERT as u32, SCROLL_Y);
            Self {
                copy_feedback: CopyFeedback::Idle,
                layout: Layout::default(),
                fonts: Fonts::new(scale),
                scale,
                width_input,
                dock_scroll,
                horizontal,
                vertical,
                panel_scroll: 0,
                rail_scroll: 0,
                panel_max: 0,
                rail_max: 0,
                buttons,
                tooltip,
                panel_labels: Vec::new(),
                panel_targets: Vec::new(),
                panel_note: Area::default(),
                header_title: Area::default(),
                header_divider: Area::default(),
                width_rect: None,
                history_rect: Area::default(),
                zoom_rect: Area::default(),
            }
        }
    }

    pub(super) fn set_copy_feedback(&mut self, feedback: CopyFeedback) {
        if self.copy_feedback == feedback {
            return;
        }
        self.copy_feedback = feedback;
        if let Some(button) = self.buttons.iter().find(|b| b.action == Action::Copy) {
            unsafe {
                SetWindowTextW(button.hwnd, wide(feedback.caption()).as_ptr());
                InvalidateRect(button.hwnd, null(), 0);
            }
        }
    }

    pub fn resize_dpi(&mut self, dpi: u32) {
        self.scale = dpi.max(96) as f32 / 96.0;
        let fonts = Fonts::new(self.scale);
        unsafe {
            SendMessageW(self.width_input, WM_SETFONT, fonts.control as usize, 0);
        }
        self.fonts = fonts;
    }

    pub fn theme_scrollbars(&self, theme: Theme) {
        for scroll in [self.dock_scroll, self.horizontal, self.vertical] {
            unsafe {
                // UxTheme animates native hover colours directly onto the
                // control, even after our WM_PAINT has finished. Disable that
                // renderer only for the three owner-painted scrollbars.
                BufferedPaintStopAllAnimations(scroll);
                if theme.high_contrast {
                    windows_sys::Win32::UI::Shell::RemoveWindowSubclass(
                        scroll,
                        Some(scroll_proc),
                        2,
                    );
                    SetWindowTheme(scroll, null(), null());
                } else if SetWindowSubclass(scroll, Some(scroll_proc), 2, theme.scene) != 0 {
                    SetWindowTheme(scroll, w!(""), w!(""));
                }
                InvalidateRect(scroll, null(), 0);
            }
        }
    }

    pub fn configure(&mut self, width: f32, height: f32, inspector: bool, drawer: bool) {
        let s = self.scale;
        let header = (HEADER_BUTTON + 18.0) * s;
        let status = 30.0 * s;
        let compact = width < 860.0 * s;
        let rail = if compact { 142.0 } else { 148.0 } * s;
        let wide = width >= 1110.0 * s;
        let dock_width = PANEL_WIDTH * s;
        let lower = (height - header - status).max(1.0);
        self.layout = Layout {
            all: Area::new(0.0, 0.0, width, height),
            header: Area::new(0.0, 0.0, width, header),
            rail: Area::new(0.0, header, rail, lower),
            stage: Area::new(
                rail,
                header,
                (width - rail - if wide && inspector { dock_width } else { 0.0 }).max(1.0),
                lower,
            ),
            status: Area::new(0.0, height - status, width, status),
            dock: ((wide && inspector) || (!wide && drawer)).then_some(Area::new(
                width - dock_width,
                header,
                dock_width,
                lower,
            )),
            drawer: !wide && drawer,
            header_labels: width >= 1080.0 * s,
        };
        self.place_children(None);
    }

    fn place_children(&mut self, scroll_only: Option<bool>) {
        let s = self.scale;
        let l = &self.layout;
        let mut placements = Vec::new();
        let full = l.header_labels;
        let mut right = l.all.width - 7.0 * s;
        for action in [Action::CloseWindow, Action::Maximize, Action::Minimize] {
            right -= 42.0 * s;
            placements.push((action, Area::new(right, 13. * s, 42. * s, 40. * s)));
        }
        right -= 17. * s;
        for (action, width) in [
            (Action::About, HEADER_BUTTON),
            (Action::Inspector, HEADER_BUTTON),
            (Action::Theme, HEADER_BUTTON),
            (Action::Pin, if full { 96.0 } else { HEADER_BUTTON }),
            (Action::Copy, if full { 124.0 } else { HEADER_BUTTON }),
            (Action::Save, if full { 80.0 } else { HEADER_BUTTON }),
            (Action::Open, if full { 108.0 } else { HEADER_BUTTON }),
        ] {
            right -= width * s;
            placements.push((
                action,
                Area::new(right, 9.0 * s, width * s, HEADER_BUTTON * s),
            ));
            let gap = match action {
                Action::Theme => {
                    self.header_divider = Area::new(
                        right - 7.0 * s,
                        (l.header.height - 28.0 * s) / 2.0,
                        s,
                        28.0 * s,
                    );
                    14.0
                }
                Action::Copy => 10.0,
                _ => 4.0,
            };
            right -= gap * s;
        }
        self.header_title = Area::new(18.0 * s, 0.0, (right - 32.0 * s).max(s), l.header.height);
        let end_of_rail = SHORTCUT_ROW + TOOL_ROW_HEIGHT + RAIL_PADDING;
        self.rail_max = (end_of_rail * s - l.rail.height).ceil().max(0.0) as i32;
        self.rail_scroll = self.rail_scroll.clamp(0, self.rail_max);
        for &action in ACTIONS {
            if let Some(top) = rail_row(action) {
                let area = Area::new(
                    RAIL_PADDING * s,
                    l.rail.y + top * s - self.rail_scroll as f32,
                    l.rail.width - 2.0 * RAIL_PADDING * s,
                    TOOL_ROW_HEIGHT * s,
                );
                if fits(l.rail, area) {
                    placements.push((action, area));
                }
            }
        }

        let body = self.panel_body();
        let mut dock_scroll = None;
        self.panel_labels.clear();
        self.panel_targets.clear();
        self.panel_max = 0;
        if let Some(body) = body {
            const HEADING: f32 = 24.0;
            const SECTION_GAP: f32 = 10.0;
            const SECTION: f32 = HEADING + PANEL_BUTTON + SECTION_GAP;
            let history = 5.0;
            let stroke = history + SECTION;
            let colors = stroke + SECTION;
            let swatches = colors + HEADING;
            let color_actions = swatches + PANEL_SWATCH + PANEL_GAP;
            let text = color_actions + PANEL_BUTTON + SECTION_GAP;
            let zoom = text + SECTION;
            let transform = zoom + SECTION;
            let note = transform + SECTION - 5.0;
            let content_height = ((note + 24.0) * s).round() as i32;
            let viewport_height = body.height.round() as i32;
            let scroll_height = if content_height > viewport_height {
                content_height + (PANEL_MARGIN * s).round() as i32
            } else {
                content_height
            };
            self.panel_max = (scroll_height - viewport_height).max(0);
            self.panel_scroll = self.panel_scroll.clamp(0, self.panel_max);
            let x = body.x + PANEL_MARGIN * s;
            let area = |x_offset, y_offset, w, h| {
                Area::new(x + x_offset * s, body.y + y_offset * s, w * s, h * s)
            };
            let panel_scroll = self.panel_scroll;
            let scrolled = |r: Area| Area::new(r.x, r.y - panel_scroll as f32, r.width, r.height);
            let mut put = |action, x, y, w, h| {
                if let Some(button) = self.buttons.iter().find(|button| button.action == action) {
                    self.panel_targets.push((button.hwnd, area(x, y, w, h)));
                }
            };
            for (y, name) in [
                (history, "Lịch sử"),
                (stroke, "Nét vẽ"),
                (colors, "Màu sắc"),
                (text, "Văn bản"),
                (zoom, "Thu phóng"),
                (transform, "Biến đổi"),
            ] {
                self.panel_labels
                    .push((scrolled(area(0.0, y, PANEL_CONTENT, HEADING)), name));
            }
            if l.drawer {
                placements.push((
                    Action::ClosePanel,
                    Area::new(
                        x + (PANEL_CONTENT - PANEL_BUTTON) * s,
                        l.header.bottom() + (PANEL_TITLE - PANEL_BUTTON) * s / 2.0,
                        PANEL_BUTTON * s,
                        PANEL_BUTTON * s,
                    ),
                ));
            }
            let control = PANEL_BUTTON;
            let pitch = control + PANEL_GAP;
            put(Action::Undo, 0.0, history + HEADING, control, control);
            put(Action::Redo, pitch, history + HEADING, control, control);
            self.history_rect =
                scrolled(area(PANEL_CONTENT - 96.0, history + HEADING, 96.0, control));
            let slider_width = PANEL_CONTENT - 2.0 * control - PANEL_FIELD_WIDTH - 3.0 * PANEL_GAP;
            let width_y = stroke + HEADING;
            put(Action::Stroke, 0.0, width_y, slider_width, control);
            put(
                Action::WidthDown,
                slider_width + PANEL_GAP,
                width_y,
                control,
                control,
            );
            put(
                Action::WidthUp,
                PANEL_CONTENT - control,
                width_y,
                control,
                control,
            );
            let numeric = area(
                slider_width + PANEL_GAP + pitch,
                width_y,
                PANEL_FIELD_WIDTH,
                control,
            );
            let swatch_pitch = (PANEL_CONTENT - PANEL_SWATCH) / 7.0;
            for index in 0..8 {
                put(
                    Action::Color(index),
                    index as f32 * swatch_pitch,
                    swatches,
                    PANEL_SWATCH,
                    PANEL_SWATCH,
                );
            }
            let color_width = (PANEL_CONTENT - PANEL_GAP) / 2.0;
            put(Action::Random, 0.0, color_actions, color_width, control);
            put(
                Action::Custom,
                color_width + PANEL_GAP,
                color_actions,
                color_width,
                control,
            );
            put(
                Action::TextBackground,
                0.0,
                text + HEADING,
                PANEL_CONTENT,
                control,
            );
            for (i, action) in [Action::ZoomOut, Action::Actual, Action::ZoomIn, Action::Fit]
                .into_iter()
                .enumerate()
            {
                put(action, i as f32 * pitch, zoom + HEADING, control, control);
            }
            self.zoom_rect = scrolled(area(PANEL_CONTENT - 76.0, zoom + HEADING, 76.0, control));
            let transform_width = (PANEL_CONTENT - 3.0 * PANEL_GAP) / 4.0;
            for (i, operation) in [
                Transform::FlipHorizontal,
                Transform::FlipVertical,
                Transform::RotateLeft,
                Transform::RotateRight,
            ]
            .into_iter()
            .enumerate()
            {
                put(
                    Action::Transform(operation),
                    i as f32 * (transform_width + PANEL_GAP),
                    transform + HEADING,
                    transform_width,
                    control,
                );
            }
            self.panel_targets.push((self.width_input, numeric));
            self.panel_note = scrolled(area(0.0, note, PANEL_CONTENT, 24.0));
            if self.panel_max > 0 {
                dock_scroll = Some(Area::new(
                    body.right() - 15.0 * s,
                    body.y,
                    14.0 * s,
                    body.height,
                ));
                scroll_info(
                    self.dock_scroll,
                    scroll_height,
                    viewport_height,
                    self.panel_scroll,
                );
            }
        }
        let panel_placement = |window| {
            let body = body?;
            let mut area = self.panel_target(window)?;
            area.y -= self.panel_scroll as f32;
            fits(body, area).then_some(area)
        };
        for button in &self.buttons {
            match scroll_only {
                Some(true) if rail_row(button.action).is_none() => continue,
                Some(false) if self.panel_target(button.hwnd).is_none() => continue,
                _ => {}
            }
            place(
                button.hwnd,
                placements
                    .iter()
                    .find(|(action, _)| *action == button.action)
                    .map(|(_, area)| *area)
                    .or_else(|| panel_placement(button.hwnd)),
            );
        }
        if scroll_only == Some(true) {
            return;
        }
        let width_rect = panel_placement(self.width_input);
        let size = |area: Option<Area>| area.map(|area| (area.width, area.height));
        let arrange_width = size(width_rect) != size(self.width_rect);
        self.width_rect = width_rect;
        place(
            self.width_input,
            width_rect.map(|area| area.inflate(-PANEL_FIELD_INSET * s)),
        );
        if arrange_width && width_rect.is_some() {
            self.center_width_input();
        }
        if width_rect.is_some() && scroll_only.is_none() {
            // EDIT can erase its padding synchronously during layout, when
            // the parent cannot yet answer WM_CTLCOLOREDIT. Repaint the
            // whole field once layout returns, including the top inset.
            unsafe { InvalidateRect(self.width_input, null(), 1) };
        }
        place(self.dock_scroll, dock_scroll);
    }

    fn panel_body(&self) -> Option<Area> {
        self.layout.dock.map(|dock| {
            let title_height = PANEL_TITLE * self.scale;
            Area::new(
                dock.x,
                dock.y + title_height,
                dock.width,
                dock.height - title_height,
            )
        })
    }

    pub fn focus_width_at(&self, point: super::document::Point) -> bool {
        if !self.width_rect.is_some_and(|area| area.contains(point)) {
            return false;
        }
        unsafe {
            SetFocus(self.width_input);
            SendMessageW(self.width_input, EM_SETSEL, 0, -1);
        }
        true
    }

    fn panel_target(&self, window: HWND) -> Option<Area> {
        self.panel_targets
            .iter()
            .find(|(hwnd, _)| *hwnd == window)
            .map(|(_, area)| *area)
    }

    fn center_width_input(&self) {
        unsafe {
            let input = self.width_input;
            SendMessageW(input, WM_SETFONT, self.fonts.control as usize, 0);
            let dc = GetDC(input);
            let font = SelectObject(dc, self.fonts.control);
            let mut metrics = TEXTMETRICW::default();
            GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, font);
            ReleaseDC(input, dc);
            let mut rect = RECT::default();
            GetClientRect(input, &mut rect);
            let inset = (PANEL_FIELD_INSET * self.scale).round() as i32;
            rect.left += inset;
            rect.right -= inset;
            rect.top = ((rect.bottom - metrics.tmHeight) / 2).max(0);
            SendMessageW(input, EM_SETRECTNP, 0, (&rect as *const RECT) as LPARAM);
        }
    }

    pub fn scroll(&mut self, position: i32, rail: bool) -> bool {
        let (slot, max) = if rail {
            (&mut self.rail_scroll, self.rail_max)
        } else {
            (&mut self.panel_scroll, self.panel_max)
        };
        let next = position.clamp(0, max);
        if *slot == next {
            return false;
        }
        *slot = next;
        self.place_children(Some(rail));
        true
    }

    pub fn tab(&mut self, parent: HWND, backwards: bool) -> bool {
        let focus = unsafe { GetFocus() };
        let candidates: Vec<_> = self
            .buttons
            .iter()
            .flat_map(|b| {
                (b.action == Action::WidthUp)
                    .then_some((self.width_input, None))
                    .into_iter()
                    .chain([(b.hwnd, rail_row(b.action))])
            })
            .filter(|&(window, rail)| unsafe {
                (rail.is_some()
                    || self.panel_target(window).is_some()
                    || IsWindowVisible(window) != 0)
                    && IsWindowEnabled(window) != 0
            })
            .collect();
        let at = candidates.iter().position(|&(window, _)| window == focus);
        let next = if backwards {
            at.and_then(|i| i.checked_sub(1))
                .or_else(|| (focus == parent).then(|| candidates.len().saturating_sub(1)))
        } else {
            at.map_or_else(|| (focus == parent).then_some(0), |i| Some(i + 1))
        };
        let (next, row) = next
            .and_then(|i| candidates.get(i).copied())
            .unwrap_or((parent, None));
        let scrolled = if let Some(row) = row {
            self.reveal_rail_row(row)
        } else if let (Some(body), Some(area)) = (self.panel_body(), self.panel_target(next)) {
            self.reveal_row(area.y - body.y, area.height, body.height, false)
        } else {
            false
        };
        unsafe {
            SetFocus(next);
        }
        scrolled
    }

    fn reveal_rail_row(&mut self, row: f32) -> bool {
        self.reveal_row(
            row * self.scale,
            TOOL_ROW_HEIGHT * self.scale,
            self.layout.rail.height,
            true,
        )
    }

    fn reveal_row(&mut self, top: f32, height: f32, viewport: f32, rail: bool) -> bool {
        let (current, maximum) = if rail {
            (self.rail_scroll, self.rail_max)
        } else {
            (self.panel_scroll, self.panel_max)
        };
        let bottom = top + height;
        let position = if top < current as f32 {
            top.floor() as i32
        } else if bottom > current as f32 + viewport {
            (bottom - viewport).ceil() as i32
        } else {
            current
        }
        .clamp(0, maximum);
        if position == current {
            return false;
        }
        self.scroll(position, rail);
        true
    }

    pub fn reveal_tool(&mut self, tool: Tool) {
        if let Some(row) = rail_row(Action::Tool(tool)) {
            self.reveal_rail_row(row);
        }
    }

    fn update_width_text(&self, width: i32) {
        unsafe {
            let label_text = wide(&width.to_string());
            let mut field = [0u16; 8];
            GetWindowTextW(self.width_input, field.as_mut_ptr(), 8);
            if !field.starts_with(&label_text) {
                SetWindowTextW(self.width_input, label_text.as_ptr());
            }
        }
    }
    pub fn refresh_width(&self, width: i32, undo: bool, redo: bool) {
        unsafe {
            self.update_width_text(width);
            for button in &self.buttons {
                let enabled = match button.action {
                    Action::Stroke => {
                        InvalidateRect(button.hwnd, null(), 0);
                        continue;
                    }
                    Action::WidthDown => width > 1,
                    Action::WidthUp => width < 50,
                    Action::Undo => undo,
                    Action::Redo => redo,
                    _ => continue,
                };
                if (IsWindowEnabled(button.hwnd) != 0) != enabled {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                        button.hwnd,
                        enabled as i32,
                    );
                    InvalidateRect(button.hwnd, null(), 0);
                }
            }
        }
    }

    pub fn refresh(
        &self,
        can_undo: bool,
        can_redo: bool,
        width: i32,
        color: u32,
        text_background: bool,
    ) {
        unsafe {
            self.update_width_text(width);
            for button in &self.buttons {
                let enabled = match button.action {
                    Action::Undo => can_undo,

                    Action::Redo => can_redo,
                    Action::WidthDown => width > 1,
                    Action::WidthUp => width < 50,
                    _ => true,
                };
                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                    button.hwnd,
                    enabled as i32,
                );
                let updated = match button.action {
                    Action::Custom => Some(format!(
                        "Màu đang dùng #{color:06X} · Chọn màu hoặc lấy màu màn hình"
                    )),
                    Action::TextBackground => Some(format!(
                        "Tô nền chữ · {}",
                        if text_background { "Bật" } else { "Tắt" }
                    )),
                    _ => None,
                };
                if let Some(label) = updated {
                    SetWindowTextW(button.hwnd, wide(&label).as_ptr());
                }
                InvalidateRect(button.hwnd, null(), 0);
            }
        }
    }

    pub fn chrome_text(&self, dc: HDC, theme: Theme, title: &str, history: &str, zoom: &str) {
        let l = &self.layout;
        let s = self.scale;
        fill(
            dc,
            Area::new(l.all.width - 142. * s, 21. * s, s, 24. * s),
            theme.line,
        );
        if visible(dc, self.header_divider) {
            fill(dc, self.header_divider, theme.line);
        }
        let label = self.header_title;
        if visible(dc, l.header) {
            let old = unsafe { SelectObject(dc, self.fonts.title) };
            let measure = |value: &str| {
                let chars = wide(value);
                let mut sz = Default::default();
                unsafe {
                    GetTextExtentPoint32W(dc, chars.as_ptr(), chars.len() as i32 - 1, &mut sz);
                }
                sz.cx as f32
            };
            let width = measure(title);
            let mut caption = std::borrow::Cow::Borrowed(title);
            if width > label.width {
                // Prefer the timestamp and the trailing identifier/extension on narrow windows.
                let count = title.chars().count();
                let offsets: Vec<_> = title
                    .char_indices()
                    .map(|(i, _)| i)
                    .chain(std::iter::once(title.len()))
                    .collect();
                let mut left = 0;
                let mut right = count;
                while left < right {
                    let keep = (left + right).div_ceil(2);
                    let trailing = (keep / 3).clamp(1, 12);
                    let split = offsets[keep - trailing];
                    let tail = offsets[count - trailing];
                    let value = format!("{}…{}", &title[..split], &title[tail..]);
                    if measure(&value) <= label.width - 2. {
                        caption = std::borrow::Cow::Owned(value);
                        left = keep;
                    } else {
                        right = keep - 1;
                    }
                }
            }
            unsafe {
                SelectObject(dc, old);
            }
            if !theme.high_contrast && label.width > 90. * s {
                let area = Area::new(0., 0., label.right() + 5. * s, label.height - s);
                let fade = (width.min(label.width) * 1.32 + 35. * s)
                    .max(320. * s)
                    .min(label.width * 1.35);
                crate::seasons::art(
                    dc,
                    box_rect(area),
                    theme.scene,
                    0,
                    fade as i32,
                    theme.window,
                );
            }
            text(dc, label, &caption, self.fonts.title, theme.text, DT_LEFT);
        }
        if !theme.high_contrast {
            let room = l.rail.height - (SHORTCUT_ROW + TOOL_ROW_HEIGHT + RAIL_PADDING) * s;
            if room > 78. * s {
                let width = (l.rail.width - 2. * s).min(room * 1.1);
                let art = Area::new(
                    l.rail.x + (l.rail.width - width) * 0.5,
                    l.rail.bottom() - room,
                    width,
                    room,
                );
                crate::seasons::panel(
                    dc,
                    box_rect(art),
                    theme.scene,
                    crate::seasons::Panel::Rail,
                    theme.panel,
                );
            }
            if let Some(panel) = l.dock {
                let top = self.panel_note.bottom() + 2. * s;
                let room = panel.bottom() - top;
                if room > 66. * s && self.panel_max == 0 {
                    let mut art = box_rect(panel);
                    art.left += s.round() as i32;
                    art.top = top.round() as i32;
                    crate::seasons::panel(
                        dc,
                        art,
                        theme.scene,
                        crate::seasons::Panel::Inspector,
                        theme.panel,
                    );
                }
            }
        }
        for row in [EDIT_GROUP_END, BEAUTIFY_ROW - RAIL_GROUP_GAP] {
            let divider = Area::new(
                15.0 * s,
                l.rail.y + (row + 2.0) * s - self.rail_scroll as f32,
                l.rail.width - 30.0 * s,
                s,
            );
            if fits(l.rail, divider) && visible(dc, divider) {
                fill(dc, divider, theme.line);
            }
        }
        if let Some(panel) = l.dock {
            let heading = Area::new(
                panel.x + PANEL_MARGIN * s,
                panel.y,
                (PANEL_CONTENT - PANEL_BUTTON - PANEL_GAP) * s,
                PANEL_TITLE * s,
            );
            text(
                dc,
                heading,
                "Thuộc tính",
                self.fonts.title,
                theme.text,
                DT_LEFT,
            );
            let divider = Area::new(heading.x, heading.bottom() - s, PANEL_CONTENT * s, s);
            if visible(dc, divider) {
                fill(dc, divider, theme.line);
            }
        }
        if let Some(body) = self.panel_body().filter(|&body| visible(dc, body)) {
            unsafe {
                SaveDC(dc);
                let r = box_rect(body);
                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
            }
            for (index, &(area, label)) in self.panel_labels.iter().enumerate() {
                if index != 0 {
                    let divider = Area::new(area.x, area.y - 4.0 * s, area.width, s);
                    if visible(dc, divider) {
                        fill(dc, divider, theme.line);
                    }
                }
                text(
                    dc,
                    area,
                    label,
                    self.fonts.control_emphasis,
                    theme.text,
                    DT_LEFT,
                );
            }
            text(
                dc,
                self.history_rect,
                history,
                self.fonts.control,
                theme.muted,
                DT_RIGHT,
            );
            if let Some(width) = self.width_rect {
                let focused = unsafe { GetFocus() == self.width_input };
                rounded(
                    dc,
                    width.inflate(-s),
                    theme.input,
                    if focused {
                        theme.focus()
                    } else {
                        theme.control_edge
                    },
                    (10.0 * s).round() as i32,
                );
            }
            text(
                dc,
                self.zoom_rect,
                zoom,
                self.fonts.control,
                theme.text,
                DT_RIGHT,
            );
            if fits(body, self.panel_note) {
                text(
                    dc,
                    self.panel_note,
                    "Áp dụng cho vùng chọn hoặc toàn ảnh.",
                    self.fonts.small,
                    theme.muted,
                    DT_LEFT,
                );
            }
            unsafe {
                RestoreDC(dc, -1);
            }
        }
    }

    pub fn status_text(&self, dc: HDC, theme: Theme, hint: &str, metrics: &str) {
        let l = &self.layout;
        let s = self.scale;
        let metric_width = 260.0 * s;
        text(
            dc,
            Area::new(
                12.0 * s,
                l.status.y,
                (l.status.width - metric_width - 24.0 * s).max(1.0),
                l.status.height,
            ),
            hint,
            self.fonts.small,
            theme.muted,
            DT_LEFT,
        );
        text(
            dc,
            Area::new(
                l.status.width - metric_width - 12.0 * s,
                l.status.y,
                metric_width,
                l.status.height,
            ),
            metrics,
            self.fonts.small,
            theme.muted,
            DT_RIGHT,
        );
    }

    pub fn draw_button(
        &self,
        draw: &DRAWITEMSTRUCT,
        theme: Theme,
        active: Tool,
        color: u32,
        width: i32,
        background: bool,
    ) {
        let Some(action) = action_from_id(draw.CtlID as usize) else {
            return;
        };
        let area = rect_area(draw.rcItem);
        let s = self.scale;
        let dc = draw.hDC;
        let disabled = draw.itemState & ODS_DISABLED != 0;
        let focused = draw.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        let pressed = draw.itemState & ODS_SELECTED != 0;
        let mut cursor = POINT::default();
        let hovered = !disabled
            && unsafe {
                GetCursorPos(&mut cursor) != 0 && WindowFromPoint(cursor) == draw.hwndItem
            };
        if matches!(
            action,
            Action::Minimize | Action::Maximize | Action::CloseWindow
        ) {
            fill(dc, area, theme.window);
            let danger = action == Action::CloseWindow && !theme.high_contrast;
            let mut ink = theme.text;
            if hovered || pressed || focused {
                let bg = if danger {
                    ink = 0xffffff;
                    if pressed { 0xa02032 } else { 0xcd3246 }
                } else if pressed {
                    theme.pressed
                } else {
                    theme.hover
                };
                rounded(
                    dc,
                    area.inflate(-3. * s),
                    bg,
                    if focused { theme.focus() } else { bg },
                    (9. * s) as i32,
                );
            }
            let icon = if action == Action::Maximize
                && unsafe { IsZoomed(GetParent(draw.hwndItem)) != 0 }
            {
                Icon::Copy
            } else {
                symbol(action, theme.scene).unwrap()
            };
            draw_symbol(dc, icon, box_rect(area), (18. * s).round() as i32, ink, ink);
            return;
        }
        let on_rail = rail_row(action).is_some();
        let utility = matches!(
            action,
            Action::Theme | Action::Inspector | Action::About | Action::ClosePanel
        );
        let on_header = matches!(
            action,
            Action::Open
                | Action::Save
                | Action::Copy
                | Action::Pin
                | Action::Theme
                | Action::Inspector
                | Action::About
        );
        let surface = if on_header { theme.window } else { theme.panel };
        fill(dc, area, surface);
        if focused {
            outline(
                dc,
                area.inflate(-s),
                theme.focus(),
                (12.0 * s).round() as i32,
            );
        }
        if action == Action::Stroke {
            let dragging = unsafe { GetCapture() == draw.hwndItem };
            self.draw_stroke(dc, area, theme, width, hovered || dragging);
            return;
        }
        if let Action::Color(index) = action {
            let paint = SWATCHES[index];
            let selected = paint == color;
            let surround = if pressed {
                Some(theme.pressed)
            } else if selected {
                Some(theme.selected)
            } else if hovered {
                Some(theme.hover)
            } else {
                None
            };
            self.draw_swatch(dc, area, theme, paint, selected, surround);
            return;
        }
        if action == Action::Custom {
            let edge = if theme.high_contrast {
                theme.text
            } else if hovered || pressed {
                theme.accent
            } else {
                theme.control_edge
            };
            rounded(
                dc,
                area.inflate(-3.0 * s),
                color,
                edge,
                (10.0 * s).round() as i32,
            );
            let chip_size = 28.0 * s;
            let chip = Area::new(
                area.width - chip_size - 8.0 * s,
                (area.height - chip_size) / 2.0,
                chip_size,
                chip_size,
            );
            let fill = if pressed { theme.selected } else { theme.input };
            let ink = if pressed {
                theme.selected_text
            } else {
                theme.text
            };
            rounded(dc, chip, fill, fill, (9.0 * s).round() as i32);
            draw_symbol(
                dc,
                Icon::Eyedropper,
                box_rect(chip),
                (19.0 * s).round() as i32,
                ink,
                ink,
            );
            return;
        }

        let primary = action == Action::Copy;
        let selected = matches!(action, Action::Tool(tool) if tool == active)
            || (action == Action::Inspector && self.layout.dock.is_some())
            || (action == Action::TextBackground && background);
        let flat = on_rail || utility;
        let (base, ink) = if disabled {
            (surface, theme.disabled)
        } else if primary {
            let base = if pressed {
                theme.primary_pressed
            } else if hovered {
                theme.primary_hover
            } else {
                theme.primary
            };
            (base, theme.primary_text)
        } else if selected {
            let base = if pressed {
                theme.pressed
            } else if hovered && !theme.high_contrast {
                blend(theme.accent, theme.selected, 20)
            } else {
                theme.selected
            };
            (base, theme.selected_text)
        } else if pressed || hovered {
            let ink = if theme.high_contrast {
                theme.selected_text
            } else {
                theme.text
            };
            (if pressed { theme.pressed } else { theme.hover }, ink)
        } else {
            (if flat { surface } else { theme.input }, theme.text)
        };
        let edge = if theme.high_contrast {
            if flat && !selected && !hovered {
                base
            } else {
                ink
            }
        } else if primary {
            if theme.dark {
                blend(ink, base, 45)
            } else {
                theme.primary_pressed
            }
        } else if selected {
            blend(theme.accent, base, 102)
        } else if flat {
            base
        } else if disabled {
            theme.line
        } else {
            theme.control_edge
        };
        rounded(
            dc,
            area.inflate(-3.0 * s),
            base,
            edge,
            (10.0 * s).round() as i32,
        );
        if selected && on_rail {
            let marker = Area::new(6.0 * s, (area.height - 18.0 * s) / 2.0, 2.0 * s, 18.0 * s);
            let accent = if theme.high_contrast {
                ink
            } else {
                theme.accent
            };
            rounded(dc, marker, accent, accent, (2.0 * s).round() as i32);
        }
        if theme.high_contrast && pressed {
            outline(dc, area.inflate(-5.0 * s), ink, (7.0 * s).round() as i32);
        }

        let name = if primary {
            self.copy_feedback.caption()
        } else if action == Action::Random {
            "Ngẫu nhiên"
        } else {
            label(action)
        };
        let size = if on_header { 24.0 } else { 22.0 } * s;
        let caption = on_rail
            || matches!(action, Action::Random | Action::TextBackground)
            || (self.layout.header_labels
                && matches!(
                    action,
                    Action::Open | Action::Save | Action::Copy | Action::Pin
                ));
        let icon = match (action, self.copy_feedback) {
            (Action::Copy, CopyFeedback::Copied) => Some(Icon::Season(theme.scene / 2)),
            (Action::Copy, CopyFeedback::Retry) => Some(Icon::Refresh),
            _ => symbol(action, theme.scene),
        };
        let Some(icon) = icon else {
            text(dc, area, name, self.fonts.control_emphasis, ink, DT_CENTER);
            return;
        };
        let icon_ink = if flat && !selected && !theme.high_contrast && !hovered && !pressed {
            theme.muted
        } else {
            ink
        };
        let detail = if theme.high_contrast || disabled || primary {
            icon_ink
        } else {
            theme.accent
        };
        let left = if on_rail { 15.0 } else { 12.0 } * s;
        let icon_area = if caption {
            Area::new(left, 0.0, size, area.height)
        } else {
            area
        };
        draw_symbol(
            dc,
            icon,
            box_rect(icon_area),
            size.round() as i32,
            icon_ink,
            detail,
        );
        if caption {
            let start = left + size + if on_rail { 9.0 } else { 7.0 } * s;
            let end = match action {
                Action::TextBackground => 74.0,
                _ => 8.0,
            } * s;
            let caption_area = Area::new(start, 0.0, area.width - start - end, area.height);
            let font = match (on_rail, selected || primary) {
                (true, true) => self.fonts.heading,
                (true, false) => self.fonts.body,
                (false, true) => self.fonts.control_emphasis,
                (false, false) => self.fonts.control,
            };
            text(dc, caption_area, name, font, ink, DT_LEFT);
        }
        if action == Action::TextBackground && !theme.high_contrast {
            let spot = Area::new(
                area.width - 54. * s,
                (area.height - 20. * s) / 2.,
                36. * s,
                20. * s,
            );
            crate::icons::draw_switch(
                dc,
                box_rect(spot),
                (17. * s).round() as i32,
                background,
                if background {
                    theme.accent
                } else {
                    theme.muted
                },
                if background {
                    theme.primary_text
                } else {
                    theme.muted
                },
            );
        } else if action == Action::TextBackground {
            let chip = Area::new(
                area.width - 66.0 * s,
                (area.height - 26.0 * s) / 2.0,
                54.0 * s,
                26.0 * s,
            );
            let chip_base = if theme.high_contrast { base } else { surface };
            rounded(dc, chip, chip_base, edge, (10.0 * s).round() as i32);
            text(
                dc,
                chip,
                if background { "Bật" } else { "Tắt" },
                self.fonts.control,
                if theme.high_contrast || selected {
                    ink
                } else {
                    theme.muted
                },
                DT_CENTER,
            );
        }
    }

    fn draw_stroke(&self, dc: HDC, area: Area, theme: Theme, width: i32, hovered: bool) {
        let s = self.scale;
        let inset = stroke_inset(s);
        let bar = Area::new(
            inset,
            area.height / 2.0 - 2.5 * s,
            area.width - inset * 2.0,
            5.0 * s,
        );
        let x = bar.x + (width - 1) as f32 / 49.0 * bar.width;
        let accent = if theme.high_contrast {
            theme.text
        } else {
            theme.accent
        };
        let track = if theme.high_contrast {
            theme.disabled
        } else {
            theme.control_edge
        };
        rounded(dc, bar, track, track, (5.0 * s).round() as i32);
        if x > bar.x {
            rounded(
                dc,
                Area::new(bar.x, bar.y, x - bar.x, bar.height),
                accent,
                accent,
                (5.0 * s).round() as i32,
            );
        }
        let cy = area.height / 2.;
        let disk = |r: f32| Area::new(x - r * s, cy - r * s, 2. * r * s, 2. * r * s);
        let radius = if hovered { 14. } else { 12.5 };
        if hovered && !theme.high_contrast {
            rounded(
                dc,
                disk(16.),
                theme.selected,
                theme.selected,
                (32. * s).round() as i32,
            );
        }
        let face = if theme.high_contrast {
            theme.input
        } else {
            theme.primary
        };
        rounded(
            dc,
            disk(radius),
            face,
            accent,
            (2. * radius * s).round() as i32,
        );
        let ink = if theme.high_contrast {
            theme.text
        } else {
            theme.primary_text
        };
        draw_symbol(
            dc,
            Icon::Season(theme.scene / 2),
            box_rect(disk(radius)),
            ((if hovered { 20. } else { 18. }) * s).round() as i32,
            ink,
            ink,
        );
    }

    fn draw_swatch(
        &self,
        dc: HDC,
        area: Area,
        theme: Theme,
        paint: u32,
        selected: bool,
        surround: Option<u32>,
    ) {
        let s = self.scale;
        let chip = area.inflate(-5.0 * s);
        let border = if theme.high_contrast {
            theme.text
        } else {
            blend(theme.text, theme.panel, 140)
        };
        if let Some(surface) = surround {
            let edge = if theme.high_contrast {
                theme.selected_text
            } else {
                theme.accent
            };
            rounded(
                dc,
                area.inflate(-3.0 * s),
                surface,
                edge,
                area.height as i32,
            );
        }
        rounded(dc, chip, paint, border, chip.height as i32);
        if selected {
            let ink = contrasting_ink(paint);
            draw_symbol(
                dc,
                Icon::Season(theme.scene / 2),
                box_rect(chip),
                (18.0 * s).round() as i32,
                ink,
                ink,
            );
        }
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        // Keep the strings alive while tooltips hold their pointers.
        for button in &self.buttons {
            let tool = TTTOOLINFOW {
                cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
                hwnd: unsafe { GetParent(button.hwnd) },
                uId: button.hwnd as usize,
                uFlags: TTF_IDISHWND,
                lpszText: button.hint.as_ptr() as *mut u16,
                ..Default::default()
            };
            unsafe {
                SendMessageW(
                    self.tooltip,
                    TTM_DELTOOLW,
                    0,
                    (&tool as *const TTTOOLINFOW) as LPARAM,
                );
            }
        }
        unsafe {
            DestroyWindow(self.tooltip);
        }
    }
}

fn fits(parent: Area, child: Area) -> bool {
    child.y >= parent.y && child.bottom() <= parent.bottom()
}

pub fn place(hwnd: HWND, area: Option<Area>) {
    unsafe {
        if let Some(area) = area {
            SetWindowPos(
                hwnd,
                null_mut(),
                area.x.round() as i32,
                area.y.round() as i32,
                area.width.round() as i32,
                area.height.round() as i32,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            );
        } else if IsWindowVisible(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn scroll_info(hwnd: HWND, total: i32, page: i32, pos: i32) {
    let view = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_PAGE | SIF_POS | SIF_RANGE,
        nMin: 0,
        nMax: total.saturating_sub(1),
        nPage: page.max(1) as u32,
        nPos: pos,
        nTrackPos: 0,
    };
    unsafe {
        SetScrollInfo(hwnd, SB_CTL, &view, 0);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub fn scroll_position(hwnd: HWND, operation: i32, current: i32, step: i32) -> i32 {
    let mut info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        ..Default::default()
    };
    unsafe {
        GetScrollInfo(hwnd, SB_CTL, &mut info);
    }
    match operation {
        SB_LINEUP => current - step,
        SB_LINEDOWN => current + step,
        SB_PAGEUP => current - info.nPage as i32,
        SB_PAGEDOWN => current + info.nPage as i32,
        SB_THUMBPOSITION | SB_THUMBTRACK => info.nTrackPos,
        SB_TOP => info.nMin,
        SB_BOTTOM => info.nMax,
        _ => current,
    }
}

// The native scrollbar reserves arrow buttons even when they aren't drawn.
// Use one geometry for rendering, hit testing and dragging instead. These
// editor controls have a zero-based range in physical pixels.
struct ScrollTrack {
    start: i32,
    thumb: i32,
    travel: i32,
    limit: i32,
    pos: i32,
    page: i32,
}

impl ScrollTrack {
    fn new(length: i32, cross: i32, range: &SCROLLINFO) -> Self {
        let total = range.nMax.saturating_add(1).max(1);
        let page = (range.nPage as i32).clamp(1, total);
        let limit = total - page;
        let pos = range.nPos.clamp(0, limit);
        let minimum = (cross * 2).min(length);
        let thumb = ((i64::from(length) * i64::from(page) + i64::from(total / 2))
            / i64::from(total)) as i32;
        let thumb = thumb.clamp(minimum, length);
        let travel = length - thumb;
        let start = ((i64::from(travel) * i64::from(pos) + i64::from(limit / 2))
            / i64::from(limit.max(1))) as i32;
        Self {
            start,
            thumb,
            travel,
            limit,
            pos,
            page,
        }
    }

    fn page_target(&self, at: i32) -> Option<i32> {
        if at < self.start {
            Some((self.pos - self.page).max(0))
        } else if at >= self.start + self.thumb {
            Some(self.pos.saturating_add(self.page).min(self.limit))
        } else {
            None
        }
    }

    fn drag_target(&self, at: i32, offset: i32) -> i32 {
        let requested = at - offset;
        // A long document can round several positions onto the edge pixel.
        // Keep a stationary click exact, but let a drag past it reach the end.
        if self.travel == 0 || requested == self.start {
            return self.pos;
        }
        let pixel = requested.clamp(0, self.travel);
        ((i64::from(pixel) * i64::from(self.limit) + i64::from(self.travel / 2))
            / i64::from(self.travel)) as i32
    }
}

// Low byte: palette and hover flag. Upper bits: drag offset plus one.
const SCROLL_HOT: usize = 0x80;

unsafe extern "system" fn scroll_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    data: usize,
) -> isize {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    let scene = data & (SCROLL_HOT - 1);
    let hot = data & SCROLL_HOT != 0;
    let offset = (data >> 8) as i32 - 1;
    unsafe {
        match msg {
            WM_MOUSEMOVE if offset < 0 && GetCapture() != hwnd => {
                if !hot {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut track) != 0 {
                        SetWindowSubclass(hwnd, Some(scroll_proc), id, scene | SCROLL_HOT);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                return 0;
            }
            WM_MOUSELEAVE => {
                if hot {
                    SetWindowSubclass(hwnd, Some(scroll_proc), id, data & !SCROLL_HOT);
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_LBUTTONUP => {
                let mut r = RECT::default();
                let mut range = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_RANGE | SIF_POS | SIF_PAGE,
                    ..Default::default()
                };
                if GetClientRect(hwnd, &mut r) != 0 && GetScrollInfo(hwnd, SB_CTL, &mut range) != 0
                {
                    let (len, cross, at) = if GetDlgCtrlID(hwnd) as usize == SCROLL_X {
                        (r.right, r.bottom, l as i16 as i32)
                    } else {
                        (r.bottom, r.right, (l >> 16) as i16 as i32)
                    };
                    let track = ScrollTrack::new(len, cross, &range);
                    let target = if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
                        if let Some(pos) = track.page_target(at) {
                            Some(pos)
                        } else {
                            SetCapture(hwnd);
                            if GetCapture() == hwnd {
                                let drag = (at - track.start + 1) as usize;
                                SetWindowSubclass(
                                    hwnd,
                                    Some(scroll_proc),
                                    id,
                                    (data & 255) | (drag << 8),
                                );
                                InvalidateRect(hwnd, null(), 0);
                            }
                            None
                        }
                    } else if offset >= 0 && GetCapture() == hwnd {
                        Some(track.drag_target(at, offset))
                    } else {
                        None
                    };
                    if let Some(pos) = target.filter(|&p| p != track.pos) {
                        SendMessageW(
                            GetParent(hwnd),
                            super::WM_SCROLL_TO,
                            pos as usize,
                            hwnd as isize,
                        );
                    }
                }
                if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                // Never enter USER32's modal arrow or page tracking loop.
                return 0;
            }
            WM_CAPTURECHANGED if offset >= 0 => {
                SetWindowSubclass(hwnd, Some(scroll_proc), id, data & 255);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(scroll_proc), id);
            }
            WM_PAINT | WM_PRINTCLIENT => {
                let mut range = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_ALL,
                    ..Default::default()
                };
                if GetScrollInfo(hwnd, SB_CTL, &mut range) != 0 {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = if msg == WM_PAINT {
                        BeginPaint(hwnd, &mut ps)
                    } else {
                        w as HDC
                    };
                    let mut r = RECT::default();
                    GetClientRect(hwnd, &mut r);
                    if !dc.is_null() && r.right > 0 && r.bottom > 0 {
                        let size = (r.right, r.bottom);
                        let control = GetDlgCtrlID(hwnd) as usize;
                        let vertical = control != SCROLL_X;
                        thread_local! {static BUFFERS:[std::cell::RefCell<Option<super::PaintBuffer>>;2]=const{[const{std::cell::RefCell::new(None)};2]};}
                        BUFFERS.with(|buffers| {
                            let mut slot = buffers[vertical as usize].borrow_mut();
                            if slot
                                .as_ref()
                                .is_none_or(|b| b.size.0 < size.0 || b.size.1 < size.1)
                            {
                                *slot = super::PaintBuffer::new(dc, size);
                            }
                            let target = slot.as_ref().map_or(dc, |b| b.dc);
                            let c = crate::seasons::COLORS[scene];
                            let paper = if control == SCROLL_DOCK { c[1] } else { c[0] };
                            let (cross, len) = if vertical {
                                (size.0, size.1)
                            } else {
                                (size.1, size.0)
                            };
                            let area = |at: i32, length: i32, thick: i32| {
                                let side = (cross - thick) as f32 / 2.;
                                if vertical {
                                    Area::new(side, at as f32, thick as f32, length as f32)
                                } else {
                                    Area::new(at as f32, side, length as f32, thick as f32)
                                }
                            };
                            fill(target, rect_area(r), paper);
                            let geometry = ScrollTrack::new(len, cross, &range);
                            let track = (cross / 3).max(2);
                            rounded(target, area(0, len, track), c[8], c[8], track);
                            if geometry.thumb > 0 {
                                let color = if GetCapture() == hwnd {
                                    c[5]
                                } else if hot {
                                    crate::seasons::blend(c[5], paper, 24)
                                } else {
                                    crate::seasons::blend(c[5], paper, 65)
                                };
                                let grip = (cross * 3 / 5).max(3);
                                rounded(
                                    target,
                                    area(geometry.start, geometry.thumb, grip),
                                    color,
                                    color,
                                    grip,
                                );
                            }
                            if target != dc {
                                BitBlt(dc, 0, 0, size.0, size.1, target, 0, 0, SRCCOPY);
                            }
                        });
                    }
                    if msg == WM_PAINT {
                        EndPaint(hwnd, &ps);
                    }
                    return 0;
                }
            }
            WM_CAPTURECHANGED => {
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

#[cfg(test)]
mod scroll_tests {
    use super::*;

    #[test]
    fn arrowless_track_reaches_both_edges_and_preserves_drag_precision() {
        let mut range = SCROLLINFO {
            nMax: 999_999,
            nPage: 100,
            ..Default::default()
        };
        let first = ScrollTrack::new(640, 15, &range);
        assert_eq!(first.start, 0);
        assert_eq!(first.page_target(0), None);
        assert_eq!(first.page_target(639), Some(100));
        assert_eq!(first.drag_target(639, 12), 999_900);
        range.nPos = 999_900;
        let last = ScrollTrack::new(640, 15, &range);
        assert_eq!(last.start + last.thumb, 640);
        assert_eq!(last.page_target(639), None);
        assert_eq!(last.page_target(0), Some(999_800));
        assert_eq!(last.drag_target(-10, 12), 0);
        range.nPos = 999_899;
        let near_end = ScrollTrack::new(640, 15, &range);
        assert_eq!(near_end.drag_target(near_end.start + 7, 7), 999_899);
        assert_eq!(near_end.drag_target(near_end.start + 8, 7), 999_900);
        range.nPos = 1;
        assert_eq!(ScrollTrack::new(640, 15, &range).drag_target(-1, 0), 0);
        range.nPos = 123_456;
        let mid = ScrollTrack::new(640, 15, &range);
        assert_eq!(mid.drag_target(mid.start + 7, 7), 123_456);
        let tiny = ScrollTrack::new(7, 15, &range);
        assert_eq!(tiny.drag_target(1, 1), range.nPos);
    }
}
