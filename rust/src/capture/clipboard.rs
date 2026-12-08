use super::native::{last_error, on_white};
use image::RgbaImage;
use std::mem::MaybeUninit;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_DIB;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};
use windows_sys::core::w;

const DIB_HEADER_SIZE: usize = 40;

pub(super) fn write(image: &RgbaImage, png: &[u8]) -> Result<(), String> {
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    if png_format == 0 {
        return Err(last_error());
    }
    let mut png = ClipboardMemory::new(png.len(), |output| {
        output.write_copy_of_slice(png);
    })?;
    let mut dib = ClipboardMemory::from_image(image)?;
    let owner = Owner::new()?;
    let _clipboard = Clipboard::open(owner.0)?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(last_error());
    }
    png.publish(png_format)?;
    dib.publish(u32::from(CF_DIB))
}

struct Owner(HWND);

impl Owner {
    fn new() -> Result<Self, String> {
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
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

impl Drop for Owner {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

struct Clipboard;

impl Clipboard {
    fn open(owner: HWND) -> Result<Self, String> {
        for _ in 0..3 {
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
        }
        if unsafe { OpenClipboard(owner) } == 0 {
            Err(last_error())
        } else {
            Ok(Self)
        }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

struct ClipboardMemory(HGLOBAL);

impl ClipboardMemory {
    fn new(size: usize, initialize: impl FnOnce(&mut [MaybeUninit<u8>])) -> Result<Self, String> {
        let memory = Self(unsafe { GlobalAlloc(GMEM_MOVEABLE, size) });
        if memory.0.is_null() {
            return Err(last_error());
        }
        let address = unsafe { GlobalLock(memory.0) }.cast::<MaybeUninit<u8>>();
        if address.is_null() {
            return Err(last_error());
        }
        unsafe {
            initialize(std::slice::from_raw_parts_mut(address, size));
            GlobalUnlock(memory.0);
        }
        Ok(memory)
    }

    fn from_image(image: &RgbaImage) -> Result<Self, String> {
        let width = i32::try_from(image.width()).map_err(|error| error.to_string())?;
        let height = i32::try_from(image.height()).map_err(|error| error.to_string())?;
        if width == 0 || height == 0 {
            return Err("Ảnh không có điểm ảnh.".to_owned());
        }
        let stride = (width as u64 * 3 + 3) & !3;
        let too_large = || "Ảnh quá lớn để sao chép.".to_owned();
        let pixels = u32::try_from(stride * height as u64).map_err(|_| too_large())?;
        let size = (pixels as usize)
            .checked_add(DIB_HEADER_SIZE)
            .filter(|&size| size <= isize::MAX as usize)
            .ok_or_else(too_large)?;
        let mut header = [0; DIB_HEADER_SIZE];
        header[0..4].copy_from_slice(&(DIB_HEADER_SIZE as u32).to_le_bytes());
        header[4..8].copy_from_slice(&width.to_le_bytes());
        header[8..12].copy_from_slice(&height.to_le_bytes());
        header[12..14].copy_from_slice(&1u16.to_le_bytes());
        header[14..16].copy_from_slice(&24u16.to_le_bytes());
        header[20..24].copy_from_slice(&pixels.to_le_bytes());

        Self::new(size, |output| {
            let (destination_header, destination_pixels) = output.split_at_mut(DIB_HEADER_SIZE);
            destination_header.write_copy_of_slice(&header);
            for (source, destination) in image
                .as_raw()
                .chunks_exact(width as usize * 4)
                .zip(destination_pixels.chunks_exact_mut(stride as usize).rev())
            {
                let (row, padding) = destination.split_at_mut(width as usize * 3);
                let source = source.as_chunks::<4>().0;
                let row = row.as_chunks_mut::<3>().0;
                if source.iter().all(|rgba| rgba[3] == 255) {
                    for (&[red, green, blue, _], bgr) in source.iter().zip(row) {
                        *bgr = [blue, green, red].map(MaybeUninit::new);
                    }
                } else {
                    for (&[red, green, blue, alpha], bgr) in source.iter().zip(row) {
                        *bgr = [
                            on_white(blue, alpha),
                            on_white(green, alpha),
                            on_white(red, alpha),
                        ]
                        .map(MaybeUninit::new);
                    }
                }
                padding.fill(MaybeUninit::new(0));
            }
        })
    }

    fn publish(&mut self, format: u32) -> Result<(), String> {
        if unsafe { SetClipboardData(format, self.0) }.is_null() {
            return Err(last_error());
        }
        self.0 = null_mut(); // The system owns published data, including after the owner HWND closes.
        Ok(())
    }
}

impl Drop for ClipboardMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GlobalFree(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_uses_bottom_up_bgr_rows_and_white_for_transparency() {
        let image = RgbaImage::from_raw(1, 2, vec![100, 20, 10, 255, 0, 100, 200, 128]).unwrap();
        let memory = ClipboardMemory::from_image(&image).unwrap();
        let address = unsafe { GlobalLock(memory.0) }.cast::<u8>();
        assert!(!address.is_null());
        let dib = unsafe { std::slice::from_raw_parts(address, DIB_HEADER_SIZE + 8) };
        assert_eq!(
            &dib[..16],
            &[40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0]
        );
        assert_eq!(&dib[40..], &[227, 177, 127, 0, 10, 20, 100, 0]);
        unsafe { GlobalUnlock(memory.0) };
    }
}
