//! Plays a short sound of our own, as loud as Windows has this program.

use quartz_core::chime::Chime;
use std::sync::OnceLock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_core::PCWSTR;

/// Goes on by itself. One that's still playing ends for it.
pub fn play(chime: Chime) {
    // Windows reads it while it plays, so it has to stay.
    static MADE: [OnceLock<Vec<u8>>; 2] = [const { OnceLock::new() }; 2];
    let file = MADE[chime as usize].get_or_init(|| chime.wav());
    unsafe {
        _ = PlaySoundW(
            PCWSTR(file.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
