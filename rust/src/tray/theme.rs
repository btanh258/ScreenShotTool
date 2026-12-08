use serde_json::Value;
use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};

use super::{startup, wide};
use crate::icons::{self, Icon};

#[derive(Clone, Copy)]
pub(crate) struct Theme {
    pub dark: bool,
    pub high_contrast: bool,
    pub window: COLORREF,
    pub panel: COLORREF,
    pub input: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
    pub line: COLORREF,
    pub accent: COLORREF,
    pub selection: COLORREF,
    pub selection_text: COLORREF,
    pub hover: COLORREF,
    control_border: COLORREF,
    primary_text: COLORREF,
    primary_hover: COLORREF,
    primary_pressed: COLORREF,
}

pub(crate) struct ButtonColors {
    pub fill: COLORREF,
    pub ink: COLORREF,
    pub border: COLORREF,
}

impl Theme {
    pub(crate) fn from_config(config: &Value) -> Self {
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
        if contrast.dwFlags & HCF_HIGHCONTRASTON != 0 {
            return unsafe {
                Self {
                    dark: false,
                    high_contrast: true,
                    window: GetSysColor(COLOR_WINDOW),
                    panel: GetSysColor(COLOR_BTNFACE),
                    input: GetSysColor(COLOR_WINDOW),
                    text: GetSysColor(COLOR_WINDOWTEXT),
                    muted: GetSysColor(COLOR_GRAYTEXT),
                    line: GetSysColor(COLOR_WINDOWTEXT),
                    accent: GetSysColor(COLOR_WINDOWTEXT),
                    selection: GetSysColor(COLOR_HIGHLIGHT),
                    selection_text: GetSysColor(COLOR_HIGHLIGHTTEXT),
                    hover: GetSysColor(COLOR_HIGHLIGHT),
                    control_border: GetSysColor(COLOR_WINDOWTEXT),
                    primary_text: GetSysColor(COLOR_HIGHLIGHTTEXT),
                    primary_hover: GetSysColor(COLOR_HIGHLIGHT),
                    primary_pressed: GetSysColor(COLOR_HIGHLIGHT),
                }
            };
        }

        let dark = match config["theme"].as_str() {
            Some("dark") => true,
            Some("light") => false,
            _ => startup::dark_theme(),
        };
        let tone = |dark_color, light_color| rgb(if dark { dark_color } else { light_color });
        Self {
            dark,
            high_contrast: false,
            window: tone(0x282220, 0xfffaf4),
            panel: tone(0x322925, 0xf7eee5),
            input: tone(0x211b19, 0xffffff),
            text: tone(0xfbf0e8, 0x2c201a),
            muted: tone(0xd0b7a9, 0x644b3f),
            line: tone(0x70594d, 0xd8c5ba),
            accent: tone(0xffb87a, 0x91492c),
            selection: tone(0x613a26, 0xfadbc8),
            selection_text: tone(0xffddc2, 0x652d18),
            hover: tone(0x47382f, 0xf0dfd0),
            control_border: tone(0xaa8270, 0x967260),
            primary_text: tone(0x2c201a, 0xfffaf4),
            primary_hover: tone(0xffcb9d, 0x9e4b2d),
            primary_pressed: tone(0xe99a60, 0x793a21),
        }
    }

    pub(crate) fn button(
        self,
        primary: bool,
        hovered: bool,
        pressed: bool,
        disabled: bool,
    ) -> ButtonColors {
        let (fill, ink, border) = if disabled {
            (self.window, self.muted, self.line)
        } else if self.high_contrast && (primary || hovered || pressed) {
            (self.selection, self.selection_text, self.line)
        } else if primary {
            let surface = if pressed {
                self.primary_pressed
            } else if hovered {
                self.primary_hover
            } else {
                self.accent
            };
            (surface, self.primary_text, surface)
        } else if pressed {
            (self.selection, self.selection_text, self.accent)
        } else if hovered {
            (self.hover, self.text, self.control_border)
        } else {
            (self.input, self.text, self.control_border)
        };
        ButtonColors { fill, ink, border }
    }

    pub(crate) fn paint_button_frame(
        self,
        dc: HDC,
        bounds: RECT,
        colors: Option<&ButtonColors>,
        dpi: u32,
        focused: bool,
    ) {
        let mut face = bounds;
        if focused && !self.high_contrast {
            round_rect(dc, bounds, scale(7, dpi), self.window, Some(self.accent));
            let inset = -scale(3, dpi);
            unsafe { InflateRect(&mut face, inset, inset) };
        }
        if let Some(colors) = colors {
            round_rect(dc, face, scale(6, dpi), colors.fill, Some(colors.border));
        }
    }

    pub(super) fn apply_caption(self, hwnd: HWND) {
        if self.high_contrast {
            return;
        }
        for (attribute, value) in [
            (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(self.dark)),
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32),
            (DWMWA_CAPTION_COLOR, self.window),
            (DWMWA_TEXT_COLOR, self.text),
        ] {
            unsafe {
                DwmSetWindowAttribute(hwnd, attribute as u32, (&value as *const u32).cast(), 4);
            }
        }
    }
}

const fn rgb(hex: u32) -> COLORREF {
    ((hex & 0xff0000) >> 16) | (hex & 0x00ff00) | ((hex & 0x0000ff) << 16)
}

pub(super) fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub(crate) fn font(size: i32, weight: i32, dpi: u32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale(size, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide("Segoe UI").as_ptr(),
        )
    }
}

pub(super) fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, rect, brush);
        DeleteObject(brush);
    }
}

pub(super) fn round_rect(dc: HDC, rect: RECT, radius: i32, fill: COLORREF, edge: Option<COLORREF>) {
    unsafe {
        let brush = CreateSolidBrush(fill);
        let pen = edge.map_or_else(
            || GetStockObject(NULL_PEN),
            |ink| CreatePen(PS_SOLID, 1, ink),
        );
        let prev_brush = SelectObject(dc, brush);
        let prev_pen = SelectObject(dc, pen);
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, prev_pen);
        SelectObject(dc, prev_brush);
        DeleteObject(brush);
        if edge.is_some() {
            DeleteObject(pen);
        }
    }
}

pub(super) fn draw_text(dc: HDC, rect: RECT, text: &str, color: COLORREF, flags: u32) {
    let text = wide(text);
    let mut rect = rect;
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        DrawTextW(dc, text.as_ptr(), (text.len() - 1) as i32, &mut rect, flags);
    }
}

pub(super) fn text_width(dc: HDC, text: &str) -> i32 {
    let text = wide(text);
    let mut size = Default::default();
    unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), (text.len() - 1) as i32, &mut size) };
    size.cx
}

pub(crate) fn draw_button_content(
    dc: HDC,
    bounds: RECT,
    icon: Icon,
    label: &str,
    ink: COLORREF,
    dpi: u32,
) {
    let icon_size = scale(16, dpi);
    let gap = scale(6, dpi);
    let label_width = text_width(dc, label);
    let total = icon_size + gap + label_width;
    let left = bounds.left + ((bounds.right - bounds.left - total) / 2).max(scale(4, dpi));
    let icon_bounds = RECT {
        left,
        right: left + icon_size,
        ..bounds
    };
    let color = icons::rgb(ink);
    icons::draw(dc, icon, icon_bounds, icon_size, color, color);
    draw_text(
        dc,
        RECT {
            left: icon_bounds.right + gap,
            ..bounds
        },
        label,
        ink,
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
    );
}
