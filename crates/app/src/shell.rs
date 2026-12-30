//! The windows, and the loop that ties everything together. Window procedures only write down what happened, so nothing
//! changes the state halfway through another change.

mod dropped;
mod flyouts;
mod hints;
mod icons;
mod remote;
mod startup;
mod tiling;
mod update;
mod widgets;
mod writes;

use crate::pace;
use crate::{
    access::{self, Access},
    bar::{APPEAR, State},
    dialog::{self, Chosen},
    feeler::Feeler,
    files::Files,
    flyout::{self, Flyout},
    front::{self, Waiting},
    keys::{self, Hotkeys},
    logo::{self, Logo},
    panel::{self, Ask, Input, Panel, Shown},
    screens::{self, Screen},
    strip::Strip,
    tip::{CLASS as TIP, Tip},
    typing,
};
use flyouts::Opening;
use quartz_core::{
    flyout::Kind,
    form::{Action, STARTUP},
    glaze::Desk,
    import,
    keys::{Combo, Shortcut, problems},
    layout::Hit,
    merge,
    settings::{AdaptiveBy, Backdrop, Edge, HoverFade, Item, Settings, Skin},
    space::depth,
    tabs::Tabs,
    track::Track,
    widget::{Click, Face},
};
use quartz_gfx::{moves::Mover, paint::Painter};
use quartz_platform::{
    behind::{Behind, Shade, Spot},
    clock,
    glaze::{Glaze, Update, Where},
    icons::{Icon, Icons, Of},
    load,
    space::{self, Space},
    stir::Stir,
};
use quartz_widget::{Input as Told, Request};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    rc::Rc,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::{Duration, Instant},
};
use windows::{
    System::DispatcherQueueController,
    UI::Composition::Compositor,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            Console::{ATTACH_PARENT_PROCESS, AttachConsole},
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::GetModuleHandleW,
            SystemServices::PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY,
            Threading::{
                OpenProcess, PROCESS_SYNCHRONIZE, ProcessExtensionPointDisablePolicy,
                SetProcessMitigationPolicy, WaitForSingleObject,
            },
            WinRT::{
                Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
                DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
            },
        },
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
        },
    },
};
use windows_core::{HSTRING, Interface, PCWSTR, Result, w};

/// Never seen. It's what other processes find and ask, and what everything that isn't about one monitor comes to.
const MAIN: PCWSTR = w!("Quartz.Main");
pub const INPUT: PCWSTR = w!("Quartz.Bar.Input");
const PANEL: PCWSTR = w!("Quartz.Settings");
pub const SHOW: PCWSTR = w!("Quartz.Bar");
/// Something is waiting to be handled.
const WAKE: u32 = WM_APP + 1;

const CLEAN: usize = 2;
const CLEAN_EVERY: Duration = Duration::from_millis(400);
const WIND: usize = 3;
/// The bar follows settings that are still changing.
const APPLY: usize = 4;
/// They're written once they stop changing.
const SAVE: usize = 5;
/// How busy the PC is has to be asked for.
const LOAD: usize = 6;
const LOAD_EVERY: u32 = 2000;
/// The bar has faded out, and its windows can go.
const HIDE: usize = 7;
/// The pointer has rested on something for a while.
const REST: usize = 8;
const REST_FOR: u32 = 600;
/// Something was said for long enough.
const SAID: usize = 9;
const SAID_FOR: u32 = 5000;
/// The pointer is on the bar for more than passing over it.
const STAY: usize = 10;
const STAY_FOR: u32 = 120;
/// How long a window manager may take to notice a new window.
const SETTLES: Duration = Duration::from_millis(1500);
/// The player has gone on far enough to see it.
const PROGRESS: usize = 12;

// 13 to 15 are those of `flyouts` and 18 that of `widgets`.

/// What other processes can ask, as the number of a `WM_COPYDATA`.
const ASK_STATUS: usize = 0;
const ASK_SETTINGS: usize = 1;
const ASK_SHOW: usize = 2;
const ASK_HIDE: usize = 3;
/// With what was typed for it, in UTF-8.
/// The name of a widget and, on the next line, what it's to do.
const ASK_WIDGET: usize = 4;
/// More than anyone types.
const ASKED_MOST: u32 = 1000;

/// How often the bar is built again while a slider moves, and how long after that the file is written.
const APPLY_EVERY: u32 = 90;
const SAVE_AFTER: u32 = 300;
/// How many changes can be undone.
const UNDO: usize = 50;

enum Event {
    Glaze(Update),
    Icon(Of, Icon),
    /// It got light or dark behind some islands.
    Shades(Vec<Shade>),
    /// How light it is behind the settings window.
    PanelShade(Vec<Shade>),
    /// Something moved near the bar.
    Stirred,
    /// Something has moved the settings window that has only just opened.
    Moved,
    /// What a widget's thread posted.
    Widget(Item, quartz_widget::News),
    Asked(Item, quartz_widget::Request),
    Pretended(String),
    /// From a process of the widgets that were dropped in.
    Hosted(remote::Heard),
    /// The folder of those has other files in it.
    Dropped,
    /// One of its files has been read.
    Looked(dropped::Looked),
    /// There's a newer version, and it was got or not.
    Release(quartz_core::update::Release),
    Update(std::result::Result<std::path::PathBuf, String>),
    /// The PC slept.
    Woke,
    /// The file with what this one keeps may be another.
    Kept(Item),
    /// Someone wants this of a widget.
    Command(String),
    /// A mouse button went down there, while a flyout is open that hasn't the focus.
    Outside(POINT),
    Settings(String),
    /// On the bar whose window it came to.
    Pointer(Pointer),
    /// Where the pointer is along the screen while clicks go through, if it's on the bar with this input window.
    Felt(isize, Option<i32>),
    /// One of our keys, by its number.
    Hotkey(i32),
    Show(bool),
    Timer(usize),
    /// Monitors, scaling or the working area changed.
    Screen,
    /// The wallpaper or a colour changed.
    Look,
    Time,
    Status,
    /// The settings window should be there.
    Open,
    Panel(Input),
    /// A dialog for a file was closed.
    Dialog(dialog::Chosen),
    /// On the one whose window it came to, or on whichever is open.
    Flyout(flyout::Input),
}

enum Pointer {
    Move(i32),
    Leave,
    Press(i32),
    /// The second press of two.
    Double(i32),
    /// The button came up here, or somewhere else.
    Release(Option<i32>),
    /// The middle one, which acts at once.
    Middle(i32),
    Menu,
    Wheel(i32),
}

thread_local! {
    /// With the window each came to.
    static EVENTS: RefCell<VecDeque<(HWND, Event)>> = const { RefCell::new(VecDeque::new()) };
    /// The window that wakes the loop, which outlives all others.
    static WAKES: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    /// The bar the pointer is on, and whether it was hidden before it came.
    static INSIDE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static WAS_HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// With `QUARTZ_PRETEND=pointer`, the pointer is where the last message says, and the settings leave the focus alone.
    static PRETENDING: Cell<bool> = const { Cell::new(false) };
    /// The main window is gone, and the program with it.
    static ENDED: Cell<bool> = const { Cell::new(false) };
    /// The settings window waits for a key, and gets all of them.
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    /// The last key it got that way. Held on to, it would go on to do what it does on the page.
    static RECORDED: Cell<usize> = const { Cell::new(0) };
}

fn note(window: HWND, event: Event) {
    EVENTS.with_borrow_mut(|events| events.push_back((window, event)));
    // Sent messages are handled without the loop waking up, and a posted one makes it.
    unsafe { _ = PostMessageW(Some(WAKES.get()), WAKE, WPARAM(0), LPARAM(0)) };
}

pub fn note_flyout(window: HWND, input: flyout::Input) {
    note(window, Event::Flyout(input));
}

/// Whether a key is held down. What whoever uses the PC holds during a test isn't the test's.
pub fn held(key: VIRTUAL_KEY) -> bool {
    !PRETENDING.get() && unsafe { GetKeyState(key.0.into()) } < 0
}

/// Has Windows say when the pointer leaves a window. One that a test pretends to have would have left again at once.
pub fn track(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    if !PRETENDING.get() {
        unsafe { _ = TrackMouseEvent(&mut track) };
    }
}

extern "system" fn input_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (x, y) = (
        (lparam.0 & 0xffff) as i16 as i32,
        ((lparam.0 >> 16) & 0xffff) as i16 as i32,
    );
    match message {
        // The last moment at which the pointer still looks the way the window behind wants it.
        WM_NCHITTEST if INSIDE.get() != window => {
            WAS_HIDDEN.set(front::pointer_hidden());
            return LRESULT(HTCLIENT as isize);
        }
        WM_MOUSEMOVE => {
            INSIDE.set(window);
            track(window);
            note(window, Event::Pointer(Pointer::Move(x)));
        }
        WM_MOUSELEAVE => {
            if INSIDE.get() == window {
                INSIDE.take();
            }
            note(window, Event::Pointer(Pointer::Leave));
        }
        WM_LBUTTONDOWN => {
            // Or the button could come up somewhere else without us knowing.
            unsafe { SetCapture(window) };
            note(window, Event::Pointer(Pointer::Press(x)));
        }
        WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(window) };
            note(window, Event::Pointer(Pointer::Double(x)));
        }
        WM_LBUTTONUP => {
            let mut size = RECT::default();
            unsafe {
                _ = GetClientRect(window, &mut size);
                note(
                    window,
                    Event::Pointer(Pointer::Release((0..size.bottom).contains(&y).then_some(x))),
                );
                _ = ReleaseCapture();
            }
        }
        WM_CAPTURECHANGED => note(window, Event::Pointer(Pointer::Release(None))),
        // Its keys are for the menu only, and Alt+F4 there shouldn't end the bar.
        WM_SYSCOMMAND => {}
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => note(window, Event::Pointer(Pointer::Middle(x))),
        WM_RBUTTONUP => note(window, Event::Pointer(Pointer::Menu)),
        WM_MOUSEWHEEL => note(
            window,
            Event::Pointer(Pointer::Wheel(i32::from((wparam.0 >> 16) as i16))),
        ),
        WM_DPICHANGED => note(window, Event::Screen),
        // Someone wants the program gone, and not this window alone.
        WM_CLOSE => unsafe {
            _ = PostMessageW(Some(WAKES.get()), WM_CLOSE, WPARAM(0), LPARAM(0));
        },
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

extern "system" fn main_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_HOTKEY => note(window, Event::Hotkey(wparam.0 as i32)),
        WM_TIMER => note(window, Event::Timer(wparam.0)),
        WM_DISPLAYCHANGE => note(window, Event::Screen),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize => {
            note(window, Event::Look)
        }
        WM_SETTINGCHANGE => note(window, Event::Time),
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize => {
            note(window, Event::Woke);
            return LRESULT(1);
        }
        WM_TIMECHANGE => note(window, Event::Time),
        WM_COPYDATA => {
            let data = unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() };
            let asked = data.map(|data| data.dwData);
            let typed = || {
                let data = data.filter(|data| !data.lpData.is_null() && data.cbData <= ASKED_MOST);
                let bytes = data.map(|data| unsafe {
                    std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize)
                });
                String::from_utf8_lossy(bytes.unwrap_or_default()).into_owned()
            };
            note(
                window,
                match asked {
                    Some(ASK_SETTINGS) => Event::Open,
                    Some(ASK_SHOW) => Event::Show(true),
                    Some(ASK_HIDE) => Event::Show(false),
                    Some(ASK_WIDGET) => Event::Command(typed()),
                    _ => Event::Status,
                },
            );
            return LRESULT(1);
        }
        WM_DESTROY => {
            ENDED.set(true);
            // Wakes the loop, but isn't enough: calls into Windows can take in messages too, and this one got lost there.
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

extern "system" fn show_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

extern "system" fn panel_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let (x, y) = (
        (lparam.0 & 0xffff) as i16 as i32,
        ((lparam.0 >> 16) & 0xffff) as i16 as i32,
    );
    let combo = |key: usize| Combo {
        ctrl: held(VK_CONTROL),
        alt: held(VK_MENU),
        shift: held(VK_SHIFT),
        win: held(VK_LWIN) || held(VK_RWIN),
        key: key as u16,
    };
    // Holding a key sends it again and again.
    let again = lparam.0 & (1 << 30) != 0;
    match message {
        WM_GETOBJECT => {
            if let Some(answer) = access::answer(window, wparam, lparam) {
                return answer;
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        // All of it is ours to draw. Windows still rounds its corners and gives it a shadow.
        WM_NCCALCSIZE if wparam.0 != 0 => {}
        // The real pointer may be over the window of a test, and isn't the test's.
        WM_NCHITTEST if PRETENDING.get() => return LRESULT(HTNOWHERE as isize),
        WM_NCHITTEST => {
            // The header moves the window, except where there's something to click.
            let mut at = POINT { x, y };
            unsafe { _ = ScreenToClient(window, &mut at) };
            let scale = unsafe { GetDpiForWindow(window) } as f32 / 96.0;
            let x = at.x as f32 / scale;
            let taken = HEADER_TAKEN
                .get()
                .iter()
                .any(|(from, to)| (*from..*to).contains(&x));
            let header = (at.y as f32) < quartz_core::panel::HEADER * scale;
            return LRESULT(if header && !taken {
                HTCAPTION
            } else {
                HTCLIENT
            } as isize);
        }
        WM_MOUSEMOVE => {
            track(window);
            note(window, Event::Panel(Input::Move(x, y)));
        }
        WM_MOUSELEAVE => note(window, Event::Panel(Input::Leave)),
        WM_LBUTTONDOWN => {
            if !PRETENDING.get() {
                unsafe { SetCapture(window) };
            }
            note(window, Event::Panel(Input::Down(x, y)));
        }
        WM_LBUTTONUP => {
            note(window, Event::Panel(Input::Up(x, y)));
            unsafe { _ = ReleaseCapture() };
        }
        WM_RBUTTONUP => note(window, Event::Panel(Input::Right(x, y))),
        WM_CAPTURECHANGED => note(window, Event::Panel(Input::Lost)),
        WM_MOUSEWHEEL => note(
            window,
            Event::Panel(Input::Wheel(i32::from((wparam.0 >> 16) as i16))),
        ),
        WM_KEYDOWN | WM_SYSKEYDOWN if RECORDING.get() => {
            RECORDED.set(wparam.0);
            if !again {
                note(window, Event::Panel(Input::Key(combo(wparam.0))));
            }
        }
        // This one only says when it comes up.
        WM_KEYUP | WM_SYSKEYUP if RECORDING.get() && wparam.0 == usize::from(VK_SNAPSHOT.0) => {
            note(window, Event::Panel(Input::Key(combo(wparam.0))))
        }
        WM_KEYUP | WM_SYSKEYUP if RECORDING.get() => {
            note(window, Event::Panel(Input::KeyUp(combo(0))))
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if again && RECORDED.get() == wparam.0 => {}
        WM_KEYDOWN => {
            RECORDED.set(0);
            note(window, Event::Panel(Input::Key(combo(wparam.0))));
        }
        // Windows beeps at a letter with Alt that nobody wants. Alt+Space is the window's own menu.
        WM_SYSCHAR if wparam.0 != 0x20 => {}
        // Alt alone would wait for a menu there isn't.
        WM_SYSCOMMAND if wparam.0 & 0xfff0 == SC_KEYMENU as usize && lparam.0 == 0 => {}
        WM_CHAR => {
            if let Some(letter) = typing::letter(wparam.0) {
                note(window, Event::Panel(Input::Letter(letter)));
            }
        }
        WM_KILLFOCUS => note(window, Event::Panel(Input::Blur)),
        WM_CLOSE => note(window, Event::Panel(Input::Close)),
        // What's behind it is another thing where it was put.
        WM_EXITSIZEMOVE => note(window, Event::Stirred),
        // Whoever drags it means it.
        WM_ENTERSIZEMOVE => {
            HOLDS.set(None);
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_WINDOWPOSCHANGED => {
            let minimized = unsafe { IsIconic(window) }.as_bool();
            if !MOVING.get()
                && !minimized
                && HOLDS.get().is_some_and(|until| Instant::now() < until)
            {
                note(window, Event::Moved);
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_DPICHANGED if MOVING.get() => {}
        WM_DPICHANGED => {
            let to = unsafe { *(lparam.0 as *const RECT) };
            let size = (to.right - to.left, to.bottom - to.top);
            unsafe {
                _ = SetWindowPos(
                    window,
                    None,
                    to.left,
                    to.top,
                    size.0,
                    size.1,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            note(
                window,
                Event::Panel(Input::Scale((wparam.0 & 0xffff) as f32 / 96.0, to)),
            );
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

thread_local! {
    /// Where the header of the settings window has something to click, at 100% scaling.
    static HEADER_TAKEN: Cell<[(f32, f32); 2]> = const { Cell::new([(0.0, 0.0); 2]) };
    /// While the program itself puts that window on another monitor, and knows the size it gets there.
    static MOVING: Cell<bool> = const { Cell::new(false) };
    /// Until when it goes back to its monitor if something else moves it.
    static HOLDS: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn attach_console() {
    // Fails when the output goes somewhere already, which is as well.
    unsafe { _ = AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Keeps other programs' hooks out of this process. RivaTuner's alone takes 51 MB in every program it gets into.
fn refuse_hooks() -> Result<()> {
    let mut policy = PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY::default();
    // The first bit is DisableExtensionPoints.
    policy.Anonymous.Flags = 1;
    unsafe {
        SetProcessMitigationPolicy(
            ProcessExtensionPointDisablePolicy,
            (&raw const policy).cast(),
            size_of_val(&policy),
        )
    }
}

/// The running bar with the same settings folder.
fn running() -> Option<HWND> {
    let title = HSTRING::from(Files::open().home.as_path());
    unsafe { FindWindowW(MAIN, &title).ok() }
}

pub fn quit() -> std::result::Result<String, String> {
    let window = running().ok_or("Quartz isn't running")?;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process =
            OpenProcess(PROCESS_SYNCHRONIZE, false, pid).map_err(|error| error.to_string())?;
        let asked = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        let ended = asked.is_ok() && WaitForSingleObject(process, 5000) == WAIT_OBJECT_0;
        _ = CloseHandle(process);
        if ended {
            Ok("stopped".into())
        } else {
            Err("it didn't stop".into())
        }
    }
}

/// Whether this process has ended, or does before long.
pub fn ended(pid: u32, wait: Duration) -> bool {
    unsafe {
        // There's none to open once it's gone.
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return true;
        };
        let ended = WaitForSingleObject(process, wait.as_millis() as u32) == WAIT_OBJECT_0;
        _ = CloseHandle(process);
        ended
    }
}

/// Whether this process has a bar that isn't stuck.
pub fn answers(pid: u32) -> bool {
    running().is_some_and(|window| unsafe {
        let mut of = 0;
        GetWindowThreadProcessId(window, Some(&mut of));
        let asked = SendMessageTimeoutW(
            window,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            1000,
            None,
        );
        of == pid && asked.0 != 0
    })
}

/// Has a widget of the running bar do what was typed for it.
pub fn command(name: &str, typed: &str) -> std::result::Result<(), String> {
    let window = running().ok_or("Quartz isn't running")?;
    let text = format!("{name}\n{typed}");
    if text.len() > ASKED_MOST as usize {
        return Err("That's too long".into());
    }
    send_asked(window, ASK_WIDGET, &text);
    Ok(())
}

fn ask(window: HWND, what: usize) {
    send_asked(window, what, "");
}

fn send_asked(window: HWND, what: usize, text: &str) {
    let data = COPYDATASTRUCT {
        dwData: what,
        cbData: text.len() as u32,
        lpData: text.as_ptr() as *mut _,
    };
    unsafe {
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            2000,
            None,
        )
    };
}

pub fn open_settings() -> std::result::Result<String, String> {
    let window = running().ok_or("Quartz isn't running")?;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        // Or its window would open behind this one.
        _ = AllowSetForegroundWindow(pid);
    }
    ask(window, ASK_SETTINGS);
    Ok("opened".into())
}

pub fn show(on: bool) -> std::result::Result<String, String> {
    let window = running().ok_or("Quartz isn't running")?;
    ask(window, if on { ASK_SHOW } else { ASK_HIDE });
    Ok("ok".into())
}

pub fn status() -> std::result::Result<String, String> {
    let window = running().ok_or("Quartz isn't running")?;
    let path = Files::open().status();
    _ = std::fs::remove_file(&path);
    ask(window, ASK_STATUS);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if let Ok(text) = std::fs::read_to_string(&path)
            && text.ends_with('\n')
        {
            return Ok(text.trim_end().into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("it doesn't answer".into())
}

struct App {
    files: Files,
    settings: Settings,
    /// The file as it is, or will be once it's written.
    text: String,
    /// What this program wrote last, which isn't news when it's seen.
    written: String,
    /// The first thing wrong with the file.
    problem: Option<String>,
    /// Everything that is, and whether a missing font is among it.
    mistakes: Vec<String>,
    /// The installed fonts, once the settings window wanted them.
    fonts: Rc<[String]>,
    /// A dialog for a file is open, and the file it gave waits for a yes, with what's said about it.
    choosing: bool,
    /// What couldn't be done just now, which the settings say.
    refused: Option<String>,
    importing: Option<(Vec<u8>, Vec<(String, bool)>)>,
    unsaved: bool,
    /// Older versions of the file, and what was changed last and when, so that one drag is one step.
    undo: Vec<String>,
    last: Option<(&'static str, Instant)>,
    /// When the bar was last built, and whether it's behind the settings.
    built: Instant,
    stale: bool,
    mover: Mover,
    painter: Painter,
    panel: Option<Panel>,
    /// The one that's open comes last, after those that are still fading out.
    flyouts: Vec<Flyout>,
    /// The one that will open, and what goes on them.
    opening: Option<Opening>,
    writes: writes::Writes,
    /// When what has faded out was last taken away, and whether a timer will do it again.
    cleaned: Instant,
    cleaning: bool,
    /// Where the settings window opened.
    home: Option<Screen>,
    logo: Option<Logo>,
    state: State,
    desk: Arc<Desk>,
    /// One for each monitor that has a bar, the main one first. None at all while no monitor is on.
    strips: Vec<Strip>,
    /// Monitors came, went or changed.
    moved: bool,
    glaze: Glaze,
    /// What it was last told about tiling, and whether it takes that.
    tiled: Option<quartz_core::tiling::engine::Setup>,
    may_tile: bool,
    /// The share of the master window while its slider is dragged on the flyout.
    master_dragged: Option<f32>,
    /// Whether this GlazeWM can say when a window is resized, once it has answered.
    sizes: Option<bool>,
    /// Only there while the bars keep their space for themselves, and what they want of it.
    space: Option<Space>,
    spaces: Vec<space::Wanted>,
    /// Only there once one was wanted, with the size they were last asked for in.
    icons: Option<Icons>,
    icon_size: u32,
    asked: HashSet<Of>,
    /// The widgets that read something on the timer.
    polling: Vec<Item>,
    widgets: widgets::Widgets,
    dropped: dropped::Dropped,
    updates: update::Updates,
    startup: startup::Known,
    /// When the first of them has something else to show or do.
    due: Option<Instant>,
    /// How often what the widgets show was something else.
    faces: u64,
    /// Whether pictures of widgets came or went, which the bar has to be looked at for.
    recounted: bool,
    /// Only there with the adaptive theme, and what it was last asked to look at.
    behind: Option<Behind>,
    /// Tells when to look anew at what's behind the glass, and over what.
    stir: Option<(Stir, Vec<RECT>)>,
    spots: (Vec<Spot>, f32, bool),
    /// The same for the settings window, on glass: the watcher, where it looks, and how light it was.
    panel_behind: Option<Behind>,
    panel_spot: Option<RECT>,
    panel_light: Option<f32>,
    window: HWND,
    wheel: i32,
    /// Hidden by a key or a command, until it's asked for again.
    hidden: bool,
    /// What's said beside the bar of a monitor, and whether it goes by itself instead of with the pointer.
    tip: Option<(String, Tip)>,
    announcing: bool,
    /// What a widget had to say last.
    said: Option<String>,
    hotkeys: Hotkeys,
    /// The game that waits for the pointer to leave the bar this window is of, and one that can't.
    waiting: Option<(HWND, Waiting)>,
    impatient: Option<HWND>,
    /// Hands events over from other threads.
    send: Box<dyn Fn() -> Box<dyn Fn(Event) + Send>>,
    /// With `QUARTZ_PRETEND`, what would have been done to the sound and the player, for tests.
    pretended: Option<Vec<String>>,
    started: Instant,
}

pub fn run() -> Result<()> {
    if running().is_some() {
        // Starting it again is the way back from a bar that can't be clicked or seen.
        Files::open().log("it's running already");
        _ = show(true);
        _ = open_settings();
        return Ok(());
    }
    if let Err(error) = refuse_hooks() {
        Files::open().log(&format!("other programs' hooks aren't kept out: {error}"));
    }
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    // Has to live as long as the thread.
    let _queue: DispatcherQueueController = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?
    };

    let pretend = std::env::var("QUARTZ_PRETEND").ok();
    PRETENDING.set(pretend.as_deref() == Some("pointer"));
    let files = Files::open();
    let text = files.read_settings();
    let (settings, mistakes) = read(&files, &text);
    let window = create_main(&files)?;
    WAKES.set(window);
    let mover = Mover::new(Compositor::new()?);
    let painter = Painter::new(&mover.compositor, 1.0)?;

    let (tx, rx) = mpsc::channel::<Event>();
    let wakes = window.0 as isize;
    let send = move |event: Event| {
        if tx.send(event).is_ok() {
            unsafe { _ = PostMessageW(Some(HWND(wakes as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
        }
    };
    let again = send.clone();
    let glaze = Glaze::start(Where::from_env(), {
        let send = send.clone();
        move |update| send(Event::Glaze(update))
    });
    let written = send.clone();
    let (read_anew, dropped) = (send.clone(), send.clone());
    files.watch(
        move |text| read_anew(Event::Settings(text)),
        move |item| written(Event::Kept(item)),
        move || dropped(Event::Dropped),
    );

    let mut app = App {
        refused: None,
        state: State::default(),
        files,
        settings,
        written: text.clone(),
        text,
        problem: mistakes.first().cloned(),
        mistakes,
        fonts: Rc::from([]),
        choosing: false,
        importing: None,
        unsaved: false,
        undo: Vec::new(),
        last: None,
        built: Instant::now(),
        stale: false,
        mover,
        painter,
        panel: None,
        flyouts: Vec::new(),
        opening: None,
        writes: Default::default(),
        cleaned: Instant::now(),
        cleaning: false,
        home: None,
        logo: None,
        desk: Arc::default(),
        strips: Vec::new(),
        moved: false,
        glaze,
        tiled: None,
        may_tile: true,
        master_dragged: None,
        sizes: None,
        space: None,
        spaces: Vec::new(),
        icons: None,
        icon_size: 0,
        asked: HashSet::new(),
        polling: Vec::new(),
        widgets: Vec::new(),
        dropped: Default::default(),
        updates: update::Updates::default(),
        startup: startup::Known::default(),
        due: None,
        faces: 0,
        recounted: false,
        behind: None,
        stir: None,
        spots: Default::default(),
        panel_behind: None,
        panel_spot: None,
        panel_light: None,
        window,
        wheel: 0,
        hidden: false,
        tip: None,
        announcing: false,
        said: None,
        hotkeys: Hotkeys::new(window),
        waiting: None,
        impatient: None,
        send: Box::new(move || Box::new(again.clone())),
        pretended: pretend.map(|_| Vec::new()),
        started: Instant::now(),
    };
    app.take_font();
    app.state.through = app.settings.bar.click_through;
    app.arrange()?;
    app.make_widgets();
    _ = std::fs::create_dir_all(app.files.widgets());
    app.find_widgets();
    app.take_font();
    app.refresh()?;
    unsafe { SetTimer(Some(window), WIND, 50 * 60 * 1000, None) };
    app.behave();
    app.after()?;
    app.clean();
    let names: Vec<_> = app.strips.iter().map(|s| s.screen.name.as_str()).collect();
    app.files.log(&format!(
        "started on {} with the {:?} skin",
        names.join(", "),
        app.settings.skin
    ));

    let mut message = MSG::default();
    while !ENDED.get() && unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe {
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            // A mouse can say where it is faster than it can be followed, and then only where it is by now counts.
            let mut next = MSG::default();
            for _ in 0..512 {
                let there = PeekMessageW(&mut next, None, 0, 0, PM_NOREMOVE).as_bool();
                if !there || ![WM_MOUSEMOVE, WAKE].contains(&next.message) {
                    break;
                }
                if PeekMessageW(
                    &mut next,
                    Some(next.hwnd),
                    next.message,
                    next.message,
                    PM_REMOVE,
                )
                .as_bool()
                {
                    DispatchMessageW(&next);
                }
            }
        }
        let mut waiting: Vec<_> = EVENTS.with_borrow_mut(std::mem::take).into();
        waiting.extend(rx.try_iter().map(|event| (window, event)));
        if waiting.is_empty() {
            continue;
        }
        let moves = waiting.iter().filter(|(_, event)| is_move(event)).count();
        newest(&mut waiting);
        if let Err(error) = pace::turn(moves, || app.handle(waiting)) {
            app.files.log(&format!("drawing failed: {error}"));
        }
        app.clean();
        // Each of these changes all of the bar. More of them than Windows can draw would pile up in it.
        if moves > 0 && app.panel.as_ref().is_some_and(Panel::is_changing) {
            unsafe { _ = DwmFlush() };
        }
    }
    app.save();
    app.files.log("stopped");
    Ok(())
}

fn is_move(event: &Event) -> bool {
    matches!(
        event,
        Event::Panel(Input::Move(..)) | Event::Flyout(flyout::Input::Move(..))
    )
}

/// Leaves out moves that another one of the same window comes right after.
fn newest(events: &mut Vec<(HWND, Event)>) {
    let old: Vec<_> = events
        .windows(2)
        .map(|pair| pair[0].0 == pair[1].0 && is_move(&pair[0].1) && is_move(&pair[1].1))
        .chain([false])
        .collect();
    let mut old = old.into_iter();
    events.retain(|_| !old.next().unwrap_or_default());
}

/// What importing would do, as it's shown, with what deserves a second look marked.
fn said(plan: &import::Plan) -> Vec<(String, bool)> {
    let count = plan.changes.len();
    let start = match count {
        0 => format!("From {}: everything is as it is already.", plan.from),
        1 => format!("From {}, one change:", plan.from),
        _ => format!("From {}, {count} changes:", plan.from),
    };
    let mut lines = vec![(start, false)];
    lines.extend(plan.changes.iter().map(|one| (one.clone(), false)));
    for (title, all) in [
        ("Takes over part of Windows:", &plan.takes_over),
        ("Left out:", &plan.left_out),
    ] {
        if !all.is_empty() {
            lines.push((title.into(), true));
            lines.extend(all.iter().map(|one| (one.clone(), true)));
        }
    }
    lines
}

/// The settings, and what's wrong with them.
fn read(files: &Files, text: &str) -> (Settings, Vec<String>) {
    if text.is_empty() {
        return Default::default();
    }
    let (settings, ignored) = Settings::read(text);
    for problem in &ignored {
        files.log(&format!("settings: ignored {problem}"));
    }
    (settings, ignored)
}

/// The kinds of windows there are, and the one that's always there. It's named after its settings, so that one for testing can
/// run beside the real one.
fn create_main(files: &Files) -> Result<HWND> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, proc) in [
            (
                MAIN,
                main_proc as unsafe extern "system" fn(_, _, _, _) -> _,
            ),
            (SHOW, show_proc),
            (INPUT, input_proc),
            (PANEL, panel_proc),
            (TIP, show_proc),
            (flyout::CLASS, flyout::procedure),
        ] {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: name,
                // Icons of the tray can be double-clicked.
                style: if [INPUT, flyout::CLASS].contains(&name) {
                    CS_DBLCLKS
                } else {
                    WNDCLASS_STYLES(0)
                },
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(windows_core::Error::from_thread());
            }
        }
        // Not one for messages only, as those aren't told when monitors change.
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            MAIN,
            &HSTRING::from(files.home.as_path()),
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

/// Leaves only these areas of a window, rounded or not, so that it takes no clicks beside them.
pub fn cut_to(window: HWND, areas: &[(RECT, bool)]) {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (area, rounded) in areas {
            let corner = if *rounded { area.bottom - area.top } else { 0 };
            let one = CreateRoundRectRgn(
                area.left,
                area.top,
                area.right + 1,
                area.bottom + 1,
                corner,
                corner,
            );
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            _ = DeleteObject(one.into());
        }
        // The window owns it from here on.
        SetWindowRgn(window, Some(all), false);
    }
}

impl App {
    fn handle(&mut self, events: Vec<(HWND, Event)>) -> Result<()> {
        // Most moves change nothing here.
        if let ([(_, Event::Panel(Input::Move(x, y)))], Some(panel)) =
            (&events[..], &mut self.panel)
            && pace::timed("follow", || panel.follow_pointer(*x, *y))?
        {
            return Ok(());
        }
        // An icon that's dragged changes only what it's over.
        let carried = match &events[..] {
            [(from, Event::Flyout(input))] if self.is_carrying(input) => {
                Some((*from, input.clone()))
            }
            _ => None,
        };
        if let Some((from, input)) = carried {
            return pace::timed("carry", || self.flyout_input(from, input));
        }
        let (mut changed, mut heights) = (false, Vec::new());
        for (from, event) in events {
            let at = self.strips.iter().position(|strip| strip.input == from);
            match event {
                // Many times a second, so nothing else is looked at for these, and only the last of each count.
                Event::Asked(item, Request::Heights(next)) => {
                    heights.retain(|one: &(Item, _)| one.0 != item);
                    heights.push((item, next));
                }
                Event::Stirred => {
                    for strip in &self.strips {
                        strip.freshen();
                    }
                    for flyout in &self.flyouts {
                        flyout.freshen();
                    }
                }
                Event::PanelShade(shades) => {
                    let light = shades.iter().find_map(|shade| shade.lightness);
                    if light.is_some() && light != self.panel_light {
                        self.panel_light = light;
                        changed = true;
                    }
                }
                Event::Shades(shades) => {
                    let adaptive = self.settings.adapts();
                    for strip in self.strips.iter_mut().filter(|_| adaptive) {
                        let mut here = Vec::new();
                        for shade in &shades {
                            let (input, island) = shade.id;
                            if strip.input.0 as isize == input {
                                let seen = &mut strip.lightness[island];
                                *seen = shade.lightness.or(*seen);
                                here.push((island, shade.light));
                            }
                        }
                        if !here.is_empty() {
                            strip.bar.shade(&here, &self.state, &strip.here)?;
                        }
                    }
                }
                Event::Glaze(Update::ClickThrough) => self.perform(Shortcut::ClickThrough),
                Event::Glaze(Update::Modes(modes)) => {
                    Arc::make_mut(&mut self.desk).modes = modes;
                    self.tell_desk();
                    changed = true;
                }
                Event::Glaze(Update::Paused(paused)) => {
                    if paused != self.desk.paused {
                        Arc::make_mut(&mut self.desk).paused = paused;
                        self.tell_desk();
                        changed = true;
                    }
                }
                Event::Glaze(Update::Note(text)) => self.files.log(&text),
                Event::Glaze(Update::Sizes(known)) => self.sizes = Some(known),
                Event::Glaze(update) => {
                    self.desk = Arc::new(match update {
                        Update::Monitors(monitors) => Desk {
                            connected: true,
                            monitors,
                            modes: self.desk.modes.clone(),
                            paused: self.desk.paused,
                        },
                        Update::Gone(error) => {
                            self.files.log(&format!("glazewm: {error}"));
                            self.sizes = None;
                            Desk::default()
                        }
                        _ => continue,
                    });
                    changed |= self.tell_desk();
                    if let Some(behind) = &self.behind {
                        behind.stir();
                    }
                }
                Event::Hotkey(id) => {
                    if let Some(shortcut) = keys::shortcut(id) {
                        self.perform(shortcut);
                        changed = true;
                    }
                }
                Event::Show(on) => changed |= self.set_hidden(!on)?,
                Event::Timer(HIDE) => unsafe {
                    _ = KillTimer(Some(self.window), HIDE);
                    for strip in self.strips.iter().filter(|_| self.hidden) {
                        _ = ShowWindow(strip.show, SW_HIDE);
                    }
                },
                Event::Timer(REST) => {
                    unsafe { _ = KillTimer(Some(self.window), REST) };
                    self.show_tip()?;
                }
                Event::Timer(SAID) => {
                    unsafe { _ = KillTimer(Some(self.window), SAID) };
                    if std::mem::take(&mut self.announcing) {
                        self.tip = None;
                    }
                }
                Event::Timer(STAY) => {
                    unsafe { _ = KillTimer(Some(self.window), STAY) };
                    self.hold();
                }
                Event::Icon(of, icon) => {
                    if self.asked.contains(&of) {
                        self.state.icons.insert(of, icon);
                        changed = true;
                    }
                }
                Event::Timer(PROGRESS) => {
                    for item in self.tracks().map(|one| one.0).collect::<Vec<_>>() {
                        for strip in &mut self.strips {
                            strip.bar.advance(item, &self.state, &strip.here)?;
                        }
                    }
                    self.pace();
                }
                Event::Widget(item, news) => changed |= self.take_news(item, news),
                Event::Looked(looked) => {
                    self.take_looked(looked);
                    self.take_font();
                    self.look_at_widgets();
                    changed = true;
                }
                Event::Hosted(heard) => changed |= self.heard(heard),
                Event::Dropped => {
                    self.find_widgets();
                    self.take_font();
                    changed = true;
                }
                Event::Timer(dropped::WATCH) => {
                    self.end_hung();
                    changed = true;
                }
                Event::Release(release) => {
                    self.take_release(release);
                    changed = true;
                }
                Event::Update(got) => self.take_update(got),
                Event::Timer(widgets::NEXT) => changed |= self.widgets_due()?,
                Event::Kept(item) => {
                    self.tell_icon(item, Told::Kept);
                    changed |= self.count_widgets();
                }
                Event::Command(text) => {
                    let (name, does) = text.split_once('\n').unwrap_or_default();
                    if let Some(item) = Item::named(name) {
                        self.widget_input(item, Told::Command(does));
                    }
                    changed = true;
                }
                Event::Outside(at) => self.clicked_outside(at)?,
                Event::Woke => {
                    self.forgive_dropped();
                    changed = true;
                    self.wake_widgets();
                }
                Event::Timer(LOAD) => changed |= self.measure(),
                // What's in the window counts until it's written.
                Event::Settings(text) if text != self.written && !self.unsaved => {
                    self.written.clone_from(&text);
                    self.adopt(text);
                }
                Event::Settings(_) => {}
                Event::Screen => self.moved = true,
                Event::Look => {
                    self.stale = true;
                    if let Some(behind) = &self.behind {
                        behind.wallpaper();
                    }
                }
                Event::Open => self.open_panel()?,
                // It has already been put somewhere else.
                Event::Panel(Input::Scale(_, to))
                    if self.panel.as_ref().is_some_and(|panel| {
                        let mut now = RECT::default();
                        unsafe { _ = GetWindowRect(panel.window, &mut now) };
                        now != to
                    }) => {}
                Event::Panel(input) => {
                    if let (Input::Scale(scale, _), Some(panel)) = (&input, &self.panel) {
                        self.logo = Some(Logo::wear(panel.window, self.theme_seen(), *scale)?);
                    }
                    let ask = match &mut self.panel {
                        Some(panel) => pace::timed("input", || panel.input(input))?,
                        None => None,
                    };
                    match ask {
                        Some(Ask::Set(path, value)) => self.set(path, value),
                        Some(Ask::SetAll(changes)) => self.set_all(changes),
                        Some(Ask::Do(action)) => self.act(action),
                        Some(Ask::Close) => self.panel = None,
                        None => {}
                    }
                }
                Event::Dialog(chosen) => self.chosen(chosen)?,
                Event::Flyout(input) => {
                    self.flyout_input(from, input)?;
                    changed = true;
                }
                Event::Moved => {
                    if let Some(screen) = self.home.clone() {
                        self.put_panel(&screen, true)?;
                    }
                }
                Event::Pretended(what) => _ = self.pretend(&what),
                Event::Asked(item, request) => {
                    self.widget_asked(item, request);
                    changed = true;
                }
                Event::Timer(flyouts::TICK) => {}
                Event::Timer(flyouts::GONE) => self.drop_flyouts(),
                Event::Timer(APPLY) => unsafe { _ = KillTimer(Some(self.window), APPLY) },
                Event::Timer(SAVE) => self.save(),
                Event::Felt(input, x) => {
                    // It may come from one that has just been closed.
                    let strip = self.strips.iter_mut().find(|s| s.input.0 as isize == input);
                    if let Some(strip) = strip.filter(|strip| strip.feeler.is_some()) {
                        strip.pointer = x.map(|x| x - strip.bar.window().left);
                    }
                }
                Event::Status => self.report(),
                Event::Pointer(pointer) => {
                    if let Some(at) = at {
                        changed |= self.point(at, pointer);
                    }
                }
                Event::Time => {
                    let before = self.faces;
                    self.tell_widgets(|| Told::TimeChanged);
                    changed |= before != self.faces;
                }
                Event::Timer(WIND) => {
                    for strip in &mut self.strips {
                        strip.bar.wind()?;
                    }
                }
                Event::Timer(_) => {}
            }
        }
        changed |= pace::timed("behave", || self.behave());
        self.show_panel()?;
        let since = self.built.elapsed().as_millis() as u32;
        if self.stale && since < APPLY_EVERY {
            unsafe { SetTimer(Some(self.window), APPLY, APPLY_EVERY - since, None) };
        } else if self.stale {
            (self.stale, self.built) = (false, Instant::now());
            self.arrange()?;
            changed = true;
        } else if std::mem::take(&mut self.moved) {
            self.arrange()?;
            changed = true;
        }
        changed |= std::mem::take(&mut self.recounted);
        if changed {
            self.refresh()?;
            // It says which parts have a place on the bar now.
            self.show_panel()?;
        }
        pace::timed("dress", || self.dress(None))?;
        for (item, heights) in heights {
            for strip in &self.strips {
                strip.bar.heights(item, heights)?;
            }
        }
        pace::timed("after", || self.after())
    }

    /// Has a bar on every monitor that should have one, as the settings say it looks. One that can stay as it is does.
    fn arrange(&mut self) -> Result<()> {
        let wanted = screens::with_a_bar(&self.settings.bar.monitor);
        for at in (0..self.strips.len()).rev() {
            let name = self.strips[at].screen.name.clone();
            if !wanted.iter().any(|screen| screen.name == name) {
                self.hover(at, None);
                if self.tip.as_ref().is_some_and(|(of, _)| *of == name) {
                    (self.tip, self.announcing) = (None, false);
                }
                self.strips.remove(at);
            }
        }
        for (place, screen) in wanted.into_iter().enumerate() {
            let main = place == 0;
            let there = self
                .strips
                .iter()
                .position(|s| s.screen.name == screen.name);
            let Some(at) = there else {
                match Strip::new(&self.mover, &self.painter, &self.settings, screen, main) {
                    Ok(strip) => {
                        if !self.hidden {
                            unsafe { _ = ShowWindow(strip.show, SW_SHOWNOACTIVATE) };
                        }
                        self.strips.insert(place.min(self.strips.len()), strip);
                    }
                    Err(error) => self.files.log(&format!("a bar failed: {error}")),
                }
                continue;
            };
            let strip = self.strips.remove(at);
            let place = place.min(self.strips.len());
            self.strips.insert(place, strip);
            let strip = &mut self.strips[place];
            // Windows going elsewhere, maybe for us, changes nothing here.
            strip.screen.work = screen.work;
            let same = strip.screen == screen && strip.here.main == main;
            strip.here.main = main;
            if same && strip.built == self.built {
                strip.stand()?;
            } else {
                if let Err(error) = strip.rebuild(&self.settings, screen, &self.state) {
                    self.files.log(&format!("a bar failed: {error}"));
                }
            }
        }
        for strip in &mut self.strips {
            strip.built = self.built;
        }
        self.pick_faces();
        Ok(())
    }

    /// Follows the settings that aren't about how the bar looks. Gives whether that shows on it.
    fn behave(&mut self) -> bool {
        let tiles = self.go_on_tiling();
        let through = self.settings.bar.click_through;
        let clickable = !self.hidden && !through;
        for at in 0..self.strips.len() {
            if self.strips[at].clickable == clickable {
                continue;
            }
            INSIDE.take();
            // Nothing tells the bar where the pointer is from here on.
            self.hover(at, None);
            let strip = &mut self.strips[at];
            strip.clickable = clickable;
            strip.here.pressed = None;
            let how = if clickable {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            };
            unsafe { _ = ShowWindow(strip.input, how) };
        }
        let changed = through != self.state.through;
        if changed {
            self.state.through = through;
            self.pick_faces();
            (self.tip, self.announcing) = (None, false);
        }
        let feel = through && !self.hidden && self.settings.bar.hover_fade != HoverFade::Off;
        for strip in &mut self.strips {
            if feel && strip.feeler.is_none() {
                let (send, input) = ((self.send)(), strip.input.0 as isize);
                strip.feeler = Feeler::start(strip.areas(), move |x| send(Event::Felt(input, x)));
            } else if !feel && strip.feeler.take().is_some() {
                strip.pointer = None;
            }
        }

        // While one is recorded, all of them are free to be pressed for it.
        let recording = self.panel.as_ref().is_some_and(Panel::recording);
        RECORDING.set(recording);
        let keys = &self.settings.keys;
        if self.hotkeys.take((!recording).then_some(keys)) && !recording {
            if self.hotkeys.glazewm.is_empty() && *keys != Default::default() {
                self.hotkeys.glazewm = keys::read_glazewm();
            }
            for (shortcut, problem) in self.key_problems() {
                self.files.log(&format!("{}: {problem}", shortcut.path()));
            }
        }
        let updates = self.go_on_updates();
        changed || tiles || updates
    }

    /// GlazeWM's own keys only matter while it runs.
    fn key_problems(&self) -> Vec<(Shortcut, String)> {
        let glazewm: &[_] = if self.desk.connected {
            &self.hotkeys.glazewm
        } else {
            &[]
        };
        problems(&self.settings.keys, self.hotkeys.refused(), glazewm)
    }

    /// What depends on where everything is by now.
    fn after(&mut self) -> Result<()> {
        let bar = &self.settings.bar;
        let fades = match bar.hover_fade {
            HoverFade::Off => false,
            HoverFade::Clickthrough => self.state.through,
            HoverFade::Always => true,
        };
        let opacity = bar.hover_opacity / 100.0;
        for strip in &mut self.strips {
            if let Some(feeler) = &strip.feeler {
                feeler.place(strip.areas());
            }
            let faded = strip
                .pointer
                .filter(|_| fades)
                .and_then(|x| strip.bar.places().island_at(x as f32));
            strip.bar.fade(faded.map(|island| (island, opacity)))?;
        }

        self.look_behind();
        self.watch_panel();
        self.keep_fresh();
        self.reserve();
        self.show_flyouts()?;
        self.say_owed();
        self.wait_for_widgets();

        // What a click does can change under the pointer, by that very click.
        if self.tip.is_some() && !self.announcing {
            self.show_tip()?;
        }
        Ok(())
    }

    /// Has the space of the bars kept free, if that's wanted. A hidden bar gives it back.
    fn reserve(&mut self) {
        let bar = &self.settings.bar;
        let on = bar.reserve_space && !self.hidden;
        let strips = self.strips.iter().filter(|_| on);
        let wanted = strips.map(|strip| space::Wanted {
            monitor: strip.screen.rect,
            top: bar.direction == Edge::Top,
            depth: depth(&self.settings, strip.screen.scale),
        });
        let wanted: Vec<_> = wanted.collect();
        if wanted == self.spaces {
            return;
        }
        self.spaces = wanted;
        // A test with a pretended pointer leaves the windows of whoever uses the PC alone.
        if PRETENDING.get() {
            return;
        }
        if self.space.is_none() {
            let log = self.files.clone();
            self.space = Space::start(move |text| log.log(&text));
        }
        if let Some(space) = &self.space {
            space.want(self.spaces.clone());
        }
        if !bar.reserve_space {
            self.space = None;
        }
    }

    /// While there's live glass, has it told when windows behind it move.
    fn keep_fresh(&mut self) {
        let live =
            self.settings.skin == Skin::Glass && self.settings.glass.backdrop == Backdrop::Live;
        if !live || self.hidden {
            self.stir = None;
            return;
        }
        let bars: Vec<_> = self.strips.iter().map(|strip| strip.bar.window()).collect();
        if self.stir.is_none() {
            let send = (self.send)();
            let stir = Stir::start(move || send(Event::Stirred));
            self.stir = stir.map(|stir| (stir, Vec::new()));
        }
        if let Some((stir, over)) = self.stir.as_mut().filter(|(_, over)| *over != bars) {
            stir.over(bars.clone());
            *over = bars;
        }
    }

    /// With the adaptive theme, has what's behind the islands watched, wherever they are now.
    fn look_behind(&mut self) {
        if !self.settings.adapts() || self.hidden {
            self.behind = None;
            return;
        }
        let spots = self.strips.iter().flat_map(|strip| {
            let (input, monitor) = (strip.input.0 as isize, strip.screen.rect);
            let spots = strip.bar.spots().into_iter();
            spots.map(move |(island, rect)| Spot {
                id: (input, island),
                rect,
                monitor,
            })
        });
        let theme = &self.settings.theme;
        let whole = theme.adaptive_by == AdaptiveBy::Bar;
        let wanted = (spots.collect(), theme.adaptive_threshold, whole);
        let new = self.behind.is_none();
        if new {
            let (shades, log) = ((self.send)(), self.files.clone());
            self.behind = Behind::start(
                move |all| shades(Event::Shades(all)),
                move |text| log.log(&text),
            );
        }
        if let Some(behind) = self.behind.as_ref().filter(|_| new || wanted != self.spots) {
            self.spots = wanted;
            behind.look(self.spots.0.clone(), self.spots.1, self.spots.2);
        }
    }

    /// Has what's behind the settings window watched while it's open on glass, to say when its texts get hard to read.
    fn watch_panel(&mut self) {
        // Tests say how light it is, as what's there is whatever's on the screen.
        if let Some(light) = std::env::var("QUARTZ_BEHIND")
            .ok()
            .and_then(|light| light.parse().ok())
        {
            self.panel_light = self.panel.is_some().then_some(light);
            return;
        }
        let window = self.panel.as_ref().map(|panel| panel.window);
        let window = window.filter(|window| {
            self.settings.skin == Skin::Glass
                && !PRETENDING.get()
                && !unsafe { IsIconic(*window) }.as_bool()
        });
        let spot = window.and_then(|window| {
            let mut rect = RECT::default();
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            unsafe {
                GetWindowRect(window, &mut rect).ok()?;
                let on = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
                GetMonitorInfoW(on, &mut monitor).ok().ok()?;
            }
            Some(Spot {
                id: (window.0 as isize, 0),
                rect,
                monitor: monitor.rcMonitor,
            })
        });
        let Some(spot) = spot else {
            (self.panel_behind, self.panel_spot, self.panel_light) = (None, None, None);
            return;
        };
        if self.panel_behind.is_none() {
            let (shades, log) = ((self.send)(), self.files.clone());
            self.panel_behind = Behind::start(
                move |all| shades(Event::PanelShade(all)),
                move |text| log.log(&text),
            );
            self.panel_spot = None;
        }
        if let Some(behind) = &self.panel_behind
            && self.panel_spot != Some(spot.rect)
        {
            self.panel_spot = Some(spot.rect);
            behind.look(vec![spot], 50.0, false);
        }
    }

    /// The bar of the monitor the pointer is on, or else the main one.
    fn near_pointer(&self) -> Option<usize> {
        let mut at = POINT::default();
        unsafe { _ = GetCursorPos(&mut at) };
        let near = self.strips.iter().position(|strip| strip.screen.has(at));
        near.or((!self.strips.is_empty()).then_some(0))
    }

    /// The bar the pointer is on.
    fn under(&self) -> Option<&Strip> {
        self.strips.iter().find(|strip| strip.pointer.is_some())
    }

    fn set_hidden(&mut self, hidden: bool) -> Result<bool> {
        if hidden == self.hidden {
            return Ok(false);
        }
        self.hidden = hidden;
        (self.tip, self.announcing) = (None, false);
        self.close_flyout(true)?;
        if hidden {
            unsafe { SetTimer(Some(self.window), HIDE, (APPEAR * 1000.0) as u32 + 30, None) };
        } else {
            // It comes with what there is by now.
            self.look_at_widgets();
        }
        for strip in &self.strips {
            if !hidden {
                unsafe { _ = ShowWindow(strip.show, SW_SHOWNOACTIVATE) };
            }
            strip.bar.appear(!hidden)?;
        }
        Ok(true)
    }

    /// Says what's under the pointer on a flyout. The bar has no tips of its own.
    fn show_tip(&mut self) -> Result<()> {
        if self.open_flyout().is_some() {
            return self.show_flyout_tip();
        }
        self.tip = None;
        Ok(())
    }

    /// Has a borderless game wait while the pointer is on the bar, if that's wanted.
    fn hold(&mut self) {
        // A flyout has the focus itself.
        let busy = self.waiting.is_some() || self.open_flyout().is_some();
        if !self.settings.bar.hold_focus || busy {
            return;
        }
        let Some((input, rect)) = self.under().map(|strip| (strip.input, strip.screen.rect)) else {
            return;
        };
        let (window, facts) = front::look(rect, WAS_HIDDEN.get());
        if facts.can_wait() && self.impatient != Some(window) {
            self.waiting = Waiting::send(window, input).map(|waiting| (input, waiting));
        }
    }

    fn let_go(&mut self) {
        if let Some((input, waiting)) = self.waiting.take()
            && let Some(gone) = waiting.end(input)
        {
            self.files
                .log("a game was minimized when it lost the focus, so it keeps it from now on");
            self.impatient = Some(gone);
        }
    }

    /// Does what a key is for. Clicks go here too.
    fn perform(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::ClickThrough => {
                let on = !self.settings.bar.click_through;
                self.set("bar.clickThrough", json!(on));
            }
            Shortcut::ToggleBar => note(self.window, Event::Show(self.hidden)),
            Shortcut::MoveBar => {
                let other = match self.settings.bar.direction {
                    Edge::Top => Edge::Bottom,
                    Edge::Bottom => Edge::Top,
                };
                self.set("bar.direction", json!(other));
            }
            Shortcut::OpenSettings => note(self.window, Event::Open),
            Shortcut::OpenVolume => self.open_of("volume"),
            Shortcut::OpenPlayer => self.open_of("media"),
            Shortcut::OpenCalendar => self.open_of("clock"),
            Shortcut::OpenNetwork => self.open_of("network"),
            Shortcut::OpenSystem => self.open_of("cpu"),
            Shortcut::OpenPower => self.open_of("power"),
            Shortcut::OpenLimits => self.open_of("limits"),
            Shortcut::OpenTray => self.open_of("tray"),
            Shortcut::OpenTiling => self.open_by_key(Kind::Tiling),
            Shortcut::ToggleTimer => self.key_of("clock", "timer"),
            Shortcut::ToggleFocus => self.key_of("clock", "focus"),
            Shortcut::AutoTiling => self.set("autoTiling", json!(!self.settings.auto_tiling)),
            Shortcut::NextLayout => self.switch_layout(self.focused_workspace(), 1),
            Shortcut::PreviousLayout => self.switch_layout(self.focused_workspace(), -1),
            Shortcut::ResetLayout => self.reset_layout(self.focused_workspace()),
            Shortcut::Mute => self.key_of("volume", "mute"),
            Shortcut::VolumeUp => self.key_of("volume", "up"),
            Shortcut::VolumeDown => self.key_of("volume", "down"),
            Shortcut::PlayPause => self.key_of("media", "toggle"),
            Shortcut::Next => self.key_of("media", "next"),
            Shortcut::Previous => self.key_of("media", "previous"),
        }
    }

    /// What a key opens or closes, near the pointer.
    fn open_by_key(&mut self, kind: Kind) {
        if let Some(at) = self.near_pointer() {
            self.try_flyout(|app| app.toggle_flyout(app.flyout_of(kind, at), at, true));
        }
    }

    /// The same for a built-in widget.
    fn open_of(&mut self, name: &str) {
        if let Some(item) = Item::named(name) {
            self.open_by_key(Kind::Widget(item));
        }
    }

    /// In a test, writes down what would have been done instead.
    fn pretend(&mut self, what: &str) -> bool {
        self.pretended
            .as_mut()
            .map(|done| done.push(what.into()))
            .is_some()
    }

    /// Takes over the text of a file.
    fn adopt(&mut self, text: String) {
        let (settings, mistakes) = read(&self.files, &text);
        (self.text, self.problem) = (text, mistakes.first().cloned());
        self.mistakes = mistakes;
        if settings != self.settings {
            self.stale |= !settings.looks_like(&self.settings);
            self.settings = settings;
            for strip in &mut self.strips {
                strip.bar.keep(&self.settings);
            }
            // Their faces follow their settings before the bar is shown again.
            let before = self.faces;
            self.look_at_widgets();
            self.recounted |= before != self.faces;
        }
        self.take_font();
    }

    /// Writes with the font that's set, if it's there, and says so if not. The bar is told what's wrong too.
    fn take_font(&mut self) {
        let font = &self.settings.theme.font_family;
        if !self.painter.set_family(font) {
            let missing =
                format!("theme.fontFamily: \"{font}\" isn't installed, so Figtree is used");
            if !self.mistakes.contains(&missing) {
                self.files.log(&format!("settings: {missing}"));
                self.problem.get_or_insert_with(|| missing.clone());
                self.mistakes.push(missing);
            }
        }
        let mut said = match self.settings.bar.warnings {
            true => self.mistakes.clone(),
            false => Vec::new(),
        };
        // A widget that waits can't be turned off with them.
        said.extend(self.widget_troubles());
        if said != self.state.mistakes {
            self.state.mistakes = said;
            self.stale = true;
        }
    }

    /// Changes several at once, as one step back.
    fn set_all(&mut self, changes: Vec<(&'static str, Value)>) {
        self.refused = None;
        let changed = changes
            .into_iter()
            .try_fold(self.text.clone(), |text, (path, value)| {
                Settings::edit(&text, path, value)
            });
        self.last = None;
        match changed {
            Ok(text) => self.replace(text, true),
            Err(error) => self.problem = Some(error),
        }
    }

    /// Changes one setting: right away on the screen, and soon in the file.
    fn set(&mut self, path: &'static str, value: Value) {
        // Windows keeps that one.
        if path == STARTUP {
            return self.set_startup(value == true);
        }
        self.refused = None;
        match Settings::edit(&self.text, path, value) {
            Ok(text) => {
                let going_on = self.last.is_some_and(|(last, at)| {
                    last == path && at.elapsed() < Duration::from_secs(1)
                });
                self.last = Some((path, Instant::now()));
                self.replace(text, !going_on);
            }
            Err(error) => self.problem = Some(error),
        }
    }

    fn replace(&mut self, text: String, remember: bool) {
        let before = std::mem::take(&mut self.text);
        if remember && before != text {
            self.undo.push(before);
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
        self.adopt(text);
        self.unsaved = true;
        unsafe { SetTimer(Some(self.window), SAVE, SAVE_AFTER, None) };
    }

    fn save(&mut self) {
        unsafe { _ = KillTimer(Some(self.window), SAVE) };
        if !std::mem::take(&mut self.unsaved) {
            return;
        }
        // Someone else may have written it since, and whatever we didn't change ourselves is theirs.
        let theirs = self.files.read_settings();
        if theirs != self.written
            && let Some(both) = merge::merged(&self.written, &self.text, &theirs)
            && both != self.text
        {
            self.files
                .log("settings: the file had changed meanwhile, and both changes are kept");
            self.adopt(both);
        }
        self.written.clone_from(&self.text);
        if let Err(error) = self.files.write_settings(&self.text) {
            self.files
                .log(&format!("settings can't be written: {error}"));
            self.problem = Some(format!("it can't be written: {error}"));
        }
    }

    fn act(&mut self, action: Action) {
        self.last = None;
        match action {
            Action::Widget(item, id) => self.widget_input(item, Told::Button(id)),
            Action::Allow(item, allow) => self.allow(item, allow),
            Action::TryAgain(item) => self.try_again(item),
            Action::ReloadWidgets => self.reload_widgets(),
            Action::OpenFile => self.open_folder(),
            Action::Quit => unsafe {
                _ = PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0))
            },
            Action::Reset => self.replace("{}\n".into(), true),
            Action::Export | Action::Import => self.choose(action),
            Action::ImportApply => self.apply_import(),
            Action::ImportCancel => self.importing = None,
            Action::Update => self.get_update(),
            // The window turns this into a setting.
            Action::ResetTheme => {}
            Action::Undo => {
                if let Some(text) = self.undo.pop() {
                    self.replace(text, false);
                }
            }
        }
    }

    /// Opens the dialog for the file, unless one is open.
    fn choose(&mut self, action: Action) {
        let Some(owner) = self.panel.as_ref().map(|panel| panel.window) else {
            return;
        };
        if std::mem::replace(&mut self.choosing, true) {
            return;
        }
        self.refused = None;
        let send = (self.send)();
        let done = move |chosen| send(Event::Dialog(chosen));
        let pretending = self.pretended.is_some();
        if action == Action::Export {
            dialog::export(owner, import::export(&self.text), pretending, done);
        } else {
            dialog::import(owner, pretending, done);
        }
    }

    fn chosen(&mut self, chosen: Chosen) -> Result<()> {
        self.choosing = false;
        match chosen {
            Chosen::Exported(None) | Chosen::Imported(None) => {}
            Chosen::Exported(Some(Ok(()))) => self.files.log("the settings were exported"),
            Chosen::Exported(Some(Err(error))) => {
                self.trouble(format!("The settings weren't exported: {error}"));
            }
            Chosen::Imported(Some(read)) => {
                let plan = read.and_then(|bytes| Ok((self.plan(&bytes)?, bytes)));
                match plan {
                    Ok((plan, bytes)) => {
                        self.importing = Some((bytes, said(&plan)));
                        // What it would do is on this page, whichever was open.
                        let shown = self.shown();
                        if let Some(panel) = &mut self.panel {
                            panel.update(shown)?;
                            panel.turn_to("config")?;
                            panel.to_top()?;
                        }
                    }
                    Err(error) => self.trouble(format!("Nothing was imported: {error}")),
                }
            }
        }
        Ok(())
    }

    fn plan(&self, bytes: &[u8]) -> std::result::Result<import::Plan, String> {
        import::plan(bytes, &self.text, &|font| {
            self.fonts.iter().any(|one| one.eq_ignore_ascii_case(font))
        })
    }

    /// Makes the changes that were shown, with the file as it was kept beside it.
    fn apply_import(&mut self) {
        let Some((bytes, _)) = self.importing.take() else {
            return;
        };
        let kept = self.files.home.join("config.json.before-import");
        let before = if self.text.is_empty() {
            "{}\n"
        } else {
            &self.text
        };
        if let Err(error) = std::fs::write(kept, before) {
            return self.trouble(format!(
                "Nothing was imported, as the file as it is can't be kept beside it: {error}"
            ));
        }
        // Again, as the file may have changed since it was shown.
        match self.plan(&bytes) {
            Ok(plan) => {
                self.last = None;
                self.replace(plan.text, true);
            }
            Err(error) => self.trouble(format!("Nothing was imported: {error}")),
        }
    }

    fn trouble(&mut self, what: String) {
        self.files.log(&what);
        self.refused = Some(what);
    }

    fn open_folder(&self) {
        if let Err(error) = std::process::Command::new("explorer.exe")
            .arg(&self.files.home)
            .spawn()
        {
            self.files.log(&format!("the folder doesn't open: {error}"));
        }
    }

    fn shown(&self) -> Shown {
        Shown {
            settings: self.settings.clone(),
            // What would be behind for the window to have the theme that's seen.
            light: quartz_core::color::theme(self.theme_seen())
                .map(|theme| theme.is_dark() == self.settings.theme.adaptive_invert),
            problem: self.problem.clone(),
            behind: self.panel_light,
            monitors: screens::choices(),
            drives: load::drives(),
            keys: self.key_problems(),
            lines: self.about_widgets().into_iter().collect(),
            buttons: self.widget_buttons(),
            places: self.settings.tiling.places(&self.desk.monitors),
            place: 0,
            tiling: self.settings.tiling.clone(),
            trouble: self.refused.clone(),
            fonts: self.fonts.clone(),
            mistakes: self.mistakes.clone(),
            import: self
                .importing
                .as_ref()
                .map(|(_, lines)| lines.clone())
                .unwrap_or_default(),
            update: self.about_update(),
            updating: self.is_updating(),
            hints: self.hints(),
            idle: self.idle(),
            startup: self.startup.state.is_on(),
            color: None,
            hsl: [0.0; 3],
            unfolded: false,
        }
    }

    fn show_panel(&mut self) -> Result<()> {
        if self.panel.is_some() {
            let shown = pace::timed("shown", || self.shown());
            if let Some(panel) = &mut self.panel {
                pace::timed("update", || panel.update(shown))?;
                pace::timed("tell", || panel.tell());
            }
        }
        Ok(())
    }

    /// Puts the settings window on this monitor, unless it's there: someone may have chosen the place it has.
    fn put_panel(&mut self, screen: &Screen, quiet: bool) -> Result<()> {
        let Some(panel) = &mut self.panel else {
            return Ok(());
        };
        let (place, scale) = panel::place(screen.work, screen.scale);
        unsafe {
            if IsIconic(panel.window).as_bool() {
                let how = if quiet { SW_SHOWNOACTIVATE } else { SW_RESTORE };
                _ = ShowWindow(panel.window, how);
            }
            let mut now = RECT::default();
            GetWindowRect(panel.window, &mut now)?;
            let middle = POINT {
                x: (now.left + now.right) / 2,
                y: (now.top + now.bottom) / 2,
            };
            if screen.has(middle) {
                return Ok(());
            }
            // Windows tells it of another scaling on the way, with a size of its own for it.
            MOVING.set(true);
            let go = || {
                SetWindowPos(
                    panel.window,
                    None,
                    place.left,
                    place.top,
                    place.right - place.left,
                    place.bottom - place.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            let went = go().and_then(|()| go());
            MOVING.set(false);
            went?;
        }
        panel.input(Input::Scale(scale, place))?;
        HEADER_TAKEN.set(panel.header_taken());
        self.dress(Some(scale))
    }

    /// The preset that shows now, by the main monitor's bar.
    fn theme_seen(&self) -> &'static str {
        let bar = self.strips.first().map(|strip| &strip.bar);
        let theme = bar.and_then(|bar| {
            let islands = &bar.places().islands;
            Some(bar.theme(islands.iter().position(Option::is_some)?))
        });
        theme.unwrap_or_else(|| self.settings.theme()).name
    }

    /// Gives the settings window the logo of the theme, if it has another one. That one goes once nothing shows it.
    fn dress(&mut self, scale: Option<f32>) -> Result<()> {
        let Some(panel) = &self.panel else {
            return Ok(());
        };
        let theme = self.theme_seen();
        let scale = scale.unwrap_or_else(|| panel.scale());
        if !self.logo.as_ref().is_some_and(|logo| logo.is(theme, scale)) {
            self.logo = Some(Logo::wear(panel.window, theme, scale)?);
        }
        Ok(())
    }

    /// Opens the settings window in the middle of the monitor that has the pointer, or brings it there and to the front.
    fn open_panel(&mut self) -> Result<()> {
        // Others may have let go of a key since, or taken one.
        self.hotkeys.retry();
        self.hotkeys.glazewm = keys::read_glazewm();
        self.tell_widgets(|| Told::Settings);
        self.look_at_startup();
        match self.painter.families() {
            Ok(all) => self.fonts = all.into(),
            Err(error) => self
                .files
                .log(&format!("the fonts can't be listed: {error}")),
        }
        // For tests: on the monitor of this name or, as always, the one of the `pointer`, and without taking the focus from
        // whoever uses the PC. It can still be clicked into.
        let aside = std::env::var("QUARTZ_SETTINGS_MONITOR").ok();
        let quiet = match std::env::var("QUARTZ_SETTINGS") {
            Ok(how) => how != "focus",
            Err(_) => PRETENDING.get() || aside.is_some(),
        };
        let mut all = screens::screens().into_iter();
        let told = aside.and_then(|name| all.find(|screen| screen.name == name));
        let Some(screen) = told.or_else(screens::under_pointer) else {
            return Ok(());
        };
        let (place, scale) = panel::place(screen.work, screen.scale);
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        if self.panel.is_some() {
            self.put_panel(&screen, quiet)?;
        } else {
            // GlazeWM gives the focus to every window it takes on, and it takes on those with a button on the taskbar.
            let kind = if quiet {
                WS_EX_TOOLWINDOW
            } else {
                WS_EX_APPWINDOW
            };
            unsafe {
                // Without a frame to resize, GlazeWM leaves it floating.
                let window = CreateWindowExW(
                    WS_EX_NOREDIRECTIONBITMAP | kind,
                    PANEL,
                    w!("Quartz settings"),
                    WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                    place.left,
                    place.top,
                    width,
                    height,
                    None,
                    None,
                    Some(GetModuleHandleW(None)?.into()),
                    None,
                )?;
                let (on, round) = (TRUE, DWMWCP_ROUND);
                DwmSetWindowAttribute(
                    window,
                    DWMWA_USE_HOSTBACKDROPBRUSH,
                    (&raw const on).cast(),
                    size_of_val(&on) as u32,
                )?;
                DwmSetWindowAttribute(
                    window,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&raw const round).cast(),
                    size_of_val(&round) as u32,
                )?;
                // Windows draws nothing of what's behind while it plays its own opening, so the window came without its
                // glass first.
                DwmSetWindowAttribute(
                    window,
                    DWMWA_TRANSITIONS_FORCEDISABLED,
                    (&raw const on).cast(),
                    size_of_val(&on) as u32,
                )?;
                // Makes Windows ask for the frame again.
                SetWindowPos(
                    window,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )?;
                let target = self
                    .mover
                    .compositor
                    .cast::<ICompositorDesktopInterop>()?
                    .CreateDesktopWindowTarget(window, false)?;
                let send = Mutex::new((self.send)());
                let wish = move |id, wish| {
                    let send = send.lock().unwrap_or_else(PoisonError::into_inner);
                    send(Event::Panel(Input::Wish(id, wish)));
                };
                // Of an import that was never answered.
                self.importing = None;
                let panel = Panel::new(
                    &self.mover,
                    &self.painter,
                    window,
                    target,
                    self.shown(),
                    scale,
                    height,
                    Access::new(window, wish),
                )?;
                HEADER_TAKEN.set(panel.header_taken());
                self.logo = Some(Logo::wear(window, self.theme_seen(), scale)?);
                // Only a nicer name.
                _ = logo::name(window);
                self.panel = Some(panel);
                // GlazeWM takes a new window to the monitor it has the focus on.
                HOLDS.set(Some(Instant::now() + SETTLES));
                self.home = Some(screen);
            }
        }
        if let Some(panel) = &self.panel {
            unsafe {
                let how = if quiet { SW_SHOWNOACTIVATE } else { SW_SHOW };
                _ = ShowWindow(panel.window, how);
                if quiet {
                    return Ok(());
                }
                if !front::claim(panel.window) {
                    self.files.log("the settings are open without the focus");
                }
            }
        }
        Ok(())
    }

    /// Shows the state, and takes clicks where the islands are now.
    fn refresh(&mut self) -> Result<()> {
        if self.hidden {
            self.want();
            self.pace();
            return Ok(());
        }
        for strip in &mut self.strips {
            strip.refresh(&self.state)?;
        }
        let faces = self.faces;
        self.want();
        // A widget that had nothing to show until it was wanted: it has to be on the bar before it's asked again whether
        // it is.
        if faces != self.faces {
            for strip in &mut self.strips {
                strip.refresh(&self.state)?;
            }
        }
        self.pace();
        Ok(())
    }

    /// How many visuals are fading out, or have and are still there.
    fn leaving(&self) -> usize {
        let bars = self.strips.iter().map(|strip| strip.bar.leaving());
        let flyouts = self.flyouts.iter().map(Flyout::leaving);
        bars.chain(flyouts).sum::<usize>() + self.panel.as_ref().map_or(0, Panel::leaving)
    }

    /// Takes away what has faded out, now and then as long as there's something. A timer alone wouldn't do: it only comes once
    /// nothing else is waiting, which nonstop input can keep from happening.
    fn clean(&mut self) {
        if self.cleaned.elapsed() >= CLEAN_EVERY {
            self.cleaned = Instant::now();
            for strip in &mut self.strips {
                strip.bar.clean();
            }
            for flyout in &mut self.flyouts {
                flyout.clean();
            }
            if let Some(panel) = &mut self.panel {
                panel.clean();
            }
            if !self.flyouts.iter().all(Flyout::is_open) {
                self.drop_flyouts();
            }
        }
        // If Windows has no timer to give, the next event asks again.
        let more = self.leaving() > 0;
        if more && !self.cleaning {
            let every = CLEAN_EVERY.as_millis() as u32 + 20;
            self.cleaning = unsafe { SetTimer(Some(self.window), CLEAN, every, None) } != 0;
        } else if !more && self.cleaning {
            unsafe { _ = KillTimer(Some(self.window), CLEAN) };
            self.cleaning = false;
        }
    }

    /// What widgets say is playing.
    fn tracks(&self) -> impl Iterator<Item = (Item, &Track)> {
        self.state
            .widgets
            .iter()
            .filter_map(|(item, face)| match face {
                Face::Track(track) => Some((*item, &**track)),
                _ => None,
            })
    }

    /// Wakes up again when what's shown of what's playing has gone on, and not at all while nothing of it is.
    fn pace(&mut self) {
        let next = |(item, track): (Item, &Track)| {
            let shown = self
                .strips
                .iter()
                .map(|strip| strip.bar.shows_progress(item, track, &strip.here));
            let (progress, time) =
                shown.fold((false, false), |all, one| (all.0 | one.0, all.1 | one.1));
            let line = track.line.filter(|_| progress && track.playing)?;
            line.next(clock::ticks(), time)
        };
        let wait = if self.hidden {
            None
        } else {
            self.tracks().filter_map(next).min()
        };
        unsafe {
            match wait {
                Some(wait) => _ = SetTimer(Some(self.window), PROGRESS, wait, None),
                None => _ = KillTimer(Some(self.window), PROGRESS),
            }
        }
    }

    /// Whether any bar shows it.
    fn on_a_bar(&self, item: Item) -> bool {
        let mut bars = self.strips.iter().map(|strip| strip.bar.places());
        !self.hidden && bars.any(|places| places.item(item).is_some())
    }

    /// Asks for the icons that aren't known yet, and forgets those of what's gone.
    fn want_icons(&mut self) {
        let scale = self.strips.iter().map(|strip| strip.screen.scale);
        let size = 1.25 * self.settings.theme.font_size * scale.fold(1.0, f32::max);
        let size = size.round() as u32;
        if size != self.icon_size {
            self.icon_size = size;
            self.asked.clear();
        }
        let mut wanted = HashSet::new();
        for strip in &self.strips {
            for (_, face) in strip.here.all(&self.state) {
                if let Face::Tabs(tabs) = face {
                    wanted.extend(
                        tabs.windows
                            .iter()
                            .map(|w| Of::Window(w.key.clone(), w.handle)),
                    );
                }
            }
        }
        let shown = self.tracks().filter(|one| self.on_a_bar(one.0));
        wanted.extend(
            shown
                .filter_map(|(_, track)| track.program.clone())
                .map(Of::Player),
        );
        wanted.extend(
            self.widgets
                .iter()
                .flat_map(|one| one.1.programs())
                .map(Of::Player),
        );
        for of in wanted.difference(&self.asked) {
            let icons = self.icons.get_or_insert_with(|| {
                let send = (self.send)();
                Icons::start(move |of, icon| send(Event::Icon(of, icon)))
            });
            icons.ask(of.clone(), size);
        }
        self.state.icons.retain(|of, _| wanted.contains(of));
        self.asked = wanted;
    }

    /// Has whatever reads anything do so only while something shows it.
    fn want(&mut self) {
        self.look_at_widgets();
        if !self.hidden {
            self.want_icons();
        }
        let polling = self.polling_widgets();
        if polling == self.polling {
            return;
        }
        self.polling = polling;
        unsafe {
            if self.polling.is_empty() {
                _ = KillTimer(Some(self.window), LOAD);
            } else {
                // Soon, as some only start counting when they're first wanted.
                SetTimer(Some(self.window), LOAD, 250, None);
            }
        }
    }

    /// The timer of those that read something. Whether the screen has to be looked at again.
    fn measure(&mut self) -> bool {
        // One more can come right after the last was asked for.
        if self.polling.is_empty() {
            return false;
        }
        unsafe { SetTimer(Some(self.window), LOAD, LOAD_EVERY, None) };
        self.tick_widgets()
    }

    /// Something the pointer did on one of the bars.
    fn point(&mut self, at: usize, pointer: Pointer) -> bool {
        let strip = &mut self.strips[at];
        match pointer {
            Pointer::Move(x) => self.hover(at, Some(x)),
            Pointer::Leave => self.hover(at, None),
            Pointer::Press(x) => {
                strip.here.pressed = strip.hit(x);
                self.dismiss(at);
                true
            }
            Pointer::Double(x) => match strip.hit(x) {
                Some(Hit::Icon(item, pin)) => {
                    self.click_pin(at, item, pin, Click::Double);
                    false
                }
                _ => self.point(at, Pointer::Press(x)),
            },
            Pointer::Middle(x) => {
                if let Some(hit) = strip.hit(x) {
                    self.click(at, hit, true);
                }
                true
            }
            Pointer::Release(x) => {
                let pressed = strip.here.pressed.take();
                let hit = x.and_then(|x| strip.hit(x));
                if let Some(hit) = hit.filter(|hit| Some(*hit) == pressed) {
                    self.click(at, hit, false);
                }
                pressed.is_some()
            }
            Pointer::Wheel(delta) => {
                // A widget shows what was done at once, and not when whatever it talks to answers.
                let before = self.faces;
                self.scroll(at, delta);
                before != self.faces
            }
            Pointer::Menu if matches!(strip.here.hover, Some(Hit::Icon(..))) => {
                if let Some(Hit::Icon(item, pin)) = strip.here.hover {
                    self.click_pin(at, item, pin, Click::Right);
                }
                false
            }
            Pointer::Menu => {
                self.tip = None;
                self.try_flyout(|app| app.close_flyout(true));
                note(self.window, Event::Open);
                false
            }
        }
    }

    fn hover(&mut self, at: usize, x: Option<i32>) -> bool {
        let mut changed = false;
        // There's one pointer, and the bar it left can be told after the one it came to.
        if x.is_some() {
            for other in (0..self.strips.len()).filter(|other| *other != at) {
                if self.strips[other].pointer.is_some() {
                    changed |= self.hover(other, None);
                }
            }
        }
        let strip = &mut self.strips[at];
        let before = std::mem::replace(&mut strip.pointer, x);
        let next = x.and_then(|x| strip.hit(x));
        let rests = std::mem::replace(&mut strip.here.hover, next) != next;
        if before.is_none() && x.is_none() {
            return changed || rests;
        }
        unsafe {
            if before.is_none() && self.settings.bar.hold_focus {
                SetTimer(Some(self.window), STAY, STAY_FOR, None);
            }
        }
        if x.is_none() {
            self.let_go();
        }
        if rests {
            if !self.announcing {
                self.tip = None;
            }
            self.rest(false);
            if let Some(Hit::Icon(item, pin)) = next {
                self.click_pin(at, item, pin, Click::Hover);
            }
        }
        changed || rests
    }

    /// Waits for the pointer to stay on something before a tip says what that is.
    fn rest(&self, on: bool) {
        unsafe {
            if on && !self.announcing {
                SetTimer(Some(self.window), REST, REST_FOR, None);
            } else {
                _ = KillTimer(Some(self.window), REST);
            }
        }
    }

    /// A press on the bar closes a flyout, unless it's where a click closes it or opens another in its place.
    fn dismiss(&mut self, at: usize) {
        let pressed = self.strips[at].here.pressed;
        let opens = pressed.and_then(flyouts::opens);
        if opens.is_none() {
            self.try_flyout(|app| app.close_flyout(true));
        }
    }

    fn try_flyout(&mut self, run: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(error) = run(self) {
            self.files.log(&format!("a flyout failed: {error}"));
        }
    }

    /// The settings, where they say what the sign on the bar is about: the page that lists what's wrong with the file, or the
    /// top of any for a newer version.
    fn show_sign(&mut self) -> Result<()> {
        self.open_panel()?;
        if let Some(panel) = &mut self.panel {
            if !self.state.mistakes.is_empty() {
                panel.turn_to("config")?;
            }
            panel.to_top()?;
        }
        Ok(())
    }

    /// The left button opens a flyout or presses a button, and the middle one does something with what a section shows.
    fn click(&mut self, at: usize, hit: Hit, middle: bool) {
        if let Some(kind) = flyouts::opens(hit).filter(|_| !middle) {
            return self.try_flyout(|app| app.toggle_flyout(app.flyout_of(kind, at), at, false));
        }
        match hit {
            Hit::Map(_) if middle => {
                let monitor = &self.strips[at].screen.name;
                self.reset_layout(self.shown_workspace(monitor));
            }
            Hit::Icon(item, pin) => {
                let click = if middle { Click::Middle } else { Click::Left };
                self.click_pin(at, item, pin, click);
            }
            // Anywhere on it, also on its buttons. Two that are one piece do what the one does that says they can be.
            Hit::Item(item)
            | Hit::Control(item, _)
            | Hit::Tab(item, _)
            | Hit::Note(item, _)
            | Hit::Window(item, _)
                if middle && item.widget().is_some() =>
            {
                let joined = self.strips[at]
                    .bar
                    .joined()
                    .filter(|pair| pair.contains(&item));
                let pair = joined.and_then(|pair| self.settings.pair(pair));
                self.widget_input(pair.map_or(item, |pair| pair.by), Told::Middle);
            }
            _ if middle => {}
            Hit::Warning if self.widgets_wait() => {
                self.try_flyout(|app| app.toggle_flyout(Kind::Approval, at, false));
            }
            Hit::Warning => {
                if let Err(error) = self.show_sign() {
                    self.files.log(&format!("the settings don't open: {error}"));
                }
            }
            Hit::Item(Item::Gear) => note(self.window, Event::Open),
            Hit::Tab(item, index) => {
                let tab = self
                    .tabs_at(at, item)
                    .and_then(|tabs| Some(tabs.tabs.get(index)?.key.clone()));
                if let Some(key) = tab {
                    self.widget_input(item, Told::Tab(&key));
                }
            }
            Hit::Note(item, index) => {
                let note = self
                    .tabs_at(at, item)
                    .and_then(|tabs| Some(tabs.notes.get(index)?.key.clone()));
                if let Some(key) = note {
                    self.widget_input(item, Told::Tab(&key));
                }
            }
            Hit::Window(item, place) => {
                let strip = &self.strips[at];
                let window = strip.bar.window_at(item, place, &self.state, &strip.here);
                if let Some(key) = window.map(|window| window.key.clone()) {
                    self.widget_input(item, Told::Window(&key));
                }
            }
            Hit::Control(item, which) => self.widget_input(item, Told::Control(which)),
            Hit::Map(_) | Hit::Item(_) => {}
        }
    }

    fn tabs_at(&self, at: usize, item: Item) -> Option<&Tabs> {
        self.strips[at].here.tabs(&self.state, item)
    }

    /// The wheel goes to whatever has something to do with it.
    fn scroll(&mut self, at: usize, delta: i32) {
        let hover = self.strips[at].here.hover;
        let tiling = matches!(hover, Some(Hit::Map(_)));
        let on = match hover {
            Some(
                Hit::Item(item)
                | Hit::Control(item, _)
                | Hit::Tab(item, _)
                | Hit::Note(item, _)
                | Hit::Window(item, _),
            ) => Some(item),
            _ => None,
        };
        // Of two that are one piece, what one half has nothing to do with goes to the other.
        let joined = self.strips[at]
            .bar
            .joined()
            .filter(|pair| on.is_some_and(|item| pair.contains(&item)));
        let takes = |item: &Item| self.widget(*item).is_some_and(|widget| widget.wheels());
        let other = joined
            .into_iter()
            .flatten()
            .filter(|item| Some(*item) != on);
        let widget = on.into_iter().chain(other).find(takes);
        if !tiling && widget.is_none() {
            return;
        }
        // A touchpad sends small parts of a step.
        self.wheel += delta;
        let steps = self.wheel / WHEEL_DELTA as i32;
        self.wheel %= WHEEL_DELTA as i32;
        if let Some(item) = widget {
            if steps != 0 && item.widget().is_some_and(|spec| spec.per_monitor) {
                let on = self.strips[at].screen.name.clone();
                self.widget_input(item, Told::Turn { on: &on, steps });
            } else if steps != 0 {
                self.widget_input(item, Told::Wheel(steps));
            }
            return;
        }
        let monitor = &self.strips[at].screen.name;
        // Down is on to the next one.
        if steps != 0 {
            self.switch_layout(self.shown_workspace(monitor), -steps as isize);
        }
    }

    fn report(&self) {
        let mut status = json!({
            "pace": pace::take(),
            "pid": std::process::id(),
            "seconds": self.started.elapsed().as_secs(),
            "skin": self.settings.skin,
            "backdrop": self.settings.glass.backdrop,
            "theme": self.settings.theme.preset,
            "clickThrough": self.state.through,
            "hidden": self.hidden,
            "tip": self.tip.as_ref().map(|(_, tip)| &tip.text),
            "tipOn": self.tip.as_ref().map(|(monitor, _)| monitor),
            "keyProblems": self.key_problems().into_iter().map(|(s, text)| (s.path().to_owned(), json!(text))).collect::<serde_json::Map<_, _>>(),
            "pretended": self.pretended,
            "waiting": self.waiting.is_some(),
            "undo": self.undo.len(),
            "saved": !self.unsaved,
            "glazewm": self.desk.connected,
            "sizes": self.sizes,
            "modes": self.desk.modes.iter().map(|mode| mode.label()).collect::<Vec<_>>(),
            "paused": self.desk.paused,
            "reserved": self.spaces.iter().map(|space| space.depth).collect::<Vec<_>>(),
            "icons": self.state.icons.values().filter(|icon| icon.is_some()).count(),
            "settings": self.panel.as_ref().map(Panel::report),
            "logo": self.logo.as_ref().map(Logo::theme).filter(|_| self.panel.is_some()),
            "flyout": self.report_flyout(),
            "tiling": self.report_tiling(),
            "leaving": self.leaving(),
        });
        // More in the macro above is more than it can take.
        self.report_widgets(&mut status);
        let bars: Vec<Value> = self
            .strips
            .iter()
            .map(|strip| strip.report(&self.state))
            .collect();
        // The main one's also at the top, where it's easy to find.
        if let (Some(all), Some(Value::Object(main))) = (status.as_object_mut(), bars.first()) {
            all.extend(main.clone());
        }
        status["bars"] = bars.into();
        // On each bar that's what's drawn of it.
        status["startup"] = self.startup.state.is_on().into();
        status["update"] = self.report_update();
        self.without_names(&mut status);
        self.without_words(&mut status);
        if let Err(error) = std::fs::write(self.files.status(), format!("{status:#}\n")) {
            self.files.log(&format!("status: {error}"));
        }
    }
}
