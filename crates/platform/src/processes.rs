//! What a process is, by its number.

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
};
use windows_core::PWSTR;

fn of<T>(pid: u32, ask: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let answer = ask(process);
        _ = CloseHandle(process);
        answer
    }
}

/// Where its file is.
pub fn path(pid: u32) -> Option<String> {
    of(pid, |process| unsafe {
        let mut path = [0; 1024];
        let mut length = path.len() as u32;
        let into = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, into, &mut length).ok()?;
        Some(String::from_utf16_lossy(&path[..length as usize]))
    })
}

/// The id of the packaged app it belongs to, if it's one.
pub fn package(pid: u32) -> Option<String> {
    of(pid, |process| unsafe {
        let mut id = [0; 256];
        let mut length = id.len() as u32;
        let into = Some(PWSTR(id.as_mut_ptr()));
        let found = GetApplicationUserModelId(process, &mut length, into).is_ok();
        // The length counts the zero at the end.
        found.then(|| String::from_utf16_lossy(&id[..(length as usize).saturating_sub(1)]))
    })
}

fn short(file: &str) -> String {
    let file = file.to_lowercase();
    let name = file.rsplit('\\').next().unwrap_or(&file);
    name.strip_suffix(".exe").unwrap_or(name).to_owned()
}

/// The name of its file, lowercase and without `.exe`.
pub fn name(pid: u32) -> Option<String> {
    path(pid).map(|path| short(&path))
}

/// Any process with one of these names.
pub fn find(names: &[String]) -> Option<u32> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        let mut more = Process32FirstW(all, &mut entry).is_ok();
        while more && found.is_none() {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = short(&String::from_utf16_lossy(&entry.szExeFile[..end]));
            found = names.contains(&name).then_some(entry.th32ProcessID);
            more = Process32NextW(all, &mut entry).is_ok();
        }
        _ = CloseHandle(all);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_very_process() {
        let ours = name(std::process::id()).unwrap();
        assert!(ours.starts_with("quartz_platform"), "{ours}");
        assert!(name(find(&[ours.clone()]).unwrap()).unwrap() == ours);
        assert_eq!(package(std::process::id()), None);
        assert_eq!(find(&["no program has this name".into()]), None);
    }
}
