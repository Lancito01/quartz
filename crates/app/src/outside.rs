//! Says when a mouse button goes down anywhere. Only there while something is open that doesn't have the focus, and so
//! wouldn't hear that someone went elsewhere. On a thread of its own, as the mouse waits for it.

use std::{cell::RefCell, thread::JoinHandle};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, POINT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::*,
};

type Tell = Box<dyn Fn(POINT)>;

thread_local!(static TELL: RefCell<Option<Tell>> = const { RefCell::new(None) });

pub struct Outside {
    id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Outside {
    pub fn start(clicked: impl Fn(POINT) + Send + 'static) -> Option<Self> {
        let (ready, told) = std::sync::mpsc::channel();
        let run = move || unsafe {
            let mut message = MSG::default();
            // Makes the queue, so that the end of it can be posted right away.
            _ = PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE);
            TELL.set(Some(Box::new(clicked)));
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(heard), None, 0);
            _ = ready.send(hook.is_ok().then(|| GetCurrentThreadId()));
            let Ok(hook) = hook else { return };
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
            _ = UnhookWindowsHookEx(hook);
        };
        let thread = std::thread::Builder::new()
            .name("outside".into())
            .stack_size(128 << 10)
            .spawn(run)
            .ok()?;
        Some(Self {
            id: told.recv().ok()??,
            thread: Some(thread),
        })
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        unsafe { _ = PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

extern "system" fn heard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let down = [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN].contains(&(wparam.0 as u32));
    if code == HC_ACTION as i32 && down {
        let at = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        TELL.with_borrow(|tell| tell.iter().for_each(|tell| tell(at)));
    }
    // Everything goes on to whom it's for.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_goes_when_nobody_needs_it() {
        for _ in 0..5 {
            assert!(super::Outside::start(|_| {}).is_some());
        }
    }
}
