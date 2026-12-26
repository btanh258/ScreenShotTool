mod clipboard;
mod native;
mod notifications;
mod overlay;
pub(crate) mod placement;
mod results;
mod shell_toasts;
mod snap;
mod targets;

pub(crate) use overlay::{Frame, PopupImage, start};
pub(crate) use results::{reposition, set_toast_enabled, toast_enabled};
pub(crate) use snap::{is_popup, menu_windows};

use image::RgbaImage;
use std::ptr::null_mut;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};

pub fn copy_image(image: &RgbaImage) -> Result<(), String> {
    let png = crate::settings::encode_png(image)?;
    clipboard::write(image, &png)
}

pub fn pin(image: RgbaImage) -> Result<(), String> {
    results::pin(image)
}

fn publish(image: RgbaImage) {
    let png = crate::settings::encode_png(&image);
    let (copied, bytes, saved) = if let Ok(png) = &png {
        (
            clipboard::write(&image, png).is_ok(),
            Some(png.len()),
            crate::settings::record_png(png).is_ok(),
        )
    } else {
        (false, None, false)
    };
    if let Err(error) = results::notify(image, copied, bytes, saved) {
        show_error("Không thể hiển thị ảnh đã chụp", &error);
    }
}

fn show_error(title: &str, message: &str) {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let title = wide(title);
    let message = wide(message);
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}
