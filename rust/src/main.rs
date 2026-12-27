#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod editor;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod seasons;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod updates;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::path::PathBuf;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "--apply-update") {
        let result = match args.as_slice() {
            [_, pid] => pid
                .to_str()
                .and_then(|pid| pid.parse::<u32>().ok())
                .filter(|pid| *pid != 0)
                .ok_or_else(|| "Tham số cập nhật không hợp lệ.".to_owned())
                .and_then(updates::apply),
            _ => Err("Tham số cập nhật không hợp lệ.".to_owned()),
        };
        return if result.is_ok() {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }

    let Ok(python_update) = updates::python::prepare() else {
        // The Python helper restores the old executable and runtime on early exit.
        return std::process::ExitCode::FAILURE;
    };

    let open = match args.as_slice() {
        [path] if !path.to_string_lossy().starts_with("--") => Some(PathBuf::from(path)),
        _ => None,
    };
    let com = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    let result = tray::run(open);
    if com >= 0 {
        unsafe { CoUninitialize() };
    }
    if python_update && result.is_err() {
        return std::process::ExitCode::FAILURE;
    }
    exit_status(result)
}

#[cfg(windows)]
fn exit_status(result: Result<(), String>) -> std::process::ExitCode {
    if let Err(error) = result {
        tray::message(std::ptr::null_mut(), "ScreenShotTool", &error);
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("ScreenShotTool requires Windows.");
    std::process::ExitCode::FAILURE
}
