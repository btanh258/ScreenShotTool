use image::RgbaImage;
use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Bounds {
    pub fn xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(self, point: POINT) -> bool {
        point.x >= self.left && point.x < self.right && point.y >= self.top && point.y < self.bottom
    }

    pub fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub fn outside(self, other: Self) -> [Self; 4] {
        let overlap = self.intersect(other);
        if overlap.area() == 0 {
            return [self, Self::default(), Self::default(), Self::default()];
        }
        [
            Self::xywh(self.left, self.top, self.width(), overlap.top - self.top),
            Self::xywh(
                self.left,
                overlap.bottom,
                self.width(),
                self.bottom - overlap.bottom,
            ),
            Self::xywh(
                self.left,
                overlap.top,
                overlap.left - self.left,
                overlap.height(),
            ),
            Self::xywh(
                overlap.right,
                overlap.top,
                self.right - overlap.right,
                overlap.height(),
            ),
        ]
    }

    pub fn offset(self, x: i32, y: i32) -> Self {
        Self::xywh(self.left + x, self.top + y, self.width(), self.height())
    }

    pub fn area(self) -> i64 {
        i64::from(self.width().max(0)) * i64::from(self.height().max(0))
    }

    pub fn native(self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

impl From<RECT> for Bounds {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

pub(super) fn last_error() -> String {
    io::Error::last_os_error().to_string()
}

pub(super) fn cursor() -> POINT {
    let mut point = POINT::default();
    unsafe { GetPhysicalCursorPos(&mut point) };
    point
}

pub(super) fn mouse_point(lparam: LPARAM) -> POINT {
    POINT {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    }
}

pub(super) fn dpi_for_monitor(monitor: HMONITOR) -> u32 {
    let mut dpi = 96;
    let mut vertical = 96;
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) } < 0 {
        return 96;
    }
    dpi
}

pub(super) fn work_area(pointer: POINT) -> (Bounds, u32) {
    let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return (
            Bounds::xywh(0, 0, unsafe { GetSystemMetrics(SM_CXSCREEN) }, unsafe {
                GetSystemMetrics(SM_CYSCREEN)
            }),
            96,
        );
    }
    (info.rcWork.into(), dpi_for_monitor(monitor))
}

pub(super) fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub(super) fn register(class: PCWSTR, proc: WNDPROC, cursor: PCWSTR, style: u32) {
    let window_class = WNDCLASSW {
        style,
        lpfnWndProc: proc,
        hInstance: unsafe { GetModuleHandleW(null()) },
        hCursor: unsafe { LoadCursorW(null_mut(), cursor) },
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassW(&window_class) };
}

pub(super) fn create<T>(
    class: PCWSTR,
    title: PCWSTR,
    extended: u32,
    bounds: Bounds,
    state: T,
) -> Result<HWND, String> {
    let mut state = Some(Box::new(state));
    let window = unsafe {
        CreateWindowExW(
            extended,
            class,
            title,
            WS_POPUP,
            bounds.left,
            bounds.top,
            bounds.width(),
            bounds.height(),
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            (&mut state as *mut Option<Box<T>>).cast::<c_void>(),
        )
    };
    if window.is_null() {
        Err(last_error())
    } else {
        Ok(window)
    }
}

// Window procedures call this only for WM_NCCREATE, while create still owns the container.
pub(super) unsafe fn attach<T>(window: HWND, lparam: LPARAM) {
    unsafe {
        let creation = &*(lparam as *const CREATESTRUCTW);
        let state = &mut *creation.lpCreateParams.cast::<Option<Box<T>>>();
        if let Some(state) = state.take() {
            SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(state) as isize);
        }
    }
}

pub(super) fn state<T>(window: HWND) -> *mut T {
    unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as *mut T }
}

pub(super) unsafe fn detach<T>(window: HWND) {
    let state = unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) as *mut T };
    if !state.is_null() {
        unsafe { drop(Box::from_raw(state)) };
    }
}

pub(super) struct Surface {
    pub dc: HDC,
    pub width: i32,
    pub height: i32,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    pixels: *mut u8,
    size: usize,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Result<Self, String> {
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|&size| width > 0 && height > 0 && size <= isize::MAX as usize)
            .ok_or_else(|| "Kích thước màn hình không hợp lệ.".to_owned())?;
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return Err(last_error());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = null_mut();
        let bitmap =
            unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0) };
        if bitmap.is_null() || pixels.is_null() {
            let error = last_error();
            unsafe { DeleteDC(dc) };
            return Err(error);
        }
        let old_bitmap = unsafe { SelectObject(dc, bitmap) };
        if old_bitmap.is_null() {
            let error = last_error();
            unsafe {
                DeleteObject(bitmap);
                DeleteDC(dc);
            }
            return Err(error);
        }
        Ok(Self {
            dc,
            width,
            height,
            bitmap,
            old_bitmap,
            pixels: pixels.cast(),
            size,
        })
    }

    pub fn frozen(desktop: Bounds) -> Result<Self, String> {
        let image = Self::new(desktop.width(), desktop.height())?;
        let screen = unsafe { GetDC(null_mut()) };
        if screen.is_null() {
            return Err(last_error());
        }
        let copied = unsafe {
            BitBlt(
                image.dc,
                0,
                0,
                image.width,
                image.height,
                screen,
                desktop.left,
                desktop.top,
                SRCCOPY | CAPTUREBLT,
            )
        };
        let error = (copied == 0).then(last_error);
        unsafe {
            GdiFlush();
            ReleaseDC(null_mut(), screen);
        }
        error.map_or(Ok(image), Err)
    }

    pub fn from_image(image: &RgbaImage) -> Result<Self, String> {
        let width = i32::try_from(image.width()).map_err(|error| error.to_string())?;
        let height = i32::try_from(image.height()).map_err(|error| error.to_string())?;
        let surface = Self::new(width, height)?;
        let pixels = unsafe { std::slice::from_raw_parts_mut(surface.pixels, surface.size) };
        for (from, to) in image
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pixels.as_chunks_mut::<4>().0)
        {
            to.copy_from_slice(&[
                on_white(from[2], from[3]),
                on_white(from[1], from[3]),
                on_white(from[0], from[3]),
                0,
            ]);
        }
        Ok(surface)
    }

    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.pixels, self.size) }
    }

    pub fn bounds(&self) -> Bounds {
        Bounds::xywh(0, 0, self.width, self.height)
    }

    pub fn crop(&self, range: Bounds) -> RgbaImage {
        let range = self.bounds().intersect(range);
        let mut rgba = Vec::with_capacity(range.area() as usize * 4);
        let stride = self.width as usize * 4;
        for y in range.top..range.bottom {
            let row = y as usize * stride;
            let pixels =
                &self.bytes()[row + range.left as usize * 4..row + range.right as usize * 4];
            for bgra in pixels.as_chunks::<4>().0 {
                rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], 255]);
            }
        }
        RgbaImage::from_raw(range.width() as u32, range.height() as u32, rgba)
            .expect("Crop buffer has one RGBA pixel per selected physical pixel")
    }

    pub fn rgb(&self, point: POINT) -> [u8; 3] {
        let offset = (point.y as usize * self.width as usize + point.x as usize) * 4;
        let pixel = &self.bytes()[offset..offset + 4];
        [pixel[2], pixel[1], pixel[0]]
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old_bitmap);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub(super) fn on_white(channel: u8, alpha: u8) -> u8 {
    let alpha = u16::from(alpha);
    ((u16::from(channel) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
}

pub(super) const fn color(rgb: u32) -> COLORREF {
    ((rgb & 0xff0000) >> 16) | (rgb & 0x00ff00) | ((rgb & 0xff) << 16)
}

pub(super) struct Theme {
    pub window: COLORREF,
    pub panel: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
    pub line: COLORREF,
    pub accent: COLORREF,
}

impl Theme {
    pub fn active() -> Self {
        let p = crate::tray::theme::Theme::from_config(&crate::settings::load());
        Self {
            window: p.window,
            panel: p.panel,
            text: p.text,
            muted: p.muted,
            line: p.line,
            accent: p.accent,
        }
    }
}

pub(super) fn fill(dc: HDC, bounds: Bounds, color: COLORREF) {
    if bounds.area() == 0 {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &bounds.native(), brush);
        DeleteObject(brush);
    }
}

pub(super) fn rounded(dc: HDC, bounds: Bounds, radius: i32, fill: COLORREF, border: COLORREF) {
    if crate::icons::frame(
        dc,
        bounds.native(),
        radius,
        Some(crate::icons::rgb(fill)),
        Some(crate::icons::rgb(border)),
    ) {
        return;
    }
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, border);
        let brush = CreateSolidBrush(fill);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, brush);
        RoundRect(
            dc,
            bounds.left,
            bounds.top,
            bounds.right,
            bounds.bottom,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(brush);
        DeleteObject(pen);
    }
}

pub(super) fn label(
    dc: HDC,
    bounds: Bounds,
    text: &str,
    height: i32,
    bold: bool,
    color: COLORREF,
    style: u32,
) {
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            if bold {
                FW_SEMIBOLD as i32
            } else {
                FW_NORMAL as i32
            },
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            CLEARTYPE_QUALITY.into(),
            FF_DONTCARE.into(),
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        let previous_mode = SetBkMode(dc, TRANSPARENT as i32);
        let previous_color = SetTextColor(dc, color);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut bounds.native(),
            style | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SetTextColor(dc, previous_color);
        SetBkMode(dc, previous_mode);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

pub(super) fn stroke(dc: HDC, points: &[POINT], color: COLORREF, width: i32, style: i32) {
    unsafe {
        let pen = CreatePen(style, width, color);
        let old = SelectObject(dc, pen);
        let mode = SetBkMode(dc, TRANSPARENT as i32);
        Polyline(dc, points.as_ptr(), points.len() as i32);
        SetBkMode(dc, mode);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}

pub(super) fn frame(dc: HDC, bounds: Bounds, color: COLORREF, thickness: i32) {
    for edge in frame_edges(bounds, thickness) {
        fill(dc, edge, color);
    }
}

pub(super) fn frame_edges(bounds: Bounds, thickness: i32) -> [Bounds; 4] {
    let Bounds {
        left,
        top,
        right,
        bottom,
    } = bounds;
    [
        Bounds::xywh(left, top, bounds.width(), thickness),
        Bounds::xywh(left, bottom - thickness, bounds.width(), thickness),
        Bounds::xywh(left, top, thickness, bounds.height()),
        Bounds::xywh(right - thickness, top, thickness, bounds.height()),
    ]
}

pub(super) fn fit(width: i32, height: i32, target: Bounds, scale_up: bool) -> Bounds {
    let mut ratio =
        (target.width() as f64 / width as f64).min(target.height() as f64 / height as f64);
    if !scale_up {
        ratio = ratio.min(1.0);
    }
    let fitted_width = ((width as f64 * ratio).round() as i32).max(1);
    let fitted_height = ((height as f64 * ratio).round() as i32).max(1);
    Bounds::xywh(
        target.left + (target.width() - fitted_width) / 2,
        target.top + (target.height() - fitted_height) / 2,
        fitted_width,
        fitted_height,
    )
}

pub(super) fn stretch(dc: HDC, source: &Surface, target: Bounds, smooth: bool) {
    unsafe {
        let mode = SetStretchBltMode(dc, if smooth { HALFTONE } else { COLORONCOLOR });
        StretchBlt(
            dc,
            target.left,
            target.top,
            target.width(),
            target.height(),
            source.dc,
            0,
            0,
            source.width,
            source.height,
            SRCCOPY,
        );
        SetStretchBltMode(dc, mode);
    }
}
