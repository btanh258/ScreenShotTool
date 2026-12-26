use super::native::{Bounds, scale};
use super::snap::surface_bounds;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, TreeScope_Descendants, UIA_ClassNamePropertyId,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

#[derive(Clone, Copy)]
struct Host {
    window: usize,
    rect: Bounds,
    dpi: u32,
}

impl Host {
    fn read(hwnd: HWND) -> Option<Self> {
        let mut rect = RECT::default();
        let mut cloaked = 0u32;
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
                || GetWindowRect(hwnd, &mut rect) == 0
            {
                return None;
            }
            let rect = Bounds::from(rect);
            let dpi = GetDpiForWindow(hwnd).clamp(96, 480);
            if !(scale(200, dpi)..=scale(640, dpi)).contains(&rect.width())
                || !(scale(68, dpi)..=scale(720, dpi)).contains(&rect.height())
            {
                return None;
            }
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                4,
            ) >= 0
                && cloaked != 0
            {
                return None;
            }
            Some(Self {
                window: hwnd as usize,
                rect,
                dpi,
            })
        }
    }

    // The Windows 11 single-toast host includes space for animation and
    // shadow. Use this only as a provisional target for the known layout.
    fn estimate(self, monitor: Bounds) -> Option<Bounds> {
        let dp = |n| scale(n, self.dpi);
        let r = self.rect;
        if (r.width() - dp(396)).abs() > 2
            || r.height() > dp(480)
            || (r.right - monitor.right).abs() > dp(90)
            || (r.bottom - monitor.bottom).abs() > dp(130)
        {
            return None;
        }
        Some(Bounds {
            left: r.left + dp(16),
            right: r.right - dp(16),
            top: r.top + dp(30),
            bottom: r.bottom - dp(13),
        })
    }
}

// EnumWindows misses the CoreWindow hosting Phone Link on Windows 11.
// Restrict UI Automation to compact, visible shell surfaces at capture time.
fn hosts() -> Vec<Host> {
    let mut found = Vec::new();
    let mut last = null_mut();
    for _ in 0..48 {
        let hwnd =
            unsafe { FindWindowExW(null_mut(), last, w!("Windows.UI.Core.CoreWindow"), null()) };
        if hwnd.is_null() || hwnd == last {
            break;
        }
        if let Some(host) = Host::read(hwnd) {
            found.push(host);
            if found.len() == 4 {
                break;
            }
        }
        last = hwnd;
    }
    found
}

pub(super) struct Pending {
    receiver: Receiver<Vec<Bounds>>,
    started: Instant,
}

impl Pending {
    pub fn poll(&self) -> Option<Vec<Bounds>> {
        match self.receiver.try_recv() {
            Ok(cards) => Some(cards),
            Err(mpsc::TryRecvError::Empty)
                if self.started.elapsed() < Duration::from_millis(350) =>
            {
                None
            }
            Err(_) => Some(Vec::new()),
        }
    }
}

pub(super) fn start(
    desktop: Bounds,
    monitors: impl Iterator<Item = Bounds> + Clone,
) -> (Vec<Bounds>, Option<Pending>, Vec<Bounds>) {
    let hosts = hosts();
    if hosts.is_empty() {
        return (vec![], None, vec![]);
    }
    let regions = hosts.iter().map(|h| h.rect).collect();
    let estimates = hosts
        .iter()
        .filter_map(|host| monitors.clone().find_map(|m| host.estimate(m)))
        .map(|r| surface_bounds(desktop, r))
        .filter(|b| b.area() > 0)
        .collect();
    let (sender, receiver) = mpsc::channel();
    let started = Instant::now();
    let job = std::thread::Builder::new()
        .name("toast-bounds".into())
        .spawn(move || {
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                return;
            }
            let cards = read_cards(&hosts, desktop);
            unsafe { CoUninitialize() };
            if let Ok(cards) = cards {
                let _ = sender.send(cards);
            }
        });
    (
        estimates,
        job.ok().map(|_| Pending { receiver, started }),
        regions,
    )
}

fn read_cards(hosts: &[Host], desktop: Bounds) -> windows::core::Result<Vec<Bounds>> {
    let mut cards = Vec::new();
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(120)?;
        automation.SetTransactionTimeout(120)?;
        let condition = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("FlexibleToastView"),
        )?;
        for host in hosts {
            let hwnd = host.window as HWND;
            let Ok(root) = automation.ElementFromHandle(windows::Win32::Foundation::HWND(hwnd))
            else {
                continue;
            };
            let Ok(list) = root.FindAll(TreeScope_Descendants, &condition) else {
                continue;
            };
            for i in 0..list.Length()?.min(12) {
                let Ok(view) = list.GetElement(i) else {
                    continue;
                };
                let Ok(bounds) = view.CurrentBoundingRectangle() else {
                    continue;
                };
                // The overlay can obscure an existing card. Verify geometry
                // against the original host rather than reading the message.
                let r = Bounds {
                    left: bounds.left,
                    top: bounds.top,
                    right: bounds.right,
                    bottom: bounds.bottom,
                };
                if r.width() >= 120
                    && r.height() >= 30
                    && r.intersect(host.rect) == r
                    && Host::read(hwnd).is_some_and(|now| now.rect == host.rect)
                {
                    let card = surface_bounds(desktop, r);
                    if card.area() > 0 {
                        cards.push(card);
                    }
                }
            }
        }
    }
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_link_and_short_toast_use_different_height_in_same_host() {
        let screen = Bounds::xywh(0, 0, 1920, 1080);
        for (top, height) in [(840, 149), (859, 130)] {
            let host = Host {
                window: 0,
                rect: Bounds::xywh(1524, top, 396, 1032 - top),
                dpi: 96,
            };
            assert_eq!(
                host.estimate(screen),
                Some(Bounds::xywh(1540, top + 30, 364, height))
            );
            assert!(host.estimate(screen.offset(1920, 0)).is_none());
        }
    }

    #[test]
    #[ignore = "Requires an active Windows notification banner"]
    fn reads_live_shell_card_bounds_without_message_text() {
        let desktop = Bounds::xywh(0, 0, 1920, 1080);
        let (estimates, pending, _) = start(desktop, std::iter::once(desktop));
        let pending = pending.expect("active toast host");
        let exact = pending
            .receiver
            .recv_timeout(Duration::from_millis(350))
            .unwrap();
        println!(
            "estimated {estimates:?}, actual {exact:?}, elapsed {:?}",
            pending.started.elapsed()
        );
        assert!(!exact.is_empty());
    }
}
