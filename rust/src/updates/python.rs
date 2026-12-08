use std::fs::{self, File};
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

use crate::settings::{CONFIG, preserve_file};

const STAGE_PREFIX: &str = ".sst-update-";
const HISTORY: &str = "history";

fn stage() -> io::Result<Option<PathBuf>> {
    let Ok(name) = std::env::var("SCREENSHOTTOOL_UPDATE_ID") else {
        return Ok(None);
    };
    let Some(suffix) = name.strip_prefix(STAGE_PREFIX) else {
        return Ok(None);
    };
    if suffix.is_empty()
        || !suffix
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Ok(None);
    }
    let exe = std::env::current_exe()?;
    let folder = exe.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let stage = folder.join(name);
    Ok(current_entry(&stage, true)?.then_some(stage))
}

pub(crate) fn prepare() -> io::Result<bool> {
    let Some(stage) = stage()? else {
        return Ok(false);
    };
    let install = stage.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let backup = stage.join("previous");
    if current_entry(&backup, true)? {
        let source = backup.join("_internal");
        if current_entry(&source, true)? {
            preserve_data(&stage, &source, install)?;
        }
    }
    Ok(true)
}

pub(crate) fn pending() -> bool {
    stage().is_ok_and(|stage| stage.is_some())
}

pub(crate) fn ready() -> io::Result<()> {
    if let Some(stage) = stage()? {
        let marker = stage.join("ready");
        match File::create_new(&marker) {
            Ok(_) => (),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                current_entry(&marker, false)?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn preserve_data(stage: &Path, source: &Path, install: &Path) -> io::Result<()> {
    // Frozen onedir builds placed portable data under _internal. The legacy
    // helper removes that entire backup after the readiness file appears.
    let mut files = Vec::new();
    if current_entry(&source.join(HISTORY), true)? {
        for entry in fs::read_dir(source.join(HISTORY))? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                current_entry(&path, false)?;
                files.push(Path::new(HISTORY).join(path.file_name().unwrap()));
            }
        }
    }
    let has_config = current_entry(&source.join(CONFIG), false)?;
    if has_config {
        files.push(PathBuf::from(CONFIG));
    }
    if files.is_empty() {
        return Ok(());
    }

    let mut destination = install.to_owned();
    if !has_config || has_conflict(source, install, &files)? {
        let suffix = stage.file_name().unwrap().to_str().unwrap();
        destination = install.join(format!(
            "ScreenShotTool-legacy-data-{}",
            &suffix[STAGE_PREFIX.len()..]
        ));
        if !current_entry(&destination, true)? {
            fs::create_dir(&destination)?;
        }
    }
    if !has_config || files.len() > 1 {
        current_entry(&destination.join(HISTORY), true)?;
    }
    // The configuration activates portable mode. Publish it after its images.
    for file in files {
        let target = destination.join(&file);
        let bytes = fs::read(source.join(file))?;
        if current_entry(&target, false)? {
            if fs::read(&target)? != bytes {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
        } else {
            preserve_file(&target, &bytes)?;
        }
    }
    Ok(())
}

fn has_conflict(source: &Path, install: &Path, files: &[PathBuf]) -> io::Result<bool> {
    if files.len() > 1
        && matches!(current_entry(&install.join(HISTORY), true), Err(error) if error.kind() == io::ErrorKind::AlreadyExists)
    {
        return Ok(true);
    }
    for file in files {
        let target = install.join(file);
        match current_entry(&target, false) {
            Ok(true) if fs::read(&target)? != fs::read(source.join(file))? => return Ok(true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(true),
            result => {
                result?;
            }
        }
    }
    Ok(false)
}

fn current_entry(path: &Path, directory: bool) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if (directory && metadata.is_dir() || !directory && metadata.is_file())
                && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 =>
        {
            Ok(true)
        }
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
