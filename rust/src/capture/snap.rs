//! Keep hit testing local to the frozen desktop. No Win32 calls on pointer movement.
use super::native::{Bounds, Surface, scale};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Menu,
    Notification,
    Floating,
    Tray,
    Window,
}

#[derive(Clone, Copy)]
pub(super) struct Window {
    pub bounds: Bounds,
    id: usize,
    kind: Kind,
}

impl Window {
    pub fn is_notification(&self, bounds: Bounds) -> bool {
        self.kind == Kind::Notification && self.bounds == bounds
    }

    pub fn menu(bounds: Bounds) -> Self {
        Self {
            bounds,
            id: 0,
            kind: Kind::Menu,
        }
    }
    #[cfg(test)]
    pub fn mock(bounds: Bounds) -> Self {
        Self {
            bounds,
            id: 1,
            kind: Kind::Window,
        }
    }
}

pub(super) fn surface_bounds(desktop: Bounds, screen_bounds: Bounds) -> Bounds {
    screen_bounds
        .intersect(desktop)
        .offset(-desktop.left, -desktop.top)
}

// WinForms ToolStripDropDown (e.g. AdGuard) is a topmost popup with
// CS_SAVEBITS, not a native #32768 menu. The suffix varies per process.
fn forms_dropdown(class: &str, style: u32, ex: u32) -> bool {
    class.starts_with("WindowsForms")
        && (class.contains(".Window.20808.") || class.contains(".Window.808."))
        && style & (WS_POPUP | WS_CHILD | WS_CAPTION) == WS_POPUP
        && ex & WS_EX_TOPMOST != 0
}

// Chromium uses the same class for main windows, tooltips and menu hosts.
// Only treat a chrome popup as a menu when focused or reported by MENUPOPUPSTART.
fn chrome_menu(hwnd: HWND) -> bool {
    let mut name = [0u16; 48];
    let n = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) } as usize;
    n == "Chrome_WidgetWin_1".len()
        && name[..n - 1]
            .iter()
            .copied()
            .eq("Chrome_WidgetWin_".encode_utf16())
        && unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & (WS_POPUP | WS_CHILD | WS_CAPTION)
            == WS_POPUP
        && unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & (WS_EX_TOPMOST | WS_EX_TOOLWINDOW)
            == (WS_EX_TOPMOST | WS_EX_TOOLWINDOW)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Menu {
    pub bounds: Bounds,
    pub dpi: Option<u32>,
}

impl Menu {
    pub fn record(hwnd: HWND, desktop: Bounds, rect: Bounds) -> Self {
        Self {
            // Keep the unclipped origin. A menu's shadow can extend off-screen.
            bounds: rect.offset(-desktop.left, -desktop.top),
            dpi: chrome_menu(hwnd).then(|| {
                unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.clamp(96, 480)
            }),
        }
    }

    pub fn target(self, frozen: &Surface) -> Bounds {
        let screen = frozen.bounds();
        let rect = self.bounds;
        let Some(dpi) = self.dpi else {
            return rect.intersect(screen);
        };
        // Chromium shadow insets scale with the window DPI. Check for the
        // shadow-to-fill transition before cropping; unshadowed menus keep
        // their full bounds. Run this after the hotkey, outside the Alt hook.
        let inset = scale(12, dpi);
        let inner = Bounds {
            left: rect.left + scale(24, dpi),
            top: rect.top + inset,
            right: rect.right - scale(24, dpi),
            bottom: rect.bottom - scale(36, dpi),
        };
        if !usable(inner) {
            return rect.intersect(screen);
        }
        let edge = |vertical: bool, boundary: i32, sign: i32| {
            let (start, length) = if vertical {
                (inner.top, inner.height())
            } else {
                (inner.left, inner.width())
            };
            let mut best = (0, 0);
            for delta in [0, -1, 1, -2, 2] {
                let a = boundary + delta;
                let mut hits = 0;
                for i in 2..=14 {
                    let b = start + length * i / 16;
                    let pt = |v| {
                        if vertical {
                            POINT { x: v, y: b }
                        } else {
                            POINT { x: b, y: v }
                        }
                    };
                    let inside = pt(a);
                    let outside = pt(a - sign);
                    let further = pt(a + sign);
                    if !screen.contains(outside) || !screen.contains(further) {
                        continue;
                    }
                    let value = frozen.rgb(inside)[1];
                    if value.abs_diff(frozen.rgb(outside)[1]) >= 5
                        && value.abs_diff(frozen.rgb(further)[1]) <= 5
                    {
                        hits += 1;
                    }
                }
                if hits > best.0 {
                    best = (hits, delta);
                }
            }
            (best.0 >= 6).then_some(best.1)
        };
        let sides = [
            edge(true, inner.left, 1),
            edge(false, inner.top, 1),
            edge(true, inner.right - 1, -1),
            edge(false, inner.bottom - 1, -1),
        ];
        if sides.iter().flatten().count() < 2 {
            return rect.intersect(screen);
        }
        let [l, t, r, b] = sides.map(Option::unwrap_or_default);
        Bounds {
            left: inner.left + l,
            top: inner.top + t,
            right: inner.right + r,
            bottom: inner.bottom + b,
        }
        .intersect(screen)
    }
}

pub(crate) fn is_popup(hwnd: HWND) -> bool {
    let mut name = [0u16; 96];
    let n = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) } as usize;
    if name[0] == b'#' as u16 {
        return name[..n].iter().copied().eq("#32768".encode_utf16());
    }
    if name[0] != b'W' as u16
        || !name[..n]
            .iter()
            .copied()
            .take(12)
            .eq("WindowsForms".encode_utf16())
    {
        return false;
    }
    forms_dropdown(
        &String::from_utf16_lossy(&name[..n]),
        unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32,
        unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32,
    )
}

// The shell can destroy the menu chain before WM_HOTKEY reaches us.
// Capture only its geometry here, not the whole window tree in the Alt hook.
pub(crate) fn menu_windows() -> Vec<HWND> {
    let mut found = Vec::new();
    let mut last = std::ptr::null_mut();
    for _ in 0..32 {
        let hwnd =
            unsafe { FindWindowExW(std::ptr::null_mut(), last, w!("#32768"), std::ptr::null()) };
        if hwnd.is_null() || hwnd == last {
            break;
        }
        last = hwnd;
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            found.push(hwnd);
        }
    }
    let foreground = unsafe { GetForegroundWindow() };
    if !foreground.is_null() && chrome_menu(foreground) {
        found.push(foreground);
    }
    found
}

pub(super) fn menu_bounds(desktop: Bounds, popup: HWND) -> Vec<Menu> {
    let mut menus = menu_windows();
    if !popup.is_null() && !menus.contains(&popup) && (is_popup(popup) || chrome_menu(popup)) {
        menus.push(popup);
    }
    menus
        .into_iter()
        .filter_map(|w| {
            let rect = visible_rect(w)?;
            usable(rect.intersect(desktop)).then(|| Menu::record(w, desktop, rect))
        })
        .collect()
}

fn usable(b: Bounds) -> bool {
    b.width() >= 12 && b.height() >= 12
}

fn visible_rect(hwnd: HWND) -> Option<Bounds> {
    let mut rect = RECT::default();
    unsafe {
        (IsWindowVisible(hwnd) != 0 && GetWindowRect(hwnd, &mut rect) != 0).then(|| rect.into())
    }
}

pub(super) fn windows_on(desktop: Bounds, menus: Vec<Menu>, frozen: &Surface) -> Vec<Window> {
    let mut windows: Vec<_> = menus
        .into_iter()
        .map(|menu| menu.target(frozen))
        .filter(|&b| usable(b))
        .map(Window::menu)
        .collect();
    let mut ctx = (desktop, &mut windows);
    unsafe {
        EnumWindows(
            Some(enum_window),
            (&mut ctx as *mut (Bounds, &mut Vec<Window>)) as isize,
        )
    };
    windows
}

// Pixel evidence also works after a notification host has been dismissed.
// Preserve the order of real menus, the tray, and smaller overlapping popups.
pub(super) fn add_cards(windows: &mut Vec<Window>, cards: Vec<Bounds>) {
    for bounds in cards {
        let index = windows
            .iter()
            .position(|w| {
                !matches!(w.kind, Kind::Menu | Kind::Tray)
                    && w.bounds.intersect(bounds).area() > 0
                    && (w.kind == Kind::Window || w.bounds.intersect(bounds) == bounds)
            })
            .unwrap_or(windows.len());
        if windows
            .get(index)
            .is_some_and(|w| w.kind == Kind::Notification && w.bounds == bounds)
        {
            continue;
        }
        windows.insert(
            index,
            Window {
                bounds,
                id: 0,
                kind: Kind::Notification,
            },
        );
    }
}

// A verified shell rectangle takes precedence over approximate image edges
// and controls below the transparent host. Context menus still take priority.
pub(super) fn add_shell_cards(windows: &mut Vec<Window>, cards: Vec<Bounds>, exact: bool) {
    for bounds in cards {
        let overlaps = |w: &Window| {
            w.kind == Kind::Notification
                && w.id == 0
                && w.bounds.intersect(bounds).area() * 2 >= w.bounds.area().min(bounds.area())
        };
        if exact {
            windows.retain(|w| !overlaps(w));
        } else if windows.iter().any(overlaps) {
            continue;
        }
        let index = windows.iter().take_while(|w| w.kind == Kind::Menu).count();
        windows.insert(
            index,
            Window {
                bounds,
                id: 0,
                kind: Kind::Notification,
            },
        );
    }
}

fn banner(style: u32, ex: u32, rect: Bounds, dpi: u32) -> bool {
    let dp = |n| super::native::scale(n, dpi);
    style & (WS_POPUP | WS_CAPTION | WS_CHILD) == WS_POPUP
        && ex & WS_EX_TOPMOST != 0
        && ex & (WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW) != 0
        && (dp(132)..=dp(720)).contains(&rect.width())
        && (dp(32)..=dp(540)).contains(&rect.height())
}

unsafe extern "system" fn enum_window(hwnd: HWND, context: LPARAM) -> i32 {
    let (desktop, windows) = unsafe { &mut *(context as *mut (Bounds, &mut Vec<Window>)) };
    if windows.len() >= 192 {
        return 0;
    }
    let Some(rect) = visible_rect(hwnd) else {
        return 1;
    };
    if !usable(rect.intersect(*desktop))
        || unsafe { IsIconic(hwnd) != 0 || hwnd == GetShellWindow() }
    {
        return 1;
    }
    let mut name = [0u16; 96];
    let n = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    let class = String::from_utf16_lossy(&name[..n as usize]);
    let kind = match class.as_str() {
        "Progman"
        | "WorkerW"
        | "SysShadow"
        | "tooltips_class32_shadow"
        | "ScreenShotTool.CaptureOverlay" => return 1,
        "#32768" => return 1, // already captured alongside the pixels
        "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow" => Kind::Tray,
        "ScreenShotTool.CaptureToast" => Kind::Notification,
        "ComboLBox"
        | "tooltips_class32"
        | "SysMonthCal32"
        | "Xaml_WindowedPopupClass"
        | "Microsoft.UI.Content.PopupWindowSiteBridge"
        | "DesktopWindowXamlSource"
        | "Windows.UI.Core.CoreWindow.Popup"
        | "Qt5QWindowPopupDropShadow" => Kind::Floating,
        _ => {
            let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
            let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
            if forms_dropdown(&class, style, ex) {
                Kind::Menu
            } else if ex & WS_EX_TOPMOST != 0
                && banner(
                    style,
                    ex,
                    rect,
                    unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96),
                )
            {
                Kind::Notification
            } else if ex & WS_EX_TRANSPARENT != 0 {
                return 1;
            } else if ex & WS_EX_TOOLWINDOW != 0
                && ex & WS_EX_TOPMOST != 0
                && !matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
                && rect.area() < desktop.area() / 2
            {
                Kind::Floating
            } else {
                Kind::Window
            }
        }
    };
    let mut cloaked = 0u32;
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    } >= 0
        && cloaked != 0
    {
        return 1;
    }
    let mut extended = RECT::default();
    let frame = if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut extended as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    } >= 0
        && usable(extended.into())
    {
        extended.into()
    } else {
        rect
    };
    let bounds = surface_bounds(*desktop, frame);
    if usable(bounds)
        && !(kind == Kind::Menu
            && windows
                .iter()
                .any(|w| w.kind == Kind::Menu && w.bounds == bounds))
    {
        windows.push(Window {
            bounds,
            id: hwnd as usize,
            kind,
        });
    }
    1
}

#[derive(Default)]
pub(super) struct Targets {
    pub edges: Vec<Bounds>,
    children: Vec<(usize, Bounds)>,
}

struct Scan {
    desktop: Bounds,
    owner: Window,
    remaining: usize,
    until: Instant,
    result: Vec<(usize, Bounds)>,
}

unsafe extern "system" fn child(hwnd: HWND, ctx: LPARAM) -> i32 {
    let scan = unsafe { &mut *(ctx as *mut Scan) };
    if scan.remaining == 0 || Instant::now() >= scan.until {
        return 0;
    }
    scan.remaining -= 1;
    let Some(rect) = visible_rect(hwnd) else {
        return 1;
    };
    let root = scan.owner;
    let mut b = surface_bounds(scan.desktop, rect).intersect(root.bounds);
    if !usable(b)
        || b == root.bounds
        || unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT != 0
    {
        return 1;
    }
    // Clip scrolled controls to the visible parent panel.
    let parent = unsafe { GetParent(hwnd) };
    if parent as usize != root.id
        && let Some(parent_rect) = visible_rect(parent)
    {
        b = b.intersect(surface_bounds(scan.desktop, parent_rect));
    }
    if usable(b) {
        scan.result.push((root.id, b));
    }
    1
}

impl Targets {
    pub fn controls(desktop: Bounds, windows: &[Window]) -> Self {
        let mut scan = Scan {
            desktop,
            owner: Window::menu(desktop),
            remaining: 768,
            until: Instant::now() + Duration::from_millis(5),
            result: Vec::new(),
        };
        for (i, owner) in windows.iter().enumerate() {
            if scan.remaining == 0 || Instant::now() >= scan.until {
                break;
            }
            if owner.kind != Kind::Window
                || windows[..i]
                    .iter()
                    .any(|front| front.bounds.intersect(owner.bounds) == owner.bounds)
            {
                continue;
            }
            scan.owner = *owner;
            unsafe {
                EnumChildWindows(
                    owner.id as HWND,
                    Some(child),
                    (&mut scan as *mut Scan) as isize,
                );
            }
        }
        Self {
            children: scan.result,
            edges: Vec::new(),
        }
    }

    pub fn add_edges(&mut self, mut edges: Vec<Bounds>, windows: &[Window]) {
        // The sampled edge often falls just inside a native border. Keep the
        // exact physical extent and avoid two wheel stops for the same control.
        edges.retain(|&edge| {
            !self.children.iter().any(|&(_, b)| {
                near(edge, b)
                    || (b.height() <= 64
                        && b.width() <= 512
                        && edge.left >= b.left - 3
                        && edge.right <= b.right + 3
                        && edge.top >= b.top - 3
                        && edge.bottom <= b.bottom + 3)
            }) && !windows.iter().any(|w| near(edge, w.bounds))
        });
        self.edges = edges;
    }

    fn candidates(&self, at: POINT, front: Option<Window>) -> impl Iterator<Item = Bounds> + '_ {
        let owner = front.map(|w| w.id);
        self.children
            .iter()
            .filter_map(move |&(id, b)| (Some(id) == owner).then_some(b))
            .chain(self.edges.iter().copied())
            .filter(move |&b| {
                b.contains(at) && front.is_none_or(|w| b != w.bounds && w.bounds.intersect(b) == b)
            })
    }

    pub fn pick(&self, at: POINT, front: Option<Window>) -> Option<Bounds> {
        if let Some(w) = front
            && w.kind != Kind::Window
        {
            return Some(w.bounds);
        }
        self.candidates(at, front)
            .min_by_key(|r| r.area())
            .or_else(|| front.map(|w| w.bounds))
    }

    pub fn levels(
        &self,
        at: POINT,
        windows: &[Window],
        monitor: Bounds,
        desktop: Bounds,
    ) -> Vec<Bounds> {
        let front = windows.iter().find(|w| w.bounds.contains(at)).copied();
        let mut levels = Vec::with_capacity(8);
        if front.is_none_or(|w| w.kind == Kind::Window) {
            levels.extend(self.candidates(at, front));
            levels.sort_unstable_by_key(|r| r.area());
            let mut prev = None;
            levels.retain(|&r| {
                if let Some(p) = prev
                    && (near(p, r) || r.intersect(p) != p)
                {
                    return false;
                }
                prev = Some(r);
                true
            });
        }
        let mut push = |r: Bounds| {
            if levels.last().is_none_or(|&b| !near(b, r)) {
                levels.push(r);
            }
        };
        if let Some(w) = front {
            push(w.bounds);
            if w.kind == Kind::Menu {
                let group = menu_group(w.bounds, windows);
                push(group);
                if let Some(tray) = windows
                    .iter()
                    .find(|v| v.kind == Kind::Tray && adjacent(group, v.bounds))
                {
                    push(tray.bounds);
                } else if let Some(parent) = windows.iter().find(|v| {
                    v.kind == Kind::Window
                        && v.bounds.contains(at)
                        && v.bounds.area() > group.area()
                }) {
                    push(parent.bounds);
                }
            } else if matches!(w.kind, Kind::Floating | Kind::Notification)
                && let Some(parent) = windows.iter().find(|v| {
                    v.kind == Kind::Window
                        && v.bounds.contains(at)
                        && v.bounds.area() > w.bounds.area()
                })
            {
                push(parent.bounds);
            }
        }
        if monitor != desktop && monitor.contains(at) {
            push(monitor);
        }
        push(desktop);
        levels
    }
}

fn menu_group(mut group: Bounds, windows: &[Window]) -> Bounds {
    // A grandchild may precede both its parents in Z order.
    loop {
        let previous = group;
        for b in windows
            .iter()
            .filter(|w| w.kind == Kind::Menu)
            .map(|w| w.bounds)
        {
            if adjacent(group, b) {
                group = Bounds {
                    left: group.left.min(b.left),
                    top: group.top.min(b.top),
                    right: group.right.max(b.right),
                    bottom: group.bottom.max(b.bottom),
                };
            }
        }
        if previous == group {
            return group;
        }
    }
}

fn near(a: Bounds, b: Bounds) -> bool {
    a.left.abs_diff(b.left) <= 3
        && a.top.abs_diff(b.top) <= 3
        && a.right.abs_diff(b.right) <= 3
        && a.bottom.abs_diff(b.bottom) <= 3
}
fn adjacent(a: Bounds, b: Bounds) -> bool {
    a.left <= b.right + 16
        && b.left <= a.right + 16
        && a.top <= b.bottom + 16
        && b.top <= a.bottom + 16
}

#[derive(Default)]
pub(super) struct Wheel {
    anchor: POINT,
    delta: i32,
    levels: Vec<Bounds>,
    index: usize,
}

impl Wheel {
    pub fn moved(&mut self, p: POINT) {
        if self.anchor.x.abs_diff(p.x) > 5 || self.anchor.y.abs_diff(p.y) > 5 {
            self.levels.clear();
            self.delta = 0;
            self.anchor = p;
        }
    }
    pub fn selected(&self) -> Option<Bounds> {
        self.levels.get(self.index).copied()
    }
    pub fn turn(&mut self, delta: i32, p: POINT, choices: impl FnOnce() -> Vec<Bounds>) {
        self.delta += delta;
        let steps = self.delta / 120;
        self.delta %= 120;
        if steps == 0 {
            return;
        }
        if self.levels.is_empty() {
            self.levels = choices();
            self.index = 0;
            self.anchor = p;
        }
        self.index = self
            .index
            .saturating_add_signed(-steps as isize)
            .min(self.levels.len().saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_menu_excludes_shadow_and_clips_after_removing_insets() {
        use image::{Rgba, RgbaImage};
        for dpi in [96, 144, 192] {
            let dp = |n| scale(n, dpi);
            let mut image =
                RgbaImage::from_pixel(dp(360) as u32, dp(390) as u32, Rgba([188, 188, 188, 255]));
            let outer = Bounds::xywh(-dp(8), dp(12), dp(349), dp(395));
            let inner = Bounds {
                left: outer.left + dp(24),
                top: outer.top + dp(12),
                right: outer.right - dp(24),
                bottom: outer.bottom - dp(36),
            };
            let menu = Menu {
                bounds: outer,
                dpi: Some(dpi),
            };
            let blank = Surface::from_image(&image).unwrap();
            assert_eq!(menu.target(&blank), outer.intersect(blank.bounds()));
            for y in inner.top..inner.bottom {
                for x in inner.left..inner.right {
                    image.put_pixel(x as u32, y as u32, Rgba([255; 4]));
                }
            }
            let frozen = Surface::from_image(&image).unwrap();
            assert_eq!(menu.target(&frozen), inner);
        }
    }

    #[test]
    fn exact_shell_toast_beats_approximation_and_background_but_not_menu() {
        let desktop = Bounds::xywh(0, 0, 1920, 1080);
        let menu = Bounds::xywh(1500, 770, 129, 130);
        let card = Bounds::xywh(1540, 870, 364, 149);
        let mut windows = vec![Window::menu(menu), Window::mock(desktop)];
        add_cards(&mut windows, vec![card.offset(-2, 1)]);
        add_shell_cards(&mut windows, vec![card.offset(-1, 0)], false);
        add_shell_cards(&mut windows, vec![card], true);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].bounds, menu);
        assert_eq!(windows[1].bounds, card);
        let targets = Targets::default();
        assert_eq!(
            targets.levels(POINT { x: 1700, y: 905 }, &windows, desktop, desktop),
            [card, desktop]
        );
    }

    #[test]
    fn notification_wins_over_inner_buttons_but_not_a_context_menu() {
        let desktop = Bounds::xywh(0, 0, 1920, 1080);
        let card = Bounds::xywh(1544, 850, 364, 149);
        let icon = Bounds::xywh(1560, 890, 48, 48);
        let menu = Bounds::xywh(1740, 784, 163, 125);
        let mut windows = vec![Window::menu(menu), Window::mock(desktop)];
        add_cards(&mut windows, vec![card]);
        let targets = Targets {
            edges: vec![icon],
            children: vec![],
        };
        let p = POINT { x: 1580, y: 906 };
        assert_eq!(
            targets.levels(p, &windows, desktop, desktop),
            [card, desktop]
        );
        let over = POINT { x: 1790, y: 890 };
        assert_eq!(targets.levels(over, &windows, desktop, desktop)[0], menu);
    }

    #[test]
    fn click_through_banner_but_not_a_fullscreen_layer_or_normal_dialog() {
        let rect = Bounds::xywh(-350, 40, 336, 112);
        let ex = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
        assert!(banner(WS_POPUP, ex, rect, 96));
        assert!(!banner(WS_POPUP | WS_CAPTION, ex, rect, 96));
        assert!(!banner(WS_POPUP, ex, Bounds::xywh(0, 0, 1920, 1080), 96));
        assert!(!banner(WS_POPUP, WS_EX_LAYERED, rect, 96));
    }

    #[test]
    fn winforms_dropdown_is_not_an_ordinary_form_or_child() {
        let name = "WindowsForms10.Window.20808.app.0.bd0a2_r6_ad1";
        assert!(forms_dropdown(name, 0x96000000, 0x10008));
        assert!(forms_dropdown(
            "WindowsForms10.Window.808.app.0.other",
            WS_POPUP,
            WS_EX_TOPMOST
        ));
        assert!(!forms_dropdown(name, WS_CHILD, WS_EX_TOPMOST));
        assert!(!forms_dropdown(name, WS_POPUP | WS_CAPTION, WS_EX_TOPMOST));
        assert!(!forms_dropdown(name, WS_POPUP, 0));
        assert!(!forms_dropdown(
            "WindowsForms10.Window.0.app.0.other",
            WS_POPUP,
            WS_EX_TOPMOST
        ));
    }

    #[test]
    fn menu_beats_its_rows_and_cycles_to_tray_then_screen() {
        let desktop = Bounds::xywh(0, 0, 1920, 1080);
        let tray = Bounds::xywh(1420, 800, 232, 202);
        let menu = Bounds::xywh(1537, 785, 174, 50);
        let windows = [
            Window::menu(menu),
            Window {
                bounds: tray,
                id: 2,
                kind: Kind::Tray,
            },
            Window::mock(desktop),
        ];
        let targets = Targets {
            edges: vec![Bounds::xywh(1540, 786, 160, 22)],
            children: vec![],
        };
        let pt = POINT { x: 1560, y: 797 };
        assert_eq!(targets.pick(pt, Some(windows[0])), Some(menu));
        assert_eq!(
            targets.levels(pt, &windows, desktop, desktop),
            [menu, tray, desktop]
        );
    }

    #[test]
    fn deep_submenus_combine_in_either_direction_without_unrelated_windows() {
        let a = Bounds::xywh(10, 10, 120, 120);
        let b = Bounds::xywh(128, 40, 90, 60);
        let c = Bounds::xywh(216, 60, 100, 110);
        let windows = [c, b, a, Bounds::xywh(820, 0, 100, 170)].map(Window::menu);
        for r in [a, b, c] {
            assert_eq!(menu_group(r, &windows), Bounds::xywh(10, 10, 306, 160));
        }
    }

    #[test]
    fn native_child_outranks_approximate_border_and_ignores_covered_controls() {
        let desktop = Bounds::xywh(0, 0, 1600, 900);
        let panel = Bounds::xywh(50, 70, 460, 260);
        let button = Bounds::xywh(120, 150, 148, 32);
        let windows = [Window::mock(Bounds::xywh(20, 30, 900, 500))];
        let mut targets = Targets {
            children: vec![(1, panel), (1, button), (2, Bounds::xywh(120, 150, 20, 20))],
            edges: vec![],
        };
        targets.add_edges(
            vec![
                Bounds::xywh(122, 152, 144, 28),
                Bounds::xywh(121, 153, 146, 18),
                Bounds::xywh(0, 150, 150, 100),
            ],
            &windows,
        );
        let p = POINT { x: 130, y: 160 };
        assert_eq!(targets.pick(p, Some(windows[0])), Some(button));
        assert_eq!(
            targets.levels(p, &windows, desktop, desktop),
            [button, panel, windows[0].bounds, desktop]
        );
    }

    #[test]
    fn precision_wheel_clamps_and_survives_minor_mouse_jitter() {
        let a = Bounds::xywh(25, 25, 60, 30);
        let b = Bounds::xywh(20, 20, 400, 300);
        let c = Bounds::xywh(0, 0, 800, 450);
        let mut wheel = Wheel::default();
        let pt = POINT { x: 40, y: 40 };
        wheel.turn(-60, pt, || panic!());
        wheel.turn(-60, pt, || vec![a, b, c]);
        assert_eq!(wheel.selected(), Some(b));
        wheel.turn(-360, pt, || panic!());
        assert_eq!(wheel.selected(), Some(c));
        wheel.moved(POINT { x: 43, y: 37 });
        wheel.turn(240, pt, || panic!());
        assert_eq!(wheel.selected(), Some(a));
        wheel.moved(POINT { x: 60, y: 40 });
        assert_eq!(wheel.selected(), None);
    }
}
