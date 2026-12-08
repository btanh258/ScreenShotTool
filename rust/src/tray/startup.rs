use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR,
};
use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_sys::Win32::System::Registry::*;

use super::wide;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const ENTRY: &str = "ScreenShotTool";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Unregistered,
    Enabled,
    DisabledByWindows,
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn command() -> Result<Vec<u16>, String> {
    let path = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = vec!['"' as u16];
    command.extend(path.as_os_str().encode_wide());
    command.extend(['"' as u16, 0]);
    Ok(command)
}

fn registry_error(code: WIN32_ERROR) -> String {
    std::io::Error::from_raw_os_error(code as i32).to_string()
}

fn registered(run_path: &str, command: &[u16]) -> Result<bool, String> {
    let mut value = [0u16; 261];
    let mut size = std::mem::size_of_val(&value) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(run_path).as_ptr(),
            wide(ENTRY).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND | ERROR_MORE_DATA | ERROR_UNSUPPORTED_TYPE => Ok(false),
        ERROR_SUCCESS => Ok(unsafe {
            CompareStringOrdinal(value.as_ptr(), -1, command.as_ptr(), -1, 1) == CSTR_EQUAL
        }),
        other => Err(registry_error(other)),
    }
}

pub(super) fn read() -> Result<State, String> {
    read_at(RUN, APPROVAL, &command()?)
}

fn read_at(run_path: &str, approval_path: &str, command: &[u16]) -> Result<State, String> {
    if !registered(run_path, command)? {
        return Ok(State::Unregistered);
    }

    let mut approval = [0; 32];
    let mut size = approval.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(approval_path).as_ptr(),
            wide(ENTRY).as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            approval.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result == ERROR_SUCCESS && size >= 4 && matches!(approval[..4], [0x03 | 0x07, 0, 0, 0]) {
        Ok(State::DisabledByWindows)
    } else {
        Ok(State::Enabled)
    }
}

pub(super) fn toggle() -> Result<State, String> {
    toggle_at(RUN, APPROVAL, &command()?)
}

fn toggle_at(run_path: &str, approval_path: &str, command: &[u16]) -> Result<State, String> {
    let enabled = registered(run_path, command)?;
    if !enabled && command.len() > 261 {
        return Err("Đường dẫn EXE quá dài cho mục khởi động của Windows.".into());
    }
    let key = writable_key(run_path)?;
    let name = wide(ENTRY);
    let result = unsafe {
        if enabled {
            RegDeleteValueW(key.0, name.as_ptr())
        } else {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_SZ,
                command.as_ptr().cast(),
                std::mem::size_of_val(command) as u32,
            )
        }
    };
    if result != ERROR_SUCCESS && !(enabled && result == ERROR_FILE_NOT_FOUND) {
        return Err(registry_error(result));
    }
    read_at(run_path, approval_path, command)
}

fn writable_key(path: &str) -> Result<Key, String> {
    let mut key = null_mut();
    let result = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            0,
            null_mut(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        )
    };
    if result == ERROR_SUCCESS {
        Ok(Key(key))
    } else {
        Err(registry_error(result))
    }
}

pub(super) fn dark_theme() -> bool {
    let mut mode = 1u32;
    let mut size = std::mem::size_of_val(&mode) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut mode as *mut u32).cast(),
            &mut size,
        )
    };
    result == ERROR_SUCCESS && mode == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(String);

    impl Drop for Fixture {
        fn drop(&mut self) {
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
        }
    }

    #[test]
    fn recognizes_quoted_commands_and_windows_startup_approval() {
        let fixture = Fixture(format!(
            r"Software\ScreenShotToolRustTest-{}",
            std::process::id()
        ));
        let run = format!(r"{}\Run", fixture.0);
        let approval = format!(r"{}\Approval", fixture.0);
        let command = wide(r#""C:\Program Files\ScreenShotTool-rust.exe""#);
        let another = wide(r#""C:\Users\Tester\Downloads\ScreenShotTool-rust.exe""#);
        assert_eq!(read_at(&run, &approval, &command), Ok(State::Unregistered));
        assert_eq!(toggle_at(&run, &approval, &command), Ok(State::Enabled));
        assert_eq!(read_at(&run, &approval, &another), Ok(State::Unregistered));
        let key = writable_key(&approval).unwrap();
        assert_eq!(
            unsafe {
                RegSetValueExW(
                    key.0,
                    wide(ENTRY).as_ptr(),
                    0,
                    REG_BINARY,
                    [3u8, 0, 0, 0].as_ptr(),
                    4,
                )
            },
            ERROR_SUCCESS
        );
        drop(key);
        assert_eq!(
            read_at(&run, &approval, &command),
            Ok(State::DisabledByWindows)
        );
        assert_eq!(
            toggle_at(&run, &approval, &command),
            Ok(State::Unregistered)
        );
    }
}
