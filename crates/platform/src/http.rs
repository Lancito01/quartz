//! Asking a server for something small.

use std::time::Duration;
use windows::Win32::Networking::WinHttp::*;
use windows_core::{HSTRING, PCWSTR, Result, w};

#[derive(Clone)]
pub struct Host {
    pub name: String,
    pub port: u16,
    pub secure: bool,
    /// Goes nowhere else, and neither keeps nor says anything about who asks.
    pub strict: bool,
}

impl Host {
    pub fn of(name: &str) -> Self {
        Self {
            name: name.into(),
            port: 443,
            secure: true,
            strict: false,
        }
    }
}

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(handle: *mut core::ffi::c_void) -> Result<Self> {
        if handle.is_null() {
            Err(windows_core::Error::from_thread())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { _ = WinHttpCloseHandle(self.0) };
    }
}

/// The status and the text of an answer. Everything is opened for this one alone, as the next is minutes away.
pub fn request(host: &Host, path: &str) -> Result<(u32, String)> {
    // An answer is a few hundred bytes, and a search a few thousand.
    request_up_to(host, path, 256 * 1024)
}

/// The same for what can be larger, but not than this.
pub fn request_up_to(host: &Host, path: &str, most: usize) -> Result<(u32, String)> {
    let (status, body) = fetch(host, path, most)?;
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

/// The same for what isn't text.
pub fn fetch(host: &Host, path: &str, most: usize) -> Result<(u32, Vec<u8>)> {
    const PATIENCE: Duration = Duration::from_secs(10);
    let patience = PATIENCE.as_millis() as i32;
    let (name, path) = (HSTRING::from(&host.name), HSTRING::from(path));
    let proxy = if host.strict && !host.secure {
        WINHTTP_ACCESS_TYPE_NO_PROXY
    } else {
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
    };
    unsafe {
        // Says what kind of program asks, and nothing about whose it is.
        let session = Handle::new(WinHttpOpen(
            w!("status-bar/1.0"),
            proxy,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, patience, patience, patience, patience)?;
        let connection = Handle::new(WinHttpConnect(session.0, &name, host.port, 0))?;
        let flags = if host.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ))?;
        if host.strict {
            let without: u32 = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
            let without = without.to_ne_bytes();
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&without),
            )?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
        let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
        while all.len() < most {
            let mut read = 0;
            WinHttpReadData(
                request.0,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                break;
            }
            all.extend_from_slice(&part[..read as usize]);
        }
        Ok((status, all))
    }
}
