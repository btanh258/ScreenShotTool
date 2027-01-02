mod http;
pub(crate) mod python;
mod release;

use release::{Release, Version};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    ReplaceFileW, SYNCHRONIZE,
};
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE};
use windows_sys::core::GUID;

const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/btanh258/ScreenShotTool/releases?per_page=30";
const TITLE: &str = "Kiểm tra cập nhật";
const STAGE_PREFIX: &str = ".sst-rust-update-";
const STAGE_FILES: [&str; 6] = [
    "manifest.json",
    "replacement.exe",
    "helper.exe",
    "helper-pid",
    "ready",
    "update-failed",
];
static CHECKING: AtomicBool = AtomicBool::new(false);

pub(crate) const AUTO_KEY: &str = "auto_check_updates";

pub(crate) fn automatic(config: &Value) -> bool {
    config[AUTO_KEY].as_bool() == Some(true)
}

pub fn check(window: HWND, background: bool) {
    if CHECKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let window = window as usize;
    let result = std::thread::Builder::new()
        .name("screenshot-update".into())
        .spawn(move || {
            let _reset = CheckGuard;
            if let Err(error) = check_release(window as HWND, background) {
                crate::tray::message(null_mut(), "Không cập nhật được ScreenShotTool", &error);
            }
        });
    if let Err(error) = result {
        CHECKING.store(false, Ordering::Release);
        if !background {
            crate::tray::message(window as HWND, TITLE, &error.to_string());
        }
    }
}

struct CheckGuard;

impl Drop for CheckGuard {
    fn drop(&mut self) {
        CHECKING.store(false, Ordering::Release);
    }
}

fn latest() -> Result<Option<Release>, String> {
    let data = http::get(API_HOST, API_PATH, 4 * 1024 * 1024, false)?;
    release::select(&data)
}

fn check_release(window: HWND, background: bool) -> Result<(), String> {
    // Suppress network/no-update noise, never errors after the user accepts.
    let result = latest();
    if background
        && (result.is_err()
            || unsafe { IsWindow(window) } == 0
            || !automatic(&crate::settings::load()))
    {
        return Ok(());
    }
    let Some(release) = result? else {
        if background {
            return Ok(());
        }
        crate::tray::message(
            null_mut(),
            TITLE,
            "Chưa có bản phát hành ổn định cho ScreenShotTool Rust.",
        );
        return Ok(());
    };
    if !release.version.newer_than_installed() {
        if background {
            return Ok(());
        }
        crate::tray::message(
            null_mut(),
            TITLE,
            &format!(
                "Bạn đang dùng bản mới nhất ({}).",
                env!("CARGO_PKG_VERSION")
            ),
        );
        return Ok(());
    }
    let prompt = format!(
        "Cập nhật từ {} lên {} và khởi động lại ScreenShotTool?\n\nHãy lưu các chỉnh sửa trước khi cập nhật. Chọn Không để cập nhật sau.",
        env!("CARGO_PKG_VERSION"),
        release.version,
    );
    if !crate::tray::confirm_update(&prompt) || unsafe { IsWindow(window) } == 0 {
        return Ok(());
    }
    let data = http::get("github.com", &release.path, release.size, true)?;
    if unsafe { IsWindow(window) } == 0 {
        return Ok(());
    }
    release::validate_bytes(&data, release.size, &release.sha256)?;
    let current = std::env::current_exe().map_err(text)?;
    let stage = create_stage(parent(&current)?)?;
    let result = prepare(&stage, &current, &release, &data)
        .and_then(|mut helper| handoff(window, &stage, &mut helper));
    if result.is_err() {
        cleanup(&stage);
    }
    result
}

fn handoff(window: HWND, stage: &Path, helper: &mut Child) -> Result<(), String> {
    // Keep the tray alive until the helper has validated and opened this process.
    let marker = stage.join("helper-pid");
    let deadline = Instant::now() + Duration::from_secs(15);
    let error = loop {
        match helper.try_wait() {
            Ok(Some(status)) => {
                return Err(format!(
                    "Trình cập nhật đã thoát trước khi sẵn sàng ({status}). Bản hiện tại vẫn đang chạy."
                ));
            }
            Err(error) => break text(error),
            Ok(None) => {}
        }
        if read_pid(&marker) == Some(helper.id()) {
            if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
                return Ok(());
            }
            break text(io::Error::last_os_error());
        }
        if Instant::now() >= deadline {
            break "Trình cập nhật không phản hồi. Bản hiện tại vẫn đang chạy.".into();
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let _ = helper.kill();
    let _ = helper.wait();
    Err(error)
}

struct Manifest {
    target: String,
    version: Version,
    size: usize,
    sha256: String,
}

fn create_stage(install: &Path) -> Result<PathBuf, String> {
    let mut id = GUID::default();
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err("Không tạo được thư mục cập nhật.".into());
    }
    let tail = id.data4.map(|byte| format!("{byte:02x}")).concat();
    let path = install.join(format!(
        "{STAGE_PREFIX}{:08x}{:04x}{:04x}{tail}",
        id.data1, id.data2, id.data3
    ));
    fs::create_dir(&path).map_err(text)?;
    Ok(path)
}

fn prepare(stage: &Path, current: &Path, release: &Release, data: &[u8]) -> Result<Child, String> {
    let target = current
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| target_name(name))
        .ok_or_else(|| "Tên ứng dụng hiện tại không hợp lệ.".to_owned())?;
    let replacement = stage.join("replacement.exe");
    create_file(&replacement, data)?;
    release::validate_resource(&replacement, release.version)?;
    let manifest = serde_json::to_vec(&json!({
        "target": target, "version": release.version.to_string(),
        "size": release.size, "sha256": &release.sha256,
    }))
    .map_err(text)?;
    create_file(&stage.join("manifest.json"), &manifest)?;
    let helper = stage.join("helper.exe");
    fs::copy(current, &helper).map_err(text)?;
    launch(&helper, "--apply-update", &std::process::id().to_string())
}

pub fn apply(parent_pid: u32) -> Result<(), String> {
    let helper = std::env::current_exe().map_err(text)?;
    let stage = parent(&helper)?;
    let name = stage
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| stage_name(name))
        .ok_or_else(|| "Thư mục cập nhật không hợp lệ.".to_owned())?;
    if helper.file_name().is_none_or(|name| name != "helper.exe") || !ordinary(stage, true) {
        return Err("Chương trình cập nhật không hợp lệ.".into());
    }
    let manifest = read_manifest(stage)?;
    let target = parent(stage)?.join(&manifest.target);
    if !ordinary(&target, false)
        || !release::has_identity(&target)
        || stage.join("backup.exe").exists()
    {
        return Err("Không tìm thấy tệp ứng dụng cần cập nhật.".into());
    }
    let parent_process = open_matching_process(parent_pid, &target)?
        .ok_or_else(|| "ScreenShotTool đã thoát trước khi xác nhận cập nhật.".to_owned())?;
    create_file(
        &stage.join("helper-pid"),
        std::process::id().to_string().as_bytes(),
    )?;
    parent_process.wait(20_000)?;
    drop(parent_process);

    let backup = stage.join("backup.exe");
    if let Err(error) = install(stage, name, &target, &backup, &manifest) {
        let recovery = restore(&backup, &target)
            .and_then(|()| {
                remove_file(&stage.join("ready"))?;
                create_file(&stage.join("update-failed"), error.as_bytes())
            })
            .and_then(|()| launch(&target, "--update-ready", name).map(|_| ()));
        return match recovery {
            Ok(()) => Err(error),
            Err(recovery_error) => Err(format!("{error}\n{recovery_error}")),
        };
    }
    let _ = remove_file(&backup);
    Ok(())
}

fn install(
    stage: &Path,
    stage_name: &str,
    target: &Path,
    backup: &Path,
    manifest: &Manifest,
) -> Result<(), String> {
    let replacement = stage.join("replacement.exe");
    let data = read_small(&replacement, manifest.size)?;
    release::validate_bytes(&data, manifest.size, &manifest.sha256)?;
    release::validate_resource(&replacement, manifest.version)?;
    drop(data);
    let target_path = path_wide(target);
    let replacement_path = path_wide(&replacement);
    let backup_path = path_wide(backup);
    if unsafe {
        ReplaceFileW(
            target_path.as_ptr(),
            replacement_path.as_ptr(),
            backup_path.as_ptr(),
            0,
            null(),
            null(),
        )
    } == 0
    {
        return Err(text(io::Error::last_os_error()));
    }

    let mut child = launch(target, "--update-ready", stage_name)?;
    let result = wait_for_ready(&mut child, &stage.join("ready"));
    if let Err(error) = result {
        if child.try_wait().map_err(text)?.is_none() {
            child.kill().map_err(text)?;
            child.wait().map_err(text)?;
        }
        return Err(error);
    }
    Ok(())
}

fn wait_for_ready(child: &mut Child, marker: &Path) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if child.try_wait().map_err(text)?.is_some() {
            return Err("Bản cập nhật đã thoát trước khi mở được khay hệ thống.".into());
        }
        if read_pid(marker) == Some(child.id()) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(75));
    }
    Err("Bản cập nhật chưa mở được khay hệ thống.".into())
}

fn restore(backup: &Path, target: &Path) -> Result<(), String> {
    if ordinary(backup, false) {
        let source = path_wide(backup);
        let destination = path_wide(target);
        if unsafe {
            MoveFileExW(
                source.as_ptr(),
                destination.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(text(io::Error::last_os_error()));
        }
    }
    if ordinary(target, false) {
        Ok(())
    } else {
        Err("Không tìm thấy bản trước của ScreenShotTool.".into())
    }
}

pub fn ready() {
    let mut args = std::env::args_os().skip(1);
    let (Some(flag), Some(name), None) = (args.next(), args.next(), args.next()) else {
        return;
    };
    if flag != "--update-ready" {
        return;
    }
    let Some(name) = name.to_str().filter(|name| stage_name(name)) else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(folder) = parent(&exe) else { return };
    let stage = folder.join(name);
    if !ordinary(&stage, true) {
        return;
    }
    let Ok(manifest) = read_manifest(&stage) else {
        return;
    };
    if exe
        .file_name()
        .is_none_or(|file| file != manifest.target.as_str())
    {
        return;
    }
    let Some(pid) = read_pid(&stage.join("helper-pid")) else {
        return;
    };
    let failed = ordinary(&stage.join("update-failed"), false);
    if !failed && release::validate_resource(&exe, manifest.version).is_err() {
        return;
    }
    if create_file(
        &stage.join("ready"),
        std::process::id().to_string().as_bytes(),
    )
    .is_err()
    {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("screenshot-update-cleanup".into())
        .spawn(move || {
            if open_matching_process(pid, &stage.join("helper.exe"))
                .and_then(|helper| helper.map_or(Ok(()), |process| process.wait(35_000)))
                .is_ok()
                && !stage.join("backup.exe").exists()
            {
                cleanup(&stage);
            }
            if failed {
                crate::tray::message(
                    null_mut(),
                    TITLE,
                    "Bản cập nhật gặp lỗi. ScreenShotTool đã khôi phục bản trước đó.",
                );
            }
        });
}

fn open_matching_process(pid: u32, expected: &Path) -> Result<Option<Process>, String> {
    if pid == 0 || pid == std::process::id() {
        return Err("Mã tiến trình cập nhật không hợp lệ.".into());
    }
    let handle = unsafe { OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(None)
        } else {
            Err(text(error))
        };
    }
    let handle = Process(handle);
    if unsafe { WaitForSingleObject(handle.0, 0) } == WAIT_OBJECT_0 {
        return Ok(None);
    }
    let mut name = vec![0u16; 32768];
    let mut length = name.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.0, 0, name.as_mut_ptr(), &mut length) } == 0 {
        let error = io::Error::last_os_error();
        if unsafe { WaitForSingleObject(handle.0, 0) } == WAIT_OBJECT_0 {
            return Ok(None);
        }
        return Err(text(error));
    }
    let actual = PathBuf::from(OsString::from_wide(&name[..length as usize]));
    if fs::canonicalize(actual).map_err(text)? != fs::canonicalize(expected).map_err(text)? {
        return Err("Tiến trình cập nhật không khớp với ScreenShotTool.".into());
    }
    Ok(Some(handle))
}

struct Process(HANDLE);

impl Process {
    fn wait(&self, timeout: u32) -> Result<(), String> {
        match unsafe { WaitForSingleObject(self.0, timeout) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err("Tiến trình ScreenShotTool vẫn đang chạy.".into()),
            _ => Err(text(io::Error::last_os_error())),
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn read_manifest(stage: &Path) -> Result<Manifest, String> {
    let data = read_small(&stage.join("manifest.json"), 4096)?;
    let value: Value = serde_json::from_slice(&data).map_err(text)?;
    let manifest = || {
        let target = value["target"]
            .as_str()
            .filter(|value| target_name(value))?
            .to_owned();
        let version = Version::parse(value["version"].as_str()?)?;
        let size = usize::try_from(value["size"].as_u64()?).ok()?;
        let sha256 = value["sha256"]
            .as_str()
            .filter(|value| release::valid_sha(value))?
            .to_owned();
        (1..=release::MAX_ASSET)
            .contains(&size)
            .then_some(Manifest {
                target,
                version,
                size,
                sha256,
            })
    };
    manifest().ok_or_else(|| "Thông tin cập nhật không hợp lệ.".to_owned())
}

fn stage_name(value: &str) -> bool {
    value.strip_prefix(STAGE_PREFIX).is_some_and(|suffix| {
        suffix.len() == 32
            && suffix
                .bytes()
                .all(|ch| ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch))
    })
}

fn target_name(value: &str) -> bool {
    let path = Path::new(value);
    !value.contains(['\0', ':', '/', '\\'])
        && matches!(path.components().next(), Some(Component::Normal(_)))
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        && !value.eq_ignore_ascii_case("helper.exe")
}

fn ordinary(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        let correct_type = if directory {
            metadata.is_dir()
        } else {
            metadata.is_file()
        };
        correct_type && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    })
}

fn cleanup(stage: &Path) {
    if stage
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(stage_name)
        && ordinary(stage, true)
    {
        for filename in STAGE_FILES {
            let path = stage.join(filename);
            if ordinary(&path, false) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(stage);
    }
}

fn read_small(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    if !ordinary(path, false) {
        return Err(format!("Không đọc được {}.", path.display()));
    }
    let file = File::open(path).map_err(text)?;
    let mut data = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(text)?;
    if data.len() > limit {
        Err("Tệp cập nhật vượt quá kích thước cho phép.".into())
    } else {
        Ok(data)
    }
}

fn read_pid(path: &Path) -> Option<u32> {
    let data = read_small(path, 16).ok()?;
    std::str::from_utf8(&data).ok()?.trim().parse().ok()
}

fn create_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(text)?;
    file.write_all(data)
        .and_then(|()| file.sync_all())
        .map_err(text)
}

fn remove_file(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(text(error)),
    }
}

fn launch(path: &Path, flag: &str, argument: &str) -> Result<Child, String> {
    Command::new(path)
        .args([flag, argument])
        .current_dir(parent(path)?)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(text)
}

fn parent(path: &Path) -> Result<&Path, String> {
    path.parent()
        .ok_or_else(|| "Không tìm thấy thư mục cài đặt.".to_owned())
}

fn path_wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_checks_require_explicit_opt_in() {
        for config in [
            json!({}),
            json!({"auto_check_updates":false}),
            json!({"auto_check_updates":"true"}),
        ] {
            assert!(!automatic(&config));
        }
        assert!(automatic(&json!({"auto_check_updates":true})));
    }

    #[test]
    fn validates_only_reserved_stage_names_and_plain_installed_paths() {
        assert!(stage_name(
            ".sst-rust-update-0123456789abcdef0123456789abcdef"
        ));
        assert!(!stage_name(
            ".sst-native-update-0123456789abcdef0123456789abcdef"
        ));
        assert!(!stage_name(
            "other/.sst-rust-update-0123456789abcdef0123456789abcdef"
        ));
        assert!(!stage_name(
            ".sst-rust-update-0123456789abcdef0123456789abCdef"
        ));
        assert!(target_name("Screen Shot Tool.EXE"));
        for unavailable in [
            "helper.exe",
            "../ScreenShotTool.exe",
            "C:asset.exe",
            "target.exe:alternative.exe",
            "/x.exe",
        ] {
            assert!(!target_name(unavailable));
        }
    }
}
