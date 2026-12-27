use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};

const ASSET: &str = "ScreenShotTool.exe";
const LEGACY_ORIGINAL_FILENAME: &str = "ScreenShotTool-rust.exe";
pub(super) const MAX_ASSET: usize = 64 * 1024 * 1024;
const REPOSITORY: &str = "https://github.com/btanh258/ScreenShotTool";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Version([u16; 3]);

impl Version {
    // The 1.6.0 updater also checks the replacement's embedded Windows filename.
    // The transition build keeps that identity but downloads the new asset name.
    fn original_filename(self) -> &'static str {
        match self.0 {
            [1, 6, 0 | 1] => LEGACY_ORIGINAL_FILENAME,
            _ => ASSET,
        }
    }

    pub fn parse(tag: &str) -> Option<Self> {
        let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
        let mut version = [0; 3];
        for field in &mut version {
            let text = parts.next()?;
            if text.is_empty() || !text.bytes().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            *field = text.parse().ok()?;
        }
        parts.next().is_none().then_some(Self(version))
    }

    pub fn newer_than_installed(self) -> bool {
        let installed = Self::parse(concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            ".",
            env!("CARGO_PKG_VERSION_PATCH")
        ))
        .expect("Cargo version fits the executable version resource");
        self > installed || (self == installed && !env!("CARGO_PKG_VERSION_PRE").is_empty())
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(formatter, "{major}.{minor}.{patch}")
    }
}

pub(super) struct Release {
    pub version: Version,
    pub path: String,
    pub size: usize,
    pub sha256: String,
}

pub(super) fn select(data: &[u8]) -> Result<Option<Release>, String> {
    let entries: Vec<Value> = serde_json::from_slice(data).map_err(|error| error.to_string())?;
    let releases = entries.iter().filter_map(|entry| {
        if entry["draft"].as_bool() == Some(true) || entry["prerelease"].as_bool() == Some(true) {
            return None;
        }
        let tag = entry["tag_name"].as_str()?;
        let version = Version::parse(tag)?;
        let path = format!("/btanh258/ScreenShotTool/releases/download/{tag}/{ASSET}");
        let url = format!("{REPOSITORY}/releases/download/{tag}/{ASSET}");
        entry["assets"].as_array()?.iter().find_map(|asset| {
            if asset["name"].as_str() != Some(ASSET)
                || asset["browser_download_url"].as_str() != Some(url.as_str())
            {
                return None;
            }
            let size = usize::try_from(asset["size"].as_u64()?).ok()?;
            if !(1..=MAX_ASSET).contains(&size) {
                return None;
            }
            let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
            valid_sha(sha256).then(|| Release {
                version,
                path: path.clone(),
                size,
                sha256: sha256.to_ascii_lowercase(),
            })
        })
    });
    Ok(releases.max_by_key(|release| release.version))
}

pub(super) fn valid_sha(sha256: &str) -> bool {
    sha256.len() == 64 && sha256.bytes().all(|ch| ch.is_ascii_hexdigit())
}

pub(super) fn validate_bytes(data: &[u8], size: usize, sha256: &str) -> Result<(), String> {
    if data.len() != size {
        return Err("Kích thước tệp tải về không khớp với bản phát hành.".into());
    }
    if !format!("{:x}", Sha256::digest(data)).eq_ignore_ascii_case(sha256) {
        return Err("Mã kiểm tra SHA-256 của tệp cập nhật không khớp.".into());
    }
    if !windows_app(data) {
        return Err("Tệp cập nhật không phải ứng dụng Windows tương thích.".into());
    }
    Ok(())
}

fn windows_app(data: &[u8]) -> bool {
    const EXECUTABLE: u16 = 0x0002;
    const DLL: u16 = 0x2000;
    const GUI: u16 = 2;
    #[cfg(target_arch = "aarch64")]
    const MACHINE: u16 = 0xaa64;
    #[cfg(not(target_arch = "aarch64"))]
    const MACHINE: u16 = 0x8664;
    let words = |start: usize| {
        data.get(start..start + 2)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u16::from_le_bytes)
    };
    let Some(offset) = data
        .get(0x3c..0x40)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u32::from_le_bytes)
        .map(|offset| offset as usize)
    else {
        return false;
    };
    if offset < 0x40 || offset > data.len().saturating_sub(94) {
        return false;
    }
    data.starts_with(b"MZ")
        && data.get(offset..offset + 4) == Some(b"PE\0\0")
        && words(offset + 4) == Some(MACHINE)
        && words(offset + 20).is_some_and(|length| length >= 70)
        && words(offset + 22).is_some_and(|flags| flags & (EXECUTABLE | DLL) == EXECUTABLE)
        && words(offset + 24) == Some(0x20b)
        && words(offset + 24 + 68) == Some(GUI)
}

pub(super) fn validate_resource(path: &Path, expected: Version) -> Result<(), String> {
    if resource_identity(path) == Some(expected) {
        Ok(())
    } else {
        Err("Thông tin trong tệp không khớp với bản phát hành ScreenShotTool Rust.".into())
    }
}

pub(super) fn has_identity(path: &Path) -> bool {
    resource_identity(path).is_some()
}

fn resource_identity(path: &Path) -> Option<Version> {
    let path = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), null_mut()) };
    if size == 0 || size > 1024 * 1024 {
        return None;
    }
    let mut info = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, info.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let query = |name: &str| {
        let name = name.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut data = null_mut();
        let mut length = 0;
        let found =
            unsafe { VerQueryValueW(info.as_ptr().cast(), name.as_ptr(), &mut data, &mut length) };
        (found != 0 && !data.is_null()).then_some((data.cast::<u8>(), length as usize))
    };
    let (fixed, length) = query("\\")?;
    if length < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    let fixed = unsafe { fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    if fixed.dwSignature != 0xfeef04bd {
        return None;
    }
    let version = Version([
        (fixed.dwFileVersionMS >> 16) as u16,
        fixed.dwFileVersionMS as u16,
        (fixed.dwFileVersionLS >> 16) as u16,
    ]);
    let (languages, length) = query("\\VarFileInfo\\Translation")?;
    for encoding in unsafe { std::slice::from_raw_parts(languages, length) }
        .as_chunks::<4>()
        .0
    {
        let language = u16::from_le_bytes([encoding[0], encoding[1]]);
        let codepage = u16::from_le_bytes([encoding[2], encoding[3]]);
        let key = format!("\\StringFileInfo\\{language:04x}{codepage:04x}\\OriginalFilename");
        if let Some((original, length)) = query(&key)
            && (1..=100).contains(&length)
        {
            let original = unsafe { std::slice::from_raw_parts(original, length * 2) };
            let original = original
                .as_chunks::<2>()
                .0
                .iter()
                .map(|ch| u16::from_le_bytes([ch[0], ch[1]]));
            if original
                .take_while(|&ch| ch != 0)
                .eq(version.original_filename().encode_utf16())
            {
                return Some(version);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_only_the_two_legacy_resource_names() {
        for patch in [0, 1] {
            assert_eq!(
                Version([1, 6, patch]).original_filename(),
                "ScreenShotTool-rust.exe"
            );
        }
        assert_eq!(Version([1, 6, 2]).original_filename(), "ScreenShotTool.exe");
        assert_eq!(Version([1, 7, 0]).original_filename(), "ScreenShotTool.exe");
    }

    #[test]
    fn selects_only_stable_canonical_asset_with_digest() {
        let candidate = |tag: &str,
                         asset: &str,
                         host: &str,
                         prerelease: bool,
                         digest: Option<String>| {
            json!({
                "tag_name": tag,
                "prerelease": prerelease,
                "assets": [{
                    "name": asset,
                    "browser_download_url": format!("{host}/btanh258/ScreenShotTool/releases/download/{tag}/{asset}"),
                    "size": 1000,
                    "digest": digest,
                }],
            })
        };
        let github = "https://github.com";
        let digest = Some(format!("sha256:{}", "01".repeat(32)));
        let releases = json!([
            candidate("v2.1.0", ASSET, github, false, digest.clone()),
            candidate("v2.0.9", ASSET, github, false, digest.clone()),
            candidate("v2.1.1", ASSET, github, true, digest.clone()),
            candidate(
                "v3.0.0",
                "ScreenShotTool-rust.exe",
                github,
                false,
                digest.clone()
            ),
            candidate(
                "v3.1.0",
                ASSET,
                "https://other.example",
                false,
                digest.clone()
            ),
            candidate("v4.0.0", ASSET, github, false, None),
        ]);
        let selected = select(&serde_json::to_vec(&releases).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(selected.version, Version([2, 1, 0]));
        assert_eq!(
            selected.path,
            "/btanh258/ScreenShotTool/releases/download/v2.1.0/ScreenShotTool.exe"
        );
        assert_eq!(selected.sha256, "01".repeat(32));
    }

    #[test]
    fn rejects_unverified_size_hash_and_pe() {
        let data = b"not an executable";
        assert!(
            validate_bytes(data, data.len() - 1, "")
                .unwrap_err()
                .contains("Kích thước")
        );
        assert!(
            validate_bytes(data, data.len(), "")
                .unwrap_err()
                .contains("SHA-256")
        );
        assert!(
            validate_bytes(data, data.len(), &format!("{:x}", Sha256::digest(data)))
                .unwrap_err()
                .contains("Windows")
        );
    }

    #[test]
    fn recognizes_the_packaged_executable_identity_and_architecture() {
        let executable = std::env::current_exe().unwrap();
        let data = std::fs::read(&executable).unwrap();
        let version = Version::parse(concat!(
            env!("CARGO_PKG_VERSION_MAJOR"),
            ".",
            env!("CARGO_PKG_VERSION_MINOR"),
            ".",
            env!("CARGO_PKG_VERSION_PATCH")
        ))
        .unwrap();
        assert_eq!(resource_identity(&executable), Some(version));
        assert!(windows_app(&data));
    }
}
