use std::io;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE, VK_RETURN,
    VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use super::PaintBuffer;
use super::chrome::{self, Theme};
use super::document::Area;

const INPUT_CLASS: *const u16 = w!("ScreenShotTool.ColorPicker.Input");
const LOUPE_CLASS: *const u16 = w!("ScreenShotTool.ColorPicker.Loupe");
const CANCEL: u32 = WM_APP + 120;
const FALLBACK_TIMER: usize = 1;
const ESC: usize = VK_ESCAPE as usize;
const ENTER: usize = VK_RETURN as usize;
const SPACE: usize = VK_SPACE as usize;
const RADIUS: i32 = 3;
const SAMPLE: i32 = 2 * RADIUS + 1;

pub(super) fn pick(owner: HWND, theme: Theme) -> Result<Option<u32>, String> {
    let mut editor = EditorVisibility::new(owner);
    let desktop = unsafe {
        bounds(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let input = Window::create(
        INPUT_CLASS,
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
        desktop,
        null_mut(),
    )?;
    let mut loupe = Loupe::new(input.0, theme, editor.can_toggle())?;
    unsafe {
        if SetWindowPos(
            input.0,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW,
        ) == 0
        {
            return Err(last_error());
        }
        SetForegroundWindow(input.0);
        DwmFlush();
    }
    let hotkeys = Hotkeys::new(input.0);
    loupe.update(cursor()?, true)?;

    let mut pressed = None;
    let mut msg = MSG::default();
    loop {
        let received = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if received == 0 {
            unsafe { PostQuitMessage(msg.wParam as i32) };
            return Ok(None);
        }
        if received < 0 {
            return Err(last_error());
        }
        if unsafe { IsWindow(owner) } == 0 {
            return Ok(None);
        }
        if msg.hwnd == input.0 {
            match msg.message {
                CANCEL => return Ok(None),
                WM_KEYDOWN | WM_HOTKEY if msg.wParam == ESC => return Ok(None),
                WM_KEYDOWN | WM_HOTKEY if msg.wParam == ENTER => {
                    return loupe.update(cursor()?, false).map(Some);
                }
                WM_KEYDOWN if msg.wParam == SPACE && msg.lParam & (1 << 30) == 0 => {
                    editor.toggle();
                    unsafe { DwmFlush() };
                    loupe.update(cursor()?, true)?;
                    continue;
                }
                WM_TIMER if msg.wParam == FALLBACK_TIMER => match hotkeys.fallback_key() {
                    Some(ESC) => return Ok(None),
                    Some(ENTER) => return loupe.update(cursor()?, false).map(Some),
                    _ => continue,
                },
                WM_MOUSEMOVE => {
                    loupe.update(msg.pt, true)?;
                    continue;
                }
                WM_LBUTTONDOWN => {
                    pressed = Some(WM_LBUTTONUP);
                    continue;
                }
                WM_RBUTTONDOWN => {
                    pressed = Some(WM_RBUTTONUP);
                    continue;
                }
                WM_LBUTTONUP | WM_RBUTTONUP if pressed == Some(msg.message) => {
                    return if msg.message == WM_LBUTTONUP {
                        loupe.update(msg.pt, false).map(Some)
                    } else {
                        Ok(None)
                    };
                }
                _ => {}
            }
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

struct EditorVisibility {
    window: HWND,
    originally_visible: bool,
    hidden: bool,
}

impl EditorVisibility {
    fn new(dialog: HWND) -> Self {
        let window = unsafe { GetWindow(dialog, GW_OWNER) };
        Self {
            window,
            originally_visible: !window.is_null() && unsafe { IsWindowVisible(window) } != 0,
            hidden: false,
        }
    }

    fn can_toggle(&self) -> bool {
        self.originally_visible
    }

    fn toggle(&mut self) {
        if self.hidden {
            self.restore();
        } else if self.can_toggle() {
            self.hidden = self.set_visibility(SWP_HIDEWINDOW);
        }
    }

    fn restore(&mut self) {
        if self.hidden {
            self.hidden = !self.set_visibility(SWP_SHOWWINDOW);
        }
    }

    fn set_visibility(&self, flag: SET_WINDOW_POS_FLAGS) -> bool {
        unsafe {
            SetWindowPos(
                self.window,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | flag,
            ) != 0
        }
    }
}

impl Drop for EditorVisibility {
    fn drop(&mut self) {
        self.restore();
    }
}

struct Window(HWND);

impl Window {
    fn create(class: *const u16, style: u32, rect: RECT, owner: HWND) -> Result<Self, String> {
        static REGISTERED: OnceLock<Result<(), String>> = OnceLock::new();
        REGISTERED
            .get_or_init(|| unsafe {
                for (name, cursor) in [(INPUT_CLASS, IDC_CROSS), (LOUPE_CLASS, IDC_ARROW)] {
                    if RegisterClassW(&WNDCLASSW {
                        hInstance: GetModuleHandleW(null()),
                        lpszClassName: name,
                        lpfnWndProc: Some(window_proc),
                        hCursor: LoadCursorW(null_mut(), cursor),
                        ..Default::default()
                    }) == 0
                    {
                        return Err(last_error());
                    }
                }
                Ok(())
            })
            .clone()?;
        let window = unsafe {
            CreateWindowExW(
                style,
                class,
                w!("Lấy màu màn hình"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                owner,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            Err(last_error())
        } else {
            Ok(Self(window))
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTCLIENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_DPICHANGED | WM_ERASEBKGND => 1,
        WM_CLOSE | WM_DISPLAYCHANGE => {
            unsafe { PostMessageW(window, CANCEL, 0, 0) };
            0
        }
        WM_GETMINMAXINFO => {
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            info.ptMaxTrackSize = POINT {
                x: unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) },
                y: unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) },
            };
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

struct Hotkeys {
    window: HWND,
    registered: [bool; 2],
}

impl Hotkeys {
    fn new(window: HWND) -> Self {
        let registered = [ESC, ENTER].map(|key| unsafe {
            RegisterHotKey(window, key as i32, MOD_NOREPEAT, key as u32) != 0
        });
        if !registered.iter().all(|&success| success) {
            unsafe { SetTimer(window, FALLBACK_TIMER, 40, None) };
        }
        Self { window, registered }
    }

    fn fallback_key(&self) -> Option<usize> {
        if unsafe { GetForegroundWindow() } == self.window {
            return None;
        }
        [ESC, ENTER]
            .into_iter()
            .zip(self.registered)
            .find_map(|(key, registered)| {
                (!registered && unsafe { GetAsyncKeyState(key as i32) } < 0).then_some(key)
            })
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.window, FALLBACK_TIMER);
            for (key, registered) in [ESC, ENTER].into_iter().zip(self.registered) {
                if registered {
                    UnregisterHotKey(self.window, key as i32);
                }
            }
        }
    }
}

struct Screen(HDC);

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { ReleaseDC(null_mut(), self.0) };
    }
}

struct Loupe {
    window: Window,
    theme: Theme,
    editor_toggle: bool,
    sample: PaintBuffer,
    screen: Screen,
    view: Option<View>,
    visible_at: Option<RECT>,
}

impl Loupe {
    fn new(input: HWND, theme: Theme, editor_toggle: bool) -> Result<Self, String> {
        let screen = Screen(unsafe { GetDC(null_mut()) });
        if screen.0.is_null() {
            return Err(last_error());
        }
        Ok(Self {
            window: Window::create(
                LOUPE_CLASS,
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                bounds(0, 0, 1, 1),
                input,
            )?,
            theme,
            editor_toggle,
            sample: PaintBuffer::new(screen.0, (SAMPLE, SAMPLE)).ok_or_else(last_error)?,
            screen,
            view: None,
            visible_at: None,
        })
    }

    fn update(&mut self, pointer: POINT, preview: bool) -> Result<u32, String> {
        let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTONULL) };
        if monitor.is_null() {
            return Err("Không thể đọc vị trí con trỏ trên màn hình.".into());
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return Err(last_error());
        }
        let wanted = bounds(pointer.x - RADIUS, pointer.y - RADIUS, SAMPLE, SAMPLE);
        let source = RECT {
            left: wanted.left.max(info.rcMonitor.left),
            top: wanted.top.max(info.rcMonitor.top),
            right: wanted.right.min(info.rcMonitor.right),
            bottom: wanted.bottom.min(info.rcMonitor.bottom),
        };
        // Fast cursor jumps can put the old loupe position inside the next sample.
        if self.visible_at.is_some_and(|plate| overlaps(plate, source)) {
            self.hide();
            unsafe { DwmFlush() };
        }
        let sample = self.sample.dc;
        chrome::fill(
            sample,
            Area::new(0.0, 0.0, SAMPLE as f32, SAMPLE as f32),
            self.theme.stage,
        );
        let copied = unsafe {
            BitBlt(
                sample,
                source.left - wanted.left,
                source.top - wanted.top,
                source.right - source.left,
                source.bottom - source.top,
                self.screen.0,
                source.left,
                source.top,
                SRCCOPY | CAPTUREBLT,
            )
        };
        if copied == 0 {
            return Err(last_error());
        }
        let pixel = unsafe { GetPixel(sample, RADIUS, RADIUS) };
        if pixel == CLR_INVALID {
            return Err("Không thể đọc màu dưới con trỏ.".into());
        }
        let color = chrome::rgb(pixel);
        if preview {
            self.show(monitor, info.rcMonitor, pointer, sample, color)?;
        }
        Ok(color)
    }

    fn show(
        &mut self,
        monitor: HMONITOR,
        desktop: RECT,
        pointer: POINT,
        sample: HDC,
        color: u32,
    ) -> Result<(), String> {
        if self
            .view
            .as_ref()
            .is_none_or(|view| view.monitor != monitor)
        {
            self.view = Some(View::new(self.screen.0, monitor)?);
        }
        let view = self.view.as_ref().unwrap();
        let Some(plate) = place(desktop, pointer, view.size, view.scale(22)) else {
            self.hide();
            return Ok(());
        };
        view.paint(self.theme, sample, color, self.editor_toggle);
        let origin = POINT {
            x: plate.left,
            y: plate.top,
        };
        let shown = unsafe {
            UpdateLayeredWindow(
                self.window.0,
                self.screen.0,
                &origin,
                &view.size,
                view.buffer.dc,
                &POINT::default(),
                0,
                null(),
                ULW_OPAQUE,
            )
        };
        if shown == 0 {
            return Err(last_error());
        }
        if self.visible_at.is_none() {
            unsafe { ShowWindow(self.window.0, SW_SHOWNOACTIVATE) };
        }
        self.visible_at = Some(plate);
        Ok(())
    }

    fn hide(&mut self) {
        if self.visible_at.take().is_some() {
            unsafe { ShowWindow(self.window.0, SW_HIDE) };
        }
    }
}

struct View {
    monitor: HMONITOR,
    dpi: i32,
    size: SIZE,
    buffer: PaintBuffer,
    label: HFONT,
    code: HFONT,
}

impl View {
    fn new(screen: HDC, monitor: HMONITOR) -> Result<Self, String> {
        let mut dpi = 96;
        let mut vertical = 96;
        if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) } < 0 {
            dpi = 96;
        }
        let scale = |value| scaled(value, dpi as i32);
        let pixels = SAMPLE * scale(13);
        let size = SIZE {
            cx: pixels + scale(163),
            cy: pixels + 2 * scale(12),
        };
        Ok(Self {
            monitor,
            dpi: dpi as i32,
            size,
            buffer: PaintBuffer::new(screen, (size.cx, size.cy)).ok_or_else(last_error)?,
            label: chrome::font(scale(13), FW_NORMAL, w!("Segoe UI")),
            code: chrome::font(scale(19), FW_SEMIBOLD, w!("Consolas")),
        })
    }

    fn scale(&self, value: i32) -> i32 {
        scaled(value, self.dpi)
    }

    fn paint(&self, theme: Theme, sample: HDC, color: u32, editor_toggle: bool) {
        let dc = self.buffer.dc;
        let size = Area::new(0.0, 0.0, self.size.cx as f32, self.size.cy as f32);
        chrome::fill(dc, size, theme.line);
        chrome::fill(dc, size.inflate(-1.0), theme.panel);
        let inset = self.scale(12);
        let cell = self.scale(13);
        let pixels = cell * SAMPLE;
        let zoom = Area::new(inset as f32, inset as f32, pixels as f32, pixels as f32);
        chrome::fill(dc, zoom.inflate(1.0), theme.line);
        unsafe {
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchBlt(
                dc, inset, inset, pixels, pixels, sample, 0, 0, SAMPLE, SAMPLE, SRCCOPY,
            );
        }
        let center = inset + cell * RADIUS;
        let target = bounds(center, center, cell, cell);
        frame(dc, target, BLACK_BRUSH);
        frame(
            dc,
            bounds(center + 1, center + 1, cell - 2, cell - 2),
            WHITE_BRUSH,
        );

        let x = (inset + pixels + self.scale(14)) as f32;
        let width = self.size.cx as f32 - x - inset as f32;
        let line =
            |top, height| Area::new(x, self.scale(top) as f32, width, self.scale(height) as f32);
        let chip = line(12, 21);
        chrome::fill(dc, chip, theme.muted);
        chrome::fill(dc, chip.inflate(-1.0), color);
        chrome::text(
            dc,
            line(37, 22),
            &format!("#{color:06X}"),
            self.code,
            theme.text,
            DT_LEFT,
        );
        chrome::text(
            dc,
            line(60, 17),
            "Bấm để chọn",
            self.label,
            theme.text,
            DT_LEFT,
        );
        chrome::text(
            dc,
            line(77, 17),
            "Esc để hủy",
            self.label,
            theme.muted,
            DT_LEFT,
        );
        if editor_toggle {
            chrome::text(
                dc,
                line(94, 17),
                "Space ẩn/hiện cửa sổ",
                self.label,
                theme.muted,
                DT_LEFT,
            );
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.label);
            DeleteObject(self.code);
        }
    }
}

fn frame(dc: HDC, rect: RECT, stock: GET_STOCK_OBJECT_FLAGS) {
    unsafe { FrameRect(dc, &rect, GetStockObject(stock)) };
}

fn last_error() -> String {
    io::Error::last_os_error().to_string()
}

fn cursor() -> Result<POINT, String> {
    let mut pointer = POINT::default();
    if unsafe { GetPhysicalCursorPos(&mut pointer) } == 0 {
        Err(last_error())
    } else {
        Ok(pointer)
    }
}

fn scaled(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

fn bounds(x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

fn overlaps(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

fn place(monitor: RECT, p: POINT, size: SIZE, gap: i32) -> Option<RECT> {
    let max_x = monitor.right - size.cx;
    let max_y = monitor.bottom - size.cy;
    if max_x < monitor.left || max_y < monitor.top {
        return None;
    }
    let x = (p.x + gap).clamp(monitor.left, max_x);
    let y = (p.y + gap).clamp(monitor.top, max_y);
    [
        (p.x + gap, y),
        (p.x - gap - size.cx, y),
        (x, p.y + gap),
        (x, p.y - gap - size.cy),
    ]
    .into_iter()
    .find(|(x, y)| (monitor.left..=max_x).contains(x) && (monitor.top..=max_y).contains(y))
    .map(|(x, y)| bounds(x, y, size.cx, size.cy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loupe_stays_on_negative_coordinate_monitor_and_avoids_sample() {
        let monitor = bounds(-1920, -500, 1920, 1080);
        let size = SIZE { cx: 236, cy: 115 };
        for pointer in [
            POINT {
                x: monitor.left,
                y: monitor.top,
            },
            POINT {
                x: monitor.right - 1,
                y: monitor.top,
            },
            POINT {
                x: monitor.left,
                y: monitor.bottom - 1,
            },
            POINT {
                x: monitor.right - 1,
                y: monitor.bottom - 1,
            },
        ] {
            let plate = place(monitor, pointer, size, 22).unwrap();
            assert!(plate.left >= monitor.left && plate.right <= monitor.right);
            assert!(plate.top >= monitor.top && plate.bottom <= monitor.bottom);
            let source = bounds(pointer.x - RADIUS, pointer.y - RADIUS, SAMPLE, SAMPLE);
            assert!(!overlaps(plate, source));
        }
    }

    #[test]
    fn loupe_uses_vertical_space_when_both_sides_are_too_narrow() {
        let monitor = bounds(0, 0, 260, 600);
        let size = SIZE { cx: 236, cy: 115 };
        let pointer = POINT { x: 130, y: 300 };
        assert_eq!(place(monitor, pointer, size, 22).unwrap().top, 322);
        assert!(place(bounds(0, 0, 40, 40), pointer, size, 22).is_none());
    }
}
