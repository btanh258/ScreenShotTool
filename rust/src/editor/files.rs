use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage, RgbaImage};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::core::w;

pub fn choose_save(owner: HWND, name: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let mut file = vec![0u16; 32768];
    let fallback;
    let stem = match name
        .map(|path| crate::settings::history_suggestion(path).unwrap_or(path))
        .and_then(Path::file_stem)
    {
        Some(stem) => stem,
        None => {
            fallback = crate::capture::suggested_name("ScreenShotTool");
            Path::new(&fallback).file_stem().unwrap()
        }
    };
    for (slot, code) in file.iter_mut().take(255).zip(stem.encode_wide()) {
        *slot = code;
    }
    let filter: Vec<u16> = "PNG (*.png)\0*.png\0WebP (*.webp)\0*.webp\0JPEG (*.jpg)\0*.jpg;*.jpeg\0BMP (*.bmp)\0*.bmp\0\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        lpstrTitle: w!("Lưu ảnh"),
        // An empty string asks the common dialog to use the selected filter's extension.
        lpstrDefExt: w!(""),
        ..Default::default()
    };
    unsafe {
        let _frame = crate::tray::theme::FileDialogFrame::install();
        if GetSaveFileNameW(&mut dialog) == 0 {
            let error = CommDlgExtendedError();
            return if error == 0 {
                Ok(None)
            } else {
                Err(format!("Không thể mở hộp thoại lưu ảnh ({error:#x})."))
            };
        }
    }
    let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    let mut path = PathBuf::from(std::ffi::OsString::from_wide(&file[..end]));
    if path.extension().is_none() {
        path.set_extension(match dialog.nFilterIndex {
            2 => "webp",
            3 => "jpg",
            4 => "bmp",
            _ => "png",
        });
    }
    Ok(Some(path))
}

fn stage(path: &Path) -> std::io::Result<(File, PathBuf)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let suffix = NEXT.fetch_add(1, Ordering::Relaxed);
        let staging = path.with_file_name(format!(
            ".ScreenShotTool-{}-{suffix}.tmp",
            std::process::id()
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&staging)
        {
            Ok(file) => return Ok((file, staging)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

pub fn save(image: &RgbaImage, path: &Path) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let format = ImageFormat::from_extension(extension)
        .filter(|format| {
            matches!(
                format,
                ImageFormat::Png | ImageFormat::WebP | ImageFormat::Jpeg | ImageFormat::Bmp
            )
        })
        .ok_or_else(|| "Chọn đuôi tệp PNG, WebP, JPEG hoặc BMP.".to_string())?;
    let (file, temporary) = stage(path).map_err(|error| error.to_string())?;
    let result = (|| {
        encode(image, BufWriter::new(file), format).map_err(|error| error.to_string())?;
        let source: Vec<_> = temporary.as_os_str().encode_wide().chain([0]).collect();
        let target: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        if unsafe {
            MoveFileExW(
                source.as_ptr(),
                target.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

fn encode(
    image: &RgbaImage,
    mut output: BufWriter<File>,
    format: ImageFormat,
) -> image::ImageResult<()> {
    let (w, h) = image.dimensions();
    let on_white = || {
        RgbImage::from_fn(w, h, |x, y| {
            let pixel = image.get_pixel(x, y);
            let alpha = u16::from(pixel[3]);
            Rgb(std::array::from_fn(|channel| {
                ((u16::from(pixel[channel]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
            }))
        })
    };
    match format {
        ImageFormat::Png => image::codecs::png::PngEncoder::new(&mut output).write_image(
            image.as_raw(),
            w,
            h,
            ExtendedColorType::Rgba8,
        ),
        ImageFormat::WebP => image::codecs::webp::WebPEncoder::new_lossless(&mut output)
            .write_image(image.as_raw(), w, h, ExtendedColorType::Rgba8),
        ImageFormat::Jpeg => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, 92)
            .encode(on_white().as_raw(), w, h, ExtendedColorType::Rgb8),
        ImageFormat::Bmp => image::codecs::bmp::BmpEncoder::new(&mut output).encode(
            on_white().as_raw(),
            w,
            h,
            ExtendedColorType::Rgb8,
        ),
        _ => unreachable!(),
    }?;
    output.flush()?;
    output.get_ref().sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn export_preserves_alpha_or_mattes_it_over_white_as_required_by_the_format() {
        let sequence = NEXT_TEST.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!(
            "sst-editor-export-{}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir(&folder).unwrap();
        let folder = TestFolder(folder);
        let source = RgbaImage::from_fn(128, 32, |x, _| {
            if x < 64 {
                Rgba([0; 4])
            } else {
                Rgba([100, 20, 240, 128])
            }
        });
        for extension in ["png", "webp", "bmp", "jpg"] {
            let path = folder.0.join(format!("chú-thích.{extension}"));
            std::fs::write(&path, b"previous contents").unwrap();
            save(&source, &path).unwrap();
            let decoded = image::open(path).unwrap().into_rgba8();
            assert_eq!(decoded.dimensions(), source.dimensions());
            if matches!(extension, "png" | "webp") {
                assert_eq!(decoded, source);
            } else {
                let white = decoded.get_pixel(20, 15);
                let tinted = decoded.get_pixel(96, 15);
                assert_eq!(*white, Rgba([255; 4]));
                let tolerance = if extension == "jpg" { 3 } else { 0 };
                for (actual, expected) in tinted.0.into_iter().zip([177, 137, 247, 255]) {
                    assert!(
                        actual.abs_diff(expected) <= tolerance,
                        "{extension}: {tinted:?}"
                    );
                }
            }
        }
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 4);
    }

    static NEXT_TEST: AtomicU64 = AtomicU64::new(0);

    struct TestFolder(PathBuf);

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
