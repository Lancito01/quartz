//! A mouse that says where it is a thousand times a second, what following it costs, and how far behind it what's held is.

use super::Running;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    UI::WindowsAndMessaging::*,
};

/// The time on the clock that all programs share, in microseconds.
pub fn now() -> i64 {
    let (mut now, mut second) = (0, 1);
    unsafe {
        _ = QueryPerformanceCounter(&mut now);
        _ = QueryPerformanceFrequency(&mut second);
    }
    (i128::from(now) * 1_000_000 / i128::from(second)) as i64
}

pub fn post(window: HWND, message: u32, (x, y): (i32, i32)) {
    let at = LPARAM(((y as isize) << 16) | (x as isize & 0xffff));
    unsafe { PostMessageW(Some(window), message, WPARAM(1), at).unwrap() };
}

/// Moves for so many seconds, one each millisecond, and gives when the pointer was where.
pub fn moves(window: HWND, seconds: f64, path: impl Fn(f64) -> (i32, i32)) -> Vec<(i64, i32)> {
    let (start, mut all) = (now(), Vec::new());
    loop {
        let at = (now() - start) as f64 / 1e6;
        if at >= seconds {
            return all;
        }
        let to = path(at);
        post(window, WM_MOUSEMOVE, to);
        all.push((now(), to.0));
        while now() - start < all.len() as i64 * 1000 {
            std::hint::spin_loop();
        }
    }
}

/// Where the middle of what has this colour is on a line of the screen, as often as it can be seen, until it's done.
pub fn watch(line: RECT, rgb: [u8; 3], done: &AtomicBool) -> Vec<(i64, f64)> {
    let mut seen = Vec::new();
    scan(line, |at, pixels| {
        let same = |pixel: &[u8; 4]| (0..3).all(|c| pixel[2 - c].abs_diff(rgb[c]) <= 2);
        let there: Vec<_> = (0..pixels.len()).filter(|x| same(&pixels[*x])).collect();
        if there.len() > 8 {
            seen.push((at, there.iter().sum::<usize>() as f64 / there.len() as f64));
        }
        !done.load(Ordering::SeqCst)
    });
    seen
}

/// Reads a line of the screen with each frame, for as long as `look` wants more.
pub fn scan(line: RECT, mut look: impl FnMut(i64, &[[u8; 4]]) -> bool) {
    unsafe {
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let width = line.right - line.left;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -1,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let image =
            CreateDIBSection(Some(copy), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let before = SelectObject(copy, image.into());
        loop {
            _ = BitBlt(
                copy,
                0,
                0,
                width,
                1,
                Some(screen),
                line.left,
                line.top,
                SRCCOPY,
            );
            let at = now();
            _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), width as usize);
            if !look(at, pixels) {
                break;
            }
            _ = DwmFlush();
        }
        SelectObject(copy, before);
        _ = DeleteObject(image.into());
        _ = DeleteDC(copy);
        ReleaseDC(None, screen);
    }
}

/// The one in the middle, the one that 95% are under, and the largest.
pub fn spread(mut all: Vec<f64>) -> [f64; 3] {
    all.sort_by(f64::total_cmp);
    let at = |part: f64| all[((all.len() - 1) as f64 * part) as usize];
    if all.is_empty() {
        [f64::NAN; 3]
    } else {
        [at(0.5), at(0.95), at(1.0)]
    }
}

/// For how many milliseconds each place was already behind the pointer when it was reached.
pub fn behind(pointer: &[(i64, i32)], places: &[(i64, f64)]) -> [f64; 3] {
    let late = places.iter().filter_map(|(at, x)| {
        let mut before = pointer.iter().rev().skip_while(|(then, _)| then > at);
        let (then, _) = before.find(|(_, was)| (f64::from(*was) - x).abs() <= 2.0)?;
        Some((at - then) as f64 / 1000.0)
    });
    spread(late.collect())
}

pub struct Cost {
    /// Of a turn, in milliseconds.
    pub turn: [f64; 3],
    /// Until a move was heeded, in milliseconds.
    pub waited: [f64; 3],
    pub animations: f64,
}

/// `half` is from the left of what's held to where the pointer has it.
pub fn cost(what: &str, bar: &Running, pointer: &[(i64, i32)], half: i32) -> Cost {
    let pace = bar.status()["pace"].clone();
    let turns: Vec<(f64, f64)> = serde_json::from_value(pace["turns"].clone()).unwrap();
    let mut held: Vec<(i64, f64)> = serde_json::from_value(pace["held"].clone()).unwrap();
    held.iter_mut().for_each(|(_, x)| *x += f64::from(half));
    let count = turns.len().max(1) as f64;
    let cost = Cost {
        turn: spread(turns.iter().map(|turn| turn.0).collect()),
        waited: behind(pointer, &held),
        animations: pace["animations"].as_f64().unwrap() / count,
    };
    let parts = pace["parts"].as_object().unwrap().iter();
    let parts = parts.map(|(name, ms)| format!("{name} {:.3}", ms.as_f64().unwrap() / count));
    println!(
        "{what}: {} moves in {count} turns; a turn {:.2?} ms (half, 95%, all under), of that {}; {:.1} animations; heeded after \
         {:.1?} ms",
        pointer.len(),
        cost.turn,
        parts.collect::<Vec<_>>().join(", "),
        cost.animations,
        cost.waited,
    );
    cost
}
