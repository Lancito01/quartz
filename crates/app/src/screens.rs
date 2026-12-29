//! The monitors there are.

use quartz_core::screens::{ALL, PRIMARY, chosen};
use serde_json::Value;
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        HiDpi::*,
        WindowsAndMessaging::{GetCursorPos, MONITORINFOF_PRIMARY},
    },
};
use windows_core::BOOL;

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Like `\\.\DISPLAY1`.
    pub name: String,
    pub rect: RECT,
    /// Without the taskbar.
    pub work: RECT,
    pub scale: f32,
    pub primary: bool,
}

impl Screen {
    pub fn has(&self, at: POINT) -> bool {
        let rect = self.rect;
        (rect.left..rect.right).contains(&at.x) && (rect.top..rect.bottom).contains(&at.y)
    }
}

pub fn screens() -> Vec<Screen> {
    if let Some(pretended) = pretended() {
        return pretended;
    }
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        TRUE
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    unsafe { _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut monitors as isize)) };
    let screen = |monitor: HMONITOR| {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }.as_bool() {
            return None;
        }
        let end = info
            .szDevice
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(info.szDevice.len());
        let (mut dpi, mut same) = (96, 96);
        unsafe { _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same) };
        Some(Screen {
            name: String::from_utf16_lossy(&info.szDevice[..end]),
            rect: info.monitorInfo.rcMonitor,
            work: info.monitorInfo.rcWork,
            scale: dpi as f32 / 96.0,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    };
    monitors.into_iter().filter_map(screen).collect()
}

/// For tests: monitors from the file `QUARTZ_SCREENS` names, so that they can come, go and change their scaling while the
/// real ones stay as they are.
fn pretended() -> Option<Vec<Screen>> {
    let text = std::fs::read_to_string(std::env::var_os("QUARTZ_SCREENS")?).ok()?;
    let one = |screen: &Value| {
        let side = |i: usize| Some(screen["rect"][i].as_i64()? as i32);
        let rect = RECT {
            left: side(0)?,
            top: side(1)?,
            right: side(2)?,
            bottom: side(3)?,
        };
        Some(Screen {
            name: screen["name"].as_str()?.into(),
            rect,
            work: rect,
            scale: screen["scale"].as_f64()? as f32,
            primary: screen["primary"].as_bool()?,
        })
    };
    let screens: Vec<Value> = serde_json::from_str(&text).ok()?;
    Some(screens.iter().filter_map(one).collect())
}

/// Those that get a bar, the main one first.
pub fn with_a_bar(setting: &str) -> Vec<Screen> {
    let all = screens();
    let names: Vec<_> = all
        .iter()
        .map(|screen| (screen.name.as_str(), screen.primary))
        .collect();
    // For tests, which stay on one monitor unless they name others.
    let instead = std::env::var("QUARTZ_MONITOR").ok();
    let setting = match &instead {
        Some(name) if [ALL, PRIMARY].contains(&setting) && !name.is_empty() => name,
        _ => setting,
    };
    chosen(setting, &names)
        .into_iter()
        .map(|index| all[index].clone())
        .collect()
}

/// The one with the pointer, whether it has a bar or not.
pub fn under_pointer() -> Option<Screen> {
    let mut at = POINT::default();
    unsafe { _ = GetCursorPos(&mut at) };
    let mut all = screens();
    let index = all.iter().position(|screen| screen.has(at));
    let index = index.or_else(|| all.iter().position(|screen| screen.primary))?;
    Some(all.swap_remove(index))
}

/// What the settings window offers. The number is the one in the name Windows gives it.
pub fn choices() -> Vec<(String, String)> {
    let number = |name: &str| {
        let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
        digits.to_owned()
    };
    let mut all: Vec<_> = screens()
        .into_iter()
        .map(|screen| (screen.name.clone(), number(&screen.name)))
        .collect();
    all.sort();
    let fixed = [(ALL, "All"), (PRIMARY, "Main")].map(|(v, n)| (v.to_owned(), n.to_owned()));
    fixed.into_iter().chain(all).collect()
}
