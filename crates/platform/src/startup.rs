//! Starting with Windows, by a line in the registry for this user alone. Whoever starts from there has the rights and the
//! priority of any other program. Windows' own settings keep beside it whether it may, which is only read here.

use crate::takeover::Yes;
use quartz_core::startup::{Startup, line};
use windows::Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Registry::*};
use windows_core::{HSTRING, Result, w};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: windows_core::PCWSTR = w!("Quartz");

fn exe() -> String {
    let path = std::env::current_exe();
    path.map_or_else(|_| String::new(), |path| path.display().to_string())
}

/// How it is now.
pub fn read(_: Yes) -> Startup {
    read_from(HKEY_CURRENT_USER, &exe())
}

pub fn turn(_: Yes, on: bool) -> Result<()> {
    turn_in(HKEY_CURRENT_USER, on, &exe())
}

fn value(root: HKEY, key: &str, of: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let key = HSTRING::from(key);
    let mut bytes = vec![0; 2048];
    let mut length = bytes.len() as u32;
    let into = Some(bytes.as_mut_ptr().cast());
    let read = unsafe { RegGetValueW(root, &key, NAME, of, None, into, Some(&mut length)) };
    read.is_ok().then(|| {
        bytes.truncate(length as usize);
        bytes
    })
}

fn read_from(root: HKEY, exe: &str) -> Startup {
    let run = value(root, RUN, RRF_RT_REG_SZ).map(|bytes| {
        let units = bytes
            .chunks_exact(2)
            .map(|two| u16::from_le_bytes([two[0], two[1]]));
        let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
        String::from_utf16_lossy(&units)
    });
    let approved = value(root, APPROVED, RRF_RT_REG_BINARY);
    Startup::of(run.as_deref(), approved.as_deref(), exe)
}

fn turn_in(root: HKEY, on: bool, exe: &str) -> Result<()> {
    let key = HSTRING::from(RUN);
    if !on {
        let gone = unsafe { RegDeleteKeyValueW(root, &key, NAME) };
        return if gone == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            gone.ok()
        };
    }
    let line = line(exe);
    let units: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let data = Some(units.as_ptr().cast());
    let size = 2 * units.len() as u32;
    unsafe { RegSetKeyValueW(root, &key, NAME, REG_SZ.0, data, size).ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a file of its own that Windows takes for a registry, and never in anybody's.
    #[test]
    fn it_is_turned_on_and_off_in_a_registry_of_its_own() {
        let folder = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        let file = folder.join(format!("startup-{}.hive", std::process::id()));
        let mut root = HKEY::default();
        let name = HSTRING::from(file.as_path());
        unsafe { RegLoadAppKeyW(&name, &mut root, KEY_ALL_ACCESS.0, REG_PROCESS_APPKEY, None) }
            .ok()
            .unwrap();
        let exe = r"D:\My apps\quartz.exe";
        assert_eq!(read_from(root, exe), Startup::Off);
        turn_in(root, false, exe).unwrap();
        turn_in(root, true, exe).unwrap();
        assert_eq!(read_from(root, exe), Startup::On);
        let moved = r"E:\Größe\quartz.exe";
        assert_eq!(read_from(root, moved), Startup::Elsewhere(exe.into()));
        turn_in(root, true, moved).unwrap();
        assert_eq!(read_from(root, moved), Startup::On);

        let approved = HSTRING::from(APPROVED);
        for (first, wanted) in [(3u8, Startup::Forbidden), (2, Startup::On)] {
            let bytes = [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
            let (data, size) = (Some(bytes.as_ptr().cast()), bytes.len() as u32);
            unsafe { RegSetKeyValueW(root, &approved, NAME, REG_BINARY.0, data, size) }
                .ok()
                .unwrap();
            assert_eq!(read_from(root, moved), wanted);
        }
        turn_in(root, false, moved).unwrap();
        assert_eq!(read_from(root, moved), Startup::Off);

        unsafe { RegCloseKey(root).ok().unwrap() };
        for end in ["", ".LOG1", ".LOG2"] {
            _ = std::fs::remove_file(format!("{}{end}", file.display()));
        }
    }
}
