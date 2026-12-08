use std::ffi::c_void;
use std::io;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::core::w;

pub(super) fn get(
    host: &str,
    path: &str,
    limit: usize,
    redirects: bool,
) -> Result<Vec<u8>, String> {
    let agent = wide(concat!("ScreenShotTool-rust/", env!("CARGO_PKG_VERSION")));
    let host = wide(host);
    let path = wide(path);
    let session = Handle::new(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    require(unsafe { WinHttpSetTimeouts(session.0, 7_500, 10_000, 10_000, 10_000) })?;
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) })?;
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    let policy = if redirects {
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP
    } else {
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER
    };
    require(unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        )
    })?;
    let headers = if redirects {
        w!("Accept: application/octet-stream\r\n")
    } else {
        w!("Accept: application/vnd.github+json\r\n")
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    require(unsafe { WinHttpSendRequest(request.0, headers, u32::MAX, null(), 0, 0, 0) })?;
    require(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;

    let mut status = 0u32;
    let mut bytes = 4u32;
    require(unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut bytes,
            null_mut(),
        )
    })?;
    match status {
        200 => {}
        403 | 429 => return Err("GitHub đang giới hạn yêu cầu cập nhật. Hãy thử lại sau.".into()),
        404 if !redirects => {
            return Err("Không tìm thấy bản phát hành công khai của ScreenShotTool.".into());
        }
        status => return Err(format!("GitHub trả về mã HTTP {status}.")),
    }

    let mut data = Vec::new();
    let mut buffer = [0u8; 32 * 1024];
    loop {
        if Instant::now() > deadline {
            return Err("Tải dữ liệu cập nhật quá thời gian cho phép.".into());
        }
        let mut count = 0;
        require(unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut count,
            )
        })?;
        let count = count as usize;
        if count == 0 {
            return Ok(data);
        }
        if count > limit.saturating_sub(data.len()) {
            return Err("Dữ liệu cập nhật vượt quá kích thước cho phép.".into());
        }
        data.extend_from_slice(&buffer[..count]);
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn require(success: i32) -> Result<(), String> {
    if success == 0 {
        Err(io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
