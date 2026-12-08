use super::native::*;
use crate::icons::{self, Icon};
use crate::tray::theme;
use image::RgbaImage;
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
const TOAST_LIFETIME: Duration = Duration::from_secs(6);
const TOAST_PROGRESS_INTERVAL_MS: u32 = 100;
const ESCAPE: usize = VK_ESCAPE as usize;
const ENTER: usize = VK_RETURN as usize;
const SPACE: usize = VK_SPACE as usize;
const TAB: usize = VK_TAB as usize;

thread_local! {
    static CURRENT_TOAST: Cell<HWND> = const { Cell::new(null_mut()) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Edit,
    Pin,
    Close,
}

struct Toast {
    theme: theme::Theme,
    button_font: HFONT,
    image: Option<RgbaImage>,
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

    fn paint(&self, dc: HDC) {
        let d = |value| self.scaled(value);
        let card = Bounds::xywh(0, 0, self.width, self.height);
        let preview = Bounds::xywh(d(14), d(14), d(82), self.height - d(29));
        let theme = &self.theme;
        fill(dc, card, theme.window);
        rounded(dc, card, d(13), theme.window, theme.line);
        rounded(dc, preview, d(7), theme.panel, theme.line);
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
            Bounds::xywh(left, d(11), title_width, d(23)),
            "Đã chụp màn hình",
            d(17),
            true,
            theme.text,
            DT_LEFT,
        );
        label(
            dc,
            Bounds::xywh(left, d(39), content, d(18)),
            self.status,
            d(12),
            false,
            theme.text,
            DT_LEFT,
        );
        label(
            dc,
            Bounds::xywh(left, d(60), content, d(16)),
            &self.details,
            d(11),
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
        if self.hovered.is_some() || self.focused.is_some() {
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

pub(super) fn notify(
    image: RgbaImage,
    copied: bool,
    bytes: Option<usize>,
    saved: bool,
) -> Result<(), String> {
    let old = CURRENT_TOAST.get();
    if !old.is_null() {
        unsafe { DestroyWindow(old) };
    }
    let (work, dpi) = work_area(cursor());
    let d = |value| scale(value, dpi);
    let width = d(384).min(work.width());
    let height = d(131).min(work.height());
    let margin = d(16);
    let bounds = Bounds::xywh(
        (work.right - width - margin).max(work.left),
        (work.bottom - height - margin).max(work.top),
        width,
        height,
    );
    let preview_width = d(74) as u32;
    let preview_height = (height - d(37)).max(1) as u32;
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
        image: Some(image),
        preview,
        details,
        status,
        width,
        height,
        dpi,
        theme: theme::Theme::from_config(&crate::settings::load()),
        button_font: theme::font(12, FW_SEMIBOLD as i32, dpi),
        deadline: None,
        paused_remaining: TOAST_LIFETIME,
        hovered: None,
        focused: None,
        pressed: None,
    };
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
    unsafe {
        ShowWindow(window, SW_SHOWNOACTIVATE);
        let mut pointer = cursor();
        if let Some(toast) = state::<Toast>(window).as_mut() {
            if WindowFromPoint(pointer) == window && ScreenToClient(window, &mut pointer) != 0 {
                toast.set_hover(window, toast.action_at(pointer));
            }
            toast.update_countdown(window);
        }
        UpdateWindow(window);
    }
    Ok(())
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
            let hovered = toast.action_at(mouse_point(lparam));
            toast.set_hover(window, hovered);
            0
        }
        WM_MOUSELEAVE => {
            toast.set_hover(window, None);
            0
        }
        WM_LBUTTONDOWN => {
            toast.pressed = toast.action_at(mouse_point(lparam));
            unsafe {
                SetCapture(window);
                InvalidateRect(window, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let action = toast
                .action_at(mouse_point(lparam))
                .filter(|action| toast.pressed == Some(*action));
            toast.pressed = None;
            if unsafe { GetCapture() } == window {
                unsafe { ReleaseCapture() };
            }
            if let Some(action) = action {
                do_action(window, action);
            } else {
                unsafe { InvalidateRect(window, null(), 0) };
            }
            0
        }
        WM_CAPTURECHANGED => {
            toast.pressed = None;
            unsafe { InvalidateRect(window, null(), 0) };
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
        unsafe { state::<Toast>(window).as_mut() }.and_then(|toast| toast.image.take())
    };
    unsafe { DestroyWindow(window) };
    let Some(image) = image else { return };
    let (result, title) = match action {
        Action::Edit => (crate::editor::open(image), "Không thể mở ảnh"),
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
            detach::<Pin>(window);
            DefWindowProcW(window, message, wparam, lparam)
        },
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
