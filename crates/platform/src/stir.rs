//! Tells when windows of others move, come or go near the bar. Windows keeps an old picture of what's behind glass until
//! then, and it has to be told to look again.

use quartz_core::stir;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::Instant,
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::IntersectRect,
    System::Threading::GetCurrentThreadId,
    UI::{Accessibility::*, HiDpi::*, WindowsAndMessaging::*},
};

const STIR: u32 = WM_APP;
/// How long the windows near the bar are taken to be the same ones, in seconds.
const KNOWN: f64 = 0.1;

pub struct Stir {
    thread: u32,
    bars: Arc<Mutex<Vec<RECT>>>,
}

impl Drop for Stir {
    fn drop(&mut self) {
        unsafe { _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

thread_local! {
    /// It has been told already.
    static TOLD: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn happened(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // Another order from front to back is only said of the desktop, which is no window of its own.
    let order = event == EVENT_OBJECT_REORDER && window == unsafe { GetDesktopWindow() };
    let whole = object == OBJID_WINDOW.0 && !window.is_invalid();
    let ours = || order || whole && unsafe { GetAncestor(window, GA_ROOT) } == window;
    if !TOLD.get() && ours() {
        TOLD.set(true);
        unsafe { _ = PostThreadMessageW(GetCurrentThreadId(), STIR, WPARAM(0), LPARAM(0)) };
    }
}

struct Hook(HWINEVENTHOOK);

impl Hook {
    fn new(from: u32, to: u32, process: u32) -> Self {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        Self(unsafe { SetWinEventHook(from, to, None, Some(happened), process, 0, flags) })
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { _ = UnhookWinEvent(self.0) };
    }
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// Whose windows are in front or behind a bar. Everyone's movements would include those of the pointer.
fn near(bars: &[RECT]) -> HashSet<u32> {
    let mut all = HashSet::from([process_of(unsafe { GetForegroundWindow() })]);
    let mut next = unsafe { GetTopWindow(None) };
    while let Ok(window) = next {
        next = unsafe { GetWindow(window, GW_HWNDNEXT) };
        let (mut rect, mut both) = (RECT::default(), RECT::default());
        unsafe {
            if IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
                && GetWindowRect(window, &mut rect).is_ok()
                && bars
                    .iter()
                    .any(|bar| IntersectRect(&mut both, bar, &rect).as_bool())
            {
                all.insert(process_of(window));
            }
        }
    }
    all.remove(&0);
    all.remove(&std::process::id());
    all
}

impl Stir {
    pub fn start(send: impl Fn() + Send + 'static) -> Option<Self> {
        let bars = Arc::new(Mutex::new(Vec::new()));
        let (ready, started) = mpsc::channel();
        let theirs = bars.clone();
        std::thread::Builder::new()
            .name("stir".into())
            .spawn(move || unsafe {
                _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                // Makes the queue, so that nothing posted from here on gets lost.
                let mut message = MSG::default();
                _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                _ = ready.send(GetCurrentThreadId());
                run(&theirs, send);
            })
            .ok()?;
        Some(Self {
            thread: started.recv().ok()?,
            bars,
        })
    }

    /// Where the bars are.
    pub fn over(&self, bars: Vec<RECT>) {
        *self.bars.lock().unwrap_or_else(PoisonError::into_inner) = bars;
        unsafe { _ = PostThreadMessageW(self.thread, STIR, WPARAM(0), LPARAM(0)) };
    }
}

fn run(bars: &Mutex<Vec<RECT>>, send: impl Fn()) {
    let _hooks = [
        Hook::new(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
        Hook::new(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, 0),
        Hook::new(EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER, 0),
        Hook::new(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0),
    ];
    let mut moves: HashMap<u32, Hook> = HashMap::new();
    let (started, mut known) = (Instant::now(), f64::NEG_INFINITY);
    let (mut stir, mut timer) = (stir::Stir::default(), 0);
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        let now = started.elapsed().as_secs_f64();
        match message.message {
            STIR => {
                TOLD.set(false);
                stir.stir(now);
            }
            WM_TIMER if message.wParam.0 == timer => {
                unsafe { _ = KillTimer(None, timer) };
                timer = 0;
            }
            _ => {
                unsafe { DispatchMessageW(&message) };
                continue;
            }
        }
        if stir.look(now) {
            send();
            // The last look is always one with those that are there by then.
            if now > known + KNOWN || stir.due().is_none() {
                known = now;
                let near = near(&bars.lock().unwrap_or_else(PoisonError::into_inner));
                moves.retain(|process, _| near.contains(process));
                for process in near {
                    let event = EVENT_OBJECT_LOCATIONCHANGE;
                    let hook = || Hook::new(event, event, process);
                    moves.entry(process).or_insert_with(hook);
                }
            }
        }
        if let Some(due) = stir.due().filter(|_| timer == 0) {
            let wait = ((due - now).max(0.0) * 1000.0).ceil() as u32;
            timer = unsafe { SetTimer(None, 0, wait, None) };
        }
    }
}
