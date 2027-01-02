mod toast_click;
use super::native::*;
use super::snap::{Menu, Targets, Wheel, Window, menu_bounds, surface_bounds, windows_on};
use super::targets::Sample;
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, MOD_NOREPEAT, RegisterHotKey, ReleaseCapture, SetCapture,
    UnregisterHotKey, VK_ESCAPE, VK_RETURN, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

const CLASS: *const u16 = w!("ScreenShotTool.CaptureOverlay");
const TIMER: usize = 1;
const CANCEL_HOTKEY: i32 = 1;
const ESCAPE: usize = VK_ESCAPE as usize;
const ENTER: usize = VK_RETURN as usize;
const SPACE: usize = VK_SPACE as usize;
const PAGE: usize = b'S' as usize;
const ACCENT: u32 = color(0xffb15b);
const DIM_COLOR: u32 = color(0x211815);
const MINIMUM_SELECTION: i32 = 10;
const DRAG_THRESHOLD: i32 = 5;
const LOUPE_RADIUS: i32 = 8;

thread_local! {
    static ACTIVE: Cell<HWND> = const { Cell::new(null_mut()) };
}

#[derive(Clone, Copy)]
struct Monitor {
    bounds: Bounds,
    dpi: u32,
}

struct Overlay {
    mode: super::Mode,
    pins: Option<super::results::HiddenPins>,
    desktop: Bounds,
    frozen: Surface,
    monitors: Vec<Monitor>,
    windows: Vec<Window>,
    targets: Targets,
    wheel: Wheel,
    pending_targets: Option<Receiver<Targets>>,
    pending_toasts: Option<super::shell_toasts::Pending>,
    shell_hosts: Vec<Bounds>,
    theme: Theme,
    pointer: POINT,
    edge_pointer: POINT,
    press: Option<Press>,
    last_key: Option<usize>,
    visuals: Visuals,
}

struct Press {
    anchor: POINT,
    snapped: Option<Bounds>,
    dragged: bool,
}

#[derive(Clone, Copy, Default)]
struct Visuals {
    pointer: POINT,
    selection: Option<SelectionVisual>,
    hint: Option<Plate>,
    loupe: Option<Plate>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Plate {
    bounds: Bounds,
    dpi: u32,
}

#[derive(Clone, Copy)]
struct SelectionVisual {
    bounds: Bounds,
    outline: Bounds,
    size_plate: Plate,
    handles: [Bounds; 4],
}

pub(crate) struct Frame {
    menus: Vec<Menu>,
    desktop: Bounds,
    frozen: Surface,
}

pub(crate) struct PopupImage {
    desktop: Bounds,
    area: Bounds,
    menu: Menu,
    pixels: Surface,
}

impl PopupImage {
    pub(crate) fn read_chain(root: HWND) -> Vec<Self> {
        let owner = unsafe { GetWindowThreadProcessId(root, null_mut()) };
        if owner == 0 {
            return vec![];
        }
        let mut windows = super::snap::menu_windows();
        if !windows.contains(&root) {
            windows.push(root);
        }
        let mut budget = 2_000_000;
        windows
            .into_iter()
            .filter(|&h| unsafe { GetWindowThreadProcessId(h, null_mut()) } == owner)
            .take(12)
            .filter_map(|h| Self::read(h, &mut budget))
            .collect()
    }

    fn read(window: HWND, budget: &mut i64) -> Option<Self> {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(window, &mut rect) } == 0 {
            return None;
        }
        let desktop = desktop_bounds();
        let area = Bounds::from(rect).intersect(desktop);
        if !(1..=*budget).contains(&area.area()) {
            return None;
        }
        let pixels = Surface::frozen(area).ok()?;
        *budget -= area.area();
        (unsafe { IsWindowVisible(window) } != 0).then_some(Self {
            desktop,
            area,
            menu: Menu::record(window, desktop, rect.into()),
            pixels,
        })
    }

    pub(crate) fn restore(self, frame: &mut Frame) {
        if frame.desktop != self.desktop {
            return;
        }
        let dest = surface_bounds(frame.desktop, self.area);
        unsafe {
            let restored = BitBlt(
                frame.frozen.dc,
                dest.left,
                dest.top,
                dest.width(),
                dest.height(),
                self.pixels.dc,
                0,
                0,
                SRCCOPY,
            );
            GdiFlush();
            if restored != 0 && !frame.menus.contains(&self.menu) {
                frame.menus.push(self.menu);
            }
        }
    }
}

pub(super) fn desktop_bounds() -> Bounds {
    unsafe {
        Bounds::xywh(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

impl Frame {
    pub(crate) fn freeze() -> Result<Self, String> {
        Self::freeze_with_popup(null_mut())
    }

    pub(crate) fn freeze_with_popup(popup: HWND) -> Result<Self, String> {
        let desktop = desktop_bounds();
        let frozen = Surface::frozen(desktop)?;
        Ok(Self {
            desktop,
            frozen,
            menus: menu_bounds(desktop, popup),
        })
    }
}

pub(super) fn active() -> bool {
    !ACTIVE.get().is_null()
}

pub(super) fn start(frame: Option<Frame>, mode: super::Mode) -> Result<(), String> {
    if !ACTIVE.get().is_null() {
        return Ok(());
    }
    let pins = matches!(mode, super::Mode::Scroll { .. }).then(super::results::HiddenPins::hide);
    let Frame {
        desktop,
        frozen,
        menus,
    } = match frame {
        Some(frame) if frame.desktop == desktop_bounds() => frame,
        _ => Frame::freeze()?,
    };
    let monitors = monitors_on(desktop);
    let (estimates, pending_toasts, regions) = super::shell_toasts::start(
        desktop,
        monitors
            .iter()
            .map(|m| m.bounds.offset(desktop.left, desktop.top)),
    );
    let shell_active = !regions.is_empty();
    let mut windows = windows_on(desktop, menus, &frozen);
    for monitor in &monitors {
        let cards = super::notifications::cards(&frozen, monitor.bounds, monitor.dpi);
        super::snap::add_cards(&mut windows, cards);
    }
    super::snap::add_shell_cards(&mut windows, estimates, false);
    let owners = windows.clone();
    let (send, receive) = mpsc::channel();
    let sample = Sample::from_surface(&frozen);
    drop(
        std::thread::Builder::new()
            .name("screenshot-targets".into())
            .spawn(move || {
                let mut targets = Targets::controls(desktop, &owners);
                targets.add_edges(sample.find(), &owners);
                let _ = send.send(targets);
            }),
    );
    let mut overlay = Overlay {
        mode,
        pins,
        desktop,
        windows,
        monitors,
        frozen,
        theme: Theme::active(),
        targets: Targets::default(),
        wheel: Wheel::default(),
        pending_targets: Some(receive),
        pending_toasts,
        shell_hosts: regions
            .iter()
            .map(|&r| surface_bounds(desktop, r))
            .collect(),
        pointer: POINT::default(),
        edge_pointer: POINT::default(),
        press: None,
        last_key: key_down(),
        visuals: Visuals::default(),
    };
    overlay.track_screen(cursor());
    overlay.visuals = overlay.layout();
    register(CLASS, Some(window_proc), IDC_CROSS, 0);
    let window = create(
        CLASS,
        w!("Chụp màn hình"),
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        desktop,
        overlay,
    )?;
    ACTIVE.set(window);
    if shell_active && !toast_click::install(regions) {
        unsafe { DestroyWindow(window) };
        return Err(
            "Không thể chặn thao tác mở thông báo. Hãy thử chụp lại khi thông báo đã ẩn.".into(),
        );
    }
    unsafe {
        if SetWindowPos(
            window,
            HWND_TOPMOST,
            desktop.left,
            desktop.top,
            desktop.width(),
            desktop.height(),
            SWP_SHOWWINDOW | SWP_NOSENDCHANGING,
        ) == 0
        {
            let error = last_error();
            DestroyWindow(window);
            return Err(error);
        }
        SetForegroundWindow(window);
        // Shell banners occupy a higher z-order band than a topmost overlay.
        // Route the real pointer to the foreground capture window before hover.
        if shell_active && GetForegroundWindow() == window && GetCapture() != window {
            SetCapture(window);
        }
        RegisterHotKey(window, CANCEL_HOTKEY, MOD_NOREPEAT, u32::from(VK_ESCAPE));
        SetTimer(window, TIMER, 25, None);
        UpdateWindow(window);
    }
    Ok(())
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        unsafe { attach::<Overlay>(window, lparam) };
    }
    let Some(overlay) = (unsafe { state::<Overlay>(window).as_mut() }) else {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        WM_GETMINMAXINFO => {
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            let size = POINT {
                x: overlay.desktop.width(),
                y: overlay.desktop.height(),
            };
            info.ptMaxTrackSize = size;
            info.ptMaxSize = size;
            0
        }
        WM_DPICHANGED | WM_ERASEBKGND => 1,
        WM_DISPLAYCHANGE | WM_CLOSE => {
            unsafe { DestroyWindow(window) };
            0
        }
        WM_NCDESTROY => {
            toast_click::remove();
            ACTIVE.set(null_mut());
            unsafe {
                KillTimer(window, TIMER);
                UnregisterHotKey(window, CANCEL_HOTKEY);
                detach::<Overlay>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
        WM_PAINT => {
            let mut damage = PaintRegion::default();
            let update = damage.update(window);
            let mut paint = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(window, &mut paint) };
            overlay.paint(dc, update.unwrap_or(std::slice::from_ref(&paint.rcPaint)));
            unsafe { EndPaint(window, &paint) };
            0
        }
        WM_MOUSEMOVE => {
            overlay.track_mouse(lparam);
            overlay.refresh(window);
            0
        }
        WM_MOUSEWHEEL => {
            if overlay.mode == super::Mode::Select && overlay.press.is_none() {
                overlay.track_screen(mouse_point(lparam));
                overlay.scroll((wparam >> 16) as i16 as i32);
                overlay.refresh(window);
            }
            0
        }
        WM_LBUTTONDOWN | toast_click::DOWN => {
            if message == toast_click::DOWN {
                overlay.track_screen(POINT {
                    x: wparam as i32,
                    y: lparam as i32,
                });
                overlay.press_here();
            } else {
                overlay.begin_press(lparam);
            }
            overlay.refresh(window);
            // Calling SetCapture twice on the same HWND can synchronously
            // send WM_CAPTURECHANGED and clear the press we just recorded.
            if unsafe { GetCapture() } != window {
                unsafe { SetCapture(window) };
            }
            0
        }
        WM_LBUTTONUP | toast_click::UP => {
            if message == toast_click::UP {
                overlay.track_screen(POINT {
                    x: wparam as i32,
                    y: lparam as i32,
                });
            } else {
                overlay.track_mouse(lparam);
            }
            let selection = if overlay.press.is_some() {
                overlay.selection()
            } else {
                None
            };
            overlay.press = None;
            if (selection.is_some() || overlay.shell_hosts.is_empty())
                && unsafe { GetCapture() } == window
            {
                unsafe { ReleaseCapture() };
            }
            if let Some(selection) = selection {
                finish(window, selection);
            } else {
                overlay.refresh(window);
            }
            0
        }
        WM_CAPTURECHANGED => {
            if overlay.press.take().is_some() {
                overlay.refresh(window);
            }
            0
        }
        WM_KEYDOWN if wparam == PAGE && lparam & (1 << 30) == 0 => {
            if overlay.press.is_none() {
                let next = match overlay.mode {
                    super::Mode::Select => super::Mode::Scroll { auto: true },
                    _ => super::Mode::Select,
                };
                // Freeze again after pins change visibility: the selection
                // preview and hit targets must match what will be captured.
                unsafe {
                    DestroyWindow(window);
                    windows_sys::Win32::Graphics::Dwm::DwmFlush();
                }
                if let Err(message) = super::start(None, next) {
                    super::show_error("Không chuyển được chế độ chụp", &message);
                }
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if matches!(wparam, ESCAPE | ENTER | SPACE) => {
            handle_key(window, overlay, wparam);
            0
        }
        WM_HOTKEY if wparam == CANCEL_HOTKEY as usize => {
            handle_key(window, overlay, ESCAPE);
            0
        }
        WM_ACTIVATE
            if wparam & 0xffff != WA_INACTIVE as usize && !overlay.shell_hosts.is_empty() =>
        {
            if unsafe { GetCapture() }.is_null() {
                unsafe { SetCapture(window) };
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_ACTIVATE if wparam & 0xffff == WA_INACTIVE as usize => {
            if overlay.pending_targets.is_none() && overlay.pending_toasts.is_none() {
                overlay.last_key = key_down();
                unsafe { SetTimer(window, TIMER, 25, None) };
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_TIMER if wparam == TIMER => {
            // Shell may receive WM_MOUSEMOVE even though the click hook still
            // gives us accurate screen coordinates. Only bridge missing moves
            // while capturing a desktop with a live banner.
            let mut changed = false;
            if !overlay.shell_hosts.is_empty() {
                let mut point = POINT::default();
                if unsafe { GetPhysicalCursorPos(&mut point) } != 0 {
                    changed = overlay.sync_shell_pointer(point);
                }
            }
            if let Some(receive) = &overlay.pending_targets {
                match receive.try_recv() {
                    Ok(targets) => {
                        overlay.targets = targets;
                        overlay.pending_targets = None;
                        changed = true;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => overlay.pending_targets = None,
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            if let Some(cards) = overlay
                .pending_toasts
                .as_ref()
                .and_then(|pending| pending.poll())
            {
                overlay.pending_toasts = None;
                if !cards.is_empty() {
                    super::snap::add_shell_cards(&mut overlay.windows, cards, true);
                    overlay.wheel = Wheel::default();
                    changed = true;
                }
            }
            if changed {
                overlay.refresh(window);
            }
            let foreground = unsafe { GetForegroundWindow() } == window;
            let key = key_down();
            let new_key = key.filter(|_| key != overlay.last_key);
            overlay.last_key = key;
            if foreground
                && overlay.shell_hosts.is_empty()
                && overlay.pending_targets.is_none()
                && overlay.pending_toasts.is_none()
            {
                unsafe { KillTimer(window, TIMER) };
            } else if let Some(key) = new_key.filter(|_| !foreground) {
                handle_key(window, overlay, key);
            }
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

#[repr(C)]
struct PaintRegion {
    // A paint bounding rectangle can span the desktop when only the guides moved.
    header: RGNDATAHEADER,
    rects: [RECT; 128],
}

impl Default for PaintRegion {
    fn default() -> Self {
        Self {
            header: RGNDATAHEADER::default(),
            rects: [RECT::default(); 128],
        }
    }
}

impl PaintRegion {
    fn update(&mut self, window: HWND) -> Option<&[RECT]> {
        let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        if region.is_null() {
            return None;
        }
        let rectangles = if unsafe { GetUpdateRgn(window, region, 0) } == RGN_ERROR {
            None
        } else {
            self.read(region)
        };
        unsafe { DeleteObject(region) };
        rectangles
    }

    fn read(&mut self, region: HRGN) -> Option<&[RECT]> {
        let read =
            unsafe { GetRegionData(region, size_of::<Self>() as u32, (self as *mut Self).cast()) };
        if read == 0 {
            return None;
        }
        self.rects.get(..self.header.nCount as usize)
    }
}

impl Visuals {
    fn changes(self, previous: Self, canvas: Bounds, mut damage: impl FnMut(Bounds)) {
        let mut invalidate = |bounds: Bounds| {
            let bounds = canvas.intersect(bounds);
            if bounds.area() > 0 {
                damage(bounds);
            }
        };
        if self.pointer.y != previous.pointer.y {
            for y in [previous.pointer.y, self.pointer.y] {
                invalidate(Bounds::xywh(0, y, canvas.width(), 1));
            }
        }
        if self.pointer.x != previous.pointer.x {
            for x in [previous.pointer.x, self.pointer.x] {
                invalidate(Bounds::xywh(x, 0, 1, canvas.height()));
            }
        }

        let bounds = self
            .selection
            .map(|selection| selection.bounds)
            .unwrap_or_default();
        let old_bounds = previous
            .selection
            .map(|selection| selection.bounds)
            .unwrap_or_default();
        if bounds != old_bounds {
            for rect in bounds
                .outside(old_bounds)
                .into_iter()
                .chain(old_bounds.outside(bounds))
            {
                invalidate(rect);
            }
        }
        let accents = self
            .selection
            .map(SelectionVisual::accents)
            .unwrap_or_default();
        let old_accents = previous
            .selection
            .map(SelectionVisual::accents)
            .unwrap_or_default();
        for (new, old) in accents.into_iter().zip(old_accents) {
            if new != old {
                invalidate(old);
                invalidate(new);
            }
        }

        let size_plate = self.selection.map(|selection| selection.size_plate);
        let old_size_plate = previous.selection.map(|selection| selection.size_plate);
        let size_changed =
            bounds.width() != old_bounds.width() || bounds.height() != old_bounds.height();
        let mouse_moved =
            self.pointer.x != previous.pointer.x || self.pointer.y != previous.pointer.y;
        for (new, old, content_changed) in [
            (size_plate, old_size_plate, size_changed),
            (self.hint, previous.hint, false),
            (self.loupe, previous.loupe, mouse_moved),
        ] {
            if new != old || content_changed {
                if let Some(plate) = old {
                    invalidate(plate.bounds);
                }
                if let Some(plate) = new.filter(|&plate| Some(plate) != old) {
                    invalidate(plate.bounds);
                }
            }
        }
    }
}

impl SelectionVisual {
    fn place_by_toast(&mut self, host: Bounds, monitor: Monitor) {
        // Shell draws above topmost windows. Keep the inner edge of our
        // stroke flush with the crop; the dark gap used to look like padding.
        let d = |n| scale(n, monitor.dpi);
        let stroke = d(2);
        let card = self.bounds;
        self.outline = Bounds {
            left: card.left - stroke,
            top: card.top - stroke,
            right: card.right + stroke,
            bottom: card.bottom + stroke,
        }
        .intersect(monitor.bounds);

        // Keep the small dimension label outside the shell stack. The card
        // itself is already visible, so no second image is needed.
        let screen = monitor.bounds;
        let gap = d(6);
        let label = self.size_plate.bounds;
        let (w, h) = (label.width(), label.height());
        let x = label.left;
        let y = card.top.clamp(screen.top, screen.bottom - h);
        let candidates = [
            (x, card.top - gap - h),
            (host.left.min(card.left) - gap - w, y),
            (host.right.max(card.right) + gap, y),
            (x, host.top.min(card.top) - gap - h),
            (x, host.bottom.max(card.bottom) + gap),
        ];
        if let Some(rect) = candidates
            .into_iter()
            .map(|(x, y)| Bounds::xywh(x, y, w, h))
            .find(|&r| r.intersect(screen) == r && r.intersect(host).area() == 0)
        {
            self.size_plate.bounds = rect;
        }
    }

    fn accents(self) -> [Bounds; 8] {
        let [top, bottom, left, right] = frame_edges(self.outline, scale(2, self.size_plate.dpi));
        let [top_left, bottom_left, top_right, bottom_right] = self.handles;
        [
            top,
            bottom,
            left,
            right,
            top_left,
            bottom_left,
            top_right,
            bottom_right,
        ]
    }
}

fn key_down() -> Option<usize> {
    [ESCAPE, ENTER, SPACE]
        .into_iter()
        .find(|&key| unsafe { GetAsyncKeyState(key as i32) } < 0)
}

fn handle_key(window: HWND, overlay: &mut Overlay, key: usize) {
    match key {
        ESCAPE => {
            unsafe { DestroyWindow(window) };
        }
        ENTER => finish(window, overlay.frozen.bounds()),
        SPACE => {
            overlay.track_screen(cursor());
            finish(
                window,
                overlay.window_target().unwrap_or(overlay.frozen.bounds()),
            );
        }
        _ => {}
    }
}

fn finish(window: HWND, selection: Bounds) {
    let Some(overlay) = (unsafe { state::<Overlay>(window).as_mut() }) else {
        return;
    };
    let selection = selection.intersect(overlay.frozen.bounds());
    let mode = overlay.mode;
    let pins = overlay.pins.take();
    let bounds = selection.offset(overlay.desktop.left, overlay.desktop.top);
    let valid = selection.width() >= MINIMUM_SELECTION && selection.height() >= MINIMUM_SELECTION;
    let result = (valid && mode == super::Mode::Select).then(|| overlay.frozen.crop(selection));
    unsafe { DestroyWindow(window) };
    if !valid {
        return;
    }
    let name = super::capture_name(bounds);
    if let Some(result) = result {
        super::LAST_REGION.set(Some(bounds));
        super::publish(result, name);
    } else if let super::Mode::Scroll { auto } = mode {
        unsafe {
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
        }
        if let Err(error) = super::scroll::start(bounds, auto, name, pins.unwrap_or_default()) {
            super::show_error("Không thể chụp cuộn", &error);
        }
    }
}

impl Overlay {
    fn begin_press(&mut self, lparam: LPARAM) {
        self.track_mouse(lparam);
        self.press_here();
    }

    fn press_here(&mut self) {
        self.press = Some(Press {
            anchor: self.pointer,
            snapped: self.snap_target(),
            dragged: false,
        });
    }

    fn track_mouse(&mut self, lparam: LPARAM) {
        if self.frozen.width > i16::MAX as i32 || self.frozen.height > i16::MAX as i32 {
            self.track_screen(cursor());
        } else {
            // The per-monitor-aware overlay's client coordinates already index the frozen pixels.
            self.track(mouse_point(lparam));
        }
    }

    fn track_screen(&mut self, position: POINT) {
        self.track(POINT {
            x: position.x - self.desktop.left,
            y: position.y - self.desktop.top,
        });
    }

    fn sync_shell_pointer(&mut self, screen: POINT) -> bool {
        let local = POINT {
            x: screen.x - self.desktop.left,
            y: screen.y - self.desktop.top,
        };
        if self.pointer.x == local.x && self.pointer.y == local.y {
            return false;
        }
        if !self
            .shell_hosts
            .iter()
            .any(|host| host.contains(local) || host.contains(self.pointer))
        {
            return false;
        }
        self.track(local);
        true
    }

    fn track(&mut self, POINT { x, y }: POINT) {
        self.pointer = POINT {
            x: x.clamp(0, self.frozen.width - 1),
            y: y.clamp(0, self.frozen.height - 1),
        };
        self.wheel.moved(self.pointer);
        self.edge_pointer = POINT {
            x: x.clamp(0, self.frozen.width),
            y: y.clamp(0, self.frozen.height),
        };
        if let Some(press) = &mut self.press {
            press.dragged |=
                (x - press.anchor.x).abs() + (y - press.anchor.y).abs() > DRAG_THRESHOLD;
        }
    }

    fn front(&self) -> Option<Window> {
        self.windows
            .iter()
            .copied()
            .find(|window| window.bounds.contains(self.pointer))
    }

    fn window_target(&self) -> Option<Bounds> {
        self.front().map(|w| w.bounds)
    }

    fn snap_target(&self) -> Option<Bounds> {
        self.wheel
            .selected()
            .or_else(|| self.targets.pick(self.pointer, self.front()))
    }

    fn scroll(&mut self, delta: i32) {
        let at = self.pointer;
        let monitor = self.monitor().bounds;
        self.wheel.turn(delta, at, || {
            self.targets
                .levels(at, &self.windows, monitor, self.frozen.bounds())
        });
    }

    fn selection(&self) -> Option<Bounds> {
        let Some(press) = &self.press else {
            return self.snap_target();
        };
        if !press.dragged {
            return press.snapped;
        }
        let (a, b) = (press.anchor, self.edge_pointer);
        Some(Bounds {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        })
    }

    fn monitor(&self) -> Monitor {
        self.monitors
            .iter()
            .copied()
            .min_by_key(|monitor| {
                let bounds = monitor.bounds;
                let x = i64::from(
                    (bounds.left - self.pointer.x)
                        .max(self.pointer.x - bounds.right + 1)
                        .max(0),
                );
                let y = i64::from(
                    (bounds.top - self.pointer.y)
                        .max(self.pointer.y - bounds.bottom + 1)
                        .max(0),
                );
                x * x + y * y
            })
            .unwrap_or(Monitor {
                bounds: self.frozen.bounds(),
                dpi: 96,
            })
    }

    fn layout(&self) -> Visuals {
        let monitor = self.monitor();
        let mut visuals = Visuals {
            pointer: self.pointer,
            selection: self
                .selection()
                .filter(|selection| selection.area() > 0)
                .map(|selection| self.layout_selection(selection, monitor)),
            hint: if self.press.is_none() {
                layout_hint(monitor)
            } else {
                None
            },
            loupe: layout_loupe(self.pointer, monitor),
        };
        if let Some(selection) = &mut visuals.selection
            && self.press.as_ref().is_none_or(|p| !p.dragged)
            && let Some(&host) = self
                .shell_hosts
                .iter()
                .find(|r| r.intersect(selection.bounds).area() > 0)
            && self
                .windows
                .iter()
                .any(|w| w.is_notification(selection.bounds))
        {
            selection.place_by_toast(host, monitor);
            visuals.loupe = None;
            visuals.hint = visuals
                .hint
                .filter(|hint| selection.size_plate.bounds.intersect(hint.bounds).area() == 0);
        }
        visuals
    }

    fn refresh(&mut self, window: HWND) {
        let next = self.layout();
        let previous = std::mem::replace(&mut self.visuals, next);
        next.changes(previous, self.frozen.bounds(), |bounds| {
            unsafe { InvalidateRect(window, &bounds.native(), 0) };
        });
    }

    fn paint(&self, dc: HDC, damage: &[RECT]) {
        if damage.is_empty() {
            return;
        }
        let selection = self.visuals.selection;
        let bright = selection
            .map(|selection| selection.bounds)
            .unwrap_or_default();
        let brush = unsafe { CreateSolidBrush(DIM_COLOR) };
        for &rect in damage {
            let clip = self.frozen.bounds().intersect(rect.into());
            if clip.area() == 0 {
                continue;
            }
            for dim in clip.outside(bright) {
                if dim.area() != 0 {
                    shade(dc, &self.frozen, dim, brush);
                }
            }
            blit(dc, &self.frozen, clip.intersect(bright));
        }
        unsafe { DeleteObject(brush) };

        self.draw_guides(dc);
        if let Some(selection) = selection {
            self.draw_selection(dc, selection);
        }
        if let Some(hint) = self.visuals.hint.filter(|plate| visible(dc, plate.bounds)) {
            self.draw_hint(dc, hint);
        }
        if let Some(loupe) = self.visuals.loupe.filter(|plate| visible(dc, plate.bounds)) {
            self.draw_loupe(dc, loupe);
        }
    }

    fn draw_guides(&self, dc: HDC) {
        let width = self.frozen.width;
        let height = self.frozen.height;
        let POINT { x, y } = self.visuals.pointer;
        let ink = color(0xece3da);
        stroke(
            dc,
            &[POINT { x: 0, y }, POINT { x: width, y }],
            ink,
            1,
            PS_DOT,
        );
        stroke(
            dc,
            &[POINT { x, y: 0 }, POINT { x, y: height }],
            ink,
            1,
            PS_DOT,
        );
    }

    fn layout_selection(&self, selection: Bounds, monitor: Monitor) -> SelectionVisual {
        let d = |value| scale(value, monitor.dpi);
        let mut handles = [Bounds::default(); 4];
        if self.press.as_ref().is_some_and(|press| press.dragged) {
            for (column, x) in [selection.left, selection.right].into_iter().enumerate() {
                for (row, y) in [selection.top, selection.bottom].into_iter().enumerate() {
                    handles[column * 2 + row] = Bounds::xywh(x - d(3), y - d(3), d(6), d(6));
                }
            }
        }
        let bounds = monitor.bounds;
        let width = d(106).min(bounds.width());
        let height = d(26).min(bounds.height());
        let x = selection.left.clamp(bounds.left, bounds.right - width);
        let above = selection.top - height - d(6);
        let y = if above >= bounds.top {
            above
        } else {
            selection.bottom + d(6)
        }
        .clamp(bounds.top, bounds.bottom - height);
        SelectionVisual {
            bounds: selection,
            outline: selection,
            size_plate: Plate {
                bounds: Bounds::xywh(x, y, width, height),
                dpi: monitor.dpi,
            },
            handles,
        }
    }

    fn draw_selection(&self, dc: HDC, selection: SelectionVisual) {
        for rect in selection.accents() {
            fill(dc, rect, ACCENT);
        }
        let plate = selection.size_plate.bounds;
        if !visible(dc, plate) {
            return;
        }
        let d = |value| scale(value, selection.size_plate.dpi);
        rounded(dc, plate, d(7), self.theme.window, self.theme.line);
        label(
            dc,
            plate,
            &format!(
                "{} × {}",
                selection.bounds.width(),
                selection.bounds.height()
            ),
            d(12),
            true,
            self.theme.text,
            DT_CENTER,
        );
    }

    fn draw_hint(&self, dc: HDC, plate: Plate) {
        let d = |value| scale(value, plate.dpi);
        let Bounds {
            left: x, top: y, ..
        } = plate.bounds;
        let width = plate.bounds.width();
        rounded(dc, plate.bounds, d(12), self.theme.window, self.theme.line);
        label(
            dc,
            Bounds::xywh(x + d(14), y + d(8), width - d(28), d(24)),
            match self.mode {
                super::Mode::Scroll { auto: true } => "Toàn trang · Kéo chọn vùng nội dung cuộn",
                super::Mode::Scroll { auto: false } => "Cuộn tay · Kéo chọn phần nội dung cần chụp",
                _ => "Bấm để chụp · Kéo để chọn vùng",
            },
            d(15),
            true,
            self.theme.text,
            DT_CENTER,
        );
        label(
            dc,
            Bounds::xywh(x + d(14), y + d(34), width - d(28), d(21)),
            match self.mode {
                super::Mode::Scroll { auto: true } => {
                    "Tự về đầu rồi chụp đến cuối · S chụp thường · Esc hủy"
                }
                super::Mode::Scroll { auto: false } => {
                    "Tránh thanh công cụ · Sau khi chọn: Enter hoàn tất · Esc hủy"
                }
                _ => "S chụp toàn trang · Space cửa sổ · Enter toàn màn hình · Esc hủy",
            },
            d(12),
            false,
            self.theme.muted,
            DT_CENTER,
        );
    }

    fn draw_loupe(&self, dc: HDC, plate: Plate) {
        let d = |value| scale(value, plate.dpi);
        let zoom = d(7);
        let preview = LOUPE_RADIUS * 2 * zoom;
        let plate = plate.bounds;
        let Bounds {
            left: x, top: y, ..
        } = plate;
        let width = plate.width();
        rounded(dc, plate, d(12), self.theme.window, self.theme.line);

        let pointer = self.visuals.pointer;
        let lens = Bounds::xywh(x + (width - preview) / 2, y + d(9), preview, preview);
        let sample = Bounds::xywh(
            pointer.x - LOUPE_RADIUS,
            pointer.y - LOUPE_RADIUS,
            LOUPE_RADIUS * 2,
            LOUPE_RADIUS * 2,
        );
        let source = self.frozen.bounds().intersect(sample);
        fill(dc, lens, DIM_COLOR);
        let destination = Bounds::xywh(
            lens.left + (source.left - sample.left) * zoom,
            lens.top + (source.top - sample.top) * zoom,
            source.width() * zoom,
            source.height() * zoom,
        );
        unsafe {
            let mode = SetStretchBltMode(dc, COLORONCOLOR);
            StretchBlt(
                dc,
                destination.left,
                destination.top,
                destination.width(),
                destination.height(),
                self.frozen.dc,
                source.left,
                source.top,
                source.width(),
                source.height(),
                SRCCOPY,
            );
            SetStretchBltMode(dc, mode);
        }
        let center = POINT {
            x: lens.left + LOUPE_RADIUS * zoom,
            y: lens.top + LOUPE_RADIUS * zoom,
        };
        stroke(
            dc,
            &[
                POINT {
                    x: lens.left,
                    y: center.y,
                },
                POINT {
                    x: lens.right,
                    y: center.y,
                },
            ],
            color(0xf7eee5),
            1,
            PS_DOT,
        );
        stroke(
            dc,
            &[
                POINT {
                    x: center.x,
                    y: lens.top,
                },
                POINT {
                    x: center.x,
                    y: lens.bottom,
                },
            ],
            color(0xf7eee5),
            1,
            PS_DOT,
        );
        frame(
            dc,
            Bounds::xywh(center.x, center.y, zoom, zoom),
            ACCENT,
            d(1),
        );
        let [r, g, b] = self.frozen.rgb(pointer);
        let text = format!(
            "{}, {}   #{r:02X}{g:02X}{b:02X}",
            pointer.x + self.desktop.left,
            pointer.y + self.desktop.top
        );
        label(
            dc,
            Bounds::xywh(x + d(10), lens.bottom + d(3), width - d(33), d(23)),
            &text,
            d(11),
            false,
            self.theme.text,
            DT_LEFT,
        );
        let swatch = Bounds::xywh(plate.right - d(21), lens.bottom + d(10), d(11), d(11));
        fill(dc, swatch, color(u32::from_be_bytes([0, r, g, b])));
        frame(dc, swatch, self.theme.line, 1);
    }
}

fn layout_hint(monitor: Monitor) -> Option<Plate> {
    let d = |value| scale(value, monitor.dpi);
    let width = d(452).min(monitor.bounds.width() - d(20));
    if width < d(180) || monitor.bounds.height() < d(90) {
        return None;
    }
    let x = monitor.bounds.left + (monitor.bounds.width() - width) / 2;
    let y = monitor.bounds.top + d(18);
    Some(Plate {
        bounds: Bounds::xywh(x, y, width, d(66)),
        dpi: monitor.dpi,
    })
}

fn layout_loupe(pointer: POINT, monitor: Monitor) -> Option<Plate> {
    let d = |value| scale(value, monitor.dpi);
    let preview = LOUPE_RADIUS * 2 * d(7);
    let width = (preview + d(20)).max(d(154));
    let height = preview + d(39);
    let bounds = monitor.bounds;
    if width + 2 * d(7) > bounds.width() || height + 2 * d(7) > bounds.height() {
        return None;
    }
    let beside = |position: i32, size: i32, left: i32, right: i32| {
        let margin = d(7);
        let offset = d(22);
        (if position + offset + size + margin <= right {
            position + offset
        } else {
            position - offset - size
        })
        .clamp(left + margin, right - size - margin)
    };
    let x = beside(pointer.x, width, bounds.left, bounds.right);
    let y = beside(pointer.y, height, bounds.top, bounds.bottom);
    Some(Plate {
        bounds: Bounds::xywh(x, y, width, height),
        dpi: monitor.dpi,
    })
}

fn visible(dc: HDC, bounds: Bounds) -> bool {
    unsafe { RectVisible(dc, &bounds.native()) != 0 }
}

fn shade(dc: HDC, source: &Surface, bounds: Bounds, brush: HBRUSH) {
    // Compose only the damaged background while keeping the captured pixels untouched.
    let composed = unsafe {
        FillRect(dc, &bounds.native(), brush) != 0
            && AlphaBlend(
                dc,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                source.dc,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 94,
                    ..Default::default()
                },
            ) != 0
    };
    if !composed {
        blit(dc, source, bounds);
    }
}

fn blit(dc: HDC, source: &Surface, bounds: Bounds) {
    if bounds.area() != 0 {
        unsafe {
            BitBlt(
                dc,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                source.dc,
                bounds.left,
                bounds.top,
                SRCCOPY,
            )
        };
    }
}

fn monitors_on(desktop: Bounds) -> Vec<Monitor> {
    let mut monitors = Vec::<Monitor>::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(enum_monitor),
            (&mut monitors as *mut Vec<Monitor>) as isize,
        );
    }
    for monitor in &mut monitors {
        monitor.bounds = surface_bounds(desktop, monitor.bounds);
    }
    monitors.retain(|monitor| monitor.bounds.area() > 0);
    monitors
}

unsafe extern "system" fn enum_monitor(
    monitor: HMONITOR,
    _: HDC,
    rect: *mut RECT,
    context: LPARAM,
) -> i32 {
    unsafe { &mut *(context as *mut Vec<Monitor>) }.push(Monitor {
        bounds: unsafe { *rect }.into(),
        dpi: dpi_for_monitor(monitor),
    });
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn mixed_dpi_overlay() -> Overlay {
        let desktop = Bounds::xywh(-160, -90, 400, 250);
        let displays = [
            (Bounds::xywh(-160, -90, 160, 180), 144),
            (Bounds::xywh(0, 0, 240, 160), 96),
        ];
        let monitors = displays
            .into_iter()
            .map(|(bounds, dpi)| Monitor {
                bounds: surface_bounds(desktop, bounds),
                dpi,
            })
            .collect();
        let pixels = RgbaImage::from_fn(400, 250, |x, y| {
            Rgba([x as u8, y as u8, (x + y) as u8, 255])
        });
        Overlay {
            mode: crate::capture::Mode::Select,
            pins: None,
            desktop,
            frozen: Surface::from_image(&pixels).unwrap(),
            monitors,
            windows: vec![Window::mock(surface_bounds(
                desktop,
                Bounds::xywh(-175, -95, 90, 80),
            ))],
            targets: Targets::default(),
            wheel: Wheel::default(),
            pending_targets: None,
            pending_toasts: None,
            shell_hosts: Vec::new(),
            theme: Theme {
                window: 0,
                panel: 0,
                text: 0,
                muted: 0,
                line: 0,
                accent: 0,
            },
            pointer: POINT::default(),
            edge_pointer: POINT::default(),
            press: None,
            last_key: None,
            visuals: Visuals::default(),
        }
    }

    fn mouse_message(x: i16, y: i16) -> LPARAM {
        (u32::from(x as u16) | (u32::from(y as u16) << 16)) as LPARAM
    }

    #[test]
    fn phone_link_hover_matches_click_and_keeps_readouts_clear_of_stacked_cards() {
        let mut overlay = mixed_dpi_overlay();
        overlay.desktop = Bounds::xywh(-1440, -100, 1440, 900);
        overlay.frozen = Surface::new(1440, 900).unwrap();
        let screen = overlay.frozen.bounds();
        for dpi in [96, 120, 144, 192] {
            let d = |n| scale(n, dpi);
            overlay.monitors = vec![Monitor {
                bounds: screen,
                dpi,
            }];
            let host = Bounds::xywh(1440 - d(396), 900 - d(395), d(396), d(347));
            let upper = Bounds::xywh(host.left + d(16), host.top + d(30), d(364), d(145));
            let lower = upper.offset(0, d(159));
            overlay.shell_hosts = vec![host];
            overlay.windows.clear();
            super::super::snap::add_shell_cards(&mut overlay.windows, vec![upper, lower], true);
            for card in [lower, upper] {
                let point = POINT {
                    x: card.right - d(12) + overlay.desktop.left,
                    y: card.top + d(21) + overlay.desktop.top,
                };
                assert!(overlay.sync_shell_pointer(point));
                assert!(!overlay.sync_shell_pointer(point));
                let visuals = overlay.layout();
                let target = visuals.selection.unwrap();
                assert_eq!(target.bounds, card);
                let [top, bottom, left, right, ..] = target.accents();
                assert_eq!((top.bottom, bottom.top), (card.top, card.bottom));
                assert_eq!((left.right, right.left), (card.left, card.right));
                assert!(visuals.loupe.is_none());
                let size = target.size_plate.bounds;
                assert_eq!(size.width(), d(106));
                assert_eq!(size.intersect(host).area(), 0);
                assert_eq!(size.intersect(screen), size);
                overlay.track_screen(point);
                overlay.press_here();
                assert_eq!(overlay.selection(), Some(target.bounds));
                overlay.press = None;
            }
            assert!(overlay.sync_shell_pointer(POINT { x: -1410, y: 50 }));
            assert!(overlay.selection().is_none());
            assert!(!overlay.sync_shell_pointer(POINT { x: -1370, y: 50 }));
        }
    }

    #[test]
    fn shell_hover_repaints_when_exact_bounds_arrive_without_pointer_movement() {
        let mut overlay = mixed_dpi_overlay();
        let frame = overlay.frozen.bounds();
        overlay.monitors = vec![Monitor {
            bounds: frame,
            dpi: 96,
        }];
        overlay.shell_hosts = vec![Bounds::xywh(200, 90, 200, 160)];
        let estimate = Bounds::xywh(206, 120, 181, 117);
        let exact = Bounds::xywh(206, 136, 181, 101);
        super::super::snap::add_shell_cards(&mut overlay.windows, vec![estimate], false);
        overlay.track(POINT { x: 30, y: 170 });
        let incremental = Surface::new(frame.width(), frame.height()).unwrap();
        let full = Surface::new(frame.width(), frame.height()).unwrap();
        overlay.visuals = overlay.layout();
        overlay.paint(incremental.dc, &[frame.native()]);
        check_paint(&mut overlay, &incremental, &full, "enter toast", |o| {
            assert!(o.sync_shell_pointer(POINT { x: 120, y: 90 }));
        });
        assert_eq!(overlay.visuals.selection.unwrap().bounds, estimate);
        check_paint(&mut overlay, &incremental, &full, "exact toast", |o| {
            super::super::snap::add_shell_cards(&mut o.windows, vec![exact], true);
        });
        let selection = overlay.visuals.selection.unwrap();
        assert_eq!(selection.bounds, exact);
        assert!(overlay.visuals.loupe.is_none());
        assert_eq!(selection.size_plate.bounds.width(), 106);
        check_paint(&mut overlay, &incremental, &full, "move on toast", |o| {
            assert!(o.sync_shell_pointer(POINT { x: 165, y: 90 }));
        });
        check_paint(&mut overlay, &incremental, &full, "leave toast", |o| {
            assert!(o.sync_shell_pointer(POINT { x: -130, y: 80 }));
        });
        assert!(overlay.visuals.loupe.is_some());
    }

    #[test]
    fn popup_restores_only_its_screen_area_on_a_negative_origin_desktop() {
        let desktop = Bounds::xywh(-20, -30, 12, 10);
        let area = Bounds::xywh(-18, -27, 6, 4);
        let background = RgbaImage::from_pixel(12, 10, Rgba([15, 38, 50, 255]));
        let menu = RgbaImage::from_pixel(6, 4, Rgba([207, 220, 240, 255]));
        let target = Menu {
            bounds: surface_bounds(desktop, area),
            dpi: None,
        };
        let popup = |desktop| PopupImage {
            menu: target,
            desktop,
            area,
            pixels: Surface::from_image(&menu).unwrap(),
        };
        let mut frame = Frame {
            menus: Vec::new(),
            desktop,
            frozen: Surface::from_image(&background).unwrap(),
        };
        popup(desktop.offset(1, 0)).restore(&mut frame);
        assert_eq!(frame.frozen.crop(frame.frozen.bounds()), background);
        popup(desktop).restore(&mut frame);
        let mut expected = background;
        image::imageops::replace(&mut expected, &menu, 2, 3);
        assert_eq!(frame.frozen.crop(frame.frozen.bounds()), expected);
        assert_eq!(frame.menus, vec![target]);
    }

    #[test]
    fn region_crossing_dpi_boundary_keeps_original_pixels() {
        let mut overlay = mixed_dpi_overlay();
        overlay.track_screen(POINT { x: -37, y: 35 });
        assert_eq!((overlay.pointer.x, overlay.pointer.y), (123, 125));
        assert_eq!(overlay.monitor().dpi, 144);
        assert_eq!(overlay.monitor().bounds, Bounds::xywh(0, 0, 160, 180));
        assert_eq!(scale(12, overlay.monitor().dpi), 18);

        overlay.begin_press(mouse_message(123, 125));
        overlay.track_mouse(mouse_message(189, 148));
        assert_eq!(overlay.monitor().dpi, 96);
        assert_eq!(overlay.monitor().bounds, Bounds::xywh(160, 90, 240, 160));
        assert_eq!(scale(12, overlay.monitor().dpi), 12);

        let selection = overlay.selection().unwrap();
        assert_eq!(selection, Bounds::xywh(123, 125, 66, 23));
        let image = overlay.frozen.crop(selection);
        assert_eq!(image.dimensions(), (66, 23));
        assert_eq!(*image.get_pixel(0, 0), Rgba([123, 125, 248, 255]));
        assert_eq!(*image.get_pixel(36, 0), Rgba([159, 125, 28, 255]));
        assert_eq!(*image.get_pixel(37, 0), Rgba([160, 125, 29, 255]));
        assert_eq!(*image.get_pixel(65, 22), Rgba([188, 147, 79, 255]));
    }

    #[test]
    fn negative_origin_window_snap_and_reverse_drag_clip_to_surface() {
        let mut overlay = mixed_dpi_overlay();
        overlay.track_screen(POINT { x: -145, y: -73 });
        let snapped = Bounds::xywh(0, 0, 75, 75);
        assert_eq!(overlay.window_target(), Some(snapped));
        overlay.begin_press(mouse_message(15, 17));
        overlay.track_mouse(mouse_message(17, 18));
        assert_eq!(overlay.selection(), Some(snapped));

        overlay.track_mouse(mouse_message(-13, -12));
        assert_eq!((overlay.pointer.x, overlay.pointer.y), (0, 0));
        assert_eq!(overlay.selection(), Some(Bounds::xywh(0, 0, 15, 17)));

        overlay.track_mouse(mouse_message(413, 260));
        assert_eq!((overlay.pointer.x, overlay.pointer.y), (399, 249));
        assert_eq!(overlay.selection(), Some(Bounds::xywh(15, 17, 385, 233)));
    }

    #[test]
    fn incremental_paint_matches_full_redraw_through_snap_and_drag_changes() {
        let mut overlay = mixed_dpi_overlay();
        overlay.monitors = vec![
            Monitor {
                bounds: Bounds::xywh(0, 0, 200, 250),
                dpi: 144,
            },
            Monitor {
                bounds: Bounds::xywh(200, 0, 200, 250),
                dpi: 96,
            },
        ];
        overlay.theme.window = color(0x282220);
        overlay.theme.text = color(0xfbf0e8);
        overlay.theme.muted = color(0xd0b7a9);
        overlay.theme.line = color(0x70594d);

        let frame = overlay.frozen.bounds();
        let incremental = Surface::new(frame.width(), frame.height()).unwrap();
        let full = Surface::new(frame.width(), frame.height()).unwrap();
        overlay.track_mouse(mouse_message(20, 20));
        overlay.visuals = overlay.layout();
        overlay.paint(incremental.dc, &[frame.native()]);

        check_paint(
            &mut overlay,
            &incremental,
            &full,
            "smart target arrival",
            |overlay| {
                overlay.targets.edges = vec![Bounds::xywh(10, 10, 52, 53)];
            },
        );
        check_paint(
            &mut overlay,
            &incremental,
            &full,
            "crossing DPI boundary",
            |overlay| {
                overlay.begin_press(mouse_message(20, 20));
                overlay.track_mouse(mouse_message(207, 125));
            },
        );
        check_paint(
            &mut overlay,
            &incremental,
            &full,
            "horizontal drag",
            |overlay| {
                overlay.track_mouse(mouse_message(210, 125));
            },
        );
        check_paint(
            &mut overlay,
            &incremental,
            &full,
            "narrow reverse drag",
            |overlay| {
                overlay.track_mouse(mouse_message(19, 10));
            },
        );
        check_paint(
            &mut overlay,
            &incremental,
            &full,
            "return to hover",
            |overlay| {
                overlay.press = None;
                overlay.track_mouse(mouse_message(368, 184));
            },
        );

        overlay.layout().changes(overlay.visuals, frame, |_| {
            panic!("unchanged frame was invalidated")
        });
    }

    fn check_paint(
        overlay: &mut Overlay,
        incremental: &Surface,
        full: &Surface,
        name: &str,
        change: impl FnOnce(&mut Overlay),
    ) {
        let previous = overlay.visuals;
        change(overlay);
        overlay.visuals = overlay.layout();
        let frame = overlay.frozen.bounds();
        let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        assert!(!region.is_null());
        overlay.visuals.changes(previous, frame, |rect| unsafe {
            let next = CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom);
            assert!(!next.is_null());
            assert_ne!(CombineRgn(region, region, next, RGN_OR), RGN_ERROR);
            DeleteObject(next);
        });
        let mut buffer = PaintRegion::default();
        let damage = buffer.read(region).unwrap();
        assert!(
            damage
                .iter()
                .map(|&rect| Bounds::from(rect).area())
                .sum::<i64>()
                < frame.area()
        );
        unsafe {
            assert_ne!(SelectClipRgn(incremental.dc, region), RGN_ERROR);
            DeleteObject(region);
        }
        overlay.paint(incremental.dc, damage);
        unsafe { SelectClipRgn(incremental.dc, null_mut()) };
        overlay.paint(full.dc, &[frame.native()]);
        unsafe { GdiFlush() };

        let changed_pixel = incremental
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(full.bytes().as_chunks::<4>().0)
            .position(|(incremental, full)| incremental[..3] != full[..3]);
        if let Some(pixel) = changed_pixel {
            let width = frame.width() as usize;
            panic!(
                "{name}: repaint differs at {}, {}",
                pixel % width,
                pixel / width
            );
        }
    }
}
