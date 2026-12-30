//! Plays a short sound of our own, as loud as Windows has this program.

use quartz_core::chime::Chime;
use std::sync::OnceLock;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT};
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

/// Again and again, until [`stop`] or another sound.
pub fn ring(chime: Chime) {
    static MADE: [OnceLock<Vec<u8>>; 2] = [const { OnceLock::new() }; 2];
    let file = MADE[chime as usize].get_or_init(|| chime.looped());
    unsafe {
        _ = PlaySoundW(
            PCWSTR(file.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT,
        );
    }
}

/// Ends what plays.
pub fn stop() {
    unsafe { _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
}
