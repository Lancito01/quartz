//! The keys Windows gives us. It sends one message when a combination is pressed, wherever the focus is, so nothing here
//! listens to what's typed.

use quartz_core::{
    keys::{Combo, Foreign, Shortcut, of_glazewm},
    settings::Keys,
};
use std::path::PathBuf;
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

pub struct Hotkeys {
    window: HWND,
    /// What was asked for last. None before that, and while a new one is recorded.
    asked: Option<Keys>,
    ours: Vec<i32>,
    refused: Vec<Shortcut>,
    /// What GlazeWM keeps for itself, read when there's a reason to.
    pub glazewm: Vec<Foreign>,
}

impl Hotkeys {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            asked: None,
            ours: Vec::new(),
            refused: Vec::new(),
            glazewm: Vec::new(),
        }
    }

    /// Takes these keys, or none, and gives back the ones from before. Gives whether anything had to be done.
    pub fn take(&mut self, keys: Option<&Keys>) -> bool {
        if self.asked.as_ref() == keys {
            return false;
        }
        self.asked = keys.cloned();
        for id in self.ours.drain(..) {
            unsafe { _ = UnregisterHotKey(Some(self.window), id) };
        }
        let Some(keys) = keys else { return true };
        self.refused.clear();
        for (index, shortcut) in Shortcut::ALL.into_iter().enumerate() {
            let Some(combo) = keys.of(shortcut) else {
                continue;
            };
            let mut held = HOT_KEY_MODIFIERS(0);
            for (on, modifier) in [
                (combo.ctrl, MOD_CONTROL),
                (combo.alt, MOD_ALT),
                (combo.shift, MOD_SHIFT),
                (combo.win, MOD_WIN),
                (!shortcut.repeats(), MOD_NOREPEAT),
            ] {
                if on {
                    held |= modifier;
                }
            }
            // From 1, in the order of `ALL`, which is how `shortcut` finds it again.
            let id = index as i32 + 1;
            match unsafe { RegisterHotKey(Some(self.window), id, held, combo.key.into()) } {
                Ok(()) => self.ours.push(id),
                Err(_) => self.refused.push(shortcut),
            }
        }
        true
    }

    /// Asks again for what others had, as they may be gone.
    pub fn retry(&mut self) {
        if !self.refused.is_empty()
            && let Some(keys) = self.asked.take()
        {
            self.take(Some(&keys));
        }
    }

    pub fn refused(&self) -> &[Shortcut] {
        &self.refused
    }
}

pub fn shortcut(id: i32) -> Option<Shortcut> {
    Shortcut::ALL.get(usize::try_from(id - 1).ok()?).copied()
}

/// GlazeWM's own keys, from its settings file. Nothing without one.
pub fn read_glazewm() -> Vec<Foreign> {
    let path = std::env::var_os("GLAZEWM_CONFIG_PATH")
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
            Some(home.join(".glzr/glazewm/config.yaml"))
        });
    path.and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| of_glazewm(&text))
        .unwrap_or_default()
}

/// A combination as it's on this keyboard, where a key can have another sign than the one it's saved by.
pub fn label(combo: Combo) -> String {
    combo.text(|key| {
        if !matches!(key, 0xba..=0xc0 | 0xdb..=0xde | 0xe2) {
            return None;
        }
        let sign = unsafe { MapVirtualKeyW(key.into(), MAPVK_VK_TO_CHAR) };
        // The highest bit says it's an accent that waits for a letter.
        char::from_u32(sign & 0x7fff)
            .filter(|sign| !sign.is_control())
            .map(|sign| sign.to_uppercase().collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_from_windows_is_the_shortcut_it_was_given_for() {
        for (index, wanted) in Shortcut::ALL.into_iter().enumerate() {
            assert_eq!(shortcut(index as i32 + 1), Some(wanted));
        }
        assert_eq!(
            (shortcut(0), shortcut(-1), shortcut(99)),
            (None, None, None)
        );
    }

    #[test]
    fn every_key_has_a_label() {
        for text in ["Ctrl+Alt+M", "PageUp", "Ctrl+;", "Win+Num0"] {
            let label = label(Combo::parse(text).unwrap());
            assert!(
                !label.is_empty() && !label.ends_with('+'),
                "{text}: {label}"
            );
        }
        assert_eq!(label(Combo::parse("ctrl+m").unwrap()), "Ctrl+M");
    }
}
