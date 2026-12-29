//! The window in front. A game that has the focus reads the mouse itself (raw input), so it also sees a click that was for
//! the bar, and nothing can keep that from it but losing the focus. So the bar can take it while the pointer is on it.

use quartz_core::tips::Front;
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::Threading::GetCurrentProcessId,
    UI::{
        Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
        Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
        WindowsAndMessaging::*,
    },
};

/// What's in front, and whether it could be sent to wait. `hidden` is whether the pointer was, before it came to the bar.
pub fn look(monitor: RECT, hidden: bool) -> (HWND, Front) {
    unsafe {
        let window = GetForegroundWindow();
        let (mut rect, mut clip, mut pid) = (RECT::default(), RECT::default(), 0);
        _ = GetWindowRect(window, &mut rect);
        _ = GetClipCursor(&mut clip);
        GetWindowThreadProcessId(window, Some(&mut pid));
        let mut name = [0; 64];
        let length = GetClassNameW(window, &mut name).max(0) as usize;
        let name = String::from_utf16_lossy(&name[..length]);
        let whole = (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let front = Front {
            fills_monitor: rect.left <= monitor.left
                && rect.top <= monitor.top
                && rect.right >= monitor.right
                && rect.bottom >= monitor.bottom,
            shell_or_ours: window.is_invalid()
                || pid == GetCurrentProcessId()
                || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&name.as_str()),
            // Not knowing counts as yes, since being wrong would minimize a game.
            exclusive: SHQueryUserNotificationState()
                .map_or(true, |state| state == QUNS_RUNNING_D3D_FULL_SCREEN),
            holds_pointer: hidden || (clip.right - clip.left, clip.bottom - clip.top) != whole,
        };
        (window, front)
    }
}

/// Whether no pointer is shown right now.
pub fn pointer_hidden() -> bool {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetCursorInfo(&mut info) }.is_ok()
        && (info.flags.0 & CURSOR_SHOWING.0 == 0 || info.hCursor.is_invalid())
}

/// Puts a window in front. Windows only allows it to whoever got input last, so it gets some: a move by nothing.
pub fn bring(window: HWND) -> bool {
    unsafe {
        if SetForegroundWindow(window).as_bool() && GetForegroundWindow() == window {
            return true;
        }
        let nothing = INPUT {
            r#type: INPUT_MOUSE,
            ..Default::default()
        };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        _ = SetForegroundWindow(window);
        GetForegroundWindow() == window
    }
}

/// Puts a window in front that someone has just asked for, or at least where it can be seen if Windows won't have it.
pub fn claim(window: HWND) -> bool {
    if bring(window) || bring(window) {
        return true;
    }
    unsafe {
        for above in [HWND_TOPMOST, HWND_NOTOPMOST] {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            _ = SetWindowPos(window, Some(above), 0, 0, 0, 0, flags);
        }
    }
    false
}

/// The window that waits while the pointer is on the bar.
pub struct Waiting(HWND);

impl Waiting {
    pub fn send(from: HWND, to: HWND) -> Option<Self> {
        bring(to).then_some(Self(from))
    }

    /// Gives it back the focus, unless someone went elsewhere meanwhile. Gives the window if it couldn't stand waiting, and
    /// was minimized.
    pub fn end(self, ours: HWND) -> Option<HWND> {
        unsafe {
            if GetForegroundWindow() != ours || !IsWindow(Some(self.0)).as_bool() {
                return None;
            }
            let gone = IsIconic(self.0).as_bool();
            if gone {
                _ = ShowWindow(self.0, SW_RESTORE);
            }
            _ = SetForegroundWindow(self.0);
            gone.then_some(self.0)
        }
    }
}
