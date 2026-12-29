//! Sees the pointer come to a bar that lets every click through. Windows tells a window like that nothing, so an invisible
//! one lies over the islands and gets out of the way at the first touch. From then until the pointer leaves, a hook says
//! where it is. Nothing runs while the pointer is anywhere else, and clicks go on to what's behind.

use crate::shell::cut_to;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, mpsc},
};
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
use windows_core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("Quartz.Bar.Feeler");
/// The islands are somewhere else.
const PLACE: u32 = WM_APP + 1;
/// The pointer isn't on them any more, but at this place.
const LEFT: u32 = WM_APP + 2;
/// Looks by itself, only while the pointer is on the bar: often without a hook, and else now and then, as Windows takes
/// away a hook that was slow once and says nothing.
const LOOK: usize = 1;
const LOOK_EVERY: u32 = 100;
const CHECK_EVERY: u32 = 1000;

struct State {
    areas: Arc<Mutex<Vec<RECT>>>,
    window: HWND,
    hook: Option<HHOOK>,
    /// The island it's on.
    over: Option<usize>,
    report: Box<dyn Fn(Option<i32>)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Feeler {
    window: isize,
    areas: Arc<Mutex<Vec<RECT>>>,
}

impl Feeler {
    /// Calls `report` with where the pointer is along the screen when it comes to another of these places, and with nothing
    /// when it left them all.
    pub fn start(areas: Vec<RECT>, report: impl Fn(Option<i32>) + Send + 'static) -> Option<Self> {
        let areas = Arc::new(Mutex::new(areas));
        let shared = areas.clone();
        let (tx, rx) = mpsc::channel();
        // On a thread of its own, so that the pointer never waits for the bar to be painted.
        std::thread::Builder::new()
            .name("pointer".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let window = match create() {
                    Ok(window) => window,
                    Err(_) => return,
                };
                STATE.set(Some(State {
                    areas: shared,
                    window,
                    hook: None,
                    over: None,
                    report: Box::new(report),
                }));
                place(window);
                unsafe { _ = ShowWindow(window, SW_SHOWNOACTIVATE) };
                _ = tx.send(window.0 as isize);
                let mut message = MSG::default();
                while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                    unsafe { DispatchMessageW(&message) };
                }
                STATE.set(None);
            })
            .ok()?;
        let window = rx.recv().ok()?;
        Some(Self { window, areas })
    }

    pub fn place(&self, areas: Vec<RECT>) {
        if let Ok(mut now) = self.areas.lock()
            && *now != areas
        {
            *now = areas;
            self.post(PLACE);
        }
    }

    fn post(&self, message: u32) {
        let window = HWND(self.window as *mut _);
        unsafe { _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Feeler {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
    }
}

fn create() -> Result<HWND> {
    unsafe {
        _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        // It's there already the second time.
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn areas() -> Vec<RECT> {
    STATE.with_borrow(|state| {
        let areas = state.as_ref().and_then(|state| state.areas.lock().ok());
        areas.map(|areas| areas.clone()).unwrap_or_default()
    })
}

/// Lays the window over the islands.
fn place(window: HWND) {
    let areas = areas();
    let least = |of: fn(&RECT) -> i32| areas.iter().map(of).min().unwrap_or(0);
    let most = |of: fn(&RECT) -> i32| areas.iter().map(of).max().unwrap_or(0);
    let (left, top) = (least(|a| a.left), least(|a| a.top));
    let (right, bottom) = (most(|a| a.right), most(|a| a.bottom));
    let inside: Vec<_> = areas
        .iter()
        .map(|area| {
            let inside = RECT {
                left: area.left - left,
                right: area.right - left,
                top: area.top - top,
                bottom: area.bottom - top,
            };
            (inside, true)
        })
        .collect();
    unsafe {
        _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            left,
            top,
            right - left,
            bottom - top,
            SWP_NOACTIVATE,
        )
    };
    cut_to(window, &inside);
}

fn at(areas: &[RECT], x: i32, y: i32) -> Option<usize> {
    areas.iter().position(|area| {
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    })
}

/// Notes which island the pointer is on. Gives whether it's on any.
fn see(x: i32, y: i32) -> bool {
    let over = at(&areas(), x, y);
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state
            && state.over != over
        {
            state.over = over;
            (state.report)(over.map(|_| x));
        }
    });
    over.is_some()
}

fn pointer() -> POINT {
    let mut at = POINT::default();
    unsafe { _ = GetCursorPos(&mut at) };
    at
}

fn touched(window: HWND) {
    unsafe {
        _ = ShowWindow(window, SW_HIDE);
        let at = pointer();
        if !see(at.x, at.y) {
            // It was gone again before we got here.
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            return;
        }
        if STATE.with_borrow(|state| state.as_ref().is_none_or(|state| state.hook.is_some())) {
            return;
        }
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(moved), None, 0).ok();
        let every = if hook.is_some() {
            CHECK_EVERY
        } else {
            LOOK_EVERY
        };
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state {
                state.hook = hook;
            }
        });
        SetTimer(Some(window), LOOK, every, None);
    }
}

fn left(window: HWND, at: POINT) {
    if see(at.x, at.y) {
        return;
    }
    let hook = STATE.with_borrow_mut(|state| state.as_mut().and_then(|state| state.hook.take()));
    unsafe {
        if let Some(hook) = hook {
            _ = UnhookWindowsHookEx(hook);
        }
        _ = KillTimer(Some(window), LOOK);
        _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    }
}

extern "system" fn moved(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wparam.0 as u32 == WM_MOUSEMOVE {
        let at = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        if self::at(&areas(), at.x, at.y).is_some() {
            see(at.x, at.y);
        } else {
            let window = STATE.with_borrow(|state| state.as_ref().map(|state| state.window));
            let (x, y) = (WPARAM(at.x as usize), LPARAM(at.y as isize));
            // The pointer gets there only after this, and the hook can't go away in the middle of its own call.
            unsafe { _ = PostMessageW(window, LEFT, x, y) };
        }
    }
    // Everything goes on to whom it's for.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

extern "system" fn proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEFIRST..=WM_MOUSELAST => touched(window),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        LEFT => {
            let (x, y) = (wparam.0 as i32, lparam.0 as i32);
            left(window, POINT { x, y });
        }
        WM_TIMER => left(window, pointer()),
        PLACE => {
            place(window);
            // They may have moved away from under it, or to it.
            if STATE.with_borrow(|state| state.as_ref().is_some_and(|s| s.over.is_some())) {
                left(window, pointer());
            }
        }
        WM_DESTROY => {
            let hook =
                STATE.with_borrow_mut(|state| state.as_mut().and_then(|state| state.hook.take()));
            unsafe {
                if let Some(hook) = hook {
                    _ = UnhookWindowsHookEx(hook);
                }
                PostQuitMessage(0);
            }
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_on_the_island_that_has_it() {
        let area = |left, right| RECT {
            left,
            right,
            top: 1390,
            bottom: 1430,
        };
        let areas = [area(100, 200), area(209, 400)];
        assert_eq!(at(&areas, 100, 1390), Some(0));
        assert_eq!(at(&areas, 399, 1429), Some(1));
        for (x, y) in [
            (204, 1400),
            (99, 1400),
            (400, 1400),
            (150, 1389),
            (150, 1430),
        ] {
            assert_eq!(at(&areas, x, y), None, "{x}, {y}");
        }
    }
}
