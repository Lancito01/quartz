//! What someone copied, read only when they paste it, and what they copy here.

use std::path::PathBuf;
use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
    },
};

const CF_UNICODETEXT: u32 = 13;

/// For tests, the file `QUARTZ_CLIPBOARD` stands in for the real one, which is never touched by anything but the owner's own
/// copy of the program.
fn stand_in() -> Option<PathBuf> {
    match std::env::var_os("QUARTZ_CLIPBOARD") {
        Some(file) => Some(file.into()),
        None => (!crate::power::is_real()).then(PathBuf::new),
    }
}

pub fn text(window: HWND) -> Option<String> {
    if let Some(file) = stand_in() {
        return std::fs::read_to_string(file).ok();
    }
    unsafe {
        OpenClipboard(Some(window)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT).ok().and_then(|data| {
            let data = HGLOBAL(data.0);
            let start = GlobalLock(data) as *const u16;
            if start.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(start, GlobalSize(data) / 2);
            let end = all.iter().position(|unit| *unit == 0).unwrap_or(all.len());
            let text = String::from_utf16_lossy(&all[..end]);
            _ = GlobalUnlock(data);
            Some(text)
        });
        _ = CloseClipboard();
        text
    }
}

/// Whether it's there now. If not, nothing should be cut.
pub fn put(window: HWND, text: &str) -> bool {
    if let Some(file) = stand_in() {
        return std::fs::write(file, text).is_ok();
    }
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(window)).is_err() {
            return false;
        }
        let put = || -> windows_core::Result<()> {
            let data = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&units[..]))?;
            let to = GlobalLock(data) as *mut u16;
            if to.is_null() {
                _ = GlobalFree(Some(data));
                return Err(windows_core::Error::from_thread());
            }
            to.copy_from_nonoverlapping(units.as_ptr(), units.len());
            _ = GlobalUnlock(data);
            EmptyClipboard()
                .and_then(|()| SetClipboardData(CF_UNICODETEXT, Some(HANDLE(data.0))).map(|_| ()))
                // Windows only has it once that worked.
                .inspect_err(|_| _ = GlobalFree(Some(data)))
        };
        let done = put().is_ok();
        _ = CloseClipboard();
        done
    }
}
