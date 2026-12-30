//! Asking a server for something small.

use quartz_core::remote::Policy;
use std::{cell::Cell, net::IpAddr, time::Duration};
use windows::Win32::Networking::{
    WinHttp::*,
    WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6, SOCKADDR_STORAGE},
};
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

pub(crate) struct Handle(pub(crate) *mut core::ffi::c_void);

// A handle of WinHTTP can be used from another thread than made it, one at a time.
unsafe impl Send for Handle {}

impl Handle {
    pub(crate) fn new(handle: *mut core::ffi::c_void) -> Result<Self> {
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
    send(host, &Request::get(path), most)
}

/// What's asked, and how.
pub struct Request<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub body: &'a str,
    /// Lines like `name: value`, or nothing.
    pub headers: &'a str,
    /// Takes a certificate nobody can vouch for, as a device at home has one of its own.
    pub own_certificate: bool,
    /// Sends nothing if what's at the other end of the connection isn't allowed, whatever its name said.
    pub only: Option<Policy>,
    /// Asks to go on as a WebSocket.
    pub upgrade: bool,
}

impl<'a> Request<'a> {
    pub fn get(path: &'a str) -> Self {
        Self {
            method: "GET",
            path,
            body: "",
            headers: "",
            own_certificate: false,
            only: None,
            upgrade: false,
        }
    }
}

/// An answer that's being read. The handles close in the order they're in.
pub struct Answer {
    pub(crate) request: Handle,
    _connection: Handle,
    _session: Handle,
    pub status: u32,
}

impl Answer {
    /// The next of it, which is waited for. Nothing is left once that's 0 long.
    pub fn read(&self, into: &mut [u8]) -> Result<usize> {
        let mut read = 0;
        unsafe {
            WinHttpReadData(
                self.request.0,
                into.as_mut_ptr().cast(),
                into.len() as u32,
                &mut read,
            )?;
        }
        Ok(read as usize)
    }
}

const SENDS: u32 = WINHTTP_CALLBACK_STATUS_SENDING_REQUEST | WINHTTP_CALLBACK_STATUS_REQUEST_SENT;

/// What a connection is checked against just before anything goes over it.
struct Check {
    only: Policy,
    refused: Cell<bool>,
}

fn address_of(socket: &SOCKADDR_STORAGE) -> Option<IpAddr> {
    match socket.ss_family {
        AF_INET => {
            let v4 = unsafe { &*(&raw const *socket).cast::<SOCKADDR_IN>() };
            Some(IpAddr::from(
                unsafe { v4.sin_addr.S_un.S_addr }.to_ne_bytes(),
            ))
        }
        AF_INET6 => {
            let v6 = unsafe { &*(&raw const *socket).cast::<SOCKADDR_IN6>() };
            Some(IpAddr::from(unsafe { v6.sin6_addr.u.Byte }))
        }
        _ => None,
    }
}

/// WinHTTP calls this on the thread that's sending, once the connection is there.
unsafe extern "system" fn sending(
    handle: *mut core::ffi::c_void,
    context: usize,
    status: u32,
    _info: *mut core::ffi::c_void,
    _length: u32,
) {
    if context == 0 || status != WINHTTP_CALLBACK_STATUS_SENDING_REQUEST {
        return;
    }
    let check = unsafe { &*(context as *const Check) };
    let mut info = WINHTTP_CONNECTION_INFO {
        cbSize: size_of::<WINHTTP_CONNECTION_INFO>() as u32,
        ..Default::default()
    };
    let mut size = info.cbSize;
    let got = unsafe {
        WinHttpQueryOption(
            handle,
            WINHTTP_OPTION_CONNECTION_INFO,
            Some((&raw mut info).cast()),
            &mut size,
        )
    };
    let address = got.ok().and_then(|()| address_of(&info.RemoteAddress));
    if !address.is_some_and(|address| check.only.allows(address)) {
        check.refused.set(true);
        unsafe { _ = WinHttpCloseHandle(handle) };
    }
}

/// Asks, and waits `patience` for each step of the answer.
pub fn open(host: &Host, what: &Request, patience: Duration) -> Result<Answer> {
    let patience = patience.as_millis() as i32;
    let (name, path) = (HSTRING::from(&host.name), HSTRING::from(what.path));
    let method = HSTRING::from(what.method);
    // What's on the same network is asked directly.
    let proxy = if (host.strict && !host.secure) || what.own_certificate || what.only.is_some() {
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
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, patience)?;
        let connection = Handle::new(WinHttpConnect(session.0, &name, host.port, 0))?;
        let flags = if host.secure {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            &method,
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
        if host.secure && what.own_certificate {
            let ignored: u32 = SECURITY_FLAG_IGNORE_UNKNOWN_CA
                | SECURITY_FLAG_IGNORE_CERT_CN_INVALID
                | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID;
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_SECURITY_FLAGS,
                Some(&ignored.to_ne_bytes()),
            )?;
        }
        if what.upgrade {
            WinHttpSetOption(Some(request.0), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)?;
        }
        let check = what.only.map(|only| Check {
            only,
            refused: Cell::new(false),
        });
        if check.is_some() {
            WinHttpSetStatusCallback(request.0, Some(sending), SENDS, 0);
        }
        let context = check
            .as_ref()
            .map_or(0, |check| std::ptr::from_ref(check) as usize);
        let headers: Vec<u16> = what.headers.encode_utf16().collect();
        let body = what.body.as_bytes();
        let sent = WinHttpSendRequest(
            request.0,
            (!headers.is_empty()).then_some(&headers[..]),
            (!body.is_empty()).then_some(body.as_ptr().cast()),
            body.len() as u32,
            body.len() as u32,
            context,
        );
        if check.as_ref().is_some_and(|check| check.refused.get()) {
            // Closed already, in the callback.
            std::mem::forget(request);
            return Err(windows_core::Error::new(
                windows::Win32::Foundation::E_ACCESSDENIED,
                "that address isn't allowed",
            ));
        }
        sent?;
        // The check is on our stack, and nothing is called with it after this.
        if check.is_some() {
            WinHttpSetStatusCallback(request.0, None, SENDS, 0);
        }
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
        Ok(Answer {
            request,
            _connection: connection,
            _session: session,
            status,
        })
    }
}

/// The status and all of the answer, but not more than `most`.
pub fn send(host: &Host, what: &Request, most: usize) -> Result<(u32, Vec<u8>)> {
    let answer = open(host, what, Duration::from_secs(10))?;
    let (mut all, mut part) = (Vec::new(), [0u8; 4096]);
    while all.len() < most {
        let read = answer.read(&mut part)?;
        if read == 0 {
            break;
        }
        all.extend_from_slice(&part[..read]);
    }
    Ok((answer.status, all))
}
