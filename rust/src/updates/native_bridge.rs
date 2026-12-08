use super::{create_file, ordinary, parent, read_pid, read_small, remove_file, target_name};
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::time::Duration;

const LEGACY_STAGE_MARKERS: [&str; 4] = ["helper-pid", "ready", "rust-ready", "target"];

pub(super) fn ready(name: &OsStr) {
    if !name.to_str().is_some_and(valid_stage_name) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Ok(folder) = parent(&exe) else { return };
    let stage = folder.join(name);
    let Some(filename) = exe
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|name| target_name(name))
    else {
        return;
    };
    if !ordinary(&stage, true) || !ordinary(&stage.join("backup.exe"), false) {
        return;
    }
    let Ok(target) = read_small(&stage.join("target"), 1024) else {
        return;
    };
    if target.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&target) != filename.as_bytes() {
        return;
    }
    if read_pid(&stage.join("helper-pid")).is_none_or(|pid| pid == 0)
        || !ordinary(&stage.join("helper.exe"), false)
        || !ordinary(&stage.join("bridge.exe"), false)
    {
        return;
    }

    if create_file(
        &stage.join("rust-ready"),
        std::process::id().to_string().as_bytes(),
    )
    .is_err()
    {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("screenshot-native-bridge-cleanup".into())
        .spawn(move || clean(&stage));
}

fn valid_stage_name(value: &str) -> bool {
    value
        .strip_prefix(".sst-native-update-")
        .is_some_and(|suffix| {
            suffix.len() == 32
                && suffix
                    .bytes()
                    .all(|ch| ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch))
        })
}

fn clean(stage: &Path) {
    // The old updater retires the backup only after accepting readiness. Windows
    // keeps both .NET images locked until their processes release them.
    for _ in 0..100 {
        if !ordinary(stage, true) || stage.join("update-failed").exists() {
            return;
        }
        if !stage.join("backup.exe").exists()
            && ordinary(&stage.join("ready"), false)
            && ["helper.exe", "bridge.exe"].into_iter().all(|name| {
                let path = stage.join(name);
                (!path.exists() || ordinary(&path, false)) && remove_file(&path).is_ok()
            })
        {
            for name in LEGACY_STAGE_MARKERS {
                let path = stage.join(name);
                if ordinary(&path, false) {
                    let _ = fs::remove_file(path);
                }
            }
            let _ = fs::remove_dir(stage);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
