//! The logo and the name a window has on the taskbar and in Alt+Tab. The logo is in quartz.exe, put there by build.rs.

use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Storage::EnhancedStorage::*,
    System::{Com::StructuredStorage::PROPVARIANT, LibraryLoader::GetModuleHandleW},
    UI::{
        HiDpi::GetSystemMetricsForDpi,
        Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
        WindowsAndMessaging::*,
    },
};
use windows_core::{PCWSTR, Result};

/// The themes that have a logo of their own in quartz.exe. Its number is 2 for the first, after the program's.
const THEMES: &[&str] = include!(concat!(env!("OUT_DIR"), "/logos.rs"));

/// Has to stay as long as the window shows it.
pub struct Logo {
    icons: [HICON; 2],
    theme: &'static str,
    scale: f32,
}

fn number(theme: &str) -> usize {
    let at = THEMES.iter().position(|name| *name == theme);
    at.map_or(1, |at| at + 2)
}

impl Logo {
    /// Gives the one of a theme to a window, in the sizes for this scaling.
    pub fn wear(window: HWND, theme: &'static str, scale: f32) -> Result<Self> {
        let icon = |metric| unsafe {
            let size = GetSystemMetricsForDpi(metric, (scale * 96.0).round() as u32);
            let instance = GetModuleHandleW(None)?.into();
            // Not a shared one, as those come in the size that was first asked for.
            LoadImageW(
                Some(instance),
                PCWSTR(number(theme) as _),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
        };
        let logo = Self {
            icons: [HICON(icon(SM_CXSMICON)?.0), HICON(icon(SM_CXICON)?.0)],
            theme,
            scale,
        };
        for (kind, icon) in [ICON_SMALL, ICON_BIG].into_iter().zip(logo.icons) {
            let icon = LPARAM(icon.0 as isize);
            unsafe { SendMessageW(window, WM_SETICON, Some(WPARAM(kind as usize)), Some(icon)) };
        }
        Ok(logo)
    }

    pub fn theme(&self) -> &'static str {
        self.theme
    }

    pub fn is(&self, theme: &str, scale: f32) -> bool {
        (self.theme, self.scale) == (theme, scale)
    }
}

/// Tells the taskbar what to call a window, and what to start if someone pins it there. Without that it uses the name of the
/// file, and it goes on using one it has seen before the program had a name.
pub fn name(window: HWND) -> Result<()> {
    let exe = std::env::current_exe().unwrap_or_default();
    let exe = exe.display();
    let about = [
        // The first one is what windows are grouped by, and the others need it.
        (PKEY_AppUserModel_ID, "Quartz.StatusBar".to_owned()),
        (PKEY_AppUserModel_RelaunchCommand, format!("\"{exe}\"")),
        (
            PKEY_AppUserModel_RelaunchDisplayNameResource,
            "Quartz".to_owned(),
        ),
        (PKEY_AppUserModel_RelaunchIconResource, format!("{exe},-1")),
    ];
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window)?;
        for (key, value) in about {
            store.SetValue(&key, &PROPVARIANT::from(value.as_str()))?;
        }
        store.Commit()
    }
}

impl Drop for Logo {
    fn drop(&mut self) {
        for icon in self.icons {
            unsafe { _ = DestroyIcon(icon) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quartz_core::presets::PRESETS;

    #[test]
    fn every_theme_has_a_logo() {
        let mut names = PRESETS.map(|theme| theme.name);
        names.sort();
        assert_eq!(THEMES, names, "run tools/logos.ps1");
        assert_eq!((number(names[0]), number("another")), (2, 1));
    }
}
