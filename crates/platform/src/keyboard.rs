//! The keyboard layout of whoever has the focus. Windows keeps one for each thread, and tells nobody else when it changes.

use windows::Win32::{
    Globalization::{LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES},
    UI::{
        Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList},
        WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

/// Like `en-US`. None while nothing has the focus, or for the few windows that don't say.
pub fn layout() -> Option<String> {
    let layout = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        if thread == 0 {
            return None;
        }
        GetKeyboardLayout(thread)
    };
    // The lower half is the language it's for.
    let language = layout.0 as usize as u32 & 0xffff;
    let mut name = [0; 85];
    let length = unsafe { LCIDToLocaleName(language, Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES) };
    (language != 0 && length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

/// Whether there's another one to change to.
pub fn can_change() -> bool {
    unsafe { GetKeyboardLayoutList(None) > 1 }
}
