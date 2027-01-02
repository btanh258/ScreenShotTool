//! A scroll session owns its timer, hotkeys and pixels. The tray keeps only a
//! nullable HWND; no screen polling or keyboard hooks survive the session.
use super::native::*;
use super::stitch::{MAX_PIXELS, Stitch};
use image::RgbaImage;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const CLASS: *const u16 = w!("ScreenShotTool.ScrollSession");
const FINISH: i32 = 1;
const CANCEL: i32 = 2;
const TIMER: usize = 1;
const AUTO_INTERVAL_MS: u32 = 340;
const REWIND_INTERVAL_MS: u32 = 180;
const TOP_SAMPLES: u8 = 3;
const MANUAL_INTERVAL_MS: u32 = 180;
const MAX_IDLE: Duration = Duration::from_secs(90);
const END_SAMPLES: u8 = 6;
const MAX_REWIND_TICKS: u16 = 240;
const MAX_AUTO_TICKS: u16 = 1800;

thread_local! {
    static ACTIVE: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub(super) fn active() -> bool {
    !ACTIVE.get().is_null()
}

pub(super) fn cancel() {
    let window = ACTIVE.get();
    if !window.is_null() {
        unsafe { DestroyWindow(window) };
    }
}

struct Target {
    point: POINT,
    bounds: Bounds,
    child: HWND,
    root: HWND,
    process: u32,
    rect: RECT,
    foreground: HWND,
}

impl Target {
    fn at(point: POINT, bounds: Bounds) -> Result<Self, String> {
        unsafe {
            let child = WindowFromPoint(point);
            let root = GetAncestor(child, GA_ROOT);
            let mut process = 0;
            let mut rect = RECT::default();
            if root.is_null()
                || root == GetDesktopWindow()
                || GetWindowThreadProcessId(child, &mut process) == 0
                || GetWindowRect(root, &mut rect) == 0
            {
                return Err("Hãy chọn vùng bên trong cửa sổ cần cuộn.".into());
            }
            Ok(Self {
                point,
                bounds,
                child,
                root,
                process,
                rect,
                foreground: GetForegroundWindow(),
            })
        }
    }

    fn check(&mut self) -> Result<(), String> {
        // A non-activating toast can cover the original wheel coordinate.
        // Only move delivery to another visible part of the *same* child.
        let mut now = Self::at(self.point, self.bounds)?;
        if now.child != self.child {
            for (u, v) in [
                (2, 2),
                (1, 2),
                (3, 2),
                (2, 1),
                (2, 3),
                (1, 1),
                (3, 1),
                (1, 3),
                (3, 3),
            ] {
                let point = POINT {
                    x: self.bounds.left + self.bounds.width() * u / 4,
                    y: self.bounds.top + self.bounds.height() * v / 4,
                };
                if unsafe { WindowFromPoint(point) } == self.child {
                    now = Self::at(point, self.bounds)?;
                    break;
                }
            }
        }
        // A click to focus the selected window is fine. Switching away, moving
        // the target or losing all safe sampling points must stop delivery.
        if self.child != now.child
            || self.root != now.root
            || self.process != now.process
            || Bounds::from(self.rect) != Bounds::from(now.rect)
            || (now.foreground != self.foreground
                && now.foreground != self.root
                && !now.foreground.is_null())
        {
            return Err("Cửa sổ đã thay đổi hoặc vùng chụp bị che.".into());
        }
        if now.foreground == self.root {
            self.foreground = self.root;
        }
        self.point = now.point;
        Ok(())
    }

    fn wheel(&mut self, phase: Phase, route: Route) -> Result<(), String> {
        self.check()?;
        let receiver = match route {
            Route::Child => self.child,
            Route::Root => self.root,
        };
        post_wheel(receiver, self.point, phase)
    }
}

// No input injection, focus stealing or cursor movement. Some browser hosts
// route wheel messages only through their top-level window, others through
// the child under the pointer. Never send to both for the same movement.
fn post_wheel(receiver: HWND, point: POINT, phase: Phase) -> Result<(), String> {
    let (Ok(x), Ok(y)) = (i16::try_from(point.x), i16::try_from(point.y)) else {
        return Err("Vùng này nằm ngoài phạm vi cuộn tự động. Hãy cuộn tay.".into());
    };
    let xy = (u32::from(x as u16) | (u32::from(y as u16) << 16)) as LPARAM;
    let ticks: i16 = match phase {
        Phase::Rewind => 480,
        Phase::Down => -120,
        Phase::Manual => return Ok(()),
    };
    if unsafe { PostMessageW(receiver, WM_MOUSEWHEEL, usize::from(ticks as u16) << 16, xy) } == 0 {
        return Err("Cửa sổ không nhận lệnh cuộn. Hãy thử chụp cuộn tay.".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Manual,
    Rewind,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Child,
    Root,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Scroll,
    Finish,
}

struct Progress {
    phase: Phase,
    route: Route,
    can_retry_root: bool,
    ticks: u16,
    image: Stitch,
    initial_height: u32,
    unchanged: u8,
    misses: u8,
    last_change: Instant,
}

impl Progress {
    fn new(image: Stitch, auto: bool, has_parent: bool) -> Self {
        Self {
            phase: if auto { Phase::Rewind } else { Phase::Manual },
            route: Route::Child,
            can_retry_root: has_parent,
            ticks: 0,
            initial_height: image.height(),
            image,
            unchanged: 0,
            misses: 0,
            last_change: Instant::now(),
        }
    }

    fn advance(&mut self, frame: RgbaImage, finish: bool) -> Result<Step, String> {
        if self.phase != Phase::Manual {
            self.ticks += 1;
            if self.ticks > MAX_AUTO_TICKS && !finish {
                return Err(
                    "Đã đạt giới hạn thời gian chụp tự động. Trang có thể cuộn vô hạn.".into(),
                );
            }
        }
        if self.phase == Phase::Rewind {
            let moved = self.image.rewind(frame)?;
            if finish {
                return Ok(Step::Finish);
            }
            if self.ticks > MAX_REWIND_TICKS {
                return Err(
                    "Không xác định được đầu trang. Hãy đưa trang về đầu rồi thử cuộn tay.".into(),
                );
            }
            if moved {
                self.can_retry_root = false;
                self.unchanged = 0;
                return Ok(Step::Scroll);
            }
            self.unchanged += 1;
            if self.unchanged >= TOP_SAMPLES {
                self.phase = Phase::Down;
                self.unchanged = 0;
                return Ok(Step::Scroll);
            }
            return Ok(self.retry_after_settling());
        }
        match self.image.push(frame) {
            Err(error) => {
                // Let a transient animation settle, without sending more wheel
                // events while overlap is uncertain.
                self.misses += 1;
                if finish || self.misses >= 3 {
                    return Err(error);
                }
                return Ok(Step::Wait);
            }
            Ok(0) => self.unchanged = self.unchanged.saturating_add(1),
            Ok(_) => {
                self.unchanged = 0;
                self.last_change = Instant::now();
            }
        }
        self.misses = 0;
        if finish {
            return Ok(Step::Finish);
        }
        if self.phase == Phase::Down {
            if self.unchanged >= END_SAMPLES {
                if self.image.height() == self.initial_height {
                    if self.can_retry_root {
                        self.route = Route::Root;
                        self.can_retry_root = false;
                        self.phase = Phase::Rewind;
                        self.unchanged = 0;
                        return Ok(Step::Scroll);
                    }
                    return Err(
                        "Không thấy nội dung cuộn. Trang có thể đã vừa màn hình hoặc cần cuộn tay."
                            .into(),
                    );
                }
                return Ok(Step::Finish);
            }
            return Ok(self.retry_after_settling());
        } else if self.last_change.elapsed() >= MAX_IDLE {
            return Err("Đã dừng do không có nội dung mới trong 90 giây.".into());
        }
        Ok(Step::Wait)
    }

    fn retry_after_settling(&self) -> Step {
        if self.unchanged.is_multiple_of(2) {
            Step::Scroll
        } else {
            Step::Wait
        }
    }
}

struct Session {
    bounds: Bounds,
    target: Target,
    name: String,
    progress: Progress,
}

impl Session {
    fn sample(&mut self, finish: bool) -> Result<bool, String> {
        self.target.check()?;
        let frame = super::grab(self.bounds)?;
        self.target.check()?;
        match self.progress.advance(frame, finish)? {
            Step::Finish => return Ok(true),
            Step::Scroll => self
                .target
                .wheel(self.progress.phase, self.progress.route)?,
            Step::Wait => (),
        }
        Ok(false)
    }
}

struct Panel {
    _pins: super::results::HiddenPins,
    // Take ownership during a tick. No borrow of window data or pixel buffer
    // crosses a reentrant Win32 call, including teardown and publication.
    session: Cell<Option<Box<Session>>>,
    theme: Theme,
    dpi: u32,
    phase: Cell<Phase>,
    height: Cell<u32>,
}

fn placement(work: Bounds, bounds: Bounds, dpi: u32) -> Option<Bounds> {
    let w = scale(350, dpi);
    let h = scale(30, dpi);
    let x = bounds.left + bounds.width() / 2;
    let y = bounds.top + bounds.height() / 2;
    work.outside(bounds).into_iter().find_map(|space| {
        if space.width() < w || space.height() < h {
            return None;
        }
        Some(Bounds::xywh(
            (x - w / 2).clamp(space.left, space.right - w),
            (y - h / 2).clamp(space.top, space.bottom - h),
            w,
            h,
        ))
    })
}

pub(super) fn start(
    bounds: Bounds,
    auto: bool,
    name: String,
    pins: super::results::HiddenPins,
) -> Result<(), String> {
    if active() {
        return Err("Đã có phiên chụp cuộn đang chạy.".into());
    }
    if bounds.width() < 64 || bounds.height() < 96 {
        return Err("Hãy chọn vùng cuộn rộng ít nhất 64 px và cao ít nhất 96 px.".into());
    }
    let point = POINT {
        x: bounds.left + bounds.width() / 2,
        y: bounds.top + bounds.height() / 2,
    };
    // The overlay flushes the compositor after destroying its selection UI.
    // Reject oversized desktops before allocating a capture surface.
    if bounds.area() > MAX_PIXELS as i64 {
        return Err("Hãy chọn vùng cuộn nhỏ hơn 24 triệu điểm ảnh.".into());
    }
    let mut target = Target::at(point, bounds)?;
    let image = Stitch::new(super::grab(bounds)?)?;
    target.check()?;
    let progress = Progress::new(image, auto, target.child != target.root);
    let (work, dpi) = work_area(point);
    let position = placement(work, bounds, dpi);
    let panel = Panel {
        _pins: pins,
        phase: Cell::new(progress.phase),
        height: Cell::new(progress.initial_height),
        session: Cell::new(Some(Box::new(Session {
            bounds,
            target,
            name,
            progress,
        }))),
        theme: Theme::active(),
        dpi,
    };
    register(CLASS, Some(procedure), IDC_ARROW, 0);
    let window = create(
        CLASS,
        w!("Chụp cuộn"),
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        position.unwrap_or_else(|| Bounds::xywh(0, 0, 1, 1)),
        panel,
    )?;
    ACTIVE.set(window);
    unsafe {
        if RegisterHotKey(window, CANCEL, MOD_NOREPEAT, u32::from(VK_ESCAPE)) == 0
            || RegisterHotKey(window, FINISH, MOD_NOREPEAT, u32::from(VK_RETURN)) == 0
        {
            cancel();
            return Err("Không đăng ký được phím Enter hoặc Esc để điều khiển chụp cuộn.".into());
        }
        if position.is_some() {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        let interval = if auto {
            REWIND_INTERVAL_MS
        } else {
            MANUAL_INTERVAL_MS
        };
        if SetTimer(window, TIMER, interval, None) == 0 {
            let error = last_error();
            cancel();
            return Err(error);
        }
    }
    if auto {
        // Issue the first wheel request without waiting for a duplicate frame.
        let Some(mut session) = take(window) else {
            return Ok(());
        };
        if let Err(error) = session.target.wheel(Phase::Rewind, Route::Child) {
            cancel();
            return Err(error);
        }
        restore(window, session);
    }
    Ok(())
}

fn take(window: HWND) -> Option<Box<Session>> {
    unsafe { state::<Panel>(window).as_ref() }?.session.take()
}

fn restore(window: HWND, session: Box<Session>) {
    if ACTIVE.get() != window {
        return;
    }
    let Some(panel) = (unsafe { state::<Panel>(window).as_ref() }) else {
        return;
    };
    let height = session.progress.image.height();
    let phase = session.progress.phase;
    let phase_changed = panel.phase.replace(phase) != phase;
    let changed = panel.height.replace(height) != height;
    panel.session.set(Some(session));
    if phase_changed {
        let interval = if phase == Phase::Rewind {
            REWIND_INTERVAL_MS
        } else {
            AUTO_INTERVAL_MS
        };
        if unsafe { SetTimer(window, TIMER, interval, None) } == 0 {
            let error = last_error();
            cancel();
            super::show_error("Không tiếp tục được phiên cuộn", &error);
            return;
        }
    }
    if changed || phase_changed {
        unsafe { InvalidateRect(window, null(), 0) };
    }
}

fn tick(window: HWND, finish: bool) {
    let Some(mut session) = take(window) else {
        return;
    };
    let result = session.sample(finish);
    if ACTIVE.get() != window {
        return;
    }
    if matches!(result, Ok(false)) {
        restore(window, session);
        return;
    }
    // Release global hotkeys and timer before displaying any modal UI.
    cancel();
    if let Err(reason) = result {
        let text: Vec<u16> = format!(
            "{reason}\n\nGiữ phần đã chụp ({} px chiều cao)?\0",
            session.progress.image.height()
        )
        .encode_utf16()
        .collect();
        let answer = unsafe {
            MessageBoxW(
                null_mut(),
                text.as_ptr(),
                w!("Đã dừng chụp cuộn"),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST,
            )
        };
        if answer != IDYES {
            return;
        }
    }
    super::LAST_REGION.set(Some(session.bounds));
    super::publish(session.progress.image.finish(), session.name);
}

fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(window, &mut ps) };
    let mut rect = RECT::default();
    unsafe { GetClientRect(window, &mut rect) };
    if let Some(panel) = unsafe { state::<Panel>(window).as_ref() } {
        let (bg, fg, dpi) = (panel.theme.panel, panel.theme.text, panel.dpi);
        let action = match panel.phase.get() {
            Phase::Rewind => "Tìm đầu trang",
            Phase::Down => "Chụp toàn trang",
            Phase::Manual => "Cuộn xuống",
        };
        let text = format!(
            "{action} · {} px   |   Enter: Xong   Esc: Hủy",
            panel.height.get()
        );
        fill(dc, rect.into(), bg);
        label(dc, rect.into(), &text, scale(14, dpi), true, fg, DT_CENTER);
    }
    unsafe { EndPaint(window, &ps) };
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => unsafe { attach::<Panel>(window, lp) },
        WM_TIMER if wp == TIMER => {
            tick(window, false);
            return 0;
        }
        WM_HOTKEY if wp == FINISH as usize => {
            tick(window, true);
            return 0;
        }
        WM_HOTKEY if wp == CANCEL as usize => {
            cancel();
            return 0;
        }
        WM_CLOSE | WM_DISPLAYCHANGE => {
            unsafe { DestroyWindow(window) };
            return 0;
        }
        WM_PAINT => {
            paint(window);
            return 0;
        }
        WM_NCDESTROY => unsafe {
            if ACTIVE.get() == window {
                ACTIVE.set(null_mut());
            }
            KillTimer(window, TIMER);
            UnregisterHotKey(window, FINISH);
            UnregisterHotKey(window, CANCEL);
            detach::<Panel>(window);
        },
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(y: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(96, height, |x, row| {
            let line = y + row;
            image::Rgba([line as u8, (line >> 8) as u8, x as u8, 255])
        })
    }

    // A hidden, test-owned Win32 window with 547 px of scrollable content.
    // Its scroll offset is changed only by the native mouse wheel messages.
    unsafe extern "system" fn test_page(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if msg == WM_MOUSEWHEEL {
                let delta = (wp >> 16) as i16;
                let old = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
                let offset = (old - isize::from(delta / 120) * 36).clamp(0, 427);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, offset);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }

    #[test]
    fn wheel_drives_middle_to_top_then_captures_exactly_one_whole_page() {
        let class = w!("ScreenShotTool.Tests.ScrollPage");
        register(class, Some(test_page), IDC_ARROW, 0);
        unsafe {
            let window = CreateWindowExW(
                0,
                class,
                null(),
                WS_POPUP,
                0,
                0,
                96,
                120,
                null_mut(),
                null_mut(),
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()),
                null(),
            );
            assert!(!window.is_null());
            SetWindowLongPtrW(window, GWLP_USERDATA, 235);
            let mut progress = Progress::new(Stitch::new(viewport(235, 120)).unwrap(), true, false);
            let mut step = Step::Scroll;
            for _ in 0..60 {
                if step == Step::Scroll {
                    post_wheel(window, POINT { x: -28, y: 76 }, progress.phase).unwrap();
                    let mut message = MSG::default();
                    assert_ne!(
                        PeekMessageW(
                            &mut message,
                            window,
                            WM_MOUSEWHEEL,
                            WM_MOUSEWHEEL,
                            PM_REMOVE
                        ),
                        0
                    );
                    assert_eq!(mouse_point(message.lParam).x, -28);
                    DispatchMessageW(&message);
                }
                let y = GetWindowLongPtrW(window, GWLP_USERDATA) as u32;
                step = progress.advance(viewport(y, 120), false).unwrap();
                if progress.phase == Phase::Rewind {
                    assert_eq!(progress.image.height(), 120);
                }
                if step == Step::Finish {
                    break;
                }
            }
            assert_eq!(step, Step::Finish);
            assert_eq!(GetWindowLongPtrW(window, GWLP_USERDATA), 427);
            assert_ne!(DestroyWindow(window), 0);
            assert_eq!(progress.image.finish(), viewport(0, 547));
        }
    }

    #[test]
    fn manual_never_sends_wheel_and_auto_retries_only_an_unresponsive_child() {
        let mut manual = Progress::new(Stitch::new(viewport(90, 120)).unwrap(), false, true);
        assert_eq!(
            manual.advance(viewport(120, 120), false).unwrap(),
            Step::Wait
        );
        assert_eq!(
            manual.advance(viewport(130, 120), true).unwrap(),
            Step::Finish
        );
        assert_eq!(manual.image.finish(), viewport(90, 160));

        let mut auto = Progress::new(Stitch::new(viewport(90, 120)).unwrap(), true, true);
        for _ in 0..TOP_SAMPLES + END_SAMPLES {
            assert_ne!(
                auto.advance(viewport(90, 120), false).unwrap(),
                Step::Finish
            );
        }
        assert_eq!((auto.phase, auto.route), (Phase::Rewind, Route::Root));
        for _ in 1..TOP_SAMPLES + END_SAMPLES {
            assert_ne!(
                auto.advance(viewport(90, 120), false).unwrap(),
                Step::Finish
            );
        }
        assert!(auto.advance(viewport(90, 120), false).is_err());
    }

    #[test]
    fn rewind_does_not_trust_a_single_stalled_frame_or_run_forever() {
        let mut auto = Progress::new(Stitch::new(viewport(400, 120)).unwrap(), true, false);
        for _ in 1..TOP_SAMPLES {
            auto.advance(viewport(400, 120), false).unwrap();
        }
        assert_eq!(
            auto.advance(viewport(100, 120), false).unwrap(),
            Step::Scroll
        );
        assert_eq!(auto.phase, Phase::Rewind);
        auto.ticks = MAX_REWIND_TICKS;
        assert!(auto.advance(viewport(50, 120), false).is_err());
    }

    #[test]
    fn rewind_switches_promptly_but_does_not_shortcut_bottom_detection() {
        let mut auto = Progress::new(Stitch::new(viewport(150, 120)).unwrap(), true, false);
        assert_eq!(auto.advance(viewport(0, 120), false).unwrap(), Step::Scroll);
        for _ in 1..TOP_SAMPLES {
            auto.advance(viewport(0, 120), false).unwrap();
            assert_eq!(auto.phase, Phase::Rewind);
        }
        assert_eq!(auto.advance(viewport(0, 120), false).unwrap(), Step::Scroll);
        assert_eq!(auto.phase, Phase::Down);
        auto.advance(viewport(35, 120), false).unwrap();
        for _ in 1..END_SAMPLES {
            assert_ne!(
                auto.advance(viewport(35, 120), false).unwrap(),
                Step::Finish
            );
        }
        assert_eq!(
            auto.advance(viewport(35, 120), false).unwrap(),
            Step::Finish
        );
    }

    #[test]
    fn panel_never_covers_sample_on_offset_monitors() {
        let work = Bounds::xywh(-1920, -80, 1920, 1080);
        for region in [
            Bounds::xywh(-1900, 0, 1880, 980),
            Bounds::xywh(-900, -80, 900, 1080),
            Bounds::xywh(-1980, -120, 1900, 950),
        ] {
            let panel = placement(work, region, 144).unwrap();
            assert_eq!(panel.intersect(region).area(), 0);
            assert_eq!(panel.intersect(work), panel);
        }
        assert_eq!(placement(work, work, 96), None);
    }
}
