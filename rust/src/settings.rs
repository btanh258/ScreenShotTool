use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
use serde_json::{Map, Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering},
};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::core::w;

pub(crate) const CONFIG: &str = "ScreenShotTool_config.json";
const HISTORY_LIMIT: usize = 20;
const RECENT_LIMIT: usize = 8;
static FILES: Mutex<()> = Mutex::new(());
static NEXT_TEMP: AtomicU32 = AtomicU32::new(0);

fn directories() -> (PathBuf, PathBuf) {
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_owned))
        .unwrap_or_else(|| PathBuf::from("."));
    if executable.join(CONFIG).is_file() {
        return (executable.clone(), executable);
    }
    let data = std::env::var_os("APPDATA")
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(path).join("ScreenShotTool"))
        .unwrap_or_else(|| executable.clone());
    (data, executable)
}

fn read_values(data: &Path, executable: &Path) -> Map<String, Value> {
    [
        data.join(CONFIG),
        std::env::current_dir().unwrap_or_default().join(CONFIG),
        executable.join(CONFIG),
    ]
    .into_iter()
    .find_map(|path| {
        let bytes = fs::read(path).ok()?;
        let json = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        serde_json::from_slice(json).ok()
    })
    .unwrap_or_default()
}

pub fn load() -> Value {
    let (data, executable) = directories();
    let mut values = read_values(&data, &executable);
    for (key, fallback) in [
        ("color", json!("#ff0000")),
        ("width", json!(4)),
        ("capture_hotkey", json!("Alt+X")),
        ("theme", json!("system")),
        ("season", json!("auto")),
        ("editor_hotkeys", json!({})),
    ] {
        values.entry(key).or_insert(fallback);
    }
    Value::Object(values)
}

pub fn set(key: &str, value: Value) -> Result<(), String> {
    set_values(&[(key, value)])
}

pub fn set_values(values: &[(&str, Value)]) -> Result<(), String> {
    let _guard = FILES.lock().map_err(|error| error.to_string())?;
    let (data, executable) = directories();
    update_values(&data, &executable, values)
}

fn update_values(data: &Path, executable: &Path, values: &[(&str, Value)]) -> Result<(), String> {
    // Preserve unreadable preferences instead of silently overwriting them on the next edit.
    let mut config = match fs::read(data.join(CONFIG)) {
        Ok(bytes) => {
            let raw = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
            match serde_json::from_slice::<Map<String, Value>>(raw) {
                Ok(config) => config,
                Err(_) => {
                    let backup = data.join(format!(
                        "{CONFIG}.{}.{}.bak",
                        std::process::id(),
                        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
                    ));
                    preserve_file(&backup, &bytes)
                        .map_err(|e| format!("Không thể sao lưu cấu hình bị lỗi. {e}"))?;
                    read_values(data, executable)
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => read_values(data, executable),
        Err(error) => return Err(error.to_string()),
    };
    for (key, value) in values {
        if *key == "editor_hotkeys"
            && let (Some(existing), Some(changes)) = (
                config.get_mut(*key).and_then(Value::as_object_mut),
                value.as_object(),
            )
        {
            existing.extend(changes.clone());
        } else {
            config.insert((*key).to_owned(), value.clone());
        }
    }
    let bytes = serde_json::to_vec_pretty(&config).map_err(|error| error.to_string())?;
    let temporary = TemporaryFile::write(data, &bytes).map_err(|error| error.to_string())?;
    move_file(&temporary.0, &data.join(CONFIG), true).map_err(|error| error.to_string())
}

pub(crate) fn dark_theme(config: &Value) -> bool {
    match config["theme"].as_str() {
        Some("dark") => true,
        Some("light") => false,
        _ => {
            let mut light = 1u32;
            let mut bytes = size_of::<u32>() as u32;
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                    w!("AppsUseLightTheme"),
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&mut light as *mut u32).cast(),
                    &mut bytes,
                )
            };
            status == 0 && light == 0
        }
    }
}

pub(crate) fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    PngEncoder::new(&mut data)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    Ok(data)
}

pub(crate) fn record_png(data: &[u8], name: &str) -> Result<PathBuf, String> {
    let _guard = FILES.lock().map_err(|error| error.to_string())?;
    let folder = directories().0.join("history");
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };
    let stamp = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds,
    );
    write_history(&folder, &stamp, data, name)
}

fn write_history(folder: &Path, stamp: &str, data: &[u8], name: &str) -> Result<PathBuf, String> {
    let temporary = TemporaryFile::write(folder, data).map_err(|error| error.to_string())?;
    let mut collision = history_entries(folder)
        .unwrap_or_default()
        .iter()
        .filter_map(|path| {
            path.file_stem()?
                .to_str()?
                .strip_prefix(stamp)?
                .split("__")
                .next()?
                .parse::<usize>()
                .ok()
        })
        .max()
        .and_then(|value| value.checked_add(1))
        .unwrap_or(0);
    let path = loop {
        let path = folder.join(format!("{stamp}{collision:04}__{name}"));
        match move_file(&temporary.0, &path, false) {
            Ok(()) => break path,
            Err(error) if matches!(error.raw_os_error(), Some(code) if code as u32 == ERROR_ALREADY_EXISTS || code as u32 == ERROR_FILE_EXISTS) =>
            {
                collision += 1;
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    if let Ok(entries) = history_entries(folder) {
        for old in entries.into_iter().skip(HISTORY_LIMIT) {
            let _ = fs::remove_file(old);
        }
    }
    Ok(path)
}

// Preserve the chronological prefix and collision index even for long scroll
// sessions. The suffix is the original Save As suggestion, not a window title.
pub(crate) fn history_suggestion(path: &Path) -> Option<&Path> {
    let (stamp, suggestion) = path.file_name()?.to_str()?.split_once("__")?;
    if !valid_stamp(stamp) {
        return None;
    }
    let stem = suggestion
        .strip_prefix("Screenshot_")?
        .strip_suffix(".png")?;
    let (app_date, time) = stem.rsplit_once('_')?;
    let (app, date) = app_date.rsplit_once('_')?;
    if app.is_empty()
        || app.chars().count() > 48
        || !app
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        || time.len() != 6
        || !time.bytes().all(|c| c.is_ascii_digit())
        || date.len() != 10
        || !date.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 4 | 7) {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return None;
    }
    Some(Path::new(suggestion))
}

// Both the original Python client and the native client stamp captures with
// YYYYMMDD-HHMMSS followed by fractional seconds and an optional collision index.
fn capture_name(path: &Path) -> bool {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    valid_stamp(stem) || history_suggestion(path).is_some()
}

fn valid_stamp(stem: &str) -> bool {
    let mut parts = stem.split('-');
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    matches!((parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(date), Some(time), Some(fraction), None) if date.len()==8 && time.len()==6 && (3..=10).contains(&fraction.len()) && digits(date) && digits(time) && digits(fraction))
}

fn history_entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file() && capture_name(&path) {
            paths.push(path);
        }
    }
    paths.sort_unstable_by(|left, right| right.file_name().cmp(&left.file_name()));
    Ok(paths)
}

pub fn recent() -> Vec<PathBuf> {
    let mut paths = history_entries(&directories().0.join("history")).unwrap_or_default();
    paths.truncate(RECENT_LIMIT);
    paths
}

pub fn clear_history() -> Result<(), String> {
    let _guard = FILES.lock().map_err(|error| error.to_string())?;
    let entries =
        history_entries(&directories().0.join("history")).map_err(|error| error.to_string())?;
    let mut failure = None;
    for path in entries {
        if let Err(error) = fs::remove_file(path)
            && error.kind() != io::ErrorKind::NotFound
        {
            failure.get_or_insert(error.to_string());
        }
    }
    failure.map_or(Ok(()), Err)
}

struct TemporaryFile(PathBuf);

pub(crate) fn preserve_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let temporary = TemporaryFile::write(folder, bytes)?;
    move_file(&temporary.0, path, false)
}

impl TemporaryFile {
    fn write(folder: &Path, bytes: &[u8]) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let (temporary, mut file) = loop {
            let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = folder.join(format!(
                ".screenshottool-{}-{sequence}.tmp",
                std::process::id()
            ));
            match open_new(&path) {
                Ok(file) => break (Self(path), file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        result?;
        Ok(temporary)
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn open_new(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

fn move_file(source: &Path, target: &Path, replace: bool) -> io::Result<()> {
    let name = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let source = name(source);
    let target = name(target);
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new() -> Self {
            let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let folder = std::env::temp_dir().join(format!(
                "screenshottool-test-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn malformed_preferences_are_preserved_before_recovery() {
        let folder = TestFolder::new();
        let broken = br#"{"theme":"dark","unknown":"#;
        fs::write(folder.0.join(CONFIG), broken).unwrap();
        for width in [3, 5] {
            update_values(&folder.0, &folder.0, &[("width", json!(width))]).unwrap();
        }
        let backup = fs::read_dir(&folder.0)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "bak"))
            .collect::<Vec<_>>();
        assert_eq!(backup.len(), 1);
        assert_eq!(fs::read(&backup[0]).unwrap(), broken);
        assert_eq!(read_values(&folder.0, &folder.0)["width"], json!(5));
    }

    #[test]
    fn settings_updates_keep_unknown_legacy_values_including_nested_shortcuts() {
        let folder = TestFolder::new();
        let config = folder.0.join(CONFIG);
        fs::write(&config, b"\xef\xbb\xbf{\"extension\":true,\"theme\":\"dark\",\"editor_hotkeys\":{\"custom\":\"X\"}}").unwrap();
        update_values(
            &folder.0,
            &folder.0,
            &[
                ("theme", json!("light")),
                ("editor_hotkeys", json!({"undo": "Ctrl+Z"})),
            ],
        )
        .unwrap();
        let values = read_values(&folder.0, &folder.0);
        assert_eq!(values["theme"], json!("light"));
        assert_eq!(values["extension"], json!(true));
        assert_eq!(
            values["editor_hotkeys"],
            json!({"custom": "X", "undo": "Ctrl+Z"})
        );
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    }

    #[test]
    fn history_cleanup_ignores_unrelated_png_files() {
        let folder = TestFolder::new();
        let other = folder.0.join("000-my-photo.png");
        fs::write(&other, b"keep").unwrap();
        for _ in 0..21 {
            write_history(
                &folder.0,
                "20261208-170225-532",
                b"capture",
                "Screenshot_test_2026-12-08_170225.png",
            )
            .unwrap();
        }
        assert_eq!(fs::read(other).unwrap(), b"keep");
        assert_eq!(history_entries(&folder.0).unwrap().len(), 20);
        assert!(capture_name(Path::new("20260318-120000-000.PNG")));
        assert!(capture_name(Path::new("20260318-120000-123456.png")));
        assert!(!capture_name(Path::new("20260318-120000-123-edit.png")));
        assert!(!capture_name(Path::new(
            "20260318-120000-123__Screenshot_notes.png"
        )));
        let name = "Screenshot_dev_app_2027-01-02_110347.png";
        let file = format!("20270102-110347-0120000__{name}");
        assert_eq!(history_suggestion(Path::new(&file)), Some(Path::new(name)));
    }

    #[test]
    fn history_does_not_overwrite_captures_with_the_same_stamp_and_keeps_twenty() {
        let folder = TestFolder::new();
        let mut paths = Vec::new();
        let stamp = "20261208-170225-532";
        for index in 0..23u8 {
            paths.push(
                write_history(
                    &folder.0,
                    stamp,
                    &[index],
                    "Screenshot_test_2026-12-08_170225.png",
                )
                .unwrap(),
            );
        }
        assert_eq!(
            history_entries(&folder.0).unwrap(),
            paths[3..].iter().rev().cloned().collect::<Vec<_>>()
        );
        assert_eq!(fs::read(&paths[3]).unwrap(), [3]);
        assert_eq!(fs::read(paths.last().unwrap()).unwrap(), [22]);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 20);
    }
}
