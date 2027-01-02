use super::native::*;
use super::placement;
use crate::icons::{self, Icon};
use crate::tray::theme;
use image::RgbaImage;
use serde_json::Value;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
    VK_RETURN, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const TOAST_CLASS: *const u16 = w!("ScreenShotTool.CaptureToast");
const PIN_CLASS: *const u16 = w!("ScreenShotTool.PinnedCapture");
const TOAST_TIMER: usize = 1;
const TOAST_ENABLED: &str = "capture_toast_enabled";
const TOAST_LIFETIME: Duration = Duration::from_secs(6);
const TOAST_PROGRESS_INTERVAL_MS: u32 = 100;
const ESCAPE: usize = VK_ESCAPE as usize;
const ENTER: usize = VK_RETURN as usize;
const SPACE: usize = VK_SPACE as usize;
const TAB: usize = VK_TAB as usize;

thread_local! {
    static CURRENT_TOAST: Cell<HWND> = const { Cell::new(null_mut()) };
    static PINS: std::cell::RefCell<Vec<HWND>> = const {std::cell::RefCell::new(Vec::new())};
}

// Never hide another application's windows. Drop runs on cancel, failed
// selection, failed startup and normal completion, before showing any result.
#[derive(Default)]
pub(super) struct HiddenPins(Vec<HWND>);

impl HiddenPins {
    pub(super) fn hide() -> Self {
        let mut hidden = Self::default();
        for hwnd in PINS.with_borrow(Clone::clone) {
            if unsafe { IsWindowVisible(hwnd) != 0 && ShowWindow(hwnd, SW_HIDE) != 0 } {
                hidden.0.push(hwnd);
            }
        }
        if !hidden.0.is_empty() {
            unsafe {
                windows_sys::Win32::Graphics::Dwm::DwmFlush();
            }
        }
        hidden
    }
}

impl Drop for HiddenPins {
    fn drop(&mut self) {
        for &hwnd in &self.0 {
            if PINS.with_borrow(|pins| pins.contains(&hwnd)) {
                unsafe {
                    ShowWindow(hwnd, SW_SHOWNA);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Edit,
    Pin,
    Close,
}

#[derive(Clone, Copy)]
struct ToastDrag {
    origin: POINT,
    offset: POINT,
    dpi: u32,
    active: bool,
}

impl ToastDrag {
    fn crossed_threshold(self, pointer: POINT) -> bool {
        let threshold = scale(4, self.dpi) as u32;
        self.origin
            .x
            .abs_diff(pointer.x)
            .max(self.origin.y.abs_diff(pointer.y))
            >= threshold
    }
}

// Once recorded, a long screenshot should not stay resident waiting for a
// possible click. Keep pixels only when there is no history file to reopen.
enum ToastImage {
    Recorded(std::path::PathBuf),
    Unsaved(RgbaImage),
}

struct Toast {
    name: String,
    theme: theme::Theme,
    button_font: HFONT,
    image: Option<ToastImage>,
    preview: Surface,
    details: String,
    status: &'static str,
    width: i32,
    height: i32,
    dpi: u32,
    deadline: Option<Instant>,
    paused_remaining: Duration,
    hovered: Option<Action>,
    focused: Option<Action>,
    pressed: Option<Action>,
    drag: Option<ToastDrag>,
    applying_placement: bool,
}

impl Toast {
    fn scaled(&self, value: i32) -> i32 {
        scale(value, self.dpi)
    }

    fn close_bounds(&self) -> Bounds {
        Bounds::xywh(
            self.width - self.scaled(38),
            self.scaled(9),
            self.scaled(28),
            self.scaled(27),
        )
    }

    fn pin_bounds(&self) -> Bounds {
        Bounds::xywh(
            self.width - self.scaled(87),
            self.height - self.scaled(49),
            self.scaled(71),
            self.scaled(31),
        )
    }

    fn edit_bounds(&self) -> Bounds {
        Bounds::xywh(
            self.pin_bounds().left - self.scaled(104),
            self.pin_bounds().top,
            self.scaled(96),
            self.scaled(31),
        )
    }

    fn action_at(&self, point: POINT) -> Option<Action> {
        let bounds = Bounds::xywh(0, 0, self.width, self.height);
        if self.close_bounds().contains(point) {
            Some(Action::Close)
        } else if self.pin_bounds().contains(point) {
            Some(Action::Pin)
        } else if bounds.contains(point) {
            Some(Action::Edit)
        } else {
            None
        }
    }

    fn update_layout(&mut self, bounds: Bounds, dpi: u32) -> bool {
        let width = bounds.width();
        let height = bounds.height();
        if (width, height, dpi) == (self.width, self.height, self.dpi) {
            return false;
        }
        if self.dpi != dpi {
            let button_font = theme::font(12, FW_SEMIBOLD as i32, dpi);
            unsafe { DeleteObject(self.button_font) };
            self.button_font = button_font;
        }
        self.width = width;
        self.height = height;
        self.dpi = dpi;
        true
    }

    fn paint(&self, dc: HDC) {
        let d = |value| self.scaled(value);
        let card = Bounds::xywh(0, 0, self.width, self.height);
        let preview = Bounds::xywh(d(13), d(47), d(82), self.height - d(62));
        let theme = &self.theme;
        // The native window clips its corners. A second rounded mask leaves a
        // crescent of the solid window color between two different radii.
        if theme.high_contrast {
            fill(dc, card, theme.window);
        } else {
            crate::seasons::toast_background(
                dc,
                card.native(),
                theme.scene,
                icons::rgb(theme.window),
            );
        }
        rounded(dc, preview, d(9), theme.panel, theme.line);
        let interior = Bounds::xywh(
            preview.left + d(4),
            preview.top + d(4),
            preview.width() - d(8),
            preview.height() - d(8),
        );
        stretch(
            dc,
            &self.preview,
            fit(self.preview.width, self.preview.height, interior, true),
            true,
        );

        let left = preview.right + d(14);
        let content = self.width - left - d(15);
        let title_width = self.close_bounds().left - left;
        label(
            dc,
            Bounds::xywh(d(17), d(11), title_width, d(23)),
            "Đã chụp màn hình",
            d(17),
            true,
            theme.text,
            DT_LEFT,
        );
        label(
            dc,
            Bounds::xywh(left, d(42), content, d(18)),
            self.status,
            d(13),
            false,
            theme.text,
            DT_LEFT,
        );
        label(
            dc,
            Bounds::xywh(left, d(60), content, d(17)),
            &self.details,
            d(12),
            false,
            theme.muted,
            DT_LEFT,
        );

        self.paint_button(
            dc,
            Action::Edit,
            self.edit_bounds(),
            Icon::Edit,
            Some("Chỉnh sửa"),
        );
        self.paint_button(dc, Action::Pin, self.pin_bounds(), Icon::Pin, Some("Ghim"));
        self.paint_button(dc, Action::Close, self.close_bounds(), Icon::Close, None);
    }

    fn progress_bounds(&self) -> Bounds {
        let d = |value| self.scaled(value);
        Bounds::xywh(d(14), self.height - d(8), self.width - d(28), d(2))
    }

    fn paint_progress(&self, dc: HDC, track: Bounds) {
        let remaining = self.deadline.map_or(self.paused_remaining, |deadline| {
            deadline.saturating_duration_since(Instant::now())
        });
        let fraction = remaining.as_secs_f64() / TOAST_LIFETIME.as_secs_f64();
        fill(dc, track, self.theme.panel);
        fill(
            dc,
            Bounds::xywh(
                track.left,
                track.top,
                (track.width() as f64 * fraction) as i32,
                track.height(),
            ),
            self.theme.accent,
        );
    }

    fn update_countdown(&mut self, window: HWND) {
        if self.hovered.is_some() || self.focused.is_some() || self.drag.is_some() {
            if let Some(deadline) = self.deadline.take() {
                self.paused_remaining = deadline.saturating_duration_since(Instant::now());
                unsafe { KillTimer(window, TOAST_TIMER) };
            }
        } else if self.deadline.is_none() {
            self.deadline = Some(Instant::now() + self.paused_remaining);
            start_toast_timer(window, self.paused_remaining);
        }
    }

    fn set_hover(&mut self, window: HWND, hovered: Option<Action>) {
        if hovered == self.hovered {
            return;
        }
        if self.hovered.is_none() {
            let mut tracking = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut tracking) };
        }
        self.hovered = hovered;
        self.update_countdown(window);
        unsafe { InvalidateRect(window, null(), 0) };
    }

    fn paint_button(
        &self,
        dc: HDC,
        action: Action,
        bounds: Bounds,
        icon: Icon,
        text: Option<&str>,
    ) {
        let d = |value| self.scaled(value);
        let rect = bounds.native();
        let hovered = self.hovered == Some(action);
        let pressed = self.pressed == Some(action) && hovered;
        let focused = self.focused == Some(action);
        let primary = action == Action::Edit;
        let colors = self.theme.button(primary, hovered, pressed, false);
        self.theme.paint_button_frame(
            dc,
            rect,
            (text.is_some() || hovered).then_some(&colors),
            self.dpi,
            focused,
        );
        if let Some(text) = text {
            let old = unsafe { SelectObject(dc, self.button_font) };
            let icon = if action == Action::Pin && pressed {
                Icon::PinFilled
            } else {
                icon
            };
            theme::draw_button_content(dc, rect, icon, text, colors.ink, self.dpi);
            unsafe { SelectObject(dc, old) };
        } else {
            let ink = icons::rgb(colors.ink);
            icons::draw(dc, icon, rect, d(16), ink, ink);
        }
        if focused && self.theme.high_contrast {
            unsafe { DrawFocusRect(dc, &rect) };
        }
    }
}

impl Drop for Toast {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.button_font) };
    }
}

pub(crate) fn toast_enabled(config: &Value) -> bool {
    config[TOAST_ENABLED].as_bool().unwrap_or(true)
}

pub(crate) fn set_toast_enabled(enabled: bool) -> Result<(), String> {
    crate::settings::set(TOAST_ENABLED, Value::Bool(enabled))?;
    if !enabled {
        dismiss_toast();
    }
    Ok(())
}

pub(super) fn dismiss_toast() {
    let old = CURRENT_TOAST.get();
    if !old.is_null() {
        unsafe { DestroyWindow(old) };
    }
}

pub(super) fn notify(
    image: RgbaImage,
    name: String,
    copied: bool,
    bytes: Option<usize>,
    recorded: Option<std::path::PathBuf>,
) -> Result<(), String> {
    dismiss_toast();
    let saved = recorded.is_some();
    let config = crate::settings::load();
    // A timed preview must never hold the only copy of an image.
    if !copied && !saved {
        return crate::editor::rescue_capture(image, name.into());
    }
    if !toast_enabled(&config) {
        return Ok(());
    }
    let (bounds, dpi) = placement::restore(&config, cursor());
    let d = |value| scale(value, dpi);
    let width = bounds.width();
    let height = bounds.height();
    let preview_width = d(74) as u32;
    let preview_height = (height - d(70)).max(1) as u32;
    let preview = if image.width() > preview_width || image.height() > preview_height {
        let size = fit(
            image.width() as i32,
            image.height() as i32,
            Bounds::xywh(0, 0, preview_width as i32, preview_height as i32),
            false,
        );
        Surface::from_image(&image::imageops::thumbnail(
            &image,
            size.width() as u32,
            size.height() as u32,
        ))?
    } else {
        Surface::from_image(&image)?
    };
    let details = bytes.map_or_else(
        || format!("{} × {}", image.width(), image.height()),
        |bytes| {
            format!(
                "{} × {}  ·  {}",
                image.width(),
                image.height(),
                human_size(bytes)
            )
        },
    );
    let status = match (copied, saved) {
        (true, true) => "Đã sao chép vào clipboard",
        (true, false) => "Đã sao chép · Không lưu được lịch sử",
        (false, true) => "Không thể sao chép · Đã lưu vào lịch sử",
        (false, false) => "Không thể sao chép hoặc lưu vào lịch sử",
    };
    let toast = Toast {
        name,
        image: Some(match recorded {
            Some(path) => ToastImage::Recorded(path),
            None => ToastImage::Unsaved(image),
        }),
        preview,
        details,
        status,
        width,
        height,
        dpi,
        theme: theme::Theme::from_config(&config),
        button_font: theme::font(12, FW_SEMIBOLD as i32, dpi),
        deadline: None,
        paused_remaining: TOAST_LIFETIME,
        hovered: None,
        focused: None,
        pressed: None,
        drag: None,
        applying_placement: false,
    };
    let high_contrast = toast.theme.high_contrast;
    register(TOAST_CLASS, Some(toast_proc), IDC_HAND, 0);
    let window = create(
        TOAST_CLASS,
        w!("Kết quả chụp màn hình"),
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        bounds,
        toast,
    )?;
    CURRENT_TOAST.set(window);
    round_window(window, width, height, d(13));
    if !high_contrast {
        // The system border can remain light even when the artwork is dark.
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DwmSetWindowAttribute,
        };
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_BORDER_COLOR as u32,
                (&DWMWA_COLOR_NONE as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
    unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    refresh_toast_hover(window, cursor());
    unsafe { UpdateWindow(window) };
    Ok(())
}

pub(crate) fn reposition() {
    let window = CURRENT_TOAST.get();
    if window.is_null() {
        return;
    }
    let pointer = cursor();
    let (bounds, dpi) = placement::restore(&crate::settings::load(), pointer);
    place_toast(window, bounds, dpi);
    refresh_toast_hover(window, pointer);
}

fn refresh_toast_hover(window: HWND, mut pointer: POINT) {
    let inside =
        unsafe { WindowFromPoint(pointer) == window && ScreenToClient(window, &mut pointer) != 0 };
    if let Some(toast) = unsafe { state::<Toast>(window).as_mut() } {
        let hovered = if inside {
            toast.action_at(pointer)
        } else {
            None
        };
        toast.set_hover(window, hovered);
        toast.update_countdown(window);
    }
}

fn screen_point(window: HWND, mut point: POINT) -> Option<POINT> {
    (unsafe { ClientToScreen(window, &mut point) } != 0).then_some(point)
}

fn window_bounds(window: HWND) -> Option<Bounds> {
    let mut rect = RECT::default();
    (unsafe { GetWindowRect(window, &mut rect) } != 0).then_some(rect.into())
}

fn place_toast(window: HWND, bounds: Bounds, dpi: u32) {
    let current = window_bounds(window);
    let Some(toast) = (unsafe { state::<Toast>(window).as_mut() }) else {
        return;
    };
    if current == Some(bounds) && toast.dpi == dpi {
        return;
    }

    // SetWindowPos can dispatch WM_DPICHANGED before it returns. The caller's bounds
    // already account for the destination monitor and its DPI.
    toast.applying_placement = true;
    let moved = unsafe {
        SetWindowPos(
            window,
            null_mut(),
            bounds.left,
            bounds.top,
            bounds.width(),
            bounds.height(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    let Some(toast) = (unsafe { state::<Toast>(window).as_mut() }) else {
        return;
    };
    toast.applying_placement = false;
    if moved != 0 && toast.update_layout(bounds, dpi) {
        round_window(window, bounds.width(), bounds.height(), scale(13, dpi));
        unsafe { InvalidateRect(window, null(), 0) };
    }
}

fn start_toast_timer(window: HWND, remaining: Duration) {
    let interval = remaining
        .as_nanos()
        .div_ceil(1_000_000)
        .clamp(1, u128::from(TOAST_PROGRESS_INTERVAL_MS));
    unsafe { SetTimer(window, TOAST_TIMER, interval as u32, None) };
}

unsafe extern "system" fn toast_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        unsafe { attach::<Toast>(window, lparam) };
    }
    let Some(toast) = (unsafe { state::<Toast>(window).as_mut() }) else {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(window, &mut paint) };
            let dirty = Bounds::from(paint.rcPaint);
            let track = toast.progress_bounds();
            let progress_dirty = dirty.intersect(track);
            if progress_dirty != dirty {
                toast.paint(dc);
            }
            if progress_dirty.area() > 0 {
                toast.paint_progress(dc, track);
            }
            unsafe { EndPaint(window, &paint) };
            0
        }
        WM_MOUSEMOVE => {
            let point = mouse_point(lparam);
            if let Some(drag) = toast.drag.as_mut()
                && let Some(pointer) = screen_point(window, point)
                && (drag.active || drag.crossed_threshold(pointer))
            {
                drag.active = true;
                let (bounds, dpi) = placement::dragged(pointer, drag.offset, drag.dpi);
                toast.pressed = None;
                toast.set_hover(window, None);
                place_toast(window, bounds, dpi);
            } else {
                let hovered = toast.action_at(point);
                toast.set_hover(window, hovered);
            }
            0
        }
        WM_MOUSELEAVE => {
            toast.set_hover(window, None);
            0
        }
        WM_LBUTTONDOWN => {
            let point = mouse_point(lparam);
            toast.pressed = toast.action_at(point);
            toast.drag =
                if toast.pressed == Some(Action::Edit) && !toast.edit_bounds().contains(point) {
                    screen_point(window, point).map(|origin| ToastDrag {
                        origin,
                        offset: point,
                        dpi: toast.dpi,
                        active: false,
                    })
                } else {
                    None
                };
            toast.set_hover(window, toast.pressed);
            toast.update_countdown(window);
            unsafe { SetCapture(window) };
            if unsafe { GetCapture() } != window
                && let Some(toast) = unsafe { state::<Toast>(window).as_mut() }
            {
                toast.drag = None;
                toast.update_countdown(window);
            }
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        WM_LBUTTONUP => {
            let point = mouse_point(lparam);
            let pointer = screen_point(window, point);
            let drag = toast.drag.take().filter(|drag| {
                drag.active || pointer.is_some_and(|pointer| drag.crossed_threshold(pointer))
            });
            let pressed = toast.pressed.take();
            let action = toast
                .action_at(point)
                .filter(|action| pressed == Some(*action));
            if unsafe { GetCapture() } == window {
                unsafe { ReleaseCapture() };
            }
            if let Some(drag) = drag {
                if let Some(pointer) = pointer {
                    let (bounds, dpi) = placement::dragged(pointer, drag.offset, drag.dpi);
                    place_toast(window, bounds, dpi);
                }
                refresh_toast_hover(window, pointer.unwrap_or_else(cursor));
                if let Some(bounds) = window_bounds(window)
                    && let Err(error) = placement::save(bounds)
                {
                    super::show_error("Không thể lưu vị trí thông báo", &error);
                }
            } else if let Some(action) = action {
                do_action(window, action);
            } else {
                refresh_toast_hover(window, pointer.unwrap_or_else(cursor));
                unsafe { InvalidateRect(window, null(), 0) };
            }
            0
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            let was_pressed = toast.pressed.take().is_some();
            let was_dragging = toast.drag.take().is_some();
            if message == WM_CANCELMODE && unsafe { GetCapture() } == window {
                unsafe { ReleaseCapture() };
            }
            if was_pressed || was_dragging {
                refresh_toast_hover(window, cursor());
                unsafe { InvalidateRect(window, null(), 0) };
            }
            0
        }
        WM_DPICHANGED => {
            if !toast.applying_placement {
                let suggested = unsafe { *(lparam as *const RECT) };
                let pointer = POINT {
                    x: suggested.left,
                    y: suggested.top,
                };
                let (bounds, dpi) =
                    placement::dragged(pointer, POINT::default(), wparam as u16 as u32);
                place_toast(window, bounds, dpi);
            }
            0
        }
        WM_KEYDOWN if matches!(wparam, ENTER | SPACE) => {
            do_action(window, toast.focused.unwrap_or(Action::Edit));
            0
        }
        WM_KEYDOWN if wparam == TAB => {
            toast.focused = Some(match toast.focused {
                None | Some(Action::Close) => Action::Edit,
                Some(Action::Edit) => Action::Pin,
                Some(Action::Pin) => Action::Close,
            });
            toast.update_countdown(window);
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        WM_KEYDOWN if wparam == ESCAPE => {
            unsafe { DestroyWindow(window) };
            0
        }
        WM_CLOSE | WM_RBUTTONUP => {
            unsafe { DestroyWindow(window) };
            0
        }
        WM_TIMER if wparam == TOAST_TIMER => {
            let Some(deadline) = toast.deadline else {
                return 0;
            };
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                unsafe { DestroyWindow(window) };
            } else {
                if remaining < Duration::from_millis(u64::from(TOAST_PROGRESS_INTERVAL_MS)) {
                    start_toast_timer(window, remaining);
                }
                unsafe { InvalidateRect(window, &toast.progress_bounds().native(), 0) };
            }
            0
        }
        WM_KILLFOCUS => {
            toast.focused = None;
            toast.update_countdown(window);
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        WM_NCDESTROY => {
            if CURRENT_TOAST.get() == window {
                CURRENT_TOAST.set(null_mut());
            }
            unsafe {
                KillTimer(window, TOAST_TIMER);
                detach::<Toast>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn do_action(window: HWND, action: Action) {
    let image = if action == Action::Close {
        None
    } else {
        unsafe { state::<Toast>(window).as_mut() }
            .and_then(|toast| Some((toast.image.take()?, std::mem::take(&mut toast.name))))
    };
    unsafe { DestroyWindow(window) };
    let Some((image, name)) = image else { return };
    let image = match image {
        ToastImage::Unsaved(image) => image,
        ToastImage::Recorded(path) => match crate::tray::load_image(&path) {
            Ok(image) => image,
            Err(error) => return super::show_error("Không mở được ảnh trong lịch sử", &error),
        },
    };
    let (result, title) = match action {
        Action::Edit => (
            crate::editor::open_named(image, Some(name.into())),
            "Không thể mở ảnh",
        ),
        Action::Pin => (pin(image), "Không thể ghim ảnh"),
        Action::Close => return,
    };
    if let Err(error) = result {
        super::show_error(title, &error);
    }
}

fn human_size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn round_window(window: HWND, width: i32, height: i32, radius: i32) {
    unsafe {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
        };
        let preference = DWMWCP_ROUND as u32;
        if DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&preference as *const u32).cast(),
            4,
        ) == 0
        {
            return;
        }
        let region = CreateRoundRectRgn(0, 0, width, height, 2 * radius, 2 * radius);
        if !region.is_null() && SetWindowRgn(window, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

struct Pin {
    image: Surface,
    theme: Theme,
    dpi: u32,
    drag_offset: Option<POINT>,
    opacity: i32,
}

pub(super) fn pin(image: RgbaImage) -> Result<(), String> {
    let image = Surface::from_image(&image)?;
    let pointer = cursor();
    let (work, dpi) = work_area(pointer);
    let border = scale(5, dpi);
    let fitting = Bounds::xywh(
        0,
        0,
        (work.width() - border * 2).max(1),
        (work.height() - border * 2).max(1),
    );
    let picture = fit(image.width, image.height, fitting, false);
    let width = picture.width() + border * 2;
    let height = picture.height() + border * 2;
    let offset = scale(24, dpi);
    let bounds = Bounds::xywh(
        (pointer.x + offset).min(work.right - width).max(work.left),
        (pointer.y + offset).min(work.bottom - height).max(work.top),
        width,
        height,
    );
    let pin = Pin {
        image,
        theme: Theme::active(),
        dpi,
        drag_offset: None,
        opacity: 255,
    };
    register(PIN_CLASS, Some(pin_proc), IDC_SIZEALL, CS_DBLCLKS);
    let window = create(
        PIN_CLASS,
        w!("Ảnh đã ghim"),
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        bounds,
        pin,
    )?;
    round_window(window, width, height, scale(8, dpi));
    unsafe {
        if SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA) == 0 {
            let error = last_error();
            DestroyWindow(window);
            return Err(error);
        }
        PINS.with_borrow_mut(|pins| pins.push(window));
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        UpdateWindow(window);
    }
    Ok(())
}

unsafe extern "system" fn pin_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        unsafe { attach::<Pin>(window, lparam) };
    }
    let Some(pin) = (unsafe { state::<Pin>(window).as_mut() }) else {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let mut client = RECT::default();
            let dc = unsafe {
                GetClientRect(window, &mut client);
                BeginPaint(window, &mut paint)
            };
            let client = Bounds::from(client);
            let border = scale(5, pin.dpi);
            fill(dc, client, pin.theme.panel);
            rounded(
                dc,
                client,
                scale(8, pin.dpi),
                pin.theme.panel,
                pin.theme.accent,
            );
            let inner = Bounds::xywh(
                border,
                border,
                client.width() - border * 2,
                client.height() - border * 2,
            );
            if inner.area() > 0 {
                stretch(
                    dc,
                    &pin.image,
                    fit(pin.image.width, pin.image.height, inner, true),
                    true,
                );
            }
            unsafe { EndPaint(window, &paint) };
            0
        }
        WM_DPICHANGED => {
            pin.dpi = (wparam & 0xffff) as u32;
            let bounds = Bounds::from(unsafe { *(lparam as *const RECT) });
            let radius = scale(8, pin.dpi);
            unsafe {
                SetWindowPos(
                    window,
                    null_mut(),
                    bounds.left,
                    bounds.top,
                    bounds.width(),
                    bounds.height(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            round_window(window, bounds.width(), bounds.height(), radius);
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        WM_LBUTTONDOWN => {
            pin.drag_offset = Some(mouse_point(lparam));
            unsafe { SetCapture(window) };
            0
        }
        WM_MOUSEMOVE => {
            if let Some(offset) = pin.drag_offset {
                let pointer = cursor();
                unsafe {
                    SetWindowPos(
                        window,
                        null_mut(),
                        pointer.x - offset.x,
                        pointer.y - offset.y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
            }
            0
        }
        WM_LBUTTONUP => {
            pin.drag_offset = None;
            if unsafe { GetCapture() } == window {
                unsafe { ReleaseCapture() };
            }
            0
        }
        WM_CAPTURECHANGED => {
            pin.drag_offset = None;
            0
        }
        WM_MOUSEWHEEL => {
            let clicks = ((wparam >> 16) as i16).signum();
            pin.opacity = (pin.opacity + 20 * i32::from(clicks)).clamp(64, 255);
            unsafe { SetLayeredWindowAttributes(window, 0, pin.opacity as u8, LWA_ALPHA) };
            0
        }
        WM_KEYDOWN if wparam == ESCAPE => {
            unsafe { DestroyWindow(window) };
            0
        }
        WM_CLOSE | WM_LBUTTONDBLCLK | WM_RBUTTONUP => {
            unsafe { DestroyWindow(window) };
            0
        }
        WM_NCDESTROY => unsafe {
            PINS.with_borrow_mut(|pins| pins.retain(|&hwnd| hwnd != window));
            detach::<Pin>(window);
            DefWindowProcW(window, message, wparam, lparam)
        },
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_pins_restores_only_previously_visible_live_windows() {
        let class = w!("ScreenShotTool.Tests.PinGuard");
        register(class, Some(DefWindowProcW), IDC_ARROW, 0);
        unsafe {
            let make = || {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class,
                    null(),
                    WS_POPUP,
                    -30000,
                    -30000,
                    2,
                    2,
                    null_mut(),
                    null_mut(),
                    windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                    null(),
                )
            };
            let [pin, hidden, other] = [make(), make(), make()];
            assert!(!pin.is_null() && !other.is_null() && !hidden.is_null());
            PINS.with_borrow_mut(|pins| pins.extend([pin, hidden]));
            ShowWindow(pin, SW_SHOWNA);
            ShowWindow(other, SW_SHOWNA);
            {
                let _guard = HiddenPins::hide();
                assert_eq!(IsWindowVisible(pin), 0);
                assert_ne!(IsWindowVisible(other), 0);
            }
            assert_ne!(IsWindowVisible(pin), 0);
            assert_eq!(IsWindowVisible(hidden), 0);
            PINS.with_borrow_mut(Vec::clear);
            for hwnd in [pin, hidden, other] {
                DestroyWindow(hwnd);
            }
        }
    }

    #[test]
    fn capture_toast_is_enabled_unless_explicitly_disabled() {
        use serde_json::json;

        assert!(toast_enabled(&json!({})));
        assert!(toast_enabled(&json!({TOAST_ENABLED: "invalid"})));
        assert!(toast_enabled(&json!({TOAST_ENABLED: true})));
        assert!(!toast_enabled(
            &json!({TOAST_ENABLED: false, "toast_position": "custom"})
        ));
    }

    #[test]
    fn drag_threshold_uses_press_dpi_and_screen_coordinates() {
        let drag = ToastDrag {
            origin: POINT { x: -1200, y: 800 },
            offset: POINT { x: 18, y: 35 },
            dpi: 144,
            active: false,
        };

        assert!(!drag.crossed_threshold(drag.origin));
        assert!(!drag.crossed_threshold(POINT { x: -1195, y: 795 }));
        assert!(drag.crossed_threshold(POINT { x: -1206, y: 800 }));
        assert!(drag.crossed_threshold(POINT { x: -1200, y: 806 }));
    }
}
