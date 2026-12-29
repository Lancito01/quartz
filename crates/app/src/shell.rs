//! The windows, and the loop that ties everything together. Window procedures only write down what happened, so nothing
//! changes the state halfway through another change.

mod agenda;
mod capture;
mod flyouts;
mod hints;
pub mod home;
mod limits;
mod power;
mod system;
mod tiling;
mod tray;
mod update;

use crate::{
    access::{self, Access},
    bar::{APPEAR, State, clock_text},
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
use crate::{pace, parts::Pictures};
use flyouts::{Dates, Opening};
use quartz_core::{
    flyout::Kind,
    form::{Action, STARTUP},
    glaze::{self, Monitor},
    graph::History,
    import,
    keys::{Combo, Shortcut, problems},
    layout::Hit,
    media::Players,
    merge,
    network::Reading,
    power::{Action as PowerAction, Power},
    settings::{
        AdaptiveBy, Animations, Backdrop, Edge, HoverFade, Item, LimitCount, NetworkUnits,
        Settings, Show, Skin, TemperatureUnit,
    },
    sound::{Device, Sound},
    space::depth,
    tray::wire::Click,
    weather::{Whereabouts, temperature},
};
use quartz_gfx::{moves::Mover, paint::Painter};
use quartz_platform::{
    audio::{Audio, Heights},
    behind::{Behind, Shade, Spot},
    clock,
    devices::Devices,
    glaze::{Glaze, Update, Where},
    icons::{Icon, Icons, Of},
    keyboard,
    load::{self, Load, Meter, Wanted},
    media::{Command, Media, Playing},
    network::Watch,
    sessions::{Player, Sessions},
    space::{self, Space},
    stir::Stir,
    volume::{Level, Volume},
    weather::{Forecast, Weather},
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    rc::Rc,
    sync::{Mutex, PoisonError, mpsc},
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

const CLOCK: usize = 1;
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
/// Which keyboard layout someone changed to has to be asked for too.
const LAYOUT: usize = 11;
const LAYOUT_EVERY: u32 = 500;
/// How long a window manager may take to notice a new window.
const SETTLES: Duration = Duration::from_millis(1500);
/// The player has gone on far enough to see it.
const PROGRESS: usize = 12;

// 13 to 15 are those of `flyouts`, 16 is that of `power`, 17 that of `limits`, and 18 that of `home`.

/// What other processes can ask, as the number of a `WM_COPYDATA`.
const ASK_STATUS: usize = 0;
const ASK_SETTINGS: usize = 1;
const ASK_SHOW: usize = 2;
const ASK_HIDE: usize = 3;
/// With what was typed for it, in UTF-8.
const ASK_TIMER: usize = 4;
/// More than anyone types.
const ASKED_MOST: u32 = 1000;

/// How often the bar is built again while a slider moves, and how long after that the file is written.
const APPLY_EVERY: u32 = 90;
const SAVE_AFTER: u32 = 300;
/// How many changes can be undone.
const UNDO: usize = 50;

enum Event {
    Glaze(Update),
    Playing(Option<Playing>),
    Icon(Of, Icon),
    /// It got light or dark behind some islands.
    Shades(Vec<Shade>),
    /// How light it is behind the settings window.
    PanelShade(Vec<Shade>),
    /// Something moved near the bar.
    Stirred,
    Heights(Heights),
    Volume(Option<Level>),
    Devices(Vec<Device>),
    /// What the adapters are like, with readings from before that a test makes up.
    Network(Reading, Vec<Reading>),
    /// Of this section's flyout.
    System(Item, Box<quartz_core::system::Reading>, Vec<[f64; 2]>),
    Disks(Vec<quartz_core::system::Disk>),
    Agenda(quartz_platform::agenda::Agenda),
    Capture(Vec<quartz_core::capture::User>),
    Players(Vec<Player>),
    /// What came of locking, restarting and so on.
    Power(PowerAction, crate::power::Outcome),
    /// Something has moved the settings window that has only just opened.
    Moved,
    Weather(Weather),
    Limits(quartz_platform::limits::Known),
    /// There's a newer version, and it was got or not.
    Release(quartz_core::update::Release),
    Update(std::result::Result<std::path::PathBuf, String>),
    /// The PC slept.
    Woke,
    /// The file with the timers and the list may be another.
    HomeWritten,
    /// Someone wants a timer, with this for its time and name.
    StartTimer(String),
    /// A mouse button went down there, while the panel is open.
    Outside(POINT),
    Settings(String),
    /// On the bar whose window it came to.
    Pointer(Pointer),
    /// Where the pointer is along the screen while clicks go through, if it's on the bar with this input window.
    Felt(isize, Option<i32>),
    Tray(quartz_platform::tray::Told),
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
                    Some(ASK_TIMER) => Event::StartTimer(typed()),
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

/// Asks the running bar for something, with a text that says more.
fn ask_with(what: usize, text: &str) -> std::result::Result<(), String> {
    let window = running().ok_or("Quartz isn't running")?;
    if text.len() > ASKED_MOST as usize {
        return Err("That's too long".into());
    }
    send_asked(window, what, text);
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
    /// The date and the month shown, while the calendar is there.
    dates: Option<Dates>,
    diary: agenda::Diary,
    capture: capture::Used,
    /// When what has faded out was last taken away, and whether a timer will do it again.
    cleaned: Instant,
    cleaning: bool,
    /// Where the settings window opened.
    home: Option<Screen>,
    logo: Option<Logo>,
    devices: Option<Devices>,
    sound: Sound,
    sessions: Option<Sessions>,
    players: Players,
    covers: Pictures,
    state: State,
    monitors: Vec<Monitor>,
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
    connected: bool,
    /// Whether this GlazeWM can say when a window is resized, once it has answered.
    sizes: Option<bool>,
    media: Media,
    /// Only there while the bars keep their space for themselves, and what they want of it.
    space: Option<Space>,
    spaces: Vec<space::Wanted>,
    /// Only there once one was wanted, with the size they were last asked for in.
    icons: Option<Icons>,
    icon_size: u32,
    asked: HashSet<Of>,
    audio: Audio,
    volume: Volume,
    meter: Meter,
    wanted: Wanted,
    /// What has gone over the network lately, and while its flyout is there, who reads and what was found.
    traffic: History,
    network: Option<Watch>,
    reading: Option<Reading>,
    /// The processor's and the memory's use lately, and while a flyout of the system is there, what it shows.
    busy: [History; 2],
    system: Vec<system::Source>,
    power: Power,
    /// Only there once the weather was wanted, with where it was last told to look.
    forecast: Option<Forecast>,
    looked: Option<Whereabouts>,
    /// Where that is, or why it isn't known.
    place: Option<std::result::Result<String, String>>,
    plans: limits::Plans,
    updates: update::Updates,
    at_home: home::AtHome,
    tray: tray::Tray,
    /// Whether the keyboard layout is asked for.
    asking: bool,
    /// The app whose sound the bars follow.
    followed: Option<String>,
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
    heights: u64,
    /// Hidden by a key or a command, until it's asked for again.
    hidden: bool,
    /// What's said beside the bar of a monitor, and whether it goes by itself instead of with the pointer.
    tip: Option<(String, Tip)>,
    announcing: bool,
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
    let sender = |make: fn(String) -> Option<Event>| {
        let (send, files) = (send.clone(), files.clone());
        move |text: String| match make(text.clone()) {
            Some(event) => send(event),
            None => files.log(&text),
        }
    };
    let log = || sender(|_| None);
    let again = send.clone();
    let glaze = Glaze::start(Where::from_env(), {
        let send = send.clone();
        move |update| send(Event::Glaze(update))
    });
    let media = Media::start(
        {
            let send = send.clone();
            // With a pretended one, the real ones don't count.
            let real = std::env::var_os("QUARTZ_PLAYING").is_none();
            move |playing| {
                if real {
                    send(Event::Playing(playing))
                }
            }
        },
        log(),
    );
    let audio = Audio::start(
        {
            let send = send.clone();
            move |heights| send(Event::Heights(heights))
        },
        log(),
    );
    let volume = Volume::start(
        {
            let send = send.clone();
            move |level| send(Event::Volume(level))
        },
        log(),
    );
    let written = send.clone();
    files.watch(sender(|text| Some(Event::Settings(text))), move || {
        written(Event::HomeWritten)
    });

    let mut app = App {
        state: State {
            clock: clock::text(settings.clock.show_seconds, settings.clock.use24h),
            playing: flyouts::stand_in_players()
                .into_iter()
                .next()
                .map(|one| one.playing),
            load: {
                let mut load = Load {
                    battery: load::battery(),
                    ..Load::default()
                };
                system::pretend(&mut load);
                load
            },
            ..State::default()
        },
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
        dates: None,
        diary: agenda::Diary::default(),
        capture: capture::Used::default(),
        cleaned: Instant::now(),
        cleaning: false,
        home: None,
        logo: None,
        devices: None,
        sound: Sound::default(),
        sessions: None,
        players: Players::default(),
        covers: Pictures::default(),
        monitors: Vec::new(),
        strips: Vec::new(),
        moved: false,
        glaze,
        tiled: None,
        may_tile: true,
        master_dragged: None,
        connected: false,
        sizes: None,
        media,
        space: None,
        spaces: Vec::new(),
        icons: None,
        icon_size: 0,
        asked: HashSet::new(),
        audio,
        volume,
        meter: Meter::default(),
        wanted: Wanted::default(),
        traffic: History::default(),
        busy: Default::default(),
        system: Vec::new(),
        power: Power::default(),
        network: None,
        reading: None,
        forecast: None,
        looked: None,
        place: None,
        plans: limits::Plans::default(),
        updates: update::Updates::default(),
        at_home: home::AtHome::default(),
        tray: tray::Tray::default(),
        asking: false,
        followed: None,
        behind: None,
        stir: None,
        spots: Default::default(),
        panel_behind: None,
        panel_spot: None,
        panel_light: None,
        window,
        wheel: 0,
        heights: 0,
        hidden: false,
        tip: None,
        announcing: false,
        hotkeys: Hotkeys::new(window),
        waiting: None,
        impatient: None,
        send: Box::new(move || Box::new(again.clone())),
        pretended: pretend.map(|_| Vec::new()),
        started: Instant::now(),
    };
    app.take_font();
    app.state.through = app.settings.bar.click_through;
    app.set_clock();
    app.read_layout();
    app.arrange()?;
    app.go_on_tray();
    app.start_home();
    app.go_on_home();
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
        let (mut changed, mut heights) = (false, None);
        for (from, event) in events {
            let at = self.strips.iter().position(|strip| strip.input == from);
            match event {
                Event::Heights(next) => heights = Some(next),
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
                    self.state.modes = modes;
                    changed = true;
                }
                Event::Glaze(Update::Paused(paused)) => {
                    changed |= paused != self.state.paused;
                    self.state.paused = paused;
                }
                Event::Glaze(Update::Note(text)) => self.files.log(&text),
                Event::Glaze(Update::Sizes(known)) => self.sizes = Some(known),
                Event::Glaze(update) => {
                    self.connected = matches!(update, Update::Monitors(_));
                    self.monitors = match update {
                        Update::Monitors(monitors) => monitors,
                        Update::Gone(error) => {
                            self.files.log(&format!("glazewm: {error}"));
                            (self.state.modes, self.state.paused) = (Vec::new(), false);
                            self.sizes = None;
                            Vec::new()
                        }
                        _ => continue,
                    };
                    changed |= self.pick_workspaces();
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
                Event::Volume(volume) => {
                    self.state.volume = volume;
                    changed = true;
                }
                Event::Icon(of, icon) => {
                    if self.asked.contains(&of) {
                        self.state.icons.insert(of, icon);
                        changed = true;
                    }
                }
                Event::Timer(PROGRESS) => {
                    for strip in &mut self.strips {
                        strip.bar.advance(Item::Media, &self.state, &strip.here)?;
                    }
                    self.pace();
                }
                Event::Weather(weather) => {
                    self.state.weather = weather.reading;
                    self.place = weather.place;
                    changed = true;
                }
                Event::Limits(known) => {
                    self.take_limits(known);
                    changed = true;
                }
                Event::Release(release) => {
                    self.take_release(release);
                    changed = true;
                }
                Event::Update(got) => self.take_update(got),
                Event::Timer(limits::TURN) => {
                    self.limits_turn(false);
                    changed = true;
                }
                Event::Timer(home::NEXT) => changed |= self.home_turn()?,
                Event::HomeWritten => changed |= self.home_written(),
                Event::StartTimer(typed) => {
                    self.start_timer(&typed);
                    changed = true;
                }
                Event::Outside(at) => self.home_outside(at)?,
                Event::Woke => {
                    self.look_home();
                    self.go_on_power(true);
                    self.limits_turn(true);
                    self.calendars_woke();
                    changed = true;
                    if let Some(forecast) = &self.forecast {
                        forecast.woke();
                    }
                }
                Event::Timer(LAYOUT) => changed |= self.read_layout(),
                Event::Timer(LOAD) => changed |= self.measure(),
                Event::Playing(playing) => {
                    self.state.playing = playing;
                    changed = true;
                }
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
                Event::Tray(told) => changed |= self.take_tray(told),
                Event::Devices(devices) => {
                    // They can still come after what wanted them has closed.
                    if self.devices.is_some() {
                        self.sound.take(devices, self.mover.now());
                    }
                }
                Event::Timer(flyouts::HELD) => unsafe {
                    _ = KillTimer(Some(self.window), flyouts::HELD);
                },
                Event::Flyout(input) => {
                    self.flyout_input(from, input)?;
                    changed = true;
                }
                Event::Moved => {
                    if let Some(screen) = self.home.clone() {
                        self.put_panel(&screen, true)?;
                    }
                }
                Event::Network(reading, past) => {
                    self.take_network(reading, past);
                    changed = true;
                }
                Event::System(of, reading, past) => {
                    self.take_system(of, *reading, past);
                    changed = true;
                }
                Event::Agenda(agenda) => {
                    self.take_agenda(agenda);
                    changed = true;
                }
                Event::Capture(users) => {
                    self.take_capture(users);
                    changed = true;
                }
                Event::Disks(all) => {
                    self.take_disks(all);
                    changed = true;
                }
                Event::Players(players) => {
                    if self.sessions.is_some() {
                        self.take_players(players);
                    }
                }
                Event::Timer(power::COMING) => {
                    self.go_on_power(false);
                    changed = true;
                }
                Event::Power(action, outcome) => {
                    self.power_done(action, outcome);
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
                Event::Timer(CLOCK) => changed |= self.set_clock(),
                Event::Time => {
                    changed |= self.look_home();
                    self.limits_turn(false);
                    changed |= self.set_clock();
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
        if self.whereabouts().is_none() && self.place.is_some() {
            (self.state.weather, self.place) = (None, None);
            changed = true;
        }
        changed |= self.count_limits();
        // It has a place on the bar only once it's known.
        if self.state.keyboard.is_empty() {
            changed |= self.read_layout();
        }
        self.show_panel()?;
        let since = self.built.elapsed().as_millis() as u32;
        if self.stale && since < APPLY_EVERY {
            unsafe { SetTimer(Some(self.window), APPLY, APPLY_EVERY - since, None) };
        } else if self.stale {
            (self.stale, self.built) = (false, Instant::now());
            self.set_clock();
            self.arrange()?;
            changed = true;
        } else if std::mem::take(&mut self.moved) {
            self.arrange()?;
            changed = true;
        }
        changed |= self.go_on_tray();
        changed |= self.go_on_home();
        changed |= self.say_capture();
        if changed {
            self.refresh()?;
            // It says which parts have a place on the bar now.
            self.show_panel()?;
        }
        pace::timed("dress", || self.dress(None))?;
        if let Some(heights) = heights {
            self.heights += 1;
            for strip in &self.strips {
                strip.bar.heights(heights)?;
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
        self.pick_workspaces();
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
        let glazewm: &[_] = if self.connected {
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
        self.tell_ends();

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
        unsafe {
            if hidden {
                SetTimer(Some(self.window), HIDE, (APPEAR * 1000.0) as u32 + 30, None);
            } else {
                self.set_clock();
            }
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

    /// The window whose icon that is.
    fn window_of<'a>(&self, strip: &'a Strip, hit: Hit) -> Option<&'a glaze::Window> {
        let Hit::Window(place) = hit else {
            return None;
        };
        let index = *strip.bar.shown_windows(&strip.here).get(place)?;
        strip.here.shown()?.windows.get(index)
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
        let sound = !matches!(
            shortcut,
            Shortcut::ClickThrough
                | Shortcut::ToggleBar
                | Shortcut::MoveBar
                | Shortcut::OpenSettings
                | Shortcut::OpenVolume
                | Shortcut::OpenPlayer
                | Shortcut::OpenCalendar
                | Shortcut::OpenNetwork
                | Shortcut::OpenSystem
                | Shortcut::OpenPower
                | Shortcut::OpenLimits
                | Shortcut::OpenTray
                | Shortcut::OpenTiling
                | Shortcut::AutoTiling
                | Shortcut::NextLayout
                | Shortcut::PreviousLayout
                | Shortcut::ResetLayout
                | Shortcut::ToggleTimer
                | Shortcut::ToggleFocus
        );
        if sound && self.pretend(shortcut.path()) {
            if let (Shortcut::Mute, Some(level)) = (shortcut, &mut self.state.volume) {
                level.muted = !level.muted;
            }
            return;
        }
        let step = self.settings.volume.scroll_step;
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
            Shortcut::OpenVolume
            | Shortcut::OpenPlayer
            | Shortcut::OpenCalendar
            | Shortcut::OpenNetwork
            | Shortcut::OpenSystem
            | Shortcut::OpenPower
            | Shortcut::OpenLimits
            | Shortcut::OpenTray
            | Shortcut::OpenTiling => {
                let kind = match shortcut {
                    Shortcut::OpenVolume => Kind::Volume,
                    Shortcut::OpenCalendar => Kind::Home,
                    Shortcut::OpenNetwork => Kind::Network,
                    Shortcut::OpenSystem => Kind::System(Item::Cpu),
                    Shortcut::OpenPower => Kind::Power,
                    Shortcut::OpenLimits => Kind::Limits,
                    Shortcut::OpenTray => Kind::Tray,
                    Shortcut::OpenTiling => Kind::Tiling,
                    _ => Kind::Media,
                };
                if let Some(at) = self.near_pointer() {
                    self.try_flyout(|app| app.toggle_flyout(app.flyout_of(kind, at), at, true));
                }
            }
            Shortcut::ToggleTimer | Shortcut::ToggleFocus => self.home_shortcut(shortcut),
            Shortcut::AutoTiling => self.set("autoTiling", json!(!self.settings.auto_tiling)),
            Shortcut::NextLayout => self.switch_layout(self.focused_workspace(), 1),
            Shortcut::PreviousLayout => self.switch_layout(self.focused_workspace(), -1),
            Shortcut::ResetLayout => self.reset_layout(self.focused_workspace()),
            Shortcut::Mute => self.volume.toggle_mute(),
            Shortcut::VolumeUp => self.volume.step(step),
            Shortcut::VolumeDown => self.volume.step(-step),
            Shortcut::PlayPause => self.media.send(Command::Toggle),
            Shortcut::Next => self.media.send(Command::Next),
            Shortcut::Previous => self.media.send(Command::Previous),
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
        let said = match self.settings.bar.warnings {
            true => self.mistakes.clone(),
            false => Vec::new(),
        };
        if said != self.state.mistakes {
            self.state.mistakes = said;
            self.stale = true;
        }
    }

    /// Changes several at once, as one step back.
    fn set_all(&mut self, changes: Vec<(&'static str, Value)>) {
        self.plans.trouble = None;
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
        self.plans.trouble = None;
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
            Action::ClaudeCode => self.connect_claude_code(),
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
        self.plans.trouble = None;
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
        self.plans.trouble = Some(what);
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
            lines: [("weather.place", self.about_place())]
                .into_iter()
                .chain(self.about_limits())
                .collect(),
            claude_code: self.plans.claude_code,
            places: self.settings.tiling.places(&self.monitors),
            place: 0,
            tiling: self.settings.tiling.clone(),
            trouble: self.plans.trouble.clone(),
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
            startup: self.tray.startup.is_on(),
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
        self.look_at_claude_code();
        self.look_at_windows();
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
            self.follow();
            self.want();
            self.pace();
            return Ok(());
        }
        for strip in &mut self.strips {
            strip.refresh(&self.state)?;
        }
        self.follow();
        self.want();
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

    /// Wakes up again when what's shown of the player has gone on, and not at all while nothing of it is.
    fn pace(&mut self) {
        let shown = self
            .strips
            .iter()
            .map(|strip| strip.bar.shows_progress(&strip.here));
        let (progress, time) =
            shown.fold((false, false), |all, one| (all.0 | one.0, all.1 | one.1));
        let playing = self.state.playing.as_ref().filter(|p| p.playing);
        let line = playing
            .and_then(|playing| playing.timeline)
            .filter(|_| progress && !self.hidden);
        let wait = line.and_then(|line| line.next(clock::ticks(), time));
        unsafe {
            match wait {
                Some(wait) => _ = SetTimer(Some(self.window), PROGRESS, wait, None),
                None => _ = KillTimer(Some(self.window), PROGRESS),
            }
        }
    }

    fn pick_workspaces(&mut self) -> bool {
        let mut changed = false;
        for strip in &mut self.strips {
            let at = self
                .monitors
                .iter()
                .position(|monitor| monitor.device_name.eq_ignore_ascii_case(&strip.screen.name));
            strip.here.number = at.map_or(0, |at| at + 1);
            let ours = at.map(|at| &self.monitors[at]);
            let next = ours.map_or(&[][..], |monitor| &monitor.workspaces);
            if next != strip.here.workspaces {
                strip.here.workspaces = next.to_vec();
                changed = true;
            }
        }
        changed
    }

    /// Whether any bar shows it.
    fn on_a_bar(&self, item: Item) -> bool {
        let mut bars = self.strips.iter().map(|strip| strip.bar.places());
        !self.hidden && bars.any(|places| places.item(item).is_some())
    }

    /// Whether the keyboard layout is another one.
    fn read_layout(&mut self) -> bool {
        if self.hidden || self.settings.sections.keyboard == Show::Never {
            return false;
        }
        let next = keyboard::layout().filter(|next| *next != self.state.keyboard);
        let changed = next.is_some();
        self.state.keyboard = next.unwrap_or_else(|| std::mem::take(&mut self.state.keyboard));
        changed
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
        if self.settings.workspaces.show_icons {
            let shown = self.strips.iter().filter_map(|strip| strip.here.shown());
            let windows = shown.flat_map(|space| &space.windows);
            wanted.extend(windows.map(|w| Of::Window(w.id.clone(), w.handle)));
        }
        if self.settings.media.app_icon && self.on_a_bar(Item::Media) {
            let player = self.state.playing.as_ref();
            wanted.extend(player.map(|playing| Of::Player(playing.app_id.clone())));
        }
        wanted.extend(
            self.players
                .list
                .iter()
                .map(|player| Of::Player(player.app.clone())),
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

    fn whereabouts(&self) -> Option<Whereabouts> {
        let weather = &self.settings.weather;
        Whereabouts::of(&weather.place, weather.find_by_ip)
            .filter(|_| self.settings.sections.weather != Show::Never)
    }

    /// Has the weather looked up only while something shows it, or would once it's known.
    fn look_up(&mut self) {
        let shown = !self.hidden && (self.state.weather.is_none() || self.on_a_bar(Item::Weather));
        let wanted = self.whereabouts();
        let wanted = wanted.filter(|_| shown);
        if wanted == self.looked {
            return;
        }
        self.looked = wanted;
        let forecast = self.forecast.get_or_insert_with(|| {
            let (send, log) = ((self.send)(), self.files.clone());
            Forecast::start(
                move |weather| send(Event::Weather(weather)),
                move |text| log.log(&text),
            )
        });
        forecast.look(self.looked.clone());
    }

    /// What to say about the place for the weather in the settings.
    fn about_place(&self) -> (String, bool) {
        match (&self.place, self.whereabouts()) {
            (_, None) => ("Nothing is looked up without one".into(), false),
            (Some(Ok(place)), _) => (place.clone(), false),
            (Some(Err(error)), _) => (error.clone(), true),
            (None, _) => ("Looking it up".into(), false),
        }
    }

    /// Reads how busy the PC is only while something shows it.
    fn want(&mut self) {
        self.look_up();
        self.look_at_calendars();
        self.look_at_capture();
        self.look_at_limits();
        if !self.hidden {
            self.want_icons();
        }
        let asking = self.on_a_bar(Item::Keyboard) && keyboard::can_change();
        if asking != self.asking {
            self.asking = asking;
            unsafe {
                if asking {
                    SetTimer(Some(self.window), LAYOUT, LAYOUT_EVERY, None);
                } else {
                    _ = KillTimer(Some(self.window), LAYOUT);
                }
            }
        }
        let shown = |item| self.on_a_bar(item);
        let wanted = Wanted {
            processor: shown(Item::Cpu),
            memory: shown(Item::Memory),
            network: shown(Item::Network),
            // One can be plugged in, and it shows only once it's known to be there.
            battery: !self.hidden && self.settings.sections.battery != Show::Never,
            disk: shown(Item::Disk).then(|| self.settings.disk.mount_point.clone()),
        };
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        unsafe {
            if self.wanted.anything() {
                // The first readings only start the counting, so the next ones come soon.
                self.measure();
                SetTimer(Some(self.window), LOAD, 250, None);
            } else {
                _ = KillTimer(Some(self.window), LOAD);
            }
        }
    }

    fn measure(&mut self) -> bool {
        // One more can come right after the last was asked for.
        if !self.wanted.anything() {
            return false;
        }
        unsafe { SetTimer(Some(self.window), LOAD, LOAD_EVERY, None) };
        let mut load = self.meter.read(&self.wanted);
        system::pretend(&mut load);
        let mut changed = load != self.state.load;
        self.state.load = load;
        changed |= self.keep_load();
        if self.wanted.network && flyouts::stand_in_network().is_none() {
            let rates = [self.state.load.network.down, self.state.load.network.up];
            self.traffic.push(self.mover.now(), rates);
            // Its graph goes on also while nothing does.
            changed |= self.network.is_some();
        }
        changed
    }

    /// Listens to the sound only while the bars follow it.
    fn follow(&mut self) {
        let media = &self.settings.media;
        let wanted = media.equalizer
            && media.live_equalizer
            && self.settings.performance.animations != Animations::None;
        let next = self
            .state
            .playing
            .as_ref()
            .filter(|playing| wanted && playing.playing && self.on_a_bar(Item::Media))
            .map(|playing| playing.app_id.clone());
        if next != self.followed {
            self.audio.follow(next.clone());
            self.followed = next;
        }
    }

    fn set_clock(&mut self) -> bool {
        let clock = &self.settings.clock;
        let text = clock::text(clock.show_seconds, clock.use24h);
        let wait = clock::until_next(clock.show_seconds).as_millis() as u32;
        unsafe {
            if self.hidden {
                _ = KillTimer(Some(self.window), CLOCK);
            } else {
                SetTimer(Some(self.window), CLOCK, wait, None);
            }
        }
        let mut changed = text != self.state.clock;
        self.state.clock = text;
        // An open calendar goes by the date, which also the time zone and the clock being set can change.
        if let Some(dates) = &mut self.dates {
            let today = flyouts::date();
            changed |= dates.today != today;
            dates.today = today;
        }
        changed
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
                Some(Hit::Tray(pin)) => {
                    self.click_pin(at, pin, Click::Double);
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
                self.scroll(at, delta);
                false
            }
            Pointer::Menu if matches!(strip.here.hover, Some(Hit::Tray(_))) => {
                if let Some(Hit::Tray(pin)) = strip.here.hover {
                    self.click_pin(at, pin, Click::Right);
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
            if let Some(Hit::Tray(pin)) = next {
                self.click_pin(at, pin, Click::Hover);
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
        let joined = self.strips[at].bar.is_joined();
        match hit {
            Hit::Item(Item::Volume) if middle => self.perform(Shortcut::Mute),
            Hit::Layout if middle => {
                let monitor = &self.strips[at].screen.name;
                self.reset_layout(self.shown_workspace(monitor));
            }
            Hit::Tray(pin) => {
                let click = if middle { Click::Middle } else { Click::Left };
                self.click_pin(at, pin, click);
            }
            // Anywhere on it, also on its buttons, and on the clock while they're one piece.
            hit if middle && (hit.is_media() || hit == Hit::Item(Item::Clock) && joined) => {
                self.perform(Shortcut::PlayPause);
            }
            Hit::Item(Item::Clock) if middle => self.click_pill(),
            Hit::Item(Item::Weather) if middle => {
                let other = match self.settings.weather.unit {
                    TemperatureUnit::Celsius => TemperatureUnit::Fahrenheit,
                    TemperatureUnit::Fahrenheit => TemperatureUnit::Celsius,
                };
                self.set("weather.unit", json!(other));
            }
            Hit::Item(Item::Network) if middle => {
                let other = match self.settings.network.units {
                    NetworkUnits::Bytes => NetworkUnits::Bits,
                    NetworkUnits::Bits => NetworkUnits::Bytes,
                };
                self.set("network.units", json!(other));
            }
            Hit::Item(Item::Limits) if middle => {
                let other = match self.settings.limits.count {
                    LimitCount::Left => LimitCount::Used,
                    LimitCount::Used => LimitCount::Left,
                };
                self.set("limits.count", json!(other));
            }
            _ if middle => {}
            Hit::Warning => {
                if let Err(error) = self.show_sign() {
                    self.files.log(&format!("the settings don't open: {error}"));
                }
            }
            Hit::Item(Item::Gear) => note(self.window, Event::Open),
            Hit::Workspace(index) => self.focus(at, index),
            Hit::PlayPause => self.perform(Shortcut::PlayPause),
            Hit::Previous => self.perform(Shortcut::Previous),
            Hit::Next => self.perform(Shortcut::Next),
            Hit::Mode(_) | Hit::Window(_) => {
                let strip = &self.strips[at];
                let command = match hit {
                    Hit::Mode(index) => {
                        let mode = self.state.modes.get(index);
                        mode.and_then(|mode| mode.leave_command())
                    }
                    _ if self.settings.workspaces.click_to_focus => {
                        let window = self.window_of(strip, hit);
                        window.and_then(|window| window.focus_command())
                    }
                    _ => None,
                };
                if let Some(command) = command {
                    self.glaze.send(&command);
                }
            }
            Hit::Workspaces | Hit::Layout | Hit::Title | Hit::Item(_) => {}
        }
    }

    fn focus(&self, at: usize, index: usize) {
        if let Some(command) = self.strips[at]
            .here
            .workspaces
            .get(index)
            .and_then(|workspace| workspace.focus_command())
        {
            self.glaze.send(&command);
        }
    }

    /// Goes through this monitor's workspaces, and stops at either end.
    fn scroll(&mut self, at: usize, delta: i32) {
        let hover = self.strips[at].here.hover;
        let volume = hover == Some(Hit::Item(Item::Volume));
        let workspaces =
            hover.is_some_and(Hit::is_workspaces) && self.settings.workspaces.scroll_to_switch;
        let players = self.strips[at].here.on_media() && self.settings.media.scroll_sessions;
        let tiling = hover == Some(Hit::Layout);
        let pill = hover == Some(Hit::Item(Item::Clock)) && self.state.home.is_some();
        if !volume && !workspaces && !players && !tiling && !pill {
            return;
        }
        // A touchpad sends small parts of a step.
        self.wheel += delta;
        let steps = self.wheel / WHEEL_DELTA as i32;
        self.wheel %= WHEEL_DELTA as i32;
        if volume {
            if steps != 0 && !self.pretend("wheel") {
                self.volume
                    .step(steps as f32 * self.settings.volume.scroll_step);
            }
            return;
        }
        if pill {
            return self.turn_pill(-steps);
        }
        if tiling {
            let monitor = &self.strips[at].screen.name;
            // Down is on to the next one.
            if steps != 0 {
                self.switch_layout(self.shown_workspace(monitor), -steps as isize);
            }
            return;
        }
        if players {
            if steps != 0 && !self.pretend("another player") {
                self.media.step(-steps);
            }
            return;
        }
        let all = &self.strips[at].here.workspaces;
        let current = all.iter().position(|workspace| workspace.is_displayed);
        if let Some(current) = current.filter(|_| steps != 0) {
            let next = (current as i32 - steps).clamp(0, all.len() as i32 - 1) as usize;
            if next != current {
                self.focus(at, next);
            }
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
            "style": self.settings.workspaces.style,
            "mediaStyle": self.settings.media.style,
            "clickThrough": self.state.through,
            "hidden": self.hidden,
            "tip": self.tip.as_ref().map(|(_, tip)| &tip.text),
            "tipOn": self.tip.as_ref().map(|(monitor, _)| monitor),
            "keyProblems": self.key_problems().into_iter().map(|(s, text)| (s.path().to_owned(), json!(text))).collect::<serde_json::Map<_, _>>(),
            "pretended": self.pretended,
            "waiting": self.waiting.is_some(),
            "undo": self.undo.len(),
            "saved": !self.unsaved,
            "glazewm": self.connected,
            "sizes": self.sizes,
            "clock": clock_text(&self.state.clock, self.strips.first().is_some_and(|s| s.bar.places().clock.date)),
            "modes": self.state.modes.iter().map(|mode| mode.label()).collect::<Vec<_>>(),
            "paused": self.state.paused,
            "reserved": self.spaces.iter().map(|space| space.depth).collect::<Vec<_>>(),
            "icons": self.state.icons.values().filter(|icon| icon.is_some()).count(),
            "load": {
                "cpu": self.state.load.processor, "memory": self.state.load.memory, "disk": self.state.load.disk,
                "battery": self.state.load.battery.map(|(charge, _)| charge),
                "connection": format!("{:?}", self.state.load.network.connection),
                "down": self.state.load.network.down, "up": self.state.load.network.up,
            },
            "volume": self.state.volume.map(|level| json!({"percent": level.percent, "muted": level.muted})),
            "media": self.state.playing.as_ref().map(|playing| json!({
                "app": playing.app_id, "title": playing.title, "playing": playing.playing, "music": playing.music,
                "time": playing.timeline.map(|line| line.text(clock::ticks(), playing.playing)),
                "cover": playing.cover.as_ref().map(|cover| [cover.original.0, cover.original.1]),
            })),
            "weather": self.state.weather.map(|now| temperature(now.celsius, self.settings.weather.unit)),
            "place": self.place.as_ref().and_then(|place| place.as_ref().ok()),
            "placeProblem": self.place.as_ref().and_then(|place| place.as_ref().err()),
            "keyboard": self.state.keyboard,
            "listening": self.followed.is_some(),
            "equalizerUpdates": self.heights,
            "settings": self.panel.as_ref().map(Panel::report),
            "logo": self.logo.as_ref().map(Logo::theme).filter(|_| self.panel.is_some()),
            "flyout": self.report_flyout(),
            "reading": self.system.iter().map(|source| source.of).collect::<Vec<_>>(),
            "power": self.report_power(),
            "limits": self.report_limits(),
            "tiling": self.report_tiling(),
            "leaving": self.leaving(),
        });
        let bars: Vec<Value> = self.strips.iter().map(Strip::report).collect();
        // The main one's also at the top, where it's easy to find.
        if let (Some(all), Some(Value::Object(main))) = (status.as_object_mut(), bars.first()) {
            all.extend(main.clone());
        }
        status["bars"] = bars.into();
        // On each bar that's what's drawn of it.
        status["trayIcons"] = self.report_tray();
        status["home"] = self.report_home();
        status["update"] = self.report_update();
        self.without_names(&mut status);
        self.without_words(&mut status);
        if let Err(error) = std::fs::write(self.files.status(), format!("{status:#}\n")) {
            self.files.log(&format!("status: {error}"));
        }
    }
}
