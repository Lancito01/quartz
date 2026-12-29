//! Keeps the space of the bars free, the way a taskbar does. Windows takes it back by itself when this program ends in any
//! way, so nothing has to watch over it. On a thread of its own, as Explorer decides about this and can take its time.

use quartz_core::space::share;
use std::{
    cell::RefCell,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};
use windows_core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("Quartz.Space");
/// Something else is wanted.
const WANT: u32 = WM_APP + 1;
/// What Explorer has to say.
const SAID: u32 = WM_APP + 2;
/// Every change moves the windows of others, so it waits until nothing changed for this long.
const SETTLE: usize = 1;
const SETTLE_FOR: u32 = 400;
/// How often in a row it looks again after a change of its own, in case someone else keeps changing it too.
const AGAIN: u32 = 5;

/// The space of one bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    pub monitor: RECT,
    pub top: bool,
    /// From the edge, in pixels.
    pub depth: i32,
}

struct Held {
    /// What Explorer knows it by.
    window: HWND,
    wanted: Wanted,
    ours: i32,
}

struct State {
    wanted: Arc<Mutex<Vec<Wanted>>>,
    main: HWND,
    held: Vec<Held>,
    /// Explorer says this to everyone when it has started again, and knows of nothing then.
    restarted: u32,
    again: u32,
    log: Box<dyn Fn(String)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Space {
    window: isize,
    wanted: Arc<Mutex<Vec<Wanted>>>,
    ended: mpsc::Receiver<()>,
}

impl Space {
    pub fn start(log: impl Fn(String) + Send + 'static) -> Option<Self> {
        let wanted = Arc::new(Mutex::new(Vec::new()));
        let shared = wanted.clone();
        let (tx, rx) = mpsc::channel();
        let (end, ended) = mpsc::channel();
        std::thread::Builder::new()
            .name("space".into())
            .stack_size(128 << 10)
            .spawn(move || {
                let Ok(main) = create() else { return };
                let restarted = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
                STATE.set(Some(State {
                    wanted: shared,
                    main,
                    held: Vec::new(),
                    restarted,
                    again: 0,
                    log: Box::new(log),
                }));
                _ = tx.send(main.0 as isize);
                let mut message = MSG::default();
                while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                    unsafe { DispatchMessageW(&message) };
                }
                if let Some(state) = STATE.take() {
                    state.held.iter().for_each(give_back);
                }
                _ = end.send(());
            })
            .ok()?;
        let window = rx.recv().ok()?;
        Some(Self {
            window,
            wanted,
            ended,
        })
    }

    /// Nothing gives all of it back.
    pub fn want(&self, wanted: Vec<Wanted>) {
        if let Ok(mut now) = self.wanted.lock() {
            *now = wanted;
        }
        self.post(WANT);
    }

    fn post(&self, message: u32) {
        let window = HWND(self.window as *mut _);
        unsafe { _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
        // Without an answer it's Windows that takes it back, once the program has ended.
        _ = self.ended.recv_timeout(Duration::from_secs(1));
    }
}

/// A window that's never seen.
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
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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

extern "system" fn proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Explorer can call back in the middle of being asked, so nothing is done here but noting it.
    let timer = |main| unsafe { _ = SetTimer(Some(main), SETTLE, SETTLE_FOR, None) };
    let known = |state: &RefCell<Option<State>>| {
        let state = state.try_borrow().ok()?;
        state.as_ref().map(|state| (state.main, state.restarted))
    };
    match message {
        WANT => timer(window),
        SAID if wparam.0 as u32 == ABN_POSCHANGED => {
            if let Some((main, _)) = STATE.with(known) {
                timer(main);
            }
        }
        SAID => {}
        WM_TIMER => {
            unsafe { _ = KillTimer(Some(window), SETTLE) };
            STATE.with_borrow_mut(|state| state.as_mut().map(State::settle));
        }
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        _ => {
            let restarted = STATE.with(known).filter(|(_, id)| *id == message);
            let Some((main, _)) = restarted.filter(|(main, _)| *main == window) else {
                return unsafe { DefWindowProcW(window, message, wparam, lparam) };
            };
            STATE.with_borrow_mut(|state| {
                if let Some(state) = state {
                    state.held.drain(..).for_each(|held| give_back(&held));
                }
            });
            timer(main);
        }
    }
    LRESULT(0)
}

impl State {
    /// Asks for what's wanted and not had yet, and gives back the rest.
    fn settle(&mut self) {
        let wanted = self
            .wanted
            .lock()
            .map(|wanted| wanted.clone())
            .unwrap_or_default();
        let mut changed = false;
        self.held.retain(|held| {
            let place = |wanted: &Wanted| (wanted.monitor, wanted.top);
            let stays = wanted.iter().any(|w| place(w) == place(&held.wanted));
            if !stays {
                give_back(held);
                changed = true;
            }
            stays
        });
        for next in wanted {
            let at = self
                .held
                .iter()
                .position(|held| held.wanted.monitor == next.monitor);
            let ours = at.map_or(0, |at| self.held[at].ours);
            let Some(others) = taken(next).map(|taken| (taken - ours).max(0)) else {
                continue;
            };
            let share = share(next.depth, others, 0);
            if share == ours {
                continue;
            }
            changed = true;
            let window = match at {
                Some(at) => self.held[at].window,
                None => match register() {
                    Some(window) => window,
                    None => {
                        (self.log)("space: Explorer doesn't keep any free".into());
                        continue;
                    }
                },
            };
            keep(window, next, others, share);
            let held = Held {
                window,
                wanted: next,
                ours: share,
            };
            match at {
                Some(at) => self.held[at] = held,
                None => self.held.push(held),
            }
        }
        // What was there from others may only be known now.
        self.again = if changed { self.again + 1 } else { 0 };
        if (1..AGAIN).contains(&self.again) {
            unsafe { SetTimer(Some(self.main), SETTLE, SETTLE_FOR, None) };
        } else {
            self.again = 0;
        }
    }
}

/// How much of that edge isn't for windows now, whoever has it.
fn taken(wanted: Wanted) -> Option<i32> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe {
        let monitor = MonitorFromRect(&wanted.monitor, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    // It's just changing, and there will be news.
    known
        .then_some(info)
        .filter(|info| info.rcMonitor == wanted.monitor)
        .map(|info| {
            if wanted.top {
                info.rcWork.top - info.rcMonitor.top
            } else {
                info.rcMonitor.bottom - info.rcWork.bottom
            }
        })
}

fn data(window: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        uCallbackMessage: SAID,
        ..Default::default()
    }
}

fn register() -> Option<HWND> {
    let window = create().ok()?;
    unsafe {
        if SHAppBarMessage(ABM_NEW, &mut data(window)) == 0 {
            _ = DestroyWindow(window);
            return None;
        }
    }
    Some(window)
}

/// Keeps `share` pixels free, beside the `others` that are taken already.
fn keep(window: HWND, wanted: Wanted, others: i32, share: i32) {
    let mut data = data(window);
    let RECT {
        left,
        top,
        right,
        bottom,
    } = wanted.monitor;
    let start = if wanted.top {
        top + others
    } else {
        bottom - others - share
    };
    data.uEdge = if wanted.top { ABE_TOP } else { ABE_BOTTOM };
    data.rc = RECT {
        left,
        top: start,
        right,
        bottom: start + share,
    };
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) };
}

fn give_back(held: &Held) {
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut data(held.window));
        _ = DestroyWindow(held.window);
    }
}
