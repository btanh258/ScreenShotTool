mod clipboard;
mod native;
mod notifications;
mod overlay;
pub(crate) mod placement;
mod results;
mod scroll;
mod shell_toasts;
mod snap;
mod stitch;
mod targets;

pub(crate) use clipboard::read_image;
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_CLIPBOARD: std::cell::Cell<Option<Vec<u8>>> = const { std::cell::Cell::new(None) };
}
pub(crate) use overlay::{Frame, PopupImage};
pub(crate) use results::{reposition, set_toast_enabled, toast_enabled};
pub(crate) use snap::{is_popup, menu_windows};

use image::RgbaImage;
use native::{Bounds, Surface};
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, POINT, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, WindowFromPoint};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Select,
    Repeat,
    Scroll { auto: bool },
}

thread_local! {
    static LAST_REGION: Cell<Option<Bounds>> = const { Cell::new(None) };
}

pub(crate) fn display_changed() {
    LAST_REGION.set(None);
    scroll::cancel();
}

pub(crate) fn busy() -> bool {
    overlay::active() || scroll::active()
}

pub(crate) fn start(frame: Option<Frame>, mode: Mode) -> Result<(), String> {
    if busy() {
        return Ok(());
    }
    if mode == Mode::Repeat {
        let bounds = LAST_REGION.get().ok_or(
            "Hãy chụp một vùng trước khi chụp lại. Khi đổi màn hình, bạn cần chọn lại vùng.",
        )?;
        results::dismiss_toast();
        unsafe {
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
        }
        let image = grab(bounds)?;
        publish(image, capture_name(bounds));
        return Ok(());
    }
    if matches!(mode, Mode::Scroll { .. }) {
        results::dismiss_toast();
    }
    overlay::start(frame, mode)
}

fn grab(bounds: Bounds) -> Result<RgbaImage, String> {
    if bounds.area() == 0 || bounds.intersect(overlay::desktop_bounds()) != bounds {
        return Err("Vùng chụp nằm ngoài màn hình. Hãy chọn lại vùng.".into());
    }
    let surface = Surface::frozen(bounds)?;
    Ok(surface.crop(surface.bounds()))
}

fn application_at(bounds: Bounds) -> Option<String> {
    let point = POINT {
        x: bounds.left + bounds.width() / 2,
        y: bounds.top + bounds.height() / 2,
    };
    let mut pid = 0;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        GetWindowThreadProcessId(WindowFromPoint(point), &mut pid);
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    Some(
        std::path::Path::new(&path)
            .file_stem()?
            .to_string_lossy()
            .into_owned(),
    )
}

fn capture_name(bounds: Bounds) -> String {
    let app = application_at(bounds);
    suggested_name(app.as_deref().unwrap_or("Desktop"))
}

pub(crate) fn suggested_name(app: &str) -> String {
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    format_name(app, now)
}

fn format_name(app: &str, now: SYSTEMTIME) -> String {
    let clean: String = app
        .chars()
        .take(48)
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_matches(['.', '_']);
    let app = if clean.is_empty() { "Desktop" } else { clean };
    format!(
        "Screenshot_{app}_{:04}-{:02}-{:02}_{:02}{:02}{:02}.png",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}

pub fn copy_image(image: &RgbaImage) -> Result<(), String> {
    let png = crate::settings::encode_png(image)?;
    clipboard::write(image, &png)
}

pub fn pin(image: RgbaImage) -> Result<(), String> {
    results::pin(image)
}

fn publish(image: RgbaImage, name: String) {
    let png = crate::settings::encode_png(&image);
    let (copied, bytes, saved) = if let Ok(png) = &png {
        (
            clipboard::write(&image, png).is_ok(),
            Some(png.len()),
            crate::settings::record_png(png, &name).ok(),
        )
    } else {
        (false, None, None)
    };
    drop(png);
    if let Err(error) = results::notify(image, name, copied, bytes, saved) {
        show_error("Không thể hiển thị ảnh đã chụp", &error);
    }
}

fn show_error(title: &str, message: &str) {
    crate::tray::message(null_mut(), title, message);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_does_not_use_stale_coords_after_display_change() {
        LAST_REGION.set(Some(Bounds::xywh(-200, 30, 100, 50)));
        display_changed();
        assert!(start(None, Mode::Repeat).is_err());
        assert!(grab(Bounds::default()).is_err());
    }

    #[test]
    fn export_names_are_safe_and_local() {
        let time = SYSTEMTIME {
            wYear: 2027,
            wMonth: 1,
            wDay: 2,
            wHour: 11,
            wMinute: 3,
            wSecond: 47,
            ..Default::default()
        };
        assert_eq!(
            format_name("chrome", time),
            "Screenshot_chrome_2027-01-02_110347.png"
        );
        assert_eq!(
            format_name("Ứng:dụng?", time),
            "Screenshot_Ứng_dụng_2027-01-02_110347.png"
        );
        assert!(format_name("../", time).starts_with("Screenshot_Desktop_"));
    }
}
